//! The repositories the benchmark works on and the changes it makes to them.
//!
//! Sources are never written to. Every run works on a fresh copy: a `git clone --shared
//! --no-checkout` (objects through alternates) given the source's refs exactly and a copy
//! of its commit-graph file, so git and gix read commits as fast as in the source. A
//! scenario prepares the copy before the engine opens it, then changes it with the git
//! CLI once the graph is complete. Dates are fixed, so every run builds the same commits.

use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context, Result, bail};

/// A change to measure, or `Open` for none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scenario {
    /// Opening the history: the first screen, then the whole graph.
    Open,
    /// One new commit on `HEAD`.
    Commit,
    /// 50 commits on a new branch from an old commit, with old dates.
    OldBranch,
    /// About 2,000 commits of an unrelated history under `refs/remotes/import/`, as a
    /// fetch of another remote would add them.
    Fetch,
    /// A branch with 20 commits of its own is deleted.
    BranchDeleted,
    /// The last 10 commits of `HEAD` are rewritten, and the remote branches that pointed
    /// at the old tip follow (a force-push).
    ForcePush,
    /// A new annotated tag on an old commit.
    OldTag,
    /// A commit on `HEAD` whose dates lie years before its parent's (clock skew).
    ClockSkew,
    /// A merge commit on `HEAD` bringing in a topic branch started 50 commits back.
    Merge,
}

impl Scenario {
    pub const ALL: [Scenario; 9] = [
        Scenario::Open,
        Scenario::Commit,
        Scenario::OldBranch,
        Scenario::Fetch,
        Scenario::BranchDeleted,
        Scenario::ForcePush,
        Scenario::OldTag,
        Scenario::ClockSkew,
        Scenario::Merge,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Scenario::Open => "open",
            Scenario::Commit => "commit",
            Scenario::OldBranch => "old-branch",
            Scenario::Fetch => "fetch",
            Scenario::BranchDeleted => "branch-deleted",
            Scenario::ForcePush => "force-push",
            Scenario::OldTag => "old-tag",
            Scenario::ClockSkew => "clock-skew",
            Scenario::Merge => "merge",
        }
    }

    pub fn by_name(name: &str) -> Option<Scenario> {
        Scenario::ALL.into_iter().find(|s| s.name() == name)
    }

    pub fn description(self) -> &'static str {
        match self {
            Scenario::Open => "open the history: first screen, then the whole graph",
            Scenario::Commit => "one new commit on HEAD",
            Scenario::OldBranch => "50 commits on a new branch from an old commit, old dates",
            Scenario::Fetch => "a fetch adds ~2,000 commits of another history under refs/remotes",
            Scenario::BranchDeleted => "a branch with 20 commits of its own is deleted",
            Scenario::ForcePush => "force-push: the last 10 commits of HEAD are rewritten",
            Scenario::OldTag => "a new annotated tag on an old commit",
            Scenario::ClockSkew => "a commit on HEAD dated years before its parent",
            Scenario::Merge => "a merge commit on HEAD bringing in a topic branch",
        }
    }

    /// Whether the scenario changes the repository after the graph is built.
    pub fn changes(self) -> bool {
        self != Scenario::Open
    }

    /// What happens before the engine opens the copy.
    pub fn prepare(self, repo: &Path) -> Result<()> {
        match self {
            Scenario::BranchDeleted => {
                let base = commit_at(repo, 0.5)?;
                let tip = chain(repo, &base, 20, time_of(repo, &base)? + 3_600, "doomed")?;
                update_ref(repo, "refs/heads/bench/doomed", &tip)
            }
            Scenario::Merge => {
                let base = commit_at_depth(repo, 50)?;
                let tip = chain(repo, &base, 3, time_of(repo, &base)? + 600, "topic")?;
                update_ref(repo, "refs/heads/bench/topic", &tip)
            }
            _ => Ok(()),
        }
    }

    /// The change itself, made once the engine's graph is complete.
    pub fn change(self, repo: &Path) -> Result<()> {
        match self {
            Scenario::Open => Ok(()),
            Scenario::Commit => {
                let head = rev(repo, "HEAD")?;
                let tip = commit(
                    repo,
                    &head,
                    &[&head],
                    "bench: one more commit",
                    time_of(repo, &head)? + 60,
                )?;
                update_ref(repo, "HEAD", &tip)
            }
            Scenario::OldBranch => {
                let base = commit_at(repo, 0.7)?;
                let tip = chain(repo, &base, 50, time_of(repo, &base)? + 3_600, "old work")?;
                update_ref(repo, "refs/heads/bench/old-work", &tip)
            }
            Scenario::Fetch => {
                let newest = time_of(repo, &rev(repo, "HEAD")?)?;
                import_history(
                    repo,
                    "refs/remotes/import",
                    2_000,
                    newest - 3 * YEAR,
                    newest,
                )
            }
            Scenario::BranchDeleted => {
                git(repo, &["update-ref", "-d", "refs/heads/bench/doomed"]).map(drop)
            }
            Scenario::ForcePush => {
                let old = rev(repo, "HEAD")?;
                let base = commit_at_depth(repo, 10)?;
                let tip = chain(repo, &base, 10, time_of(repo, &old)? + 60, "rewritten")?;
                // The branch and every remote branch that pointed at the old tip.
                let refs = git(
                    repo,
                    &["for-each-ref", "--format=%(refname)", "--points-at", &old],
                )?;
                for name in refs.lines().filter(|name| {
                    name.starts_with("refs/heads/") || name.starts_with("refs/remotes/")
                }) {
                    update_ref(repo, name, &tip)?;
                }
                update_ref(repo, "HEAD", &tip)
            }
            Scenario::OldTag => {
                let target = commit_at(repo, 0.8)?;
                let date = format!("{} +0000", time_of(repo, &target)? + 86_400);
                run(Command::new("git")
                    .current_dir(repo)
                    .args(GIT_CONFIG)
                    .args(["tag", "-a", "-m", "bench: an old tag", "bench-old-tag"])
                    .arg(&target)
                    .envs(identity(&date)))
                .map(drop)
            }
            Scenario::ClockSkew => {
                let head = rev(repo, "HEAD")?;
                // 2001-01-01, years before any parent in the test repositories.
                let tip = commit(repo, &head, &[&head], "bench: a skewed clock", 978_307_200)?;
                update_ref(repo, "HEAD", &tip)
            }
            Scenario::Merge => {
                let head = rev(repo, "HEAD")?;
                let topic = rev(repo, "refs/heads/bench/topic")?;
                let tip = commit(
                    repo,
                    &head,
                    &[&head, &topic],
                    "bench: merge the topic branch",
                    time_of(repo, &head)? + 120,
                )?;
                update_ref(repo, "HEAD", &tip)
            }
        }
    }
}

const YEAR: i64 = 365 * 86_400;

/// Settings every git call here uses: no automatic gc or maintenance in the copies.
const GIT_CONFIG: [&str; 6] = [
    "-c",
    "gc.auto=0",
    "-c",
    "maintenance.auto=false",
    "-c",
    "commit.gpgsign=false",
];

/// Makes a fresh copy of `source` at `dest` for one run; see the module documentation.
pub fn copy_repo(source: &Path, dest: &Path) -> Result<()> {
    if dest.exists() {
        std::fs::remove_dir_all(dest).with_context(|| format!("removing {}", dest.display()))?;
    }
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent)?;
    }
    run(Command::new("git")
        .args(GIT_CONFIG)
        .args(["clone", "-q", "--shared", "--no-checkout"])
        .arg(source)
        .arg(dest))?;
    let from = git_dir(source);
    let to = dest.join(".git");
    // The source's refs, exactly.
    let _ = std::fs::remove_file(to.join("packed-refs"));
    std::fs::remove_dir_all(to.join("refs"))?;
    copy_tree(&from.join("refs"), &to.join("refs"))?;
    for file in ["packed-refs", "HEAD"] {
        if from.join(file).exists() {
            std::fs::copy(from.join(file), to.join(file))?;
        }
    }
    // The commit-graph, so the copy reads commits as fast as the source (and the app
    // does not start writing one when it opens the copy).
    let info = from.join("objects/info");
    if info.join("commit-graph").exists() {
        std::fs::copy(
            info.join("commit-graph"),
            to.join("objects/info/commit-graph"),
        )?;
    }
    if info.join("commit-graphs").is_dir() {
        copy_tree(
            &info.join("commit-graphs"),
            &to.join("objects/info/commit-graphs"),
        )?;
    }
    Ok(())
}

/// Creates the tiny synthetic repository in `dir` (once): about 160 commits on `main`
/// with topic branches merged into it, open branches, a remote branch and tags.
pub fn make_tiny(dir: &Path) -> Result<PathBuf> {
    if dir.join(".git/objects/info/commit-graph").exists() {
        return Ok(dir.to_path_buf());
    }
    if dir.exists() {
        std::fs::remove_dir_all(dir)?;
    }
    std::fs::create_dir_all(dir)?;
    run(Command::new("git")
        .current_dir(dir)
        .args(GIT_CONFIG)
        .args(["init", "-q", "-b", "main"]))?;
    let mut out = Stream::new(1_600_000_000, 3_600);
    let mut main_tip: Option<u32> = None;
    for round in 0..20 {
        let mut topic = main_tip;
        for _ in 0..3 {
            topic = Some(out.commit(&format!("refs/heads/topic{round}"), topic, None));
        }
        for _ in 0..4 {
            main_tip = Some(out.commit("refs/heads/main", main_tip, None));
        }
        if round % 4 != 3 {
            main_tip = Some(out.commit("refs/heads/main", main_tip, topic));
        }
        if round % 4 == 0 {
            out.tag(&format!("v0.{round}"), main_tip.unwrap_or(1));
        }
    }
    out.reset(
        "refs/remotes/origin/main",
        main_tip.map_or(1, |tip| tip.saturating_sub(5)),
    );
    fast_import(dir, &out.text)?;
    // Merged topics are deleted, as after a pull request; the others stay open.
    for round in 0..20 {
        if round % 4 != 3 {
            git(
                dir,
                &["update-ref", "-d", &format!("refs/heads/topic{round}")],
            )?;
        }
    }
    git(dir, &["symbolic-ref", "HEAD", "refs/heads/main"])?;
    git(dir, &["commit-graph", "write", "--reachable"])?;
    Ok(dir.to_path_buf())
}

/// Adds about `count` commits of a history unrelated to the repository's under `prefix`
/// (`main` and a `topic` branch merged into it every 40 commits), dated from `from` to
/// `to`.
pub fn import_history(repo: &Path, prefix: &str, count: u32, from: i64, to: i64) -> Result<()> {
    let step = ((to - from) / i64::from(count.max(1))).max(1);
    let mut out = Stream::new(from, step);
    let (main, topic_ref) = (format!("{prefix}/main"), format!("{prefix}/topic"));
    let mut main_tip: Option<u32> = None;
    while out.mark < count {
        if out.mark % 40 == 20 {
            let mut topic = main_tip;
            for _ in 0..5 {
                topic = Some(out.commit(&topic_ref, topic, None));
            }
            main_tip = Some(out.commit(&main, main_tip, topic));
        } else {
            main_tip = Some(out.commit(&main, main_tip, None));
        }
    }
    fast_import(repo, &out.text)
}

/// A `git fast-import` stream being written: commits a fixed step apart in time, by three
/// authors in turn, each changing one small file.
#[derive(Debug)]
struct Stream {
    text: String,
    mark: u32,
    time: i64,
    step: i64,
}

impl Stream {
    fn new(time: i64, step: i64) -> Self {
        Self {
            text: String::new(),
            mark: 0,
            time,
            step,
        }
    }

    /// A commit on `reference` with first parent `from` and second parent `merge`;
    /// returns its mark.
    fn commit(&mut self, reference: &str, from: Option<u32>, merge: Option<u32>) -> u32 {
        self.mark += 1;
        self.time += self.step;
        let (mark, time) = (self.mark, self.time);
        let name = reference.rsplit('/').next().unwrap_or(reference);
        let message = match merge {
            Some(_) => format!("Merge into {name} ({mark})"),
            None => format!("Change {mark} on {name}"),
        };
        let author = mark % 3;
        let _ = write!(
            self.text,
            "commit {reference}\nmark :{mark}\n\
             author Author {author} <author{author}@example.com> {time} +0000\n\
             committer Author {author} <author{author}@example.com> {time} +0000\n\
             data {}\n{message}\n",
            message.len()
        );
        if let Some(from) = from {
            let _ = writeln!(self.text, "from :{from}");
        }
        if let Some(merge) = merge {
            let _ = writeln!(self.text, "merge :{merge}");
        }
        let _ = write!(
            self.text,
            "M 100644 inline file{}.txt\ndata 4\n{:03}\n\n",
            mark % 7,
            mark % 1000
        );
        mark
    }

    fn tag(&mut self, name: &str, target: u32) {
        let time = self.time;
        let _ = write!(
            self.text,
            "tag {name}\nfrom :{target}\n\
             tagger Author 0 <author0@example.com> {time} +0000\ndata 7\nrelease\n"
        );
    }

    fn reset(&mut self, reference: &str, target: u32) {
        let _ = write!(self.text, "reset {reference}\nfrom :{target}\n\n");
    }
}

fn fast_import(repo: &Path, stream: &str) -> Result<()> {
    let mut child = Command::new("git")
        .current_dir(repo)
        .args(GIT_CONFIG)
        .args(["fast-import", "--quiet", "--done"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .context("starting git fast-import")?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(stream.as_bytes())?;
        stdin.write_all(b"done\n")?;
    }
    let status = child.wait()?;
    if !status.success() {
        bail!("git fast-import failed in {}", repo.display());
    }
    Ok(())
}

/// The git directory of `repo` (a working tree or a bare repository).
pub fn git_dir(repo: &Path) -> PathBuf {
    let dot_git = repo.join(".git");
    if dot_git.is_dir() {
        dot_git
    } else {
        repo.to_path_buf()
    }
}

fn copy_tree(from: &Path, to: &Path) -> Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_tree(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}

/// Runs git in `repo` and returns its standard output.
pub fn git(repo: &Path, args: &[&str]) -> Result<String> {
    run(Command::new("git")
        .current_dir(repo)
        .args(GIT_CONFIG)
        .args(args))
}

fn run(command: &mut Command) -> Result<String> {
    let output = command
        .stdin(Stdio::null())
        .output()
        .with_context(|| format!("running {command:?}"))?;
    if !output.status.success() {
        bail!(
            "{command:?} failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn rev(repo: &Path, name: &str) -> Result<String> {
    Ok(git(
        repo,
        &["rev-parse", "--verify", &format!("{name}^{{commit}}")],
    )?
    .trim()
    .to_owned())
}

fn time_of(repo: &Path, id: &str) -> Result<i64> {
    git(repo, &["show", "-s", "--format=%ct", id])?
        .trim()
        .parse()
        .context("a commit time")
}

/// The commit `depth` steps down the first parents of `HEAD` (fewer when the line is
/// shorter).
fn commit_at_depth(repo: &Path, depth: u64) -> Result<String> {
    let count: u64 = git(repo, &["rev-list", "--first-parent", "--count", "HEAD"])?
        .trim()
        .parse()
        .context("a count")?;
    rev(
        repo,
        &format!("HEAD~{}", depth.min(count.saturating_sub(1))),
    )
}

/// The commit `fraction` of the way down the first parents of `HEAD`.
fn commit_at(repo: &Path, fraction: f64) -> Result<String> {
    let count: u64 = git(repo, &["rev-list", "--first-parent", "--count", "HEAD"])?
        .trim()
        .parse()
        .context("a count")?;
    let depth = (count.saturating_sub(1) as f64 * fraction) as u64;
    commit_at_depth(repo, depth)
}

/// The environment of a commit or tag by the benchmark at `date` (`<seconds> +0000`).
fn identity(date: &str) -> [(&'static str, String); 6] {
    [
        ("GIT_AUTHOR_NAME", "Bench Author".into()),
        ("GIT_AUTHOR_EMAIL", "bench@example.com".into()),
        ("GIT_AUTHOR_DATE", date.into()),
        ("GIT_COMMITTER_NAME", "Bench Author".into()),
        ("GIT_COMMITTER_EMAIL", "bench@example.com".into()),
        ("GIT_COMMITTER_DATE", date.into()),
    ]
}

/// A commit with the tree of `tree_of` and `parents`, made at `time`.
fn commit(
    repo: &Path,
    tree_of: &str,
    parents: &[&str],
    message: &str,
    time: i64,
) -> Result<String> {
    let mut command = Command::new("git");
    command
        .current_dir(repo)
        .args(GIT_CONFIG)
        .args(["commit-tree", &format!("{tree_of}^{{tree}}")]);
    for parent in parents {
        command.args(["-p", parent]);
    }
    command
        .args(["-m", message])
        .envs(identity(&format!("{time} +0000")));
    Ok(run(&mut command)?.trim().to_owned())
}

/// `count` commits in a line on top of `base`, a minute apart from `time`.
fn chain(repo: &Path, base: &str, count: u32, time: i64, label: &str) -> Result<String> {
    let mut tip = base.to_owned();
    for n in 0..count {
        tip = commit(
            repo,
            &tip,
            &[&tip],
            &format!("bench: {label} {}", n + 1),
            time + i64::from(n) * 60,
        )?;
    }
    Ok(tip)
}

fn update_ref(repo: &Path, name: &str, id: &str) -> Result<()> {
    git(repo, &["update-ref", name, id]).map(drop)
}
