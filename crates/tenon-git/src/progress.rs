//! Reads the progress git and git-lfs print, and turns it into one that follows the bytes
//! moved: git counts objects and git-lfs files, so one large file among three stands at 66%
//! from its first byte to its last.
//!
//! What a push sends and what git-lfs downloads can be added up (`measure.rs`). What git
//! itself receives cannot, since the server only says how many objects there are; its
//! percentage goes once it stops saying anything ([`Stall`]).

mod lfs;
mod measure;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use tenon_model::{LfsCommand, Operation, ProgressStep, Transfer};

use crate::ops::ProgressFn;
use lfs::Download;
use measure::{Measure, Pointer};

/// git's phase that sends a push's objects.
const SENDING: &str = "Writing objects";
/// git-lfs's phase that sends the files' contents, before git's own.
const UPLOADING: &str = "Uploading LFS objects";

/// git-lfs's phase that fetches files on its own (`git lfs pull`), and what a download that
/// git-lfs does as git's filter is reported as.
const DOWNLOADING: &str = "Downloading LFS objects";
/// git's phase for that filter; it moves only when a file is through.
const FILTERING: &str = "Filtering content";

/// Parses a progress line of git or git-lfs, e.g.
/// `remote: Receiving objects:  45% (450/1000), 1.20 MiB | 800.00 KiB/s`.
pub(crate) fn parse(line: &str) -> Option<ProgressStep> {
    let line = line.trim();
    let line = line.strip_prefix("remote:").unwrap_or(line).trim_start();
    let (phase, rest) = line.split_once(':')?;
    let (percent, rest) = rest.trim_start().split_once('%')?;
    if phase.is_empty() || percent.is_empty() || !percent.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let percent = percent.parse::<u32>().ok()?.min(100) as u8;
    let phase = phase.trim();
    let transfer = rest.split_once("), ").and_then(|(_, rest)| transfer(rest));
    // git-lfs counts files: 0% until the first one is through, whatever was sent of it.
    let stuck = percent == 0 && is_lfs(phase) && transfer.is_some_and(|moved| moved.bytes > 0);
    Some(ProgressStep {
        phase: phase.to_owned(),
        percent: (!stuck).then_some(percent),
        transfer,
    })
}

/// Like [`parse`], only for the lines git-lfs prints, which reach stdout through the
/// `pre-push` hook.
pub(crate) fn parse_lfs(line: &[u8]) -> Option<ProgressStep> {
    // Real output may be anything; the lines looked for are short.
    if line.len() > 512 {
        return None;
    }
    parse(std::str::from_utf8(line).ok()?).filter(|step| is_lfs(&step.phase))
}

fn is_lfs(phase: &str) -> bool {
    phase.ends_with(" LFS objects")
}

/// `1.20 MiB | 800.00 KiB/s, done.`
fn transfer(text: &str) -> Option<Transfer> {
    let text = text.split(", ").next()?;
    let (bytes, speed) = match text.split_once(" | ") {
        Some((bytes, speed)) => (bytes, speed.trim().strip_suffix("/s").and_then(size)),
        None => (text, None),
    };
    Some(Transfer {
        bytes: size(bytes)?,
        total: None,
        per_second: speed,
    })
}

/// A size as git (`1.20 MiB`, `537 bytes`) or git-lfs (`1.2 MB`) writes it.
fn size(text: &str) -> Option<u64> {
    let (number, unit) = text.trim().split_once(' ')?;
    let unit: f64 = match unit {
        "B" | "byte" | "bytes" => 1.,
        "KiB" => 1024.,
        "MiB" => 1024_f64.powi(2),
        "GiB" => 1024_f64.powi(3),
        "KB" => 1e3,
        "MB" => 1e6,
        "GB" => 1e9,
        "TB" => 1e12,
        _ => return None,
    };
    let number: f64 = number.parse().ok()?;
    (number.is_finite() && number >= 0.).then_some((number * unit) as u64)
}

/// Hears of a running git's progress.
pub(crate) trait Reporter {
    fn step(&mut self, step: ProgressStep);

    /// Called every few milliseconds while git runs, for progress git does not print.
    fn tick(&mut self) {}
}

impl<F: FnMut(ProgressStep)> Reporter for F {
    fn step(&mut self, step: ProgressStep) {
        self(step);
    }
}

/// Passes on the progress of one operation, with percentages that follow the bytes.
pub(crate) struct Tracker<'a, 'b> {
    out: &'a mut ProgressFn<'b>,
    /// The size of what git sends.
    objects: Option<Measure<u64>>,
    /// The files git-lfs sends.
    uploads: Option<Measure<Vec<Pointer>>>,
    /// The files git-lfs fetches.
    download: Option<Download>,
    stall: Stall,
}

impl<'a, 'b> Tracker<'a, 'b> {
    pub(crate) fn new(out: &'a mut ProgressFn<'b>) -> Self {
        Self {
            out,
            objects: None,
            uploads: None,
            download: None,
            stall: Stall::default(),
        }
    }

    /// For a clone into `dest`.
    pub(crate) fn of_clone(dest: &Path, out: &'a mut ProgressFn<'b>) -> Self {
        let mut this = Self::new(out);
        let revisions = vec!["HEAD^{tree}".to_owned()];
        let storage = dest.join(".git").join("lfs");
        this.download = Some(Download::new(dest.to_owned(), storage, revisions));
        this
    }

    /// For `operation` in the repository at `workdir`, whose shared git folder is
    /// `common_dir` and which has the commit `head` checked out.
    pub(crate) fn of_operation(
        workdir: PathBuf,
        common_dir: &Path,
        head: Option<String>,
        operation: &Operation,
        out: &'a mut ProgressFn<'b>,
    ) -> Self {
        let mut this = Self::new(out);
        if let Some(revisions) = pushed(operation) {
            this.objects = Some(measure::object_bytes(workdir.clone(), revisions.clone()));
            this.uploads = Some(measure::pointers(workdir, revisions));
            return this;
        }
        let revisions = match operation {
            Operation::Lfs(LfsCommand::Push { .. }) => {
                let revisions = ["--branches", "--tags"].map(str::to_owned);
                this.uploads = Some(measure::pointers(workdir, revisions.into()));
                return this;
            }
            Operation::Lfs(LfsCommand::Fetch | LfsCommand::Pull) => vec!["HEAD^{tree}".to_owned()],
            // Only what changes is written, so only that is downloaded.
            Operation::Pull { .. } => ["FETCH_HEAD^{tree}".to_owned()]
                .into_iter()
                .chain(head.map(|head| format!("^{head}^{{tree}}")))
                .collect(),
            _ => return this,
        };
        this.download = Some(Download::new(workdir, common_dir.join("lfs"), revisions));
        this
    }

    /// `step` as git reported it, with the share of the bytes where they are known.
    fn adjust(&mut self, mut step: ProgressStep) -> ProgressStep {
        if step.percent == Some(100) {
            return step;
        }
        let total = match step.phase.as_str() {
            SENDING => self.objects.as_mut().map(|objects| objects.get().copied()),
            UPLOADING => self.uploads.as_mut().map(|files| files.get().map(sum)),
            DOWNLOADING => self.download.as_mut().map(|files| files.wanted().map(sum)),
            _ => None,
        };
        match total {
            Some(Known::Yes(total)) if total > 0 => {
                of_total(&mut step, total);
                return step;
            }
            // Not git's own figure for a moment, which would then jump back.
            Some(Known::NotYet) => {
                step.percent = None;
                return step;
            }
            _ => {}
        }
        if self.stall.says_nothing(&step) {
            step.percent = None;
        }
        step
    }
}

impl Reporter for Tracker<'_, '_> {
    fn step(&mut self, step: ProgressStep) {
        // The download's own steps say more.
        if step.phase == FILTERING
            && step.percent != Some(100)
            && self.download.as_ref().is_some_and(Download::is_followed)
        {
            return;
        }
        if step.phase == DOWNLOADING
            && let Some(download) = &mut self.download
        {
            download.is_reported();
        }
        let step = self.adjust(step);
        (self.out)(step);
    }

    fn tick(&mut self) {
        if let Some((transfer, total)) = self.download.as_mut().and_then(Download::look) {
            let mut step = ProgressStep {
                phase: DOWNLOADING.to_owned(),
                percent: None,
                transfer: Some(transfer),
            };
            of_total(&mut step, total);
            (self.out)(step);
        }
    }
}

/// A figure that takes a moment to find out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Known<T> {
    Yes(T),
    NotYet,
    Never,
}

impl<T> Known<T> {
    fn map<U>(self, map: impl FnOnce(T) -> U) -> Known<U> {
        match self {
            Self::Yes(value) => Known::Yes(map(value)),
            Self::NotYet => Known::NotYet,
            Self::Never => Known::Never,
        }
    }
}

impl<T: Copy> Known<&T> {
    fn copied(self) -> Known<T> {
        self.map(|value| *value)
    }
}

#[allow(clippy::ptr_arg)] // Passed to `Known::map` as it is.
fn sum(files: &Vec<Pointer>) -> u64 {
    files
        .iter()
        .fold(0, |sum, file| sum.saturating_add(file.size))
}

/// Makes `step` say how much of `total` bytes it moved. 100% is for git to say: what it
/// compresses on the way may differ from what was measured.
fn of_total(step: &mut ProgressStep, total: u64) {
    let transfer = step.transfer.get_or_insert_default();
    let share = u128::from(transfer.bytes) * 100 / u128::from(total.max(1));
    step.percent = Some(share.min(99) as u8);
    transfer.total = (transfer.bytes <= total).then_some(total);
}

/// The revisions whose objects `operation` pushes, as `git rev-list` takes them.
fn pushed(operation: &Operation) -> Option<Vec<String>> {
    let (mut revisions, remote): (Vec<String>, _) = match operation {
        Operation::Push {
            remote,
            branches,
            tags,
            ..
        } => {
            let mut tips: Vec<String> = if branches.is_empty() {
                vec!["HEAD".into()]
            } else {
                branches.iter().map(|b| b.local.clone()).collect()
            };
            if *tags {
                tips.push("--tags".into());
            }
            (tips, remote.as_deref())
        }
        Operation::PushTag { remote, name } => {
            (vec![format!("refs/tags/{name}")], Some(remote.as_str()))
        }
        _ => return None,
    };
    revisions.push("--not".into());
    revisions.push(match remote {
        Some(remote) => format!("--remotes={remote}"),
        None => "--remotes".into(),
    });
    Some(revisions)
}

/// Notices when a percentage that counts objects stands still while the bytes go on, as it
/// does for a large file.
#[derive(Default)]
struct Stall {
    phase: String,
    percent: u8,
    /// When the phase got to `percent`, and the bytes moved until then.
    since: Option<(Instant, u64)>,
    /// The phase's percentage proved to say nothing.
    found: bool,
}

/// How long a percentage may stand still, and how much may move meanwhile, before it goes.
const STALL_TIME: Duration = Duration::from_secs(1);
const STALL_BYTES: u64 = 10_000_000;

impl Stall {
    fn says_nothing(&mut self, step: &ProgressStep) -> bool {
        let (Some(percent), Some(moved)) = (step.percent, step.transfer) else {
            return self.found && self.phase == step.phase;
        };
        if self.phase != step.phase {
            *self = Self {
                phase: step.phase.clone(),
                ..Self::default()
            };
        }
        match self.since {
            Some((at, before)) if self.percent == percent => {
                // More than everything before it, twice over: one object outweighs the rest.
                let here = moved.bytes.saturating_sub(before);
                let large = here >= STALL_BYTES && here / 2 >= before;
                self.found |= large && at.elapsed() >= STALL_TIME;
            }
            _ => {
                self.percent = percent;
                self.since = Some((Instant::now(), moved.bytes));
            }
        }
        self.found
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tenon_test_support::{commit_all, git, init, write};

    fn step(phase: &str, percent: u8, transfer: Option<Transfer>) -> ProgressStep {
        ProgressStep {
            phase: phase.into(),
            percent: Some(percent),
            transfer,
        }
    }

    #[test]
    fn parses_progress_lines() {
        assert_eq!(
            parse("Receiving objects:  45% (450/1000)"),
            Some(step("Receiving objects", 45, None))
        );
        assert_eq!(
            parse("remote: Counting objects: 100% (3/3), done."),
            Some(step("Counting objects", 100, None))
        );
        assert_eq!(
            parse("Resolving deltas:   7% (1/14)"),
            Some(step("Resolving deltas", 7, None))
        );
        assert_eq!(parse("fatal: repository not found"), None);
        assert_eq!(parse("From /tmp/x"), None);
    }

    #[test]
    fn parses_bytes_and_speed() {
        let transfer = |bytes, per_second| {
            Some(Transfer {
                bytes,
                total: None,
                per_second,
            })
        };
        assert_eq!(
            parse("Writing objects:  66% (2/3), 1.50 MiB | 512.00 KiB/s"),
            Some(step(
                "Writing objects",
                66,
                transfer(1_572_864, Some(524_288))
            ))
        );
        assert_eq!(
            parse("Writing objects: 100% (5/5), 537 bytes | 537.00 KiB/s, done."),
            Some(step("Writing objects", 100, transfer(537, Some(549_888))))
        );
        assert_eq!(
            parse("Uploading LFS objects:  45% (1/2), 500 MB | 3.2 MB/s     "),
            Some(step(
                "Uploading LFS objects",
                45,
                transfer(500_000_000, Some(3_200_000))
            ))
        );
        let first = parse("Uploading LFS objects:   0% (0/2), 88 MB | 12 MB/s").unwrap();
        assert_eq!(first.percent, None);
        assert_eq!(
            parse("Receiving objects:  10% (1/10), 12 parsecs | 1 MiB/s"),
            Some(step("Receiving objects", 10, None))
        );
    }

    #[test]
    fn only_lfs_lines_are_taken_from_stdout() {
        assert!(parse_lfs(b"Uploading LFS objects:   0% (0/1), 0 B | 0 B/s").is_some());
        assert!(parse_lfs(b"Coverage: 45% (9/20)").is_none());
        assert!(parse_lfs(b"\xff\xfe: 45%").is_none());
    }

    fn moved(bytes: u64) -> Option<Transfer> {
        Some(Transfer {
            bytes,
            ..Transfer::default()
        })
    }

    /// What `tracker` makes of `step` once it knows the total.
    fn settled(tracker: &mut Tracker<'_, '_>, step: &ProgressStep) -> ProgressStep {
        let start = Instant::now();
        loop {
            let adjusted = tracker.adjust(step.clone());
            if adjusted.percent.is_some() {
                return adjusted;
            }
            assert!(start.elapsed() < measure::MEASURE_LIMIT, "never measured");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn tracker<'a, 'b>(
        dir: &Path,
        operation: &Operation,
        out: &'a mut ProgressFn<'b>,
    ) -> Tracker<'a, 'b> {
        Tracker::of_operation(dir.to_owned(), &dir.join(".git"), None, operation, out)
    }

    fn push() -> Operation {
        Operation::Push {
            remote: Some("origin".into()),
            branches: vec![],
            force_with_lease: false,
            tags: false,
        }
    }

    #[test]
    fn git_lfs_is_measured_by_its_pointers() {
        let dir = init();
        let pointer = |name: char, size: u64| {
            let oid = name.to_string().repeat(64);
            format!("version https://git-lfs.github.com/spec/v1\noid sha256:{oid}\nsize {size}\n")
        };
        write(dir.path(), "sent.bin", &pointer('a', 500_000_000));
        commit_all(dir.path(), "sent");
        git(
            dir.path(),
            &["update-ref", "refs/remotes/origin/main", "HEAD"],
        );
        write(dir.path(), "one.bin", &pointer('b', 300_000_000));
        write(dir.path(), "two.bin", &pointer('c', 200_000_000));
        write(dir.path(), "size.txt", "size 7\n");
        write(dir.path(), "large.txt", &"size 9\n".repeat(1000));
        commit_all(dir.path(), "to push");

        let mut out = |_| {};
        let uploading = step(UPLOADING, 50, moved(250_000_000));
        let sent = settled(&mut tracker(dir.path(), &push(), &mut out), &uploading);
        assert_eq!(sent.percent, Some(50));
        assert_eq!(sent.transfer.unwrap().total, Some(500_000_000));
        // Everything there is; git-lfs counts what the server has as sent.
        let all = Operation::Lfs(LfsCommand::Push {
            remote: "origin".into(),
        });
        let sent = settled(&mut tracker(dir.path(), &all, &mut out), &uploading);
        assert_eq!(sent.percent, Some(25));
        // Nothing of it is here yet.
        let fetch = Operation::Lfs(LfsCommand::Fetch);
        let downloading = step(DOWNLOADING, 66, moved(100_000_000));
        let got = settled(&mut tracker(dir.path(), &fetch, &mut out), &downloading);
        assert_eq!(got.percent, Some(10));
        assert_eq!(got.transfer.unwrap().total, Some(1_000_000_000));

        assert_eq!(measure::parse_batch(b"abc missing\nabd blob 2\nhi\n"), []);
    }

    #[test]
    fn a_push_is_measured_in_bytes() {
        let dir = init();
        // Does not compress: a xorshift sequence.
        let mut state = 0x2545_f491_4f6c_dd1d_u64;
        let noise: Vec<u8> = std::iter::repeat_with(|| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state as u8
        })
        .take(1_000_000)
        .collect();
        std::fs::write(dir.path().join("large.bin"), noise).unwrap();
        commit_all(dir.path(), "large");
        let mut out = |_| {};
        let mut progress = tracker(dir.path(), &push(), &mut out);
        // Other phases stay as they are.
        let counting = step("Counting objects", 50, None);
        assert_eq!(progress.adjust(counting.clone()), counting);
        let half = settled(&mut progress, &step(SENDING, 66, moved(500_000)));
        assert_eq!(half.percent, Some(49));
        let total = half.transfer.unwrap().total.unwrap();
        assert!((1_000_000..1_010_000).contains(&total), "{total}");
        // More than measured: not done before git says so.
        let over = progress.adjust(step(SENDING, 66, moved(2_000_000)));
        assert_eq!(over.percent, Some(99));
        assert_eq!(over.transfer.unwrap().total, None);

        // Nothing left to send once the remote has it.
        git(
            dir.path(),
            &["update-ref", "refs/remotes/origin/main", "HEAD"],
        );
        let mut progress = tracker(dir.path(), &push(), &mut out);
        let sent = step(SENDING, 66, moved(1));
        assert_eq!(settled(&mut progress, &sent), sent);
    }

    #[test]
    fn a_percentage_goes_once_one_object_outweighs_the_rest() {
        const MB: u64 = 1_000_000;
        let receiving = |percent, bytes| step("Receiving objects", percent, moved(bytes));
        let later = |stall: &mut Stall| {
            let (at, _) = stall.since.as_mut().unwrap();
            *at = at.checked_sub(STALL_TIME).unwrap();
        };
        let mut stall = Stall::default();
        assert!(!stall.says_nothing(&receiving(66, MB)));
        // A lot, but at once.
        assert!(!stall.says_nothing(&receiving(66, 30 * MB)));
        later(&mut stall);
        assert!(stall.says_nothing(&receiving(66, 40 * MB)));
        // Not back for a moment when the next object starts.
        assert!(stall.says_nothing(&receiving(75, 90 * MB)));
        // Another phase starts afresh.
        assert!(!stall.says_nothing(&step("Resolving deltas", 10, None)));

        // Slow, but every percent weighs the same.
        let mut stall = Stall::default();
        for percent in 10..20 {
            assert!(!stall.says_nothing(&receiving(percent, u64::from(percent) * 20 * MB)));
            later(&mut stall);
            let almost = u64::from(percent) * 20 * MB + 19 * MB;
            assert!(!stall.says_nothing(&receiving(percent, almost)));
        }
    }
}
