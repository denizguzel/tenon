//! Repository > Measure performance: times what Tenon asks of a repository (status,
//! branches, history, a diff and, if allowed, a file change coming back as a live
//! update), collects how big the repository is, turns both into suggestions and into
//! a plain text summary for bug reports. Everything goes through the [`Backend`], so a
//! WSL repository is measured through its agent, the way the window sees it. GPUI-free.

use std::time::{Duration, Instant};

use tenon_backend::Backend;
use tenon_model::{
    DiffOptions, DiffTarget, FileChange, LogQuery, RepoEvent, RepoId, RepoMetrics, RepoStatus,
};

use crate::i18n::fl;
use crate::text;

/// What is timed, in the order it runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Step {
    Status,
    Refs,
    Log,
    Diff,
    /// A file written next to the repository's files until the status shows it, and
    /// removed again.
    Live,
}

impl Step {
    pub(crate) const ALL: [Step; 5] = [Step::Status, Step::Refs, Step::Log, Step::Diff, Step::Live];

    /// How many times the step runs; the median is what counts.
    fn runs(self) -> usize {
        match self {
            Step::Status | Step::Refs => 5,
            Step::Log | Step::Diff | Step::Live => 3,
        }
    }

    /// Up to these durations a result is fast, then fine; slower is slow.
    fn thresholds(self) -> (Duration, Duration) {
        let ms = Duration::from_millis;
        match self {
            Step::Status => (ms(100), ms(300)),
            Step::Refs => (ms(50), ms(200)),
            Step::Log | Step::Diff => (ms(100), ms(400)),
            Step::Live => (ms(100), ms(500)),
        }
    }

    pub(crate) fn label(self) -> String {
        match self {
            Step::Status => fl!("perf-step-status"),
            Step::Refs => fl!("perf-step-refs"),
            Step::Log => fl!("perf-step-log"),
            Step::Diff => fl!("perf-step-diff"),
            Step::Live => fl!("perf-step-live"),
        }
    }
}

/// The durations of one step's runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Samples(Vec<Duration>);

impl Samples {
    pub(crate) fn median(&self) -> Duration {
        let mut sorted = self.0.clone();
        sorted.sort();
        sorted.get(sorted.len() / 2).copied().unwrap_or_default()
    }

    pub(crate) fn slowest(&self) -> Duration {
        self.0.iter().max().copied().unwrap_or_default()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Measured {
    Done(Samples),
    /// Nothing to measure, e.g. no commit to diff yet, or the live check was not allowed.
    Skipped,
    /// The localized reason.
    Failed(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Rating {
    Fast,
    Fine,
    Slow,
}

pub(crate) fn rating(step: Step, duration: Duration) -> Rating {
    let (fast, fine) = step.thresholds();
    if duration <= fast {
        Rating::Fast
    } else if duration <= fine {
        Rating::Fine
    } else {
        Rating::Slow
    }
}

/// Config values that change how fast git is with many files.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Settings {
    pub(crate) untracked_cache: Option<String>,
    pub(crate) fsmonitor: Option<String>,
    pub(crate) many_files: Option<String>,
}

const SETTING_KEYS: [&str; 3] = ["core.untrackedCache", "core.fsmonitor", "feature.manyFiles"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Report {
    pub(crate) steps: Vec<(Step, Measured)>,
    /// The localized reason when the sizes could not be read.
    pub(crate) metrics: Result<RepoMetrics, String>,
    pub(crate) changed_files: usize,
    pub(crate) untracked_files: usize,
    pub(crate) settings: Settings,
}

impl Report {
    pub(crate) fn median(&self, step: Step) -> Option<Duration> {
        self.steps.iter().find_map(|(s, measured)| match measured {
            Measured::Done(samples) if *s == step => Some(samples.median()),
            _ => None,
        })
    }
}

/// How long the live check waits for a change to come back.
const LIVE_TIMEOUT: Duration = Duration::from_secs(3);

/// Runs every step against `repo`, calling `on_step` before each. `live` allows the
/// check that writes and removes a file in the worktree. Blocks for a few seconds.
pub(crate) fn measure(
    backend: &dyn Backend,
    repo: RepoId,
    live: bool,
    mut on_step: impl FnMut(Step),
) -> Report {
    let mut steps = Vec::new();
    let mut status: Option<RepoStatus> = None;
    let mut head: Option<tenon_model::CommitId> = None;
    for step in Step::ALL {
        on_step(step);
        let measured = match step {
            Step::Status => time(step, || backend.status(repo).map(|s| status = Some(s))),
            Step::Refs => time(step, || backend.refs(repo).map(drop)),
            Step::Log => time(step, || {
                let page = backend.log(
                    repo,
                    LogQuery {
                        limit: 300,
                        ..Default::default()
                    },
                )?;
                head = page.commits.first().map(|commit| commit.id.clone());
                Ok(())
            }),
            Step::Diff => match &head {
                None => Measured::Skipped,
                Some(id) => match backend.commit_details(repo, id.clone()) {
                    Err(error) => Measured::Failed(text::error(&error)),
                    Ok(details) => match details.files.first() {
                        None => Measured::Skipped,
                        Some(file) => time(step, || {
                            let target = DiffTarget::Commit {
                                id: id.clone(),
                                path: file.path.clone(),
                            };
                            backend
                                .diff(repo, None, target, DiffOptions::default())
                                .map(drop)
                        }),
                    },
                },
            },
            Step::Live if live => live_check(backend, repo),
            Step::Live => Measured::Skipped,
        };
        steps.push((step, measured));
    }

    let entries = status.map(|status| status.entries).unwrap_or_default();
    let untracked_files = entries
        .iter()
        .filter(|entry| entry.unstaged == Some(FileChange::Untracked))
        .count();
    let settings = backend
        .config(repo, SETTING_KEYS.map(str::to_owned).to_vec())
        .map(|values| {
            let value = |key: &str| {
                values
                    .iter()
                    .find(|value| value.key == key)
                    .and_then(|value| value.effective.clone())
            };
            Settings {
                untracked_cache: value(SETTING_KEYS[0]),
                fsmonitor: value(SETTING_KEYS[1]),
                many_files: value(SETTING_KEYS[2]),
            }
        })
        .unwrap_or_default();
    Report {
        steps,
        metrics: backend.metrics(repo).map_err(|error| text::error(&error)),
        changed_files: entries.len() - untracked_files,
        untracked_files,
        settings,
    }
}

fn time(step: Step, mut run: impl FnMut() -> tenon_model::Result<()>) -> Measured {
    let mut samples = Vec::new();
    for _ in 0..step.runs() {
        let started = Instant::now();
        if let Err(error) = run() {
            return Measured::Failed(text::error(&error));
        }
        samples.push(started.elapsed());
    }
    Measured::Done(Samples(samples))
}

/// Writes a file into the worktree and waits for the status that shows it, then removes
/// it and waits for the status without it; each wait is one sample.
fn live_check(backend: &dyn Backend, repo: RepoId) -> Measured {
    let name = format!(".tenon-measure-{}", std::process::id());
    let events = backend.subscribe();
    let mut samples = Vec::new();
    let mut result = Ok(());
    for _ in 0..Step::Live.runs() {
        for present in [true, false] {
            let contents = present.then(|| b"Tenon performance check\n".to_vec());
            let started = Instant::now();
            if let Err(error) = backend.write_probe_file(repo, name.clone(), contents) {
                result = Err(text::error(&error));
                break;
            }
            if !wait_for(&events, repo, &name, present) {
                result = Err(fl!("perf-live-timeout"));
                break;
            }
            samples.push(started.elapsed());
        }
        if result.is_err() {
            break;
        }
    }
    // Never leave the file behind, whatever happened.
    let _ = backend.write_probe_file(repo, name, None);
    match result {
        Ok(()) => Measured::Done(Samples(samples)),
        Err(reason) => Measured::Failed(reason),
    }
}

/// Whether a status with (or without) `name` arrives in time.
fn wait_for(events: &flume::Receiver<RepoEvent>, repo: RepoId, name: &str, present: bool) -> bool {
    let deadline = Instant::now() + LIVE_TIMEOUT;
    loop {
        match events.recv_deadline(deadline) {
            Ok(RepoEvent::StatusChanged {
                repo: r, status, ..
            }) if r == repo => {
                if status.entries.iter().any(|entry| entry.path == name) == present {
                    return true;
                }
            }
            Ok(_) => {}
            Err(_) => return false,
        }
    }
}

/// Something that would make the repository faster or Tenon's view of it more reliable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Suggestion {
    /// Many loose objects, many packs or garbage: `git gc` packs them.
    Pack { loose: u64, packs: u64 },
    /// Many files and a slow status: git can remember untracked directories.
    UntrackedCache,
    /// A very large index: git's settings for many files.
    ManyFiles,
    /// A large repository on Windows: git's own file system monitor.
    Fsmonitor,
    /// Many untracked files, which every status lists.
    Untracked { count: usize },
    /// Close to the most directories the system lets Tenon watch.
    WatchLimit { watched: u64, limit: u64 },
}

impl Suggestion {
    /// The git arguments that apply it, where Tenon can do so with a click.
    pub(crate) fn git_args(&self) -> Option<Vec<String>> {
        let args: &[&str] = match self {
            Suggestion::Pack { .. } => &["gc"],
            Suggestion::UntrackedCache => &["config", "core.untrackedCache", "true"],
            Suggestion::ManyFiles => &["config", "feature.manyFiles", "true"],
            Suggestion::Fsmonitor => &["config", "core.fsmonitor", "true"],
            Suggestion::Untracked { .. } | Suggestion::WatchLimit { .. } => return None,
        };
        Some(args.iter().map(|arg| (*arg).to_owned()).collect())
    }

    /// A command to copy and run by hand, where Tenon does not run it itself.
    pub(crate) fn manual_command(&self) -> Option<String> {
        match self {
            Suggestion::WatchLimit { limit, .. } => Some(format!(
                "echo fs.inotify.max_user_watches={} | sudo tee /etc/sysctl.d/90-tenon.conf && sudo sysctl --system",
                (limit * 4).max(524_288)
            )),
            _ => None,
        }
    }

    pub(crate) fn title(&self) -> String {
        match self {
            Suggestion::Pack { .. } => fl!("perf-tip-pack-title"),
            Suggestion::UntrackedCache => fl!("perf-tip-untracked-cache-title"),
            Suggestion::ManyFiles => fl!("perf-tip-many-files-title"),
            Suggestion::Fsmonitor => fl!("perf-tip-fsmonitor-title"),
            Suggestion::Untracked { .. } => fl!("perf-tip-untracked-title"),
            Suggestion::WatchLimit { .. } => fl!("perf-tip-watch-limit-title"),
        }
    }

    pub(crate) fn body(&self) -> String {
        match self {
            &Suggestion::Pack { loose, packs } => fl!(
                "perf-tip-pack-body",
                loose = loose.to_string(),
                packs = packs
            ),
            Suggestion::UntrackedCache => fl!("perf-tip-untracked-cache-body"),
            Suggestion::ManyFiles => fl!("perf-tip-many-files-body"),
            Suggestion::Fsmonitor => {
                crate::i18n::fl_os!("perf-tip-fsmonitor-body", "perf-tip-fsmonitor-body-macos")
            }
            &Suggestion::Untracked { count } => {
                fl!("perf-tip-untracked-body", count = count.to_string())
            }
            &Suggestion::WatchLimit { watched, limit } => fl!(
                "perf-tip-watch-limit-body",
                watched = watched.to_string(),
                limit = limit.to_string()
            ),
        }
    }
}

/// Whether a config value turns the setting on (`true`, `yes`, `on`, `1`).
fn enabled(value: Option<&str>) -> bool {
    value.is_some_and(|value| {
        matches!(
            value.trim().to_ascii_lowercase().as_str(),
            "true" | "yes" | "on" | "1"
        )
    })
}

/// What `report` suggests, most useful first; empty when nothing stands out.
pub(crate) fn suggestions(report: &Report) -> Vec<Suggestion> {
    let mut tips = Vec::new();
    let status_slow = report
        .median(Step::Status)
        .is_some_and(|median| rating(Step::Status, median) != Rating::Fast);
    if let Ok(metrics) = &report.metrics {
        let many_files = enabled(report.settings.many_files.as_deref());
        if metrics.tracked_files >= 100_000 && !many_files {
            tips.push(Suggestion::ManyFiles);
        }
        // feature.manyFiles turns the untracked cache on already, whether it is set or
        // about to be suggested.
        if metrics.tracked_files >= 20_000
            && status_slow
            && !many_files
            && !tips.contains(&Suggestion::ManyFiles)
            && !enabled(report.settings.untracked_cache.as_deref())
        {
            tips.push(Suggestion::UntrackedCache);
        }
        if metrics.os == "windows"
            && metrics.tracked_files >= 20_000
            && status_slow
            && !enabled(report.settings.fsmonitor.as_deref())
        {
            tips.push(Suggestion::Fsmonitor);
        }
        if let (Some(watched), Some(limit)) = (metrics.watched_dirs, metrics.watch_limit)
            && limit > 0
            && watched * 10 >= limit * 8
        {
            tips.push(Suggestion::WatchLimit { watched, limit });
        }
        if metrics.loose_objects >= 5_000 || metrics.packs >= 50 || metrics.garbage > 0 {
            tips.push(Suggestion::Pack {
                loose: metrics.loose_objects,
                packs: metrics.packs,
            });
        }
    }
    if report.untracked_files >= 1_000 {
        tips.push(Suggestion::Untracked {
            count: report.untracked_files,
        });
    }
    tips
}

/// A duration for people: whole milliseconds from 10 ms up, one decimal below.
pub(crate) fn duration(duration: Duration) -> String {
    let ms = duration.as_secs_f64() * 1000.0;
    if ms >= 10.0 {
        fl!("perf-ms", n = format!("{ms:.0}"))
    } else {
        fl!("perf-ms", n = format!("{ms:.1}"))
    }
}

/// The report as plain text, to paste into a bug report: where, the timings, the sizes
/// and the suggestions.
pub(crate) fn summary(report: &Report, path: &str, version: &str) -> String {
    let mut lines = vec![
        fl!("perf-summary-title", version = version),
        fl!("perf-summary-path", path = path),
        String::new(),
    ];
    for (step, measured) in &report.steps {
        let result = match measured {
            Measured::Done(samples) => fl!(
                "perf-summary-timing",
                median = duration(samples.median()),
                slowest = duration(samples.slowest())
            ),
            Measured::Skipped => fl!("perf-skipped"),
            Measured::Failed(reason) => fl!("perf-summary-failed", reason = reason.as_str()),
        };
        lines.push(format!("{}: {result}", step.label()));
    }
    lines.push(String::new());
    match &report.metrics {
        Ok(metrics) => {
            for (label, value) in facts(report, metrics) {
                lines.push(format!("{label}: {value}"));
            }
        }
        Err(reason) => lines.push(fl!("perf-summary-failed", reason = reason.as_str())),
    }
    let tips = suggestions(report);
    if !tips.is_empty() {
        lines.push(String::new());
        for tip in tips {
            lines.push(format!("- {}", tip.title()));
        }
    }
    lines.join("\n")
}

/// The sizes worth showing, as label and value.
pub(crate) fn facts(report: &Report, metrics: &RepoMetrics) -> Vec<(String, String)> {
    let mut facts = vec![
        (fl!("perf-fact-tracked"), metrics.tracked_files.to_string()),
        (fl!("perf-fact-changed"), report.changed_files.to_string()),
        (
            fl!("perf-fact-untracked"),
            report.untracked_files.to_string(),
        ),
        (fl!("perf-fact-commits"), metrics.commits.to_string()),
        (
            fl!("perf-fact-loose"),
            fl!(
                "perf-fact-objects",
                count = metrics.loose_objects.to_string(),
                size = text::file_size(metrics.loose_size_kib * 1024)
            ),
        ),
        (
            fl!("perf-fact-packed"),
            fl!(
                "perf-fact-packs",
                count = metrics.packed_objects.to_string(),
                packs = metrics.packs,
                size = text::file_size(metrics.pack_size_kib * 1024)
            ),
        ),
    ];
    match (metrics.watched_dirs, metrics.watch_limit) {
        (Some(watched), Some(limit)) => facts.push((
            fl!("perf-fact-watched"),
            fl!(
                "perf-fact-watched-of",
                watched = watched.to_string(),
                limit = limit.to_string()
            ),
        )),
        (Some(watched), None) => facts.push((fl!("perf-fact-watched"), watched.to_string())),
        (None, _) => facts.push((fl!("perf-fact-watched"), fl!("perf-fact-watched-recursive"))),
    }
    let system = match metrics.os.as_str() {
        "linux" => "Linux".to_owned(),
        "windows" => "Windows".to_owned(),
        "macos" => "macOS".to_owned(),
        other => other.to_owned(),
    };
    facts.push((fl!("perf-fact-system"), system));
    facts
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    fn report(status_ms: u64, metrics: RepoMetrics) -> Report {
        Report {
            steps: vec![(Step::Status, Measured::Done(Samples(vec![ms(status_ms)])))],
            metrics: Ok(metrics),
            changed_files: 0,
            untracked_files: 0,
            settings: Settings::default(),
        }
    }

    #[test]
    fn the_median_ignores_one_slow_run() {
        let samples = Samples(vec![ms(5), ms(90), ms(6), ms(4), ms(7)]);
        assert_eq!(samples.median(), ms(6));
        assert_eq!(samples.slowest(), ms(90));
        assert_eq!(Samples(Vec::new()).median(), Duration::ZERO);
    }

    #[test]
    fn rates_against_each_steps_thresholds() {
        assert_eq!(rating(Step::Status, ms(20)), Rating::Fast);
        assert_eq!(rating(Step::Status, ms(250)), Rating::Fine);
        assert_eq!(rating(Step::Refs, ms(250)), Rating::Slow);
    }

    #[test]
    fn a_small_fast_repository_needs_nothing() {
        let metrics = RepoMetrics {
            tracked_files: 300,
            watched_dirs: Some(40),
            watch_limit: Some(65_536),
            os: "linux".into(),
            ..Default::default()
        };
        assert!(suggestions(&report(8, metrics)).is_empty());
    }

    #[test]
    fn a_large_slow_repository_gets_git_settings() {
        let metrics = RepoMetrics {
            tracked_files: 150_000,
            loose_objects: 9_000,
            packs: 3,
            os: "windows".into(),
            ..Default::default()
        };
        let tips = suggestions(&report(400, metrics.clone()));
        assert_eq!(
            tips,
            [
                Suggestion::ManyFiles,
                Suggestion::Fsmonitor,
                Suggestion::Pack {
                    loose: 9_000,
                    packs: 3
                }
            ]
        );
        assert_eq!(
            tips[0].git_args().unwrap(),
            ["config", "feature.manyFiles", "true"]
        );

        // Already set up: only what is still missing.
        let mut tuned = report(400, metrics);
        tuned.settings = Settings {
            untracked_cache: None,
            fsmonitor: Some("true".into()),
            many_files: Some("yes".into()),
        };
        assert_eq!(
            suggestions(&tuned),
            [Suggestion::Pack {
                loose: 9_000,
                packs: 3
            }]
        );
    }

    #[test]
    fn warns_before_the_watch_limit() {
        let metrics = RepoMetrics {
            watched_dirs: Some(7_000),
            watch_limit: Some(8_192),
            os: "linux".into(),
            ..Default::default()
        };
        let tips = suggestions(&report(8, metrics));
        assert_eq!(
            tips,
            [Suggestion::WatchLimit {
                watched: 7_000,
                limit: 8_192
            }]
        );
        assert!(tips[0].git_args().is_none());
        assert!(
            tips[0]
                .manual_command()
                .unwrap()
                .contains("max_user_watches=524288")
        );
    }

    #[test]
    fn the_summary_lists_timings_sizes_and_tips() {
        let mut report = report(
            12,
            RepoMetrics {
                tracked_files: 1_234,
                loose_objects: 6_000,
                os: "linux".into(),
                ..Default::default()
            },
        );
        report.steps.push((Step::Live, Measured::Skipped));
        let text = summary(&report, "/work/repo", "1.2.3");
        assert!(text.contains("1.2.3"), "{text}");
        assert!(text.contains("/work/repo"), "{text}");
        assert!(text.contains("1234"), "{text}");
        assert!(
            text.contains(
                &Suggestion::Pack {
                    loose: 6_000,
                    packs: 0
                }
                .title()
            )
        );
    }
}
