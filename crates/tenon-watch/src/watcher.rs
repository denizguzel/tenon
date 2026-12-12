use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use notify::event::ModifyKind;
use notify::{EventKind, RecursiveMode, Watcher as _};
use tenon_git::{GitRepo, IgnoreMatcher};
use tenon_model::{Error, ErrorKind, Result};

use crate::classify::{Layout, PathClass};

/// How directories are registered with the operating system.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Strategy {
    /// One non-recursive watch per directory, skipping ignored directories. Required for
    /// inotify, where every watched directory counts against `fs.inotify.max_user_watches`.
    PerDirectory,
    /// A single recursive watch on the worktree root, with ignored paths filtered per event.
    /// Right for `ReadDirectoryChangesW` and FSEvents, which are recursive natively.
    Recursive,
}

impl Strategy {
    pub fn for_current_platform() -> Self {
        if cfg!(target_os = "linux") {
            Self::PerDirectory
        } else {
            Self::Recursive
        }
    }
}

#[derive(Debug, Clone)]
pub struct WatchConfig {
    pub strategy: Strategy,
    /// A change is reported once no further event arrived for this long...
    pub quiet: Duration,
    /// ...or once this much time has passed since the first event, whichever comes first.
    /// Keeps the UI updating during long bursts such as a checkout.
    pub max_delay: Duration,
}

impl Default for WatchConfig {
    fn default() -> Self {
        Self {
            strategy: Strategy::for_current_platform(),
            quiet: Duration::from_millis(10),
            max_delay: Duration::from_millis(50),
        }
    }
}

#[derive(Debug, Clone)]
pub enum WatchSignal {
    /// Something that can affect `git status` changed.
    Changed {
        /// When the first event of this batch was received.
        first_event_at: Instant,
    },
    /// Watching is degraded but continues; reported at most once per kind.
    Problem(Error),
}

/// Watches one repository until dropped.
///
/// `on_signal` runs on the watcher's own thread and should return quickly; hand the work
/// off to another thread instead of computing the status inside it.
#[derive(Debug)]
pub struct RepoWatcher {
    messages: flume::Sender<Message>,
    thread: Option<JoinHandle<()>>,
    strategy: Strategy,
    /// Paths given their own watch so far (see [`RepoWatcher::watched_dirs`]).
    watched: Arc<AtomicUsize>,
}

enum Message {
    Fs(notify::Result<notify::Event>, Instant),
    Stop,
}

impl RepoWatcher {
    /// Starts watching. All initial watches are in place when this returns, so a status
    /// computed afterwards cannot miss a change.
    pub fn start(
        repo: GitRepo,
        config: WatchConfig,
        on_signal: impl FnMut(WatchSignal) + Send + 'static,
    ) -> Result<Self> {
        let layout = Layout {
            workdir: absolute(repo.workdir())?,
            git_dir: absolute(repo.git_dir())?,
            common_dir: absolute(repo.common_dir())?,
        };
        let (messages, inbox) = flume::unbounded();
        let fs_messages = messages.clone();
        let watcher = notify::recommended_watcher(move |event| {
            // Fails only after the worker has stopped, when nobody needs the event anymore.
            let _ = fs_messages.send(Message::Fs(event, Instant::now()));
        })
        .map_err(Error::internal)?;

        let strategy = config.strategy;
        let watched = Arc::new(AtomicUsize::new(0));
        let mut worker = Worker {
            repo,
            layout,
            config,
            sink: Sink {
                watcher,
                on_signal: Box::new(on_signal),
                limit_reported: false,
                watched: HashSet::new(),
                count: Arc::clone(&watched),
            },
        };
        worker.watch_everything()?;

        let thread = std::thread::Builder::new()
            .name("tenon-watch".into())
            .spawn(move || worker.run(&inbox))
            .map_err(Error::internal)?;
        Ok(Self {
            messages,
            thread: Some(thread),
            strategy,
            watched,
        })
    }

    /// How many directories are watched one by one, with [`Strategy::PerDirectory`];
    /// `None` with a single recursive watch. Directories deleted since they were added
    /// still count, so this is an upper bound.
    pub fn watched_dirs(&self) -> Option<usize> {
        (self.strategy == Strategy::PerDirectory).then(|| self.watched.load(Ordering::Relaxed))
    }
}

/// The most directories one user may watch (`fs.inotify.max_user_watches`), where the
/// operating system has such a limit.
pub fn watch_limit() -> Option<u64> {
    std::fs::read_to_string("/proc/sys/fs/inotify/max_user_watches")
        .ok()
        .and_then(|value| value.trim().parse().ok())
}

impl Drop for RepoWatcher {
    fn drop(&mut self) {
        let _ = self.messages.send(Message::Stop);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

struct Worker {
    repo: GitRepo,
    layout: Layout,
    config: WatchConfig,
    sink: Sink,
}

/// The parts of the worker that registering watches needs, kept apart from `repo` so an
/// [`IgnoreMatcher`] borrowing the repository can be used while watches are added.
struct Sink {
    watcher: notify::RecommendedWatcher,
    on_signal: Box<dyn FnMut(WatchSignal) + Send>,
    limit_reported: bool,
    /// Every path given a watch; adding one again is a no-op for the operating system.
    watched: HashSet<PathBuf>,
    /// `watched.len()`, readable from other threads.
    count: Arc<AtomicUsize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WatchOutcome {
    Added,
    Failed,
    LimitReached,
}

impl Worker {
    fn watch_everything(&mut self) -> Result<()> {
        let layout = &self.layout;
        match self.config.strategy {
            Strategy::Recursive => {
                self.sink
                    .watcher
                    .watch(&layout.workdir, RecursiveMode::Recursive)
                    .map_err(Error::internal)?;
            }
            Strategy::PerDirectory => {
                self.sink
                    .watcher
                    .watch(&layout.workdir, RecursiveMode::NonRecursive)
                    .map_err(Error::internal)?;
                self.sink.watched.insert(layout.workdir.clone());
                let mut ignore = self.repo.ignore_matcher()?;
                watch_tree(&mut self.sink, &mut ignore, layout, &layout.workdir);
            }
        }

        let recursive_root =
            (self.config.strategy == Strategy::Recursive).then_some(&layout.workdir);
        let covered = |path: &Path| recursive_root.is_some_and(|root| path.starts_with(root));
        let mut git_watches = vec![(&layout.git_dir, RecursiveMode::NonRecursive)];
        if layout.common_dir != layout.git_dir {
            git_watches.push((&layout.common_dir, RecursiveMode::NonRecursive));
        }
        let refs = layout.common_dir.join("refs");
        git_watches.push((&refs, RecursiveMode::Recursive));
        for (path, mode) in git_watches {
            if !covered(path) {
                self.sink.add_watch(path, mode);
            }
        }
        Ok(())
    }

    fn run(mut self, inbox: &flume::Receiver<Message>) {
        let mut first_event: Option<Instant> = None;
        let mut last_event = Instant::now();
        loop {
            let received = match first_event {
                None => inbox
                    .recv()
                    .map_err(|_| flume::RecvTimeoutError::Disconnected),
                Some(first) => inbox.recv_deadline(
                    (last_event + self.config.quiet).min(first + self.config.max_delay),
                ),
            };
            let mut batch = match received {
                Ok(Message::Fs(event, at)) => vec![(event, at)],
                Ok(Message::Stop) | Err(flume::RecvTimeoutError::Disconnected) => return,
                Err(flume::RecvTimeoutError::Timeout) => {
                    if let Some(first_event_at) = first_event.take() {
                        (self.sink.on_signal)(WatchSignal::Changed { first_event_at });
                    }
                    continue;
                }
            };
            for message in inbox.try_iter() {
                match message {
                    Message::Fs(event, at) => batch.push((event, at)),
                    Message::Stop => return,
                }
            }
            if let Some(at) = self.process(batch) {
                first_event = Some(first_event.map_or(at, |first| first.min(at)));
                last_event = Instant::now();
            }
        }
    }

    /// Handles a batch of raw events. Returns the time of the earliest relevant one.
    fn process(&mut self, batch: Vec<(notify::Result<notify::Event>, Instant)>) -> Option<Instant> {
        let mut earliest: Option<Instant> = None;
        let mut relevant = |at: Instant| earliest = Some(earliest.map_or(at, |e| e.min(at)));
        let mut rewalk = false;
        let mut new_dirs: Vec<PathBuf> = Vec::new();
        let mut ignore: Option<IgnoreMatcher<'_>> = None;

        for (event, at) in batch {
            let event = match event {
                Ok(event) => event,
                Err(err) => {
                    if matches!(err.kind, notify::ErrorKind::MaxFilesWatch) {
                        self.sink.report_limit();
                    } else {
                        tracing::warn!("file watcher error: {err}");
                    }
                    relevant(at);
                    continue;
                }
            };
            if event.need_rescan() {
                // The kernel dropped events; we no longer know what changed.
                rewalk = true;
                relevant(at);
                continue;
            }
            if matches!(event.kind, EventKind::Access(_)) {
                continue;
            }
            let may_add_dir = matches!(
                event.kind,
                EventKind::Create(_) | EventKind::Modify(ModifyKind::Name(_))
            );
            for path in &event.paths {
                match self.layout.classify(path) {
                    PathClass::Irrelevant => {}
                    PathClass::GitState { is_ignore_file } => {
                        rewalk |= is_ignore_file;
                        relevant(at);
                    }
                    PathClass::Worktree {
                        is_ignore_file: true,
                        ..
                    } => {
                        rewalk = true;
                        relevant(at);
                    }
                    PathClass::Worktree {
                        rel,
                        is_ignore_file: false,
                    } => {
                        let matcher = match &mut ignore {
                            Some(matcher) => matcher,
                            None => match self.repo.ignore_matcher() {
                                Ok(matcher) => ignore.insert(matcher),
                                Err(err) => {
                                    tracing::warn!("cannot read ignore rules: {err}");
                                    relevant(at);
                                    continue;
                                }
                            },
                        };
                        let is_dir = path.is_dir();
                        if matcher.is_ignored(&rel, is_dir) {
                            continue;
                        }
                        relevant(at);
                        if may_add_dir && is_dir && self.config.strategy == Strategy::PerDirectory {
                            new_dirs.push(path.clone());
                        }
                    }
                }
            }
        }

        if self.config.strategy == Strategy::PerDirectory {
            if rewalk {
                // Ignore rules may have changed, so start over with a fresh matcher.
                // Re-adding an existing watch is a no-op.
                drop(ignore);
                match self.repo.ignore_matcher() {
                    Ok(mut matcher) => watch_tree(
                        &mut self.sink,
                        &mut matcher,
                        &self.layout,
                        &self.layout.workdir,
                    ),
                    Err(err) => tracing::warn!("cannot read ignore rules: {err}"),
                }
            } else if let Some(matcher) = &mut ignore {
                // Files created in a new directory before its watch was added are not
                // missed: the status computed for this batch scans the directory anyway.
                for dir in &new_dirs {
                    watch_tree(&mut self.sink, matcher, &self.layout, dir);
                }
            }
        }
        earliest
    }
}

impl Sink {
    fn add_watch(&mut self, path: &Path, mode: RecursiveMode) -> WatchOutcome {
        match self.watcher.watch(path, mode) {
            Ok(()) => {
                if self.watched.insert(path.to_path_buf()) {
                    self.count.store(self.watched.len(), Ordering::Relaxed);
                }
                WatchOutcome::Added
            }
            Err(err) if matches!(err.kind, notify::ErrorKind::MaxFilesWatch) => {
                self.report_limit();
                WatchOutcome::LimitReached
            }
            Err(err) => {
                // Usually a directory that disappeared while we were walking.
                tracing::debug!("cannot watch {}: {err}", path.display());
                WatchOutcome::Failed
            }
        }
    }

    fn report_limit(&mut self) {
        if std::mem::replace(&mut self.limit_reported, true) {
            return;
        }
        let limit = watch_limit();
        tracing::warn!("file watch limit reached ({limit:?}); some changes will be missed");
        (self.on_signal)(WatchSignal::Problem(Error::new(
            ErrorKind::WatchLimitReached { limit },
            "the operating system refused to add more file watches",
        )));
    }
}

/// Watches `root` and every directory below it that is neither ignored nor inside a
/// `.git` directory. Symbolic links are not followed.
fn watch_tree(sink: &mut Sink, ignore: &mut IgnoreMatcher<'_>, layout: &Layout, root: &Path) {
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        match sink.add_watch(&dir, RecursiveMode::NonRecursive) {
            WatchOutcome::Added => {}
            WatchOutcome::Failed => continue,
            WatchOutcome::LimitReached => return,
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            if !entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                continue;
            }
            let path = entry.path();
            if let PathClass::Worktree { rel, .. } = layout.classify(&path)
                && !ignore.is_ignored(&rel, true)
            {
                pending.push(path);
            }
        }
    }
}

fn absolute(path: &Path) -> Result<PathBuf> {
    std::path::absolute(path).map_err(Error::internal)
}
