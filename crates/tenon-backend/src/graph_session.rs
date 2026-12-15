//! History's graph sessions: the whole commit graph of an unfiltered log query
//! ([`tenon_graph::Graph`]), built and kept next to the repository (in the agent for WSL
//! repositories), so the window asks only for the rows it shows
//! ([`crate::Backend::graph_open`], [`crate::Backend::graph_rows`]).
//!
//! Each session has a thread of its own. It builds the graph, handing the first rows to
//! the caller of `graph_open` as soon as they are known (from the cache folder's copy of
//! the first screen, or counted lazily over the commit-graph file), then waits for
//! refresh signals: the refresher sends one whenever the refs change, and the
//! commit-graph writer when it is done. Each refresh runs [`Graph::update`] and, when rows
//! changed, emits [`RepoEvent::GraphChanged`] with the first row that differs.
//!
//! The graph is saved to the cache folder ([`Graph::save`]) a few seconds after it was
//! built or changed, and when the session ends, so the next open reads one file instead
//! of building everything. The folder is kept below [`CACHE_LIMIT`] bytes and files
//! unused for [`CACHE_MAX_AGE`] are removed. Nothing is ever written to the repository.

use std::collections::HashMap;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime};

use tenon_graph::{Graph, GraphQuery, Options, ScreenRow};
use tenon_model::{
    CommitId, Error, GraphAnchor, GraphCell, GraphChange, GraphFailure, GraphListRow, GraphOpened,
    GraphPosition, GraphRows, GraphSegment, GraphSessionId, GraphShape, LogQuery, RepoEvent,
    RepoId, Result,
};

use crate::broadcast::Broadcast;

/// How long a changed graph waits for more changes before it is saved.
const SAVE_AFTER: Duration = Duration::from_secs(5);
/// The most rows one [`Session::rows`] call returns.
const MAX_ROWS: u64 = 4096;
/// The cache folder's size limit; the files used longest ago go first.
pub(crate) const CACHE_LIMIT: u64 = 1 << 30;
/// Cache files not used for this long are removed.
pub(crate) const CACHE_MAX_AGE: Duration = Duration::from_secs(30 * 24 * 60 * 60);

/// Whether History's graph engine can show `query`: it has no filters (path, search,
/// authors, dates, file types). Filtered queries are read with a log session.
pub fn graph_handles(query: &LogQuery) -> bool {
    GraphQuery::from_log_query(query).is_ok()
}

/// The graph sessions of one open repository.
#[derive(Debug, Default)]
pub(crate) struct Graphs {
    sessions: Mutex<HashMap<GraphSessionId, Handle>>,
}

/// A session as its repository keeps it; dropping it ends the session's thread.
#[derive(Debug)]
struct Handle {
    shared: Arc<Shared>,
    refresh: flume::Sender<()>,
}

/// What a session's thread and its callers share.
#[derive(Debug)]
struct Shared {
    state: Mutex<State>,
    /// Signalled when the graph is built or failed.
    ready: Condvar,
    drawn: u32,
}

#[derive(Debug, Default)]
struct State {
    graph: Option<Graph>,
    version: u64,
    failed: Option<Error>,
}

/// What a session is opened for.
pub(crate) struct Open {
    pub(crate) repo: RepoId,
    pub(crate) session: GraphSessionId,
    /// The repository's git directory.
    pub(crate) path: PathBuf,
    pub(crate) query: LogQuery,
    pub(crate) first_rows: u32,
    pub(crate) drawn: u32,
    pub(crate) cache: Option<PathBuf>,
    pub(crate) events: Arc<Broadcast<RepoEvent>>,
}

impl Graphs {
    /// Starts a session and waits for its first rows.
    pub(crate) fn open(&self, open: Open) -> Result<GraphOpened> {
        let query = GraphQuery::from_log_query(&open.query)?;
        let shared = Arc::new(Shared {
            state: Mutex::new(State::default()),
            ready: Condvar::new(),
            drawn: open.drawn,
        });
        let (refresh, signals) = flume::unbounded();
        let (opened_tx, opened) = flume::bounded(1);
        let session = open.session;
        let worker = Worker {
            shared: Arc::clone(&shared),
            open,
            query,
            opened: Some(opened_tx),
            screen_len: 0,
        };
        std::thread::Builder::new()
            .name(format!("tenon-graph {}", session.0))
            .spawn(move || worker.run(&signals))
            .map_err(Error::internal)?;
        lock(&self.sessions).insert(session, Handle { shared, refresh });
        let result = opened
            .recv()
            .unwrap_or_else(|_| Err(Error::internal("the graph thread ended")));
        if result.is_err() {
            lock(&self.sessions).remove(&session);
        }
        result
    }

    fn shared(&self, session: GraphSessionId) -> Result<Arc<Shared>> {
        lock(&self.sessions)
            .get(&session)
            .map(|handle| Arc::clone(&handle.shared))
            .ok_or_else(|| Error::internal(format!("graph session {} is not open", session.0)))
    }

    /// Rows `range` of `session`, waiting for the graph to be built.
    pub(crate) fn rows(&self, session: GraphSessionId, range: Range<u64>) -> Result<GraphRows> {
        let shared = self.shared(session)?;
        let state = shared.wait()?;
        let Some(graph) = state.graph.as_ref() else {
            return Err(Error::internal("the graph is not built"));
        };
        let len = graph.len() as u64;
        let end = range.end.min(len).min(range.start.saturating_add(MAX_ROWS));
        let start = range.start.min(end);
        let span = to_usize(start)..to_usize(end);
        let cells = graph.rows(span.clone(), shared.drawn);
        let summaries = graph.summaries(span)?;
        Ok(GraphRows {
            version: state.version,
            shape: Some(shape_of(graph)),
            start,
            rows: summaries
                .into_iter()
                .zip(cells)
                .map(|(commit, cell)| GraphListRow {
                    commit,
                    cell: cell_of(&cell, u32::MAX),
                })
                .collect(),
        })
    }

    /// The row of commit `id` in `session`, waiting for the graph to be built.
    pub(crate) fn find(&self, session: GraphSessionId, id: &CommitId) -> Result<GraphPosition> {
        let shared = self.shared(session)?;
        let state = shared.wait()?;
        Ok(GraphPosition {
            version: state.version,
            row: state
                .graph
                .as_ref()
                .and_then(|graph| graph.row_of_commit(id))
                .map(|row| row as u64),
        })
    }

    /// Ends `session`; its thread saves the graph if it changed since the last save.
    pub(crate) fn close(&self, session: GraphSessionId) {
        lock(&self.sessions).remove(&session);
    }

    /// Asks every session to bring its graph up to date.
    pub(crate) fn refresh(&self) {
        for handle in lock(&self.sessions).values() {
            let _ = handle.refresh.send(());
        }
    }

    /// Ends every session.
    pub(crate) fn close_all(&self) {
        lock(&self.sessions).clear();
    }
}

impl Shared {
    /// The state once the graph is built, or its error.
    fn wait(&self) -> Result<MutexGuard<'_, State>> {
        let mut state = lock(&self.state);
        loop {
            if let Some(error) = &state.failed {
                return Err(error.clone());
            }
            if state.graph.is_some() {
                return Ok(state);
            }
            state = self
                .ready
                .wait(state)
                .unwrap_or_else(std::sync::PoisonError::into_inner);
        }
    }
}

/// A session's thread.
struct Worker {
    shared: Arc<Shared>,
    open: Open,
    query: GraphQuery,
    /// Answers `graph_open`; `None` once it has.
    opened: Option<flume::Sender<Result<GraphOpened>>>,
    /// How many rows the answer had.
    screen_len: usize,
}

impl Worker {
    fn run(mut self, signals: &flume::Receiver<()>) {
        let started = Instant::now();
        let cache_file = self
            .open
            .cache
            .as_ref()
            .map(|dir| dir.join(tenon_graph::cache_file_name(&self.open.path, &self.query)));
        let built = self.build(cache_file.as_deref());
        let (graph, mut unsaved) = match built {
            Ok(built) => built,
            Err(error) => {
                tracing::warn!("{}: building the graph failed: {error}", self.open.repo);
                self.fail(error);
                return;
            }
        };
        tracing::info!(
            "{}: graph of {} commits ready in {:?} ({} MB)",
            self.open.repo,
            graph.len(),
            started.elapsed(),
            graph.heap_bytes() / 1_000_000
        );
        let shape = shape_of(&graph);
        {
            let mut state = lock(&self.shared.state);
            state.graph = Some(graph);
            state.version = 1;
        }
        self.shared.ready.notify_all();
        match self.opened.take() {
            Some(opened) => {
                // The first rows were not known before the whole graph.
                let state = lock(&self.shared.state);
                let first = state.graph.as_ref().map_or_else(
                    || Ok(Vec::new()),
                    |graph| {
                        graph.screen(to_usize(u64::from(self.open.first_rows)), self.shared.drawn)
                    },
                );
                drop(state);
                let _ = opened.send(first.map(|rows| {
                    GraphOpened {
                        session: self.open.session,
                        version: 1,
                        rows: rows
                            .iter()
                            .map(|row| row_of(row, self.shared.drawn))
                            .collect(),
                        shape: Some(shape),
                    }
                }));
            }
            None => self.changed(GraphChange {
                repo: self.open.repo,
                session: self.open.session,
                version: 1,
                shape,
                // The first rows sent are the graph's first rows.
                first_changed: (self.screen_len as u64).min(shape.len),
            }),
        }

        let mut since = Instant::now();
        loop {
            let signal = if unsaved {
                signals.recv_deadline(since + SAVE_AFTER)
            } else {
                signals
                    .recv()
                    .map_err(|_| flume::RecvTimeoutError::Disconnected)
            };
            match signal {
                Ok(()) => {
                    // Refresh signals that piled up meanwhile ask for the same.
                    while signals.try_recv().is_ok() {}
                    if self.update() {
                        unsaved = true;
                        since = Instant::now();
                    }
                }
                Err(flume::RecvTimeoutError::Timeout) => {
                    self.save(cache_file.as_deref());
                    unsaved = false;
                }
                Err(flume::RecvTimeoutError::Disconnected) => {
                    if unsaved {
                        self.save(cache_file.as_deref());
                    }
                    return;
                }
            }
        }
    }

    /// Builds the graph, handing over the first rows as soon as they are known. Returns
    /// whether it differs from the cache file.
    fn build(&mut self, cache_file: Option<&Path>) -> Result<(Graph, bool)> {
        let path = self.open.path.clone();
        let options = Options::default();
        let rows = to_usize(u64::from(self.open.first_rows));
        let drawn = self.shared.drawn;
        if let Some(file) = cache_file.filter(|file| file.exists()) {
            let cached = Graph::cached_first_screen(&path, &self.query, options, file, rows)
                .ok()
                .flatten();
            let unchanged = cached.is_some();
            let screen = cached.or_else(|| {
                Graph::first_screen(&path, &self.query, options, rows, drawn)
                    .ok()
                    .flatten()
            });
            if let Some(screen) = screen {
                self.send_screen(&screen);
            }
            let (graph, used) = Graph::open_cached(&path, self.query.clone(), options, file)?;
            if used {
                touch(file);
            }
            return Ok((graph, !used || !unchanged));
        }
        let graph =
            Graph::open_streaming(&path, self.query.clone(), options, rows, drawn, |screen| {
                self.send_screen(&screen)
            })?;
        Ok((graph, true))
    }

    /// Answers `graph_open` with the first rows, before the whole graph is known.
    fn send_screen(&mut self, screen: &[ScreenRow]) {
        if let Some(opened) = self.opened.take() {
            self.screen_len = screen.len();
            let _ = opened.send(Ok(GraphOpened {
                session: self.open.session,
                version: 0,
                rows: screen
                    .iter()
                    .map(|row| row_of(row, self.shared.drawn))
                    .collect(),
                shape: None,
            }));
        }
    }

    fn fail(&mut self, error: Error) {
        lock(&self.shared.state).failed = Some(error.clone());
        self.shared.ready.notify_all();
        match self.opened.take() {
            Some(opened) => {
                let _ = opened.send(Err(error));
            }
            None => self.open.events.send(&RepoEvent::GraphFailed(GraphFailure {
                repo: self.open.repo,
                session: self.open.session,
                error,
            })),
        }
    }

    /// Brings the graph up to date; returns whether it changed.
    fn update(&self) -> bool {
        let started = Instant::now();
        let mut state = lock(&self.shared.state);
        let Some(graph) = state.graph.as_mut() else {
            return false;
        };
        match graph.update() {
            Ok(update) if update.changed => {
                let shape = shape_of(graph);
                state.version += 1;
                let change = GraphChange {
                    repo: self.open.repo,
                    session: self.open.session,
                    version: state.version,
                    shape,
                    first_changed: update.first_changed as u64,
                };
                drop(state);
                tracing::info!(
                    "{}: graph updated in {:?}: {} -> {} rows, from row {}, {} new commits",
                    self.open.repo,
                    started.elapsed(),
                    update.old_len,
                    update.new_len,
                    update.first_changed,
                    update.new_commits
                );
                self.changed(change);
                true
            }
            Ok(_) => false,
            Err(error) => {
                // The refs may be in the middle of changing; the next refresh tries again.
                tracing::warn!("{}: updating the graph failed: {error}", self.open.repo);
                false
            }
        }
    }

    fn changed(&self, change: GraphChange) {
        self.open.events.send(&RepoEvent::GraphChanged(change));
    }

    fn save(&self, file: Option<&Path>) {
        let Some(file) = file else { return };
        let Some(dir) = file.parent() else { return };
        // Sessions of the same query would write the same temporary file.
        static SAVING: Mutex<()> = Mutex::new(());
        let _saving = lock(&SAVING);
        let started = Instant::now();
        let state = lock(&self.shared.state);
        let Some(graph) = state.graph.as_ref() else {
            return;
        };
        let saved = std::fs::create_dir_all(dir)
            .map_err(Error::internal)
            .and_then(|()| graph.save(file));
        drop(state);
        match saved {
            Ok(()) => {
                tracing::debug!("{}: graph saved in {:?}", self.open.repo, started.elapsed());
                prune(dir, file, CACHE_LIMIT, CACHE_MAX_AGE);
            }
            Err(error) => tracing::warn!("{}: saving the graph failed: {error}", self.open.repo),
        }
    }
}

impl Drop for Worker {
    /// Callers waiting for a graph that will never come (the thread panicked) get an
    /// error instead.
    fn drop(&mut self) {
        let mut state = lock(&self.shared.state);
        if state.graph.is_none() && state.failed.is_none() {
            state.failed = Some(Error::internal("the graph thread ended"));
        }
        drop(state);
        self.shared.ready.notify_all();
    }
}

/// Marks `file` as used now, so pruning keeps it.
fn touch(file: &Path) {
    if let Ok(handle) = std::fs::File::options().write(true).open(file) {
        let _ = handle.set_modified(SystemTime::now());
    }
}

/// Removes the graph cache files of `dir` unused for `max_age`, then the oldest ones until
/// the rest take at most `limit` bytes. `keep` stays.
pub(crate) fn prune(dir: &Path, keep: &Path, limit: u64, max_age: Duration) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let now = SystemTime::now();
    let keep_head = keep.with_extension("head");
    let mut files: Vec<(SystemTime, u64, PathBuf)> = entries
        .flatten()
        .filter(|entry| entry.file_name().to_string_lossy().starts_with("graph-"))
        .filter_map(|entry| {
            let meta = entry.metadata().ok()?;
            meta.is_file()
                .then(|| (meta.modified().unwrap_or(now), meta.len(), entry.path()))
        })
        .collect();
    files.sort();
    let mut total: u64 = files.iter().map(|(_, size, _)| size).sum();
    for (modified, size, path) in files {
        if path == keep || path == keep_head {
            continue;
        }
        let old = now.duration_since(modified).unwrap_or_default() > max_age;
        if (old || total > limit) && std::fs::remove_file(&path).is_ok() {
            total = total.saturating_sub(size);
        }
    }
}

fn shape_of(graph: &Graph) -> GraphShape {
    GraphShape {
        len: graph.len() as u64,
        max_lanes: u32::try_from(graph.max_lanes()).unwrap_or(u32::MAX),
    }
}

fn row_of(row: &ScreenRow, drawn: u32) -> GraphListRow {
    GraphListRow {
        commit: row.summary.clone(),
        cell: cell_of(&row.graph, drawn),
    }
}

/// `cell` for the window, without the lines entirely right of the first `drawn` columns
/// (the cache's first rows keep every line).
fn cell_of(cell: &tenon_graph::GraphRow, drawn: u32) -> GraphCell {
    let anchor = |anchor: tenon_graph::Anchor| match anchor {
        tenon_graph::Anchor::Top => GraphAnchor::Top,
        tenon_graph::Anchor::Center => GraphAnchor::Center,
        tenon_graph::Anchor::Bottom => GraphAnchor::Bottom,
    };
    GraphCell {
        column: cell.column,
        color: cell.color,
        segments: cell
            .segments
            .iter()
            .filter(|segment| segment.from.0.min(segment.to.0) < drawn)
            .map(|segment| GraphSegment {
                from: (segment.from.0, anchor(segment.from.1)),
                to: (segment.to.0, anchor(segment.to.1)),
                color: segment.color,
            })
            .collect(),
        is_merge: cell.is_merge,
    }
}

fn to_usize(value: u64) -> usize {
    usize::try_from(value).unwrap_or(usize::MAX)
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prune_removes_old_files_then_the_oldest_over_the_limit() {
        let dir = tempfile::tempdir().unwrap();
        let file = |name: &str, size: usize, age_days: u64| {
            let path = dir.path().join(name);
            std::fs::write(&path, vec![0u8; size]).unwrap();
            let when = SystemTime::now() - Duration::from_secs(age_days * 24 * 60 * 60);
            std::fs::File::options()
                .write(true)
                .open(&path)
                .unwrap()
                .set_modified(when)
                .unwrap();
            path
        };
        let ancient = file("graph-a.bin", 10, 40);
        let older = file("graph-b.bin", 100, 3);
        let newer = file("graph-c.bin", 100, 2);
        let kept = file("graph-d.bin", 100, 1);
        let other = file("notes.txt", 10, 90);
        prune(
            dir.path(),
            &kept,
            250,
            Duration::from_secs(30 * 24 * 60 * 60),
        );
        assert!(!ancient.exists());
        assert!(!older.exists());
        assert!(newer.exists());
        assert!(kept.exists());
        assert!(other.exists(), "only graph files are touched");
    }
}
