use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::Instant;

use tenon_git::{CancelToken, GitRepo};
use tenon_model::{
    AuthorCommits, Blame, Checkpoint, CheckpointAction, CommitContext, CommitContextRequest,
    CommitDetails, CommitId, CommitSummary, ConfigValue, DiffOptions, DiffSides, DiffTarget, Error,
    ErrorKind, FileContent, FileDiff, GraphOpened, GraphPosition, GraphRows, GraphSessionId,
    LogChunk, LogPage, LogQuery, LogSessionId, MergePreview, OpId, OpProgress, Operation,
    ProgressStep, RefDetails, RefreshTiming, RefsSnapshot, RepoEvent, RepoId, RepoInfo,
    RepoMetrics, RepoOverview, RepoStatistics, RepoStatus, Result, TreeEntry, WorktreeStatus,
};
use tenon_watch::{RepoWatcher, WatchConfig, WatchSignal};

use crate::broadcast::Broadcast;
use crate::graph_session::{self, Graphs};
use crate::log_session;
use crate::{Backend, askpass};

/// Reads repositories in this process and watches them for changes.
///
/// Cheap to clone; clones share the same set of open repositories.
#[derive(Debug, Clone)]
pub struct LocalBackend {
    shared: Arc<Shared>,
}

#[derive(Debug)]
struct Shared {
    config: WatchConfig,
    next_id: AtomicU32,
    next_log: AtomicU64,
    next_graph: AtomicU64,
    /// Where History's graphs are saved between sessions; see [`LocalBackend::set_graph_cache`].
    graph_cache: Mutex<Option<PathBuf>>,
    repos: Mutex<HashMap<RepoId, OpenRepo>>,
    /// Running operations, for [`Backend::cancel`] and to place credential requests.
    ops: Arc<Mutex<HashMap<OpId, (RepoId, CancelToken)>>>,
    /// Relays git's credential prompts, if enabled with [`LocalBackend::with_askpass`].
    askpass: Option<askpass::Server>,
    events: Arc<Broadcast<RepoEvent>>,
}

/// One open repository: a watcher feeding a refresher thread that recomputes the status.
/// Both are absent when the file system cannot be watched.
#[derive(Debug)]
struct OpenRepo {
    git: GitRepo,
    watcher: Option<RepoWatcher>,
    refresher: Option<JoinHandle<()>>,
    /// Asks the refresher for a refresh, after operations whose effects the watcher does
    /// not see (e.g. `.git/worktrees`).
    poke: Option<flume::Sender<WatchSignal>>,
    /// Log walks kept open for [`Backend::log_next`]; dropping one ends its walk.
    log_sessions: HashMap<LogSessionId, flume::Sender<log_session::NextChunk>>,
    /// History's graphs ([`Backend::graph_open`]), brought up to date by the refresher.
    graphs: Arc<Graphs>,
}

impl Drop for OpenRepo {
    fn drop(&mut self) {
        self.graphs.close_all();
        // Dropping the watcher and the poke sender closes the signal channel, which ends
        // the refresher.
        drop(self.poke.take());
        drop(self.watcher.take());
        if let Some(refresher) = self.refresher.take() {
            let _ = refresher.join();
        }
    }
}

impl LocalBackend {
    pub fn new(config: WatchConfig) -> Self {
        Self {
            shared: Arc::new(Shared {
                config,
                next_id: AtomicU32::new(1),
                next_log: AtomicU64::new(1),
                next_graph: AtomicU64::new(1),
                graph_cache: Mutex::new(None),
                repos: Mutex::new(HashMap::new()),
                ops: Arc::new(Mutex::new(HashMap::new())),
                askpass: None,
                events: Arc::new(Broadcast::new()),
            }),
        }
    }

    /// A backend that relays git's credential prompts (`GIT_ASKPASS`, `SSH_ASKPASS`) as
    /// [`RepoEvent::CredentialRequested`] events. `executable` is run by git to ask; it must
    /// call [`askpass::run_if_requested`] at startup. Without this, git fails where it would
    /// have to ask.
    pub fn with_askpass(config: WatchConfig, executable: PathBuf) -> Self {
        let ops: Arc<Mutex<HashMap<OpId, (RepoId, CancelToken)>>> = Arc::default();
        let events = Arc::new(Broadcast::new());
        let server = {
            let ops = Arc::clone(&ops);
            let events = Arc::clone(&events);
            askpass::Server::start(executable, move |draft| {
                let repo = lock(&ops).get(&draft.op).map(|(repo, _)| *repo);
                let Some(repo) = repo else { return false };
                events.send(&RepoEvent::CredentialRequested(draft.complete(repo)));
                true
            })
        };
        let askpass = match server {
            Ok(server) => Some(server),
            Err(err) => {
                tracing::warn!("cannot relay credential prompts: {err}");
                None
            }
        };
        Self {
            shared: Arc::new(Shared {
                config,
                next_id: AtomicU32::new(1),
                next_log: AtomicU64::new(1),
                next_graph: AtomicU64::new(1),
                graph_cache: Mutex::new(None),
                repos: Mutex::new(HashMap::new()),
                ops,
                askpass,
                events,
            }),
        }
    }

    /// Where History's graphs are saved so the next open reads one file instead of
    /// building everything (an application cache folder, never inside a repository);
    /// `None` keeps them in memory only.
    pub fn set_graph_cache(&self, dir: Option<PathBuf>) {
        *lock(&self.shared.graph_cache) = dir;
    }

    /// `GIT_ASKPASS` and friends for operation `op`, if prompts are relayed.
    fn askpass_env(&self, op: OpId) -> Vec<(String, String)> {
        self.shared
            .askpass
            .as_ref()
            .map(|askpass| askpass.env(op))
            .unwrap_or_default()
    }

    /// Forgets a finished operation and any question of it still waiting.
    fn finish_op(&self, op: OpId) {
        lock(&self.shared.ops).remove(&op);
        if let Some(askpass) = &self.shared.askpass {
            askpass.decline_all(op);
        }
    }

    /// Writes `contents` to `rel_path` in the worktree, or deletes it if `None`.
    /// For tooling that needs to trigger a change on this side of a pipe.
    pub fn debug_write_file(
        &self,
        repo: RepoId,
        rel_path: &str,
        contents: Option<&[u8]>,
    ) -> Result<()> {
        let rel = Path::new(rel_path);
        if !rel.components().all(|c| matches!(c, Component::Normal(_))) {
            return Err(Error::internal(format!(
                "not a plain relative path: {rel_path}"
            )));
        }
        let path = self.git(repo)?.workdir().join(rel);
        match contents {
            Some(contents) => std::fs::write(&path, contents),
            None => std::fs::remove_file(&path),
        }
        .map_err(|err| Error::internal(format!("{}: {err}", path.display())))
    }

    /// Runs a cancellable git operation: registers it for [`Backend::cancel`], passes it
    /// the askpass environment and a progress callback that emits events, and refreshes
    /// the repository afterwards.
    fn with_op<T>(
        &self,
        repo: RepoId,
        op: OpId,
        run: impl FnOnce(
            &GitRepo,
            &[(String, String)],
            &CancelToken,
            &mut tenon_git::ProgressFn<'_>,
        ) -> Result<T>,
    ) -> Result<T> {
        let git = self.git(repo)?;
        let cancel = CancelToken::default();
        lock(&self.shared.ops).insert(op, (repo, cancel.clone()));
        let env = self.askpass_env(op);
        let events = &self.shared.events;
        let mut progress = |step: ProgressStep| {
            events.send(&RepoEvent::Progress(OpProgress { repo, op, step }));
        };
        let result = run(&git, &env, &cancel, &mut progress);
        self.finish_op(op);
        self.poke(repo);
        result
    }

    fn repos(&self) -> MutexGuard<'_, HashMap<RepoId, OpenRepo>> {
        lock(&self.shared.repos)
    }

    /// Refreshes the repository's status and refs as if a file had changed.
    fn poke(&self, repo: RepoId) {
        // Not sent under the lock.
        let poke = self.repos().get(&repo).and_then(|open| open.poke.clone());
        if let Some(poke) = poke {
            let _ = poke.send(WatchSignal::Changed {
                first_event_at: Instant::now(),
            });
        }
    }

    fn graphs(&self, repo: RepoId) -> Result<Arc<Graphs>> {
        self.repos()
            .get(&repo)
            .map(|open| Arc::clone(&open.graphs))
            .ok_or_else(|| Error::new(ErrorKind::UnknownRepo, format!("{repo} is not open")))
    }

    /// A handle for this thread; computing a status must not hold the lock.
    fn git(&self, repo: RepoId) -> Result<GitRepo> {
        self.repos()
            .get(&repo)
            .map(|open| open.git.clone())
            .ok_or_else(|| Error::new(ErrorKind::UnknownRepo, format!("{repo} is not open")))
    }
}

impl Backend for LocalBackend {
    fn open_repo(&self, path: &str) -> Result<RepoInfo> {
        let git = GitRepo::discover(Path::new(path))?;
        let id = RepoId(self.shared.next_id.fetch_add(1, Ordering::Relaxed));

        // Watch first, then read: a change between the two is caught either way.
        let (signals_tx, signals_rx) = flume::unbounded();
        let poke = signals_tx.clone();
        let watcher = RepoWatcher::start(git.clone(), self.shared.config.clone(), move |s| {
            let _ = signals_tx.send(s);
        });
        let initial = git.status()?;
        let initial_refs = git.refs().ok();
        let graphs = Arc::new(Graphs::default());

        let (watcher, refresher, poke, watch_error) = match watcher {
            Ok(watcher) => {
                let git = git.clone();
                let events = Arc::clone(&self.shared.events);
                let graphs = Arc::clone(&graphs);
                let refresher = std::thread::Builder::new()
                    .name(format!("tenon-refresh {id}"))
                    .spawn(move || {
                        let last = Last {
                            status: initial,
                            refs: initial_refs,
                        };
                        refresh_loop(id, &git, last, &signals_rx, &events, &graphs);
                    })
                    .map_err(Error::internal)?;
                (Some(watcher), Some(refresher), Some(poke), None)
            }
            Err(err) => {
                // Still useful without live updates, e.g. on a network share.
                tracing::warn!("cannot watch {}: {err}", git.workdir().display());
                (
                    None,
                    None,
                    None,
                    Some(Error::new(ErrorKind::WatchUnavailable, err.detail)),
                )
            }
        };

        let writing_commit_graph = !git.has_commit_graph();
        let info = RepoInfo {
            id,
            workdir: git.workdir().display().to_string(),
            watch_error,
            writing_commit_graph,
        };
        self.repos().insert(
            id,
            OpenRepo {
                git,
                watcher,
                refresher,
                poke,
                log_sessions: HashMap::new(),
                graphs: Arc::clone(&graphs),
            },
        );
        tracing::info!("opened {id} at {}", info.workdir);
        if writing_commit_graph {
            let graph_repo = self.git(id)?;
            let events = Arc::clone(&self.shared.events);
            let graphs = Arc::downgrade(&graphs);
            let spawned = std::thread::Builder::new()
                .name(format!("tenon-commit-graph {id}"))
                .spawn(move || {
                    let started = Instant::now();
                    let written = match graph_repo.write_commit_graph() {
                        Ok(()) => {
                            tracing::info!("{id}: commit-graph written in {:?}", started.elapsed());
                            true
                        }
                        Err(error) => {
                            tracing::warn!("cannot write a commit-graph: {error}");
                            false
                        }
                    };
                    // A graph built without the file is built again with it.
                    if written && let Some(graphs) = graphs.upgrade() {
                        graphs.refresh();
                    }
                    events.send(&RepoEvent::CommitGraphDone { repo: id, written });
                });
            if let Err(err) = spawned {
                tracing::warn!("cannot start the commit-graph thread: {err}");
            }
        }
        Ok(info)
    }

    fn close_repo(&self, repo: RepoId) -> Result<()> {
        let open = self.repos().remove(&repo);
        // Dropped outside the lock: it waits for an in-flight refresh to finish.
        match open {
            Some(open) => {
                drop(open);
                tracing::info!("closed {repo}");
                Ok(())
            }
            None => Err(Error::new(
                ErrorKind::UnknownRepo,
                format!("{repo} is not open"),
            )),
        }
    }

    fn status(&self, repo: RepoId) -> Result<RepoStatus> {
        self.git(repo)?.status()
    }

    fn refs(&self, repo: RepoId) -> Result<RefsSnapshot> {
        self.git(repo)?.refs()
    }

    fn log(&self, repo: RepoId, query: LogQuery) -> Result<LogPage> {
        self.git(repo)?.log(&query)
    }

    fn log_start(&self, repo: RepoId, query: LogQuery) -> Result<LogSessionId> {
        let git = self.git(repo)?;
        let requests = log_session::spawn(git, query)?;
        let session = LogSessionId(self.shared.next_log.fetch_add(1, Ordering::Relaxed));
        let mut repos = self.repos();
        let open = repos
            .get_mut(&repo)
            .ok_or_else(|| Error::new(ErrorKind::UnknownRepo, format!("{repo} is not open")))?;
        // Sessions whose walk is over (their thread gone) are dropped as new ones start.
        open.log_sessions
            .retain(|_, requests| !requests.is_disconnected());
        open.log_sessions.insert(session, requests);
        Ok(session)
    }

    fn log_next(&self, repo: RepoId, session: LogSessionId, limit: u32) -> Result<LogChunk> {
        let requests = self
            .repos()
            .get(&repo)
            .and_then(|open| open.log_sessions.get(&session).cloned());
        match requests {
            // Waits outside the lock: the walk may take a while.
            Some(requests) => log_session::next(&requests, limit),
            None => Ok(LogChunk {
                done: true,
                ..LogChunk::default()
            }),
        }
    }

    fn log_stop(&self, repo: RepoId, session: LogSessionId) -> Result<()> {
        if let Some(open) = self.repos().get_mut(&repo) {
            open.log_sessions.remove(&session);
        }
        Ok(())
    }

    fn log_count(&self, repo: RepoId, query: LogQuery) -> Result<u64> {
        self.git(repo)?.log_count(&query)
    }

    fn graph_open(
        &self,
        repo: RepoId,
        query: LogQuery,
        first_rows: u32,
        drawn: u32,
    ) -> Result<GraphOpened> {
        let git = self.git(repo)?;
        let graphs = self.graphs(repo)?;
        let session = GraphSessionId(self.shared.next_graph.fetch_add(1, Ordering::Relaxed));
        graphs.open(graph_session::Open {
            repo,
            session,
            path: git.git_dir().to_path_buf(),
            query,
            first_rows,
            drawn,
            cache: lock(&self.shared.graph_cache).clone(),
            events: Arc::clone(&self.shared.events),
        })
    }

    fn graph_rows(
        &self,
        repo: RepoId,
        session: GraphSessionId,
        rows: std::ops::Range<u64>,
    ) -> Result<GraphRows> {
        self.graphs(repo)?.rows(session, rows)
    }

    fn graph_find(
        &self,
        repo: RepoId,
        session: GraphSessionId,
        id: CommitId,
    ) -> Result<GraphPosition> {
        self.graphs(repo)?.find(session, &id)
    }

    fn graph_close(&self, repo: RepoId, session: GraphSessionId) -> Result<()> {
        if let Ok(graphs) = self.graphs(repo) {
            graphs.close(session);
        }
        Ok(())
    }

    fn rebase_commits(&self, repo: RepoId, onto: Option<CommitId>) -> Result<Vec<CommitSummary>> {
        self.git(repo)?.rebase_commits(onto.as_ref())
    }

    fn commit_details(&self, repo: RepoId, id: CommitId) -> Result<CommitDetails> {
        self.git(repo)?.commit_details(&id)
    }

    fn tree(&self, repo: RepoId, id: CommitId, dir: String) -> Result<Vec<TreeEntry>> {
        self.git(repo)?.tree(&id, &dir)
    }

    fn config(&self, repo: RepoId, keys: Vec<String>) -> Result<Vec<ConfigValue>> {
        self.git(repo)?.config(&keys)
    }

    fn local_config(&self, repo: RepoId) -> Result<Vec<(String, String)>> {
        self.git(repo)?.local_config()
    }

    fn worktree_file(&self, repo: RepoId, path: String) -> Result<FileContent> {
        self.git(repo)?.worktree_file(&path)
    }

    fn file_at(&self, repo: RepoId, id: CommitId, path: String) -> Result<FileContent> {
        self.git(repo)?.file_at(&id, &path)
    }

    fn blame(&self, repo: RepoId, path: String, rev: Option<CommitId>) -> Result<Blame> {
        self.git(repo)?.blame(&path, rev.as_ref())
    }

    fn diff(
        &self,
        repo: RepoId,
        op: Option<OpId>,
        target: DiffTarget,
        options: DiffOptions,
    ) -> Result<FileDiff> {
        let git = self.git(repo)?;
        let cancel = CancelToken::default();
        // Only reads, so unlike `with_op` it neither asks for passwords nor refreshes.
        if let Some(op) = op {
            lock(&self.shared.ops).insert(op, (repo, cancel.clone()));
        }
        let result = git.diff_cancellable(&target, &options, &cancel);
        if let Some(op) = op {
            self.finish_op(op);
        }
        result
    }

    fn diff_sides(
        &self,
        repo: RepoId,
        target: DiffTarget,
        old_path: Option<String>,
    ) -> Result<DiffSides> {
        self.git(repo)?.diff_sides(&target, old_path.as_deref())
    }

    fn run(&self, repo: RepoId, op: OpId, operation: Operation) -> Result<()> {
        self.with_op(repo, op, |git, env, cancel, progress| {
            git.run_with_env(&operation, env, cancel, progress)
        })
    }

    fn run_git(&self, repo: RepoId, op: OpId, args: Vec<String>) -> Result<String> {
        self.with_op(repo, op, |git, env, cancel, progress| {
            git.run_args(&args, env, cancel, progress)
        })
    }

    fn cancel(&self, op: OpId) -> Result<()> {
        if let Some((_, cancel)) = lock(&self.shared.ops).get(&op) {
            cancel.cancel();
        }
        if let Some(askpass) = &self.shared.askpass {
            askpass.decline_all(op);
        }
        Ok(())
    }

    fn clone_repo(&self, op: OpId, url: String, path: String, recursive: bool) -> Result<()> {
        let cancel = CancelToken::default();
        lock(&self.shared.ops).insert(op, (RepoId::NONE, cancel.clone()));
        let env = self.askpass_env(op);
        let events = &self.shared.events;
        let mut progress = |step: ProgressStep| {
            events.send(&RepoEvent::Progress(OpProgress {
                repo: RepoId::NONE,
                op,
                step,
            }));
        };
        let result = tenon_git::clone_repository(
            &url,
            Path::new(&path),
            recursive,
            &env,
            &cancel,
            &mut progress,
        );
        self.finish_op(op);
        result
    }

    fn global_config(&self, keys: Vec<String>) -> Result<Vec<ConfigValue>> {
        tenon_git::global_config(&keys)
    }

    fn set_global_config(&self, key: String, value: Option<String>) -> Result<()> {
        tenon_git::set_global_config(&key, value.as_deref())
    }

    fn init_repo(&self, path: String) -> Result<()> {
        tenon_git::init_repository(Path::new(&path))
    }

    fn metrics(&self, repo: RepoId) -> Result<RepoMetrics> {
        let watched_dirs = self
            .repos()
            .get(&repo)
            .and_then(|open| open.watcher.as_ref())
            .and_then(RepoWatcher::watched_dirs);
        let metrics = self.git(repo)?.metrics()?;
        Ok(RepoMetrics {
            watched_dirs: watched_dirs.map(|dirs| dirs as u64),
            watch_limit: watched_dirs.and_then(|_| tenon_watch::watch_limit()),
            ..metrics
        })
    }

    fn write_probe_file(
        &self,
        repo: RepoId,
        rel_path: String,
        contents: Option<Vec<u8>>,
    ) -> Result<()> {
        self.debug_write_file(repo, &rel_path, contents.as_deref())
    }

    fn checkpoint(&self, repo: RepoId, action: CheckpointAction) -> Result<Option<Checkpoint>> {
        let git = self.git(repo)?;
        match action {
            CheckpointAction::Get => git.checkpoint(),
            CheckpointAction::Set => git.set_checkpoint().map(Some),
            CheckpointAction::Clear => git.clear_checkpoint().map(|()| None),
        }
    }

    fn snapshot(&self, repo: RepoId) -> Result<CommitId> {
        self.git(repo)?.snapshot()
    }

    fn checkpoint_changes(&self, repo: RepoId) -> Result<Option<u32>> {
        self.git(repo)?.checkpoint_changes()
    }

    fn merge_preview(&self, repo: RepoId, rev: String) -> Result<MergePreview> {
        self.git(repo)?.merge_preview(&rev)
    }

    fn commit_context(&self, repo: RepoId, request: CommitContextRequest) -> Result<CommitContext> {
        self.git(repo)?.commit_context(&request)
    }

    fn log_authors(&self, repo: RepoId) -> Result<Vec<AuthorCommits>> {
        self.git(repo)?.log_authors()
    }

    fn ref_details(&self, repo: RepoId) -> Result<RefDetails> {
        self.git(repo)?.ref_details()
    }

    fn worktrees(&self, repo: RepoId) -> Result<Vec<WorktreeStatus>> {
        self.git(repo)?.worktree_statuses()
    }

    fn overview(&self, path: String) -> Result<RepoOverview> {
        GitRepo::discover(Path::new(&path))?.overview()
    }

    fn statistics(
        &self,
        path: String,
        since: Option<i64>,
        until: Option<i64>,
    ) -> Result<RepoStatistics> {
        GitRepo::discover(Path::new(&path))?.statistics(since, until)
    }

    fn answer_credential(&self, id: u64, answer: Option<String>) -> Result<()> {
        if let Some(askpass) = &self.shared.askpass {
            askpass.answer(id, answer);
        }
        Ok(())
    }

    fn subscribe(&self) -> flume::Receiver<RepoEvent> {
        self.shared.events.subscribe()
    }
}

/// What a refresher last reported, to send only real changes.
struct Last {
    status: RepoStatus,
    refs: Option<RefsSnapshot>,
}

/// Recomputes the status and refs whenever the watcher signals a change, and reports what
/// differs from the last report. Runs until the watcher is dropped.
fn refresh_loop(
    id: RepoId,
    git: &GitRepo,
    mut last: Last,
    signals: &flume::Receiver<WatchSignal>,
    events: &Broadcast<RepoEvent>,
    graphs: &Graphs,
) {
    while let Ok(signal) = signals.recv() {
        let mut first_event_at = match signal {
            WatchSignal::Changed { first_event_at } => first_event_at,
            WatchSignal::Problem(error) => {
                events.send(&RepoEvent::Problem { repo: id, error });
                continue;
            }
        };
        // Coalesce changes that piled up while the previous status was being computed.
        for signal in signals.try_iter() {
            match signal {
                WatchSignal::Changed { first_event_at: at } => {
                    first_event_at = first_event_at.min(at);
                }
                WatchSignal::Problem(error) => {
                    events.send(&RepoEvent::Problem { repo: id, error });
                }
            }
        }

        let started = Instant::now();
        match git.status() {
            Ok(status) if status != last.status => {
                let ready = Instant::now();
                let timing = RefreshTiming {
                    since_first_event_us: micros(ready - first_event_at),
                    compute_us: micros(ready - started),
                };
                last.status = status.clone();
                events.send(&RepoEvent::StatusChanged {
                    repo: id,
                    status,
                    timing,
                });
            }
            Ok(_) => events.send(&RepoEvent::FilesChanged { repo: id }),
            Err(error) => {
                tracing::warn!("{id}: status failed: {error}");
                events.send(&RepoEvent::Problem { repo: id, error });
            }
        }

        match git.refs() {
            Ok(refs) if last.refs.as_ref() != Some(&refs) => {
                last.refs = Some(refs.clone());
                graphs.refresh();
                events.send(&RepoEvent::RefsChanged { repo: id, refs });
            }
            Ok(_) => {}
            Err(error) => tracing::debug!("{id}: refs failed: {error}"),
        }
    }
}

/// A panic while holding one of our locks cannot leave the map half-updated.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn micros(duration: std::time::Duration) -> u64 {
    u64::try_from(duration.as_micros()).unwrap_or(u64::MAX)
}
