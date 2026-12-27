use std::cell::Cell;
use std::io::{Read, Write};
use std::path::Path;
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant};

use tenon_model::{
    ConflictResolution, Error, ErrorKind, Head, LfsCommand, MergeMode, Operation, PatchTarget,
    ProgressStep, RebaseAction, RebaseStep, ResetMode, Result,
};

use crate::GitRepo;
use crate::progress::{Reporter, Tracker};

/// Lets another thread cancel a running [`GitRepo::run`]. Cheap to clone.
#[derive(Debug, Clone, Default)]
pub struct CancelToken(Arc<AtomicBool>);

impl CancelToken {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

/// Hears of the progress git reports.
pub type ProgressFn<'a> = dyn FnMut(ProgressStep) + 'a;

/// How often the supervising loop looks at the cancel token and the child.
const POLL: Duration = Duration::from_millis(10);

/// How long output may stay silent after git ended before the rest is given up: a hook may
/// have left a process running that still holds the pipes.
const DRAIN: Duration = Duration::from_millis(100);

/// How long [`exec`] waits for the end of git's stdout once git has ended. It is there
/// already unless the machine is stalled.
const OUTPUT_WAIT: Duration = Duration::from_secs(5);

/// What a finished git process left behind.
pub(crate) struct Finished {
    pub code: Option<i32>,
    pub stdout: Vec<u8>,
    /// stderr without progress lines.
    pub stderr: String,
}

impl Finished {
    pub(crate) fn success(&self) -> bool {
        self.code == Some(0)
    }

    /// The error for a failed `subcommand`: stderr, or stdout when stderr is empty.
    pub(crate) fn into_error(self, subcommand: &str) -> Error {
        let stdout = String::from_utf8_lossy(&self.stdout);
        let mut message = self.stderr.trim().to_owned();
        if message.is_empty() {
            message = stdout.trim().to_owned();
        }
        // Conflicts are named on stdout even when stderr has the error.
        let reason = crate::failure::classify(&format!("{}\n{stdout}", self.stderr));
        Error::new(
            ErrorKind::GitFailed {
                command: subcommand.to_owned(),
                message,
                reason,
            },
            format!("git {subcommand} exited with {:?}", self.code),
        )
    }
}

enum Chunk {
    Out(Vec<u8>),
    /// stdout was read to its end.
    OutEnd,
    Err(String),
}

fn spawn_error(err: std::io::Error) -> Error {
    if err.kind() == std::io::ErrorKind::NotFound {
        Error::new(ErrorKind::GitNotFound, err.to_string())
    } else {
        Error::internal(err)
    }
}

/// Clones `url` into `dest`, which must not exist or be an empty directory. Its parent
/// directories are created. `env` is added to git's environment (e.g. `GIT_ASKPASS`).
pub fn clone_repository(
    url: &str,
    dest: &Path,
    recursive: bool,
    env: &[(String, String)],
    cancel: &CancelToken,
    progress: &mut ProgressFn<'_>,
) -> Result<()> {
    let parent = dest
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .ok_or_else(|| Error::internal(format!("{} has no parent directory", dest.display())))?;
    std::fs::create_dir_all(parent).map_err(Error::internal)?;
    crate::env::wait_until_resolved();
    let mut args: Vec<String> = vec!["clone".into(), "--progress".into()];
    if recursive {
        args.push("--recurse-submodules".into());
    }
    args.extend(["--".into(), url.to_owned(), dest.display().to_string()]);
    let mut tracker = Tracker::of_clone(dest, progress);
    let finished = exec_action(parent, &args, None, env, cancel, &mut tracker)?;
    if cancel.is_cancelled() {
        // git leaves nothing behind when killed early, but may when killed late.
        let _ = std::fs::remove_dir_all(dest);
        return Err(Error::new(ErrorKind::Cancelled, "cancelled by the user"));
    }
    if finished.success() {
        Ok(())
    } else {
        Err(finished.into_error("clone"))
    }
}

/// Creates a repository in `path`, creating the directory if needed. Reinitializing an
/// existing repository is harmless.
pub fn init_repository(path: &Path) -> Result<()> {
    std::fs::create_dir_all(path).map_err(Error::internal)?;
    let args = vec!["init".to_owned()];
    let finished = exec_quiet(path, &args)?;
    if finished.success() {
        Ok(())
    } else {
        Err(finished.into_error("init"))
    }
}

impl GitRepo {
    /// Whether the repository has a commit-graph file. Walking the history in date order
    /// without one has to read every commit before returning the first (seconds on large
    /// repositories); with one it takes a few milliseconds.
    pub fn has_commit_graph(&self) -> bool {
        let info = self.common_dir().join("objects").join("info");
        info.join("commit-graph").exists() || info.join("commit-graphs").exists()
    }

    /// Writes a commit-graph file for every reachable commit. Meant to run in the
    /// background after opening a repository that has none ([`Self::has_commit_graph`]).
    pub fn write_commit_graph(&self) -> Result<()> {
        let args = ["commit-graph", "write", "--reachable"].map(String::from);
        let finished = exec_quiet(self.workdir(), &args)?;
        if finished.success() {
            Ok(())
        } else {
            Err(finished.into_error("commit-graph"))
        }
    }
}

/// Runs git in `workdir` without input, extra environment, cancelling or progress.
pub(crate) fn exec_quiet(workdir: &Path, args: &[String]) -> Result<Finished> {
    exec(
        workdir,
        args,
        None,
        &[],
        &CancelToken::default(),
        &mut |_| {},
    )
}

/// Runs `git <args>` in `workdir`, feeding `stdin`, reporting progress and honoring
/// `cancel`. Does not interpret the exit code. For commands whose output is read: it is
/// all there, or this fails, since half a list looks like a short one.
pub(crate) fn exec(
    workdir: &Path,
    args: &[String],
    stdin: Option<&[u8]>,
    env: &[(String, String)],
    cancel: &CancelToken,
    progress: &mut ProgressFn<'_>,
) -> Result<Finished> {
    let wait = Some(OUTPUT_WAIT);
    let mut progress = |step: ProgressStep| progress(step);
    supervise(workdir, args, stdin, env, cancel, &mut progress, wait)
}

/// Like [`exec`] for commands run for what they do. They may run hooks, which may leave a
/// process behind that holds the pipes, so the output is what came until shortly after git
/// ended.
fn exec_action(
    workdir: &Path,
    args: &[String],
    stdin: Option<&[u8]>,
    env: &[(String, String)],
    cancel: &CancelToken,
    progress: &mut dyn Reporter,
) -> Result<Finished> {
    supervise(workdir, args, stdin, env, cancel, progress, None)
}

/// Runs git for [`exec`] and [`exec_action`]. `output_wait` is how long to wait for the end
/// of stdout after git ended, failing without it; `None` takes what is there.
fn supervise(
    workdir: &Path,
    args: &[String],
    stdin: Option<&[u8]>,
    env: &[(String, String)],
    cancel: &CancelToken,
    progress: &mut dyn Reporter,
    output_wait: Option<Duration>,
) -> Result<Finished> {
    let action = output_wait.is_none();
    let mut command = crate::process::command(crate::program::program());
    crate::env::apply(&mut command);
    if action {
        // Without a terminal git-lfs says nothing until it is done.
        command.env("GIT_LFS_FORCE_PROGRESS", "1");
    }
    command
        .envs(env.iter().map(|(k, v)| (k, v)))
        .args(["-c", "color.ui=false", "-c", "core.quotepath=false"])
        .args(args)
        .current_dir(workdir)
        // Never wait for a credential prompt nobody can see.
        .env("GIT_TERMINAL_PROMPT", "0")
        // Parseable, English output.
        .env("LC_ALL", "C")
        // Never open an editor (merge messages, rebase --continue).
        .env("GIT_EDITOR", "true")
        .env("GIT_MERGE_AUTOEDIT", "no")
        .stdin(if stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command.spawn().map_err(spawn_error)?;

    let (tx, rx) = mpsc::channel::<Chunk>();
    if let (Some(data), Some(mut pipe)) = (stdin, child.stdin.take()) {
        let data = data.to_vec();
        std::thread::spawn(move || {
            // A broken pipe means git stopped reading; its exit status tells the story.
            let _ = pipe.write_all(&data);
        });
    }
    if let Some(mut out) = child.stdout.take() {
        let tx = tx.clone();
        std::thread::spawn(move || {
            let mut buf = [0u8; 16 * 1024];
            loop {
                let chunk = match out.read(&mut buf) {
                    Ok(0) => Chunk::OutEnd,
                    Ok(n) => Chunk::Out(buf[..n].to_vec()),
                    Err(err) if err.kind() == std::io::ErrorKind::Interrupted => continue,
                    // Without its end the output counts as incomplete.
                    Err(_) => break,
                };
                let ended = matches!(chunk, Chunk::OutEnd);
                if tx.send(chunk).is_err() || ended {
                    break;
                }
            }
        });
    }
    if let Some(mut err) = child.stderr.take() {
        let tx = tx.clone();
        std::thread::spawn(move || {
            // Progress lines end in `\r`, everything else in `\n`.
            let mut buf = [0u8; 4096];
            let mut line = Vec::new();
            while let Ok(n) = err.read(&mut buf) {
                if n == 0 {
                    break;
                }
                for &byte in &buf[..n] {
                    if byte == b'\r' || byte == b'\n' {
                        if !line.is_empty() {
                            let text = String::from_utf8_lossy(&line).into_owned();
                            line.clear();
                            if tx.send(Chunk::Err(text)).is_err() {
                                return;
                            }
                        }
                    } else {
                        line.push(byte);
                    }
                }
            }
            if !line.is_empty() {
                let _ = tx.send(Chunk::Err(String::from_utf8_lossy(&line).into_owned()));
            }
        });
    }
    drop(tx);

    let mut stdout = Vec::new();
    // An action's stdout by line, to take git-lfs's progress out of it.
    let mut out_line = Vec::new();
    let mut stderr = String::new();
    let stdout_ended = Cell::new(false);
    let mut absorb = |chunk: Chunk, progress: &mut dyn Reporter| match chunk {
        Chunk::Out(bytes) if action => {
            for byte in bytes {
                out_line.push(byte);
                if byte == b'\r' || byte == b'\n' {
                    match crate::progress::parse_lfs(&out_line) {
                        Some(step) => progress.step(step),
                        None => stdout.extend_from_slice(&out_line),
                    }
                    out_line.clear();
                }
            }
        }
        Chunk::Out(bytes) => stdout.extend_from_slice(&bytes),
        Chunk::OutEnd => stdout_ended.set(true),
        Chunk::Err(line) => match crate::progress::parse(&line) {
            Some(step) => progress.step(step),
            None => {
                stderr.push_str(&line);
                stderr.push('\n');
            }
        },
    };

    let mut pipes_open = true;
    let status = loop {
        if cancel.is_cancelled() {
            crate::process::kill_tree(&mut child);
            // Anything that escaped (a daemonized helper) may still hold the pipes; the
            // reader threads end on their own once it is gone.
            return Err(Error::new(ErrorKind::Cancelled, "cancelled by the user"));
        }
        progress.tick();
        if pipes_open {
            match rx.recv_timeout(POLL) {
                Ok(chunk) => absorb(chunk, progress),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => pipes_open = false,
            }
        } else {
            std::thread::sleep(POLL);
        }
        if let Some(status) = child.try_wait().map_err(Error::internal)? {
            break status;
        }
    };
    // Collect what is still in flight. Only output that is needed is worth waiting for;
    // background grandchildren are not.
    let mut heard = Instant::now();
    loop {
        let wait = output_wait.filter(|_| !stdout_ended.get());
        match rx.recv_timeout(if wait.is_some() { POLL } else { DRAIN }) {
            Ok(chunk) => {
                absorb(chunk, progress);
                heard = Instant::now();
            }
            Err(RecvTimeoutError::Timeout) if wait.is_some_and(|wait| heard.elapsed() < wait) => {
                if cancel.is_cancelled() {
                    return Err(Error::new(ErrorKind::Cancelled, "cancelled by the user"));
                }
            }
            Err(_) => break,
        }
    }
    if output_wait.is_some() && !stdout_ended.get() {
        let subcommand = args.iter().find(|arg| !arg.starts_with('-'));
        return Err(Error::internal(format!(
            "git {} ended ({status}) but its output did not",
            subcommand.map_or("", String::as_str)
        )));
    }
    stdout.append(&mut out_line);
    Ok(Finished {
        code: status.code(),
        stdout,
        stderr,
    })
}

/// One git command line plus what it needs on stdin.
struct Invocation {
    args: Vec<String>,
    stdin: Option<Vec<u8>>,
    env: Vec<(String, String)>,
}

impl Invocation {
    fn new<const N: usize>(args: [&str; N]) -> Self {
        Self {
            args: args.map(str::to_owned).into(),
            stdin: None,
            env: Vec::new(),
        }
    }

    fn env(mut self, key: &str, value: impl Into<String>) -> Self {
        self.env.push((key.to_owned(), value.into()));
        self
    }

    fn arg(mut self, arg: impl Into<String>) -> Self {
        self.args.push(arg.into());
        self
    }

    fn flag(self, enabled: bool, flag: &str) -> Self {
        if enabled { self.arg(flag) } else { self }
    }

    fn paths(mut self, paths: &[String]) -> Self {
        // Paths from the UI are names, never glob patterns. (Only for commands that take
        // paths: some, like `stash -u`, break with the global option.)
        self.args.insert(0, "--literal-pathspecs".into());
        self.args.push("--".into());
        self.args.extend(paths.iter().cloned());
        self
    }

    fn stdin(mut self, data: impl Into<Vec<u8>>) -> Self {
        self.stdin = Some(data.into());
        self
    }

    fn subcommand(&self) -> &str {
        self.args
            .iter()
            .find(|arg| !arg.starts_with('-'))
            .map_or("git", String::as_str)
    }
}

/// `path` as a single-quoted word for the shell git runs editors and `exec` lines with.
/// Forward slashes work for Git for Windows' shell too.
fn shell_quote(path: &Path) -> String {
    let path = path.display().to_string().replace('\\', "/");
    format!("'{}'", path.replace('\'', "'\\''"))
}

/// Rejects values that git would read as options.
fn plain(value: &str) -> Result<&str> {
    if value.starts_with('-') || value.is_empty() {
        return Err(Error::internal(format!("invalid argument {value:?}")));
    }
    Ok(value)
}

impl GitRepo {
    /// Appends a line to the root `.gitignore` (a worktree file, not git state, so it is
    /// written directly). Keeps the file's line endings.
    fn add_ignore_rule(&self, pattern: &str) -> Result<()> {
        if pattern.trim().is_empty() || pattern.contains(['\n', '\r']) {
            return Err(Error::internal(format!(
                "invalid ignore pattern {pattern:?}"
            )));
        }
        let path = self.workdir().join(".gitignore");
        let existing = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(err) => return Err(Error::internal(err)),
        };
        if existing.lines().any(|line| line == pattern) {
            return Ok(());
        }
        let newline = if existing.contains("\r\n") {
            "\r\n"
        } else {
            "\n"
        };
        let mut text = existing;
        if !text.is_empty() && !text.ends_with('\n') {
            text.push_str(newline);
        }
        text.push_str(pattern);
        text.push_str(newline);
        std::fs::write(&path, text).map_err(Error::internal)
    }

    /// Runs `operation` with the git CLI in the worktree. Blocks until git exits;
    /// `cancel` kills it.
    pub fn run(
        &self,
        operation: &Operation,
        cancel: &CancelToken,
        progress: &mut ProgressFn<'_>,
    ) -> Result<()> {
        self.run_with_env(operation, &[], cancel, progress)
    }

    /// [`Self::run`] with extra environment variables for git, such as `GIT_ASKPASS`.
    pub fn run_with_env(
        &self,
        operation: &Operation,
        env: &[(String, String)],
        cancel: &CancelToken,
        progress: &mut ProgressFn<'_>,
    ) -> Result<()> {
        crate::env::wait_until_resolved();
        // `git rm` leaves a removed submodule's repository in `.git/modules`, and adding
        // one under the same name again would then need `--force`.
        let module_dir = match operation {
            Operation::SubmoduleRemove { path } => self.submodule_git_dir(path),
            _ => None,
        };
        let mut tracker = Tracker::of_operation(
            self.workdir().to_owned(),
            self.common_dir(),
            self.inner.head_id().ok().map(|id| id.to_string()),
            operation,
            progress,
        );
        let receives = matches!(operation, Operation::Fetch { .. } | Operation::Pull { .. });
        let options = if receives {
            self.receive_options()
        } else {
            Vec::new()
        };
        for invocation in self.plan(operation, cancel)? {
            if cancel.is_cancelled() {
                return Err(Error::new(ErrorKind::Cancelled, "cancelled by the user"));
            }
            let env: Vec<(String, String)> = env.iter().chain(&invocation.env).cloned().collect();
            let args: Vec<String> = options.iter().chain(&invocation.args).cloned().collect();
            let finished = exec_action(
                self.workdir(),
                &args,
                invocation.stdin.as_deref(),
                &env,
                cancel,
                &mut tracker,
            )?;
            if !finished.success() {
                if matches!(operation, Operation::BisectRun { .. }) {
                    return Err(crate::bisect::run_failure(finished));
                }
                return Err(finished.into_error(invocation.subcommand()));
            }
        }
        if let Some(dir) = module_dir
            && let Err(error) = std::fs::remove_dir_all(&dir)
        {
            tracing::warn!("cannot remove {}: {error}", dir.display());
        }
        self.refresh_remote_tags_after(operation, env, cancel);
        Ok(())
    }

    /// What git is told on top of the user's config when it fetches. It writes the objects of
    /// a small fetch one by one and says nothing until it is done, which takes long when one
    /// of them is large; for a pack it keeps, it reports the bytes. `git maintenance` joins
    /// the packs, as it does those of larger fetches.
    fn receive_options(&self) -> Vec<String> {
        let config = self.inner.config_snapshot();
        let chosen = ["fetch.unpackLimit", "transfer.unpackLimit"]
            .iter()
            .any(|key| config.string(*key).is_some());
        if chosen {
            Vec::new()
        } else {
            vec!["-c".into(), "fetch.unpackLimit=1".into()]
        }
    }

    /// Where git keeps the repository of the submodule at `path` (`.git/modules/<name>`),
    /// if it is there.
    fn submodule_git_dir(&self, path: &str) -> Option<std::path::PathBuf> {
        let submodules = self.inner.submodules().ok()??;
        let name = submodules
            .into_iter()
            .find(|submodule| submodule.path().is_ok_and(|p| p == path))?
            .name()
            .to_string();
        let dir = self.common_dir().join("modules").join(name);
        dir.is_dir().then_some(dir)
    }

    /// Runs `git <args>` as the user typed them (a custom command) and returns what it
    /// printed, stdout then stderr. Fails like [`Self::run`] on a non-zero exit.
    pub fn run_args(
        &self,
        args: &[String],
        env: &[(String, String)],
        cancel: &CancelToken,
        progress: &mut ProgressFn<'_>,
    ) -> Result<String> {
        crate::env::wait_until_resolved();
        let Some(first) = args.first() else {
            return Err(Error::internal("no git arguments"));
        };
        let finished = exec_action(
            self.workdir(),
            args,
            None,
            env,
            cancel,
            &mut Tracker::new(progress),
        )?;
        if cancel.is_cancelled() {
            return Err(Error::new(ErrorKind::Cancelled, "cancelled by the user"));
        }
        if !finished.success() {
            let subcommand = first.clone();
            return Err(finished.into_error(&subcommand));
        }
        let mut output = String::from_utf8_lossy(&finished.stdout).into_owned();
        if !finished.stderr.trim().is_empty() {
            if !output.is_empty() && !output.ends_with('\n') {
                output.push('\n');
            }
            output.push_str(&finished.stderr);
        }
        Ok(output)
    }

    /// Runs git and returns stdout, failing like [`Self::run`] on a non-zero exit.
    pub(crate) fn query(&self, args: &[&str], cancel: &CancelToken) -> Result<Vec<u8>> {
        let args: Vec<String> = args.iter().map(|a| (*a).to_owned()).collect();
        let finished = exec(self.workdir(), &args, None, &[], cancel, &mut |_| {})?;
        if finished.success() {
            Ok(finished.stdout)
        } else {
            Err(finished.into_error(
                args.iter()
                    .find(|a| !a.starts_with('-'))
                    .map_or("git", String::as_str),
            ))
        }
    }

    fn ref_exists(&self, name: &str, cancel: &CancelToken) -> Result<bool> {
        let args = ["show-ref", "--verify", "--quiet", name].map(str::to_owned);
        let finished = exec(self.workdir(), &args, None, &[], cancel, &mut |_| {})?;
        Ok(finished.success())
    }

    /// The merge, rebase, cherry-pick or revert in progress, as its git subcommand.
    fn sequencer_command(&self) -> Result<&'static str> {
        let dir = self.git_dir();
        let state = if dir.join("rebase-merge").exists() || dir.join("rebase-apply").exists() {
            "rebase"
        } else if dir.join("MERGE_HEAD").exists() {
            "merge"
        } else if dir.join("CHERRY_PICK_HEAD").exists() {
            "cherry-pick"
        } else if dir.join("REVERT_HEAD").exists() {
            "revert"
        } else {
            return Err(Error::new(
                ErrorKind::NotFound {
                    what: "operation in progress".into(),
                },
                "no merge, rebase, cherry-pick or revert is in progress",
            ));
        };
        Ok(state)
    }

    /// Translates an operation into git command lines. Some need to look at the repository
    /// first (unborn branch, local vs remote branch, tracked vs untracked paths).
    /// Writes the todo list (and reworded messages) for an interactive rebase into
    /// `.git/tenon-rebase/` and returns the `GIT_SEQUENCE_EDITOR` that installs it.
    fn write_rebase_todo(&self, steps: &[RebaseStep]) -> Result<String> {
        if steps.is_empty() {
            return Err(Error::internal(
                "an interactive rebase needs at least one step",
            ));
        }
        let dir = self.inner.git_dir().join("tenon-rebase");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).map_err(Error::internal)?;
        let mut todo = String::new();
        for (ix, step) in steps.iter().enumerate() {
            let id = plain(&step.id.0)?;
            match &step.action {
                RebaseAction::Pick => todo.push_str(&format!("pick {id}\n")),
                RebaseAction::Reword { message } => {
                    let file = dir.join(format!("message-{ix}"));
                    std::fs::write(&file, message).map_err(Error::internal)?;
                    todo.push_str(&format!(
                        "pick {id}\nexec git commit --amend --only --allow-empty -q -F {}\n",
                        shell_quote(&file)
                    ));
                }
                RebaseAction::Edit => todo.push_str(&format!("edit {id}\n")),
                RebaseAction::Squash => todo.push_str(&format!("squash {id}\n")),
                RebaseAction::Fixup => todo.push_str(&format!("fixup {id}\n")),
                RebaseAction::Drop => todo.push_str(&format!("drop {id}\n")),
            }
        }
        let todo_file = dir.join("todo");
        std::fs::write(&todo_file, todo).map_err(Error::internal)?;
        Ok(format!("cp {}", shell_quote(&todo_file)))
    }

    fn plan(&self, operation: &Operation, cancel: &CancelToken) -> Result<Vec<Invocation>> {
        use Operation as Op;
        fn inv<const N: usize>(args: [&str; N]) -> Invocation {
            Invocation::new(args)
        }
        if let Some(plan) = plan_from_options(operation) {
            return plan;
        }
        Ok(match operation {
            Op::Stage { paths } if paths.is_empty() => vec![],
            Op::Stage { paths } => vec![inv(["add", "-A"]).paths(paths)],
            Op::Unstage { paths } if paths.is_empty() => vec![],
            Op::Unstage { paths } => {
                if matches!(self.head()?, Head::Unborn(_)) {
                    vec![inv(["rm", "--cached", "-r", "-q"]).paths(paths)]
                } else {
                    vec![inv(["restore", "--staged"]).paths(paths)]
                }
            }
            Op::Discard { paths } if paths.is_empty() => vec![],
            Op::Discard { paths } => {
                let listing = self.query(
                    &["--literal-pathspecs", "ls-files", "-z", "--"]
                        .into_iter()
                        .chain(paths.iter().map(String::as_str))
                        .collect::<Vec<_>>(),
                    cancel,
                )?;
                let tracked: Vec<&str> = listing
                    .split(|&b| b == 0)
                    .filter_map(|f| std::str::from_utf8(f).ok())
                    .filter(|f| !f.is_empty())
                    .collect();
                let has_tracked = |p: &str| {
                    let dir = format!("{}/", p.trim_end_matches('/'));
                    tracked.iter().any(|t| *t == p || t.starts_with(&dir))
                };
                let restorable: Vec<String> =
                    paths.iter().filter(|p| has_tracked(p)).cloned().collect();
                let mut plan = Vec::new();
                if !restorable.is_empty() {
                    plan.push(inv(["restore", "--worktree"]).paths(&restorable));
                }
                // Deletes untracked files (and only those) under the paths.
                plan.push(inv(["clean", "-f", "-q", "-d"]).paths(paths));
                plan
            }
            Op::ApplyPatch {
                patch,
                target,
                reverse,
            } => vec![
                inv([
                    "apply",
                    "--recount",
                    "--unidiff-zero",
                    "--whitespace=nowarn",
                ])
                .flag(*target == PatchTarget::Index, "--cached")
                .flag(*reverse, "--reverse")
                .arg("-")
                .stdin(patch.as_bytes()),
            ],
            Op::Commit { message, amend } => {
                if *amend && message.trim().is_empty() {
                    vec![inv(["commit", "--amend", "--no-edit"])]
                } else {
                    vec![
                        inv(["commit", "-F", "-"])
                            .flag(*amend, "--amend")
                            .stdin(message.as_bytes()),
                    ]
                }
            }
            Op::RewordHead { message } => vec![
                inv(["commit", "--amend", "--only", "--allow-empty", "-F", "-"])
                    .stdin(message.as_bytes()),
            ],
            Op::Checkout { target } => {
                let target = plain(target)?;
                if self.ref_exists(&format!("refs/heads/{target}"), cancel)? {
                    vec![inv(["switch", target])]
                } else if self.ref_exists(&format!("refs/remotes/{target}"), cancel)? {
                    let local = target.split_once('/').map_or(target, |(_, name)| name);
                    if self.ref_exists(&format!("refs/heads/{local}"), cancel)? {
                        vec![inv(["switch", local])]
                    } else {
                        vec![inv(["switch", "-c", local, "--track", target])]
                    }
                } else {
                    vec![inv(["switch", "--detach", target])]
                }
            }
            Op::SetConfig { key, value } => {
                let key = plain(key)?;
                match value {
                    Some(value) => vec![inv(["config", "--local", "--", key]).arg(value.clone())],
                    // Unsetting a key that is not set is not an error here.
                    None if self.config_get(key, true)?.is_none() => vec![],
                    None => vec![inv(["config", "--local", "--unset-all", "--", key])],
                }
            }
            Op::ResolveConflict { path, resolution } => {
                let stages = self.query(
                    &["--literal-pathspecs", "ls-files", "-u", "-z", "--", path],
                    cancel,
                )?;
                // Entries read `<mode> <id> <stage>\t<path>`.
                let has_stage = |stage: u8| {
                    stages
                        .split(|&b| b == 0)
                        .filter_map(|entry| entry.split(|&b| b == b'\t').next())
                        .any(|meta| meta.ends_with(&[b' ', b'0' + stage]))
                };
                let paths = [path.clone()];
                match resolution {
                    ConflictResolution::Ours | ConflictResolution::Theirs => {
                        let (stage, flag) = match resolution {
                            ConflictResolution::Ours => (2, "--ours"),
                            _ => (3, "--theirs"),
                        };
                        if has_stage(stage) {
                            vec![
                                inv(["checkout", flag]).paths(&paths),
                                inv(["add"]).paths(&paths),
                            ]
                        } else {
                            vec![inv(["rm", "-q"]).paths(&paths)]
                        }
                    }
                    ConflictResolution::Content(text) => {
                        if path.split('/').any(|part| part == ".." || part.is_empty()) {
                            return Err(Error::internal(format!("invalid path {path:?}")));
                        }
                        std::fs::write(self.workdir().join(path), text).map_err(Error::internal)?;
                        vec![inv(["add"]).paths(&paths)]
                    }
                }
            }
            Op::InteractiveRebase { onto, steps } => {
                let editor = self.write_rebase_todo(steps)?;
                let base = match onto {
                    Some(onto) => plain(&onto.0)?,
                    None => "--root",
                };
                vec![inv(["rebase", "-i", base]).env("GIT_SEQUENCE_EDITOR", editor)]
            }
            Op::Continue => vec![inv([self.sequencer_command()?, "--continue"])],
            Op::Abort => vec![inv([self.sequencer_command()?, "--abort"])],
            Op::SubmoduleUpdate {
                init,
                recursive,
                paths,
            } => {
                let update = inv(["submodule", "update"])
                    .flag(*init, "--init")
                    .flag(*recursive, "--recursive");
                vec![if paths.is_empty() {
                    update
                } else {
                    update.paths(paths)
                }]
            }
            Op::SubmoduleAdd { url, path, branch } => {
                let mut add = inv(["submodule", "add"]);
                if let Some(branch) = branch {
                    add = add.arg("-b").arg(plain(branch)?);
                }
                vec![add.arg("--").arg(url.clone()).arg(path.clone())]
            }
            Op::SubmoduleSync => vec![inv(["submodule", "sync", "--recursive"])],
            Op::SubmoduleRemove { path } => vec![
                inv(["submodule", "deinit", "-f"]).paths(std::slice::from_ref(path)),
                inv(["rm", "-f", "-q"]).paths(std::slice::from_ref(path)),
            ],
            Op::AddWorktree {
                path,
                branch,
                create,
            } => vec![if *create {
                inv(["worktree", "add", "-b"])
                    .arg(branch)
                    .arg("--")
                    .arg(path)
            } else {
                inv(["worktree", "add", "--"]).arg(path).arg(branch)
            }],
            Op::BisectRun { command } => {
                if command.trim().is_empty() {
                    return Err(Error::internal("bisect run needs a command"));
                }
                self.check_bisect_ready(cancel)?;
                // git quotes each argument of `bisect run` and hands the result to its
                // shell (`sh`, Git for Windows' own on Windows), so `eval` makes that
                // shell read the command line as typed: quotes, pipes, `&&`, `exit 125`.
                // `eval` is built into the shell, so no other program has to be found.
                vec![inv(["bisect", "run", "eval"]).arg(command.as_str())]
            }
            Op::Ignore { pattern } => {
                self.add_ignore_rule(pattern)?;
                vec![]
            }
            Op::RemoveWorktree { path, force } => vec![
                inv(["worktree", "remove"])
                    .flag(*force, "--force")
                    .arg("--")
                    .arg(path),
            ],
            Op::MoveWorktree { path, new_path } => {
                vec![inv(["worktree", "move", "--"]).arg(path).arg(new_path)]
            }
            Op::LockWorktree { path } => vec![inv(["worktree", "lock", "--"]).arg(path)],
            Op::UnlockWorktree { path } => vec![inv(["worktree", "unlock", "--"]).arg(path)],
            Op::PruneWorktrees => vec![inv(["worktree", "prune"])],
            Op::Lfs(command) => vec![match command {
                LfsCommand::Install => inv(["lfs", "install", "--local"]),
                LfsCommand::Track { pattern } => inv(["lfs", "track", plain(pattern)?]),
                LfsCommand::Untrack { pattern } => inv(["lfs", "untrack", plain(pattern)?]),
                LfsCommand::Fetch => inv(["lfs", "fetch"]),
                LfsCommand::Pull => inv(["lfs", "pull"]),
                LfsCommand::Push { remote } => inv(["lfs", "push", "--all", plain(remote)?]),
                LfsCommand::Prune => inv(["lfs", "prune"]),
                LfsCommand::Lock { path } => inv(["lfs", "lock", plain(path)?]),
                LfsCommand::Unlock { path, force: false } => inv(["lfs", "unlock", plain(path)?]),
                LfsCommand::Unlock { path, force: true } => {
                    inv(["lfs", "unlock", "--force", plain(path)?])
                }
            }],
            Op::FlowInit { config } => {
                let mut plan = Vec::new();
                for (key, value) in tenon_model::FlowConfig::KEYS.iter().zip(config.values()) {
                    if value.starts_with('-') {
                        return Err(Error::internal(format!("invalid value {value:?}")));
                    }
                    plan.push(inv(["config", "--local", key, value]));
                }
                let develop = plain(&config.develop)?;
                if !self.ref_exists(&format!("refs/heads/{develop}"), cancel)? {
                    plan.push(inv(["branch", develop, plain(&config.main)?]));
                }
                plan
            }
            Op::FlowStart { kind, name } => {
                let config = self.require_flow_config()?;
                let branch = config.branch(*kind, plain(name)?);
                vec![inv(["switch", "-c", &branch, plain(config.base(*kind))?])]
            }
            Op::FlowFinish {
                kind,
                name,
                tag_message,
                keep_branch,
            } => {
                let config = self.require_flow_config()?;
                let branch = config.branch(*kind, plain(name)?);
                let merge = |into: &str| -> Result<[Invocation; 2]> {
                    Ok([
                        inv(["switch", plain(into)?]),
                        inv(["merge", "--no-ff", "--no-edit", &branch]),
                    ])
                };
                let mut plan = Vec::new();
                if kind.is_tagged() {
                    plan.extend(merge(&config.main)?);
                    // Already there when finishing again after a conflict.
                    let tag = format!("{}{name}", config.tag_prefix);
                    if !self.ref_exists(&format!("refs/tags/{tag}"), cancel)? {
                        let message = tag_message.as_deref().unwrap_or(name);
                        plan.push(inv(["tag", "-a", "-m", message, plain(&tag)?]));
                    }
                }
                plan.extend(merge(&config.develop)?);
                if !*keep_branch {
                    plan.push(inv(["branch", "-d", &branch]));
                }
                plan
            }
            // Planned from their options alone, above.
            _ => unreachable!("planned by plan_from_options"),
        })
    }
}

/// The git command lines `operation` runs, as text to show and copy (`git push origin
/// main`), for operations planned from their options alone; `None` for operations that
/// look at the repository first, and for options git would refuse. An interactive rebase
/// shows its `git rebase -i` line; the todo list it installs is the dialog's to show.
pub fn command_lines(operation: &Operation) -> Option<Vec<String>> {
    if let Operation::InteractiveRebase { onto, .. } = operation {
        let base = match onto {
            Some(onto) => plain(&onto.0).ok()?,
            None => "--root",
        };
        return Some(vec![command_text(&["rebase", "-i", base])]);
    }
    let plan = plan_from_options(operation)?.ok()?;
    Some(plan.iter().map(|inv| command_text(&inv.args)).collect())
}

/// `git` and `args` as one line a shell reads back the same: words with characters a
/// shell treats specially are single-quoted.
pub fn command_text<S: AsRef<str>>(args: &[S]) -> String {
    let mut text = String::from("git");
    for arg in args {
        let arg = arg.as_ref();
        text.push(' ');
        let plain = !arg.is_empty()
            && arg
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "_@%+=:,./-^~{}".contains(c));
        if plain {
            text.push_str(arg);
        } else {
            text.push('\'');
            text.push_str(&arg.replace('\'', "'\\''"));
            text.push('\'');
        }
    }
    text
}

/// The plan of an operation that needs nothing but its own options (no look at the
/// repository, no files written), or `None` for the others. What [`command_lines`] shows
/// is therefore exactly what runs.
fn plan_from_options(operation: &Operation) -> Option<Result<Vec<Invocation>>> {
    use Operation as Op;
    fn inv<const N: usize>(args: [&str; N]) -> Invocation {
        Invocation::new(args)
    }
    let plan = || -> Result<Option<Vec<Invocation>>> {
        Ok(Some(match operation {
            Op::CreateBranch {
                name,
                start,
                checkout,
            } => {
                let mut cmd = if *checkout {
                    inv(["switch", "-c"])
                } else {
                    inv(["branch"])
                };
                cmd = cmd.arg(plain(name)?);
                if let Some(start) = start {
                    cmd = cmd.arg(plain(start)?);
                }
                vec![cmd]
            }
            Op::RenameBranch { from, to } => {
                vec![inv(["branch", "-m", plain(from)?, plain(to)?])]
            }
            Op::DeleteBranch { name, force } => {
                vec![inv([
                    "branch",
                    if *force { "-D" } else { "-d" },
                    plain(name)?,
                ])]
            }
            Op::DeleteRemoteBranch { remote, name } => vec![inv([
                "push",
                "--progress",
                plain(remote)?,
                "--delete",
                plain(name)?,
            ])],
            Op::SetUpstream { branch, upstream } => match upstream {
                Some(upstream) => vec![inv([
                    "branch",
                    &format!("--set-upstream-to={}", plain(upstream)?),
                    plain(branch)?,
                ])],
                None => vec![inv(["branch", "--unset-upstream", plain(branch)?])],
            },
            Op::FastForward { branch, upstream } => vec![inv([
                "fetch",
                ".",
                &format!(
                    "refs/remotes/{}:refs/heads/{}",
                    plain(upstream)?,
                    plain(branch)?
                ),
            ])],
            Op::CreateTag {
                name,
                target,
                message,
            } => {
                let mut cmd = inv(["tag"]);
                if let Some(message) = message {
                    cmd = cmd.arg("-a").arg("-m").arg(message);
                }
                cmd = cmd.arg(plain(name)?);
                if let Some(target) = target {
                    cmd = cmd.arg(plain(target)?);
                }
                vec![cmd]
            }
            Op::DeleteTag { name } => vec![inv(["tag", "-d", plain(name)?])],
            Op::PushTag { remote, name } => vec![inv([
                "push",
                "--progress",
                plain(remote)?,
                &format!("refs/tags/{}", plain(name)?),
            ])],
            Op::Merge {
                rev,
                mode,
                message,
                log,
                commit,
            } => {
                let rev = plain(rev)?;
                // Without `-m`, `--no-edit` keeps git from opening an editor.
                let with_message = |cmd: Invocation| match message {
                    Some(message) => cmd.arg("-m").arg(message),
                    None => cmd.arg("--no-edit"),
                };
                match mode {
                    MergeMode::FastForwardOnly => vec![inv(["merge", "--ff-only", rev])],
                    // `--squash` never commits; the commit is a step of its own.
                    MergeMode::Squash => {
                        let mut plan = vec![inv(["merge", "--squash", rev])];
                        if *commit {
                            plan.push(with_message(inv(["commit"])));
                        }
                        plan
                    }
                    MergeMode::FastForward | MergeMode::MergeCommit => vec![
                        with_message(
                            inv(["merge"])
                                .flag(*mode == MergeMode::MergeCommit, "--no-ff")
                                .flag(!*commit, "--no-commit")
                                .flag(*log, "--log"),
                        )
                        .arg(rev),
                    ],
                }
            }
            Op::Rebase { onto } => vec![inv(["rebase", plain(onto)?])],
            Op::CherryPick { id } => vec![inv(["cherry-pick", plain(&id.0)?])],
            Op::Revert { id } => vec![inv(["revert", "--no-edit", plain(&id.0)?])],
            Op::Reset { target, mode } => {
                let mode = match mode {
                    ResetMode::Soft => "--soft",
                    ResetMode::Mixed => "--mixed",
                    ResetMode::Hard => "--hard",
                };
                vec![inv(["reset", mode, plain(target)?])]
            }
            Op::StashSave {
                message,
                include_untracked,
                staged_only,
                paths,
            } => {
                let mut cmd = inv(["stash", "push"])
                    .flag(*include_untracked, "--include-untracked")
                    .flag(*staged_only, "--staged");
                if let Some(message) = message {
                    cmd = cmd.arg("-m").arg(message);
                }
                if !paths.is_empty() {
                    // Not `paths()`: `stash` breaks with `--literal-pathspecs`.
                    cmd = cmd.arg("--");
                    for path in paths {
                        cmd = cmd.arg(format!(":(literal){path}"));
                    }
                }
                vec![cmd]
            }
            Op::StashApply { index, pop } => vec![inv([
                "stash",
                if *pop { "pop" } else { "apply" },
                &format!("stash@{{{index}}}"),
            ])],
            Op::StashDrop { index } => {
                vec![inv(["stash", "drop", &format!("stash@{{{index}}}")])]
            }
            Op::Fetch { remote, prune } => {
                let cmd = inv(["fetch", "--progress"]).flag(*prune, "--prune");
                vec![match remote {
                    Some(remote) => cmd.arg(plain(remote)?),
                    None => cmd.arg("--all"),
                }]
            }
            Op::Pull {
                remote,
                branch,
                rebase,
                autostash,
            } => {
                let mut cmd = inv([
                    "pull",
                    "--progress",
                    if *rebase { "--rebase" } else { "--no-rebase" },
                ])
                .flag(*autostash, "--autostash");
                if let Some(remote) = remote {
                    cmd = cmd.arg(plain(remote)?);
                    if let Some(branch) = branch {
                        cmd = cmd.arg(plain(branch)?);
                    }
                }
                vec![cmd]
            }
            Op::Push {
                remote,
                branches,
                force_with_lease,
                tags,
            } => {
                // `-u` sets every pushed branch's upstream; when only some should track,
                // their upstreams are set one by one after the push.
                let all_track = !branches.is_empty() && branches.iter().all(|b| b.track);
                let mut cmd = inv(["push", "--progress"])
                    .flag(all_track, "-u")
                    .flag(*force_with_lease, "--force-with-lease")
                    .flag(*tags, "--tags");
                for branch in branches {
                    if let Some(lease) = &branch.lease {
                        cmd = cmd.arg(format!(
                            "--force-with-lease={}:{}",
                            plain(&branch.remote_branch)?,
                            plain(&lease.0)?
                        ));
                    }
                }
                let remote = match remote {
                    Some(remote) => Some(plain(remote)?),
                    None if branches.is_empty() => None,
                    None => Some("origin"),
                };
                if let Some(remote) = remote {
                    cmd = cmd.arg(remote);
                }
                for branch in branches {
                    let local = plain(&branch.local)?;
                    let remote_branch = plain(&branch.remote_branch)?;
                    cmd = cmd.arg(if local == remote_branch {
                        local.to_owned()
                    } else {
                        format!("{local}:{remote_branch}")
                    });
                }
                let mut plan = vec![cmd];
                if !all_track && let Some(remote) = remote {
                    for branch in branches.iter().filter(|b| b.track) {
                        plan.push(
                            inv(["branch"])
                                .arg(format!(
                                    "--set-upstream-to={remote}/{}",
                                    branch.remote_branch
                                ))
                                .arg(branch.local.clone()),
                        );
                    }
                }
                plan
            }
            Op::AddRemote { name, url } => {
                vec![inv(["remote", "add", plain(name)?, plain(url)?])]
            }
            Op::RemoveRemote { name } => vec![inv(["remote", "remove", plain(name)?])],
            Op::EditRemote {
                name,
                new_name,
                url,
            } => {
                let mut plan = Vec::new();
                if name != new_name {
                    plan.push(inv(["remote", "rename", plain(name)?, plain(new_name)?]));
                }
                plan.push(inv(["remote", "set-url", plain(new_name)?, plain(url)?]));
                plan
            }
            _ => return Ok(None),
        }))
    };
    plan().transpose()
}

#[cfg(test)]
mod tests {
    use super::{CancelToken, Finished, OUTPUT_WAIT, command_lines, command_text, supervise};
    use std::time::{Duration, Instant};
    use tenon_model::{
        CommitId, ErrorKind, MergeMode, Operation, PushBranch, RebaseAction, RebaseStep, Result,
    };

    /// Runs a git alias that ends at once and leaves `script` running with its stdout.
    fn leave_behind(script: &str, output_wait: Option<Duration>) -> Result<Finished> {
        let dir = tempfile::tempdir().unwrap();
        let alias = format!("alias.late=!({script}) &");
        supervise(
            dir.path(),
            &["-c".into(), alias, "late".into()],
            None,
            &[],
            &CancelToken::default(),
            &mut |_| {},
            output_wait,
        )
    }

    #[test]
    fn output_that_is_read_arrives_whole_or_fails() {
        // Later than git's end by more than the drain.
        let late = leave_behind("sleep 0.5; echo late", Some(OUTPUT_WAIT)).unwrap();
        assert_eq!(late.stdout, b"late\n");
        let cut = leave_behind(
            "echo early; sleep 3; echo late",
            Some(Duration::from_secs(1)),
        );
        assert_eq!(cut.err().map(|err| err.kind), Some(ErrorKind::Internal));
    }

    #[test]
    fn actions_do_not_wait_for_what_a_hook_left_running() {
        let start = Instant::now();
        let finished = leave_behind("sleep 5; echo late", None).unwrap();
        assert!(finished.success());
        assert!(finished.stdout.is_empty());
        assert!(start.elapsed() < Duration::from_secs(4));
    }

    #[test]
    fn command_lines_show_what_runs() {
        let push = Operation::Push {
            remote: Some("origin".into()),
            branches: vec![PushBranch {
                local: "main".into(),
                remote_branch: "main".into(),
                track: true,
                lease: None,
            }],
            force_with_lease: false,
            tags: false,
        };
        assert_eq!(
            command_lines(&push),
            Some(vec!["git push --progress -u origin main".to_owned()])
        );
        let forced = Operation::Push {
            remote: Some("origin".into()),
            branches: vec![PushBranch {
                local: "topic".into(),
                remote_branch: "x".into(),
                track: false,
                lease: Some(CommitId("abc123".into())),
            }],
            force_with_lease: false,
            tags: false,
        };
        assert_eq!(
            command_lines(&forced),
            Some(vec![
                "git push --progress --force-with-lease=x:abc123 origin topic:x".to_owned()
            ])
        );
        let mixed = Operation::Push {
            remote: None,
            branches: vec![
                PushBranch {
                    local: "a".into(),
                    remote_branch: "a".into(),
                    track: true,
                    lease: None,
                },
                PushBranch {
                    local: "b".into(),
                    remote_branch: "other".into(),
                    track: false,
                    lease: None,
                },
                PushBranch {
                    local: "c".into(),
                    remote_branch: "topic".into(),
                    track: true,
                    lease: None,
                },
            ],
            force_with_lease: true,
            tags: true,
        };
        assert_eq!(
            command_lines(&mixed),
            Some(vec![
                "git push --progress --force-with-lease --tags origin a b:other c:topic".to_owned(),
                "git branch --set-upstream-to=origin/a a".to_owned(),
                "git branch --set-upstream-to=origin/topic c".to_owned(),
            ])
        );
        let pull = Operation::Pull {
            remote: Some("origin".into()),
            branch: Some("main".into()),
            rebase: true,
            autostash: true,
        };
        assert_eq!(
            command_lines(&pull),
            Some(vec![
                "git pull --progress --rebase --autostash origin main".to_owned()
            ])
        );
        let tag = Operation::CreateTag {
            name: "v1.0".into(),
            target: None,
            message: Some("It's out".into()),
        };
        assert_eq!(
            command_lines(&tag),
            Some(vec![r"git tag -a -m 'It'\''s out' v1.0".to_owned()])
        );
        let rebase = Operation::InteractiveRebase {
            onto: Some(CommitId("abc123".into())),
            steps: vec![RebaseStep {
                id: CommitId("def456".into()),
                action: RebaseAction::Pick,
            }],
        };
        assert_eq!(
            command_lines(&rebase),
            Some(vec!["git rebase -i abc123".to_owned()])
        );
        let merge = |mode, message: Option<&str>, log, commit| Operation::Merge {
            rev: "feature".into(),
            mode,
            message: message.map(str::to_owned),
            log,
            commit,
        };
        let lines = |op| command_lines(&op).unwrap();
        assert_eq!(
            lines(merge(MergeMode::FastForward, None, false, true)),
            ["git merge --no-edit feature"]
        );
        assert_eq!(
            lines(merge(MergeMode::MergeCommit, Some("Join"), true, false)),
            ["git merge --no-ff --no-commit --log -m Join feature"]
        );
        assert_eq!(
            lines(merge(MergeMode::FastForwardOnly, None, false, true)),
            ["git merge --ff-only feature"]
        );
        assert_eq!(
            lines(merge(MergeMode::Squash, None, false, true)),
            ["git merge --squash feature", "git commit --no-edit"]
        );
        assert_eq!(
            lines(merge(MergeMode::Squash, Some("All in one"), false, false)),
            ["git merge --squash feature"]
        );
    }

    #[test]
    fn command_lines_skip_what_they_cannot_tell() {
        // Checking out looks at the repository first.
        let checkout = Operation::Checkout {
            target: "main".into(),
        };
        assert_eq!(command_lines(&checkout), None);
        // git would read the branch as an option; the operation is refused.
        let branch = Operation::CreateBranch {
            name: "-f".into(),
            start: None,
            checkout: true,
        };
        assert_eq!(command_lines(&branch), None);
    }

    #[test]
    fn command_text_quotes_only_what_needs_it() {
        assert_eq!(
            command_text(&["log", "HEAD~2..main", "--format=%H"]),
            "git log HEAD~2..main --format=%H"
        );
        assert_eq!(
            command_text(&["commit", "-m", "two words", ""]),
            "git commit -m 'two words' ''"
        );
    }
}
