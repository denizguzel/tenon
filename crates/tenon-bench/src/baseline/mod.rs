//! Today's commit graph pipeline, driven the way History drives it: a backend log session
//! (`Backend::log_start` and `log_next`, the gix walk of `tenon_git::GitRepo::log_walk`)
//! read in chunks of 300, then 5,000 and 20,000 commits, each chunk turned into compact
//! rows and laid out by `Ingest` while the next one is read, with `log_count` running
//! beside it. Any change restarts the whole walk, as the app does today.
//!
//! `graph.rs` and `log_rows.rs` are copies of `crates/tenon/src/graph.rs` and
//! `crates/tenon/src/log_rows.rs`, which live in the window's binary crate and cannot be
//! linked from here. They are the app's files without their tests, with the one import
//! of `graph` changed and an addition at the end of `log_rows.rs` below a marker line;
//! a test (`tests/baseline_copies.rs`) fails when they drift from the app's files.

#[allow(
    dead_code,
    reason = "a copy of the app's file; the benchmark uses part of it"
)]
mod graph;
#[allow(
    dead_code,
    reason = "a copy of the app's file; the benchmark uses part of it"
)]
mod log_rows;

use std::io::{Read, Write};
use std::ops::Range;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread::JoinHandle;

use tenon_backend::{Backend, LocalBackend, RemoteBackend};
use tenon_model::{Error, LogChunk, LogQuery, LogSessionId, RepoId, Result};
use tenon_watch::WatchConfig;

use crate::{Anchor, GraphEngine, Layout, Memory, Row, Segment, Transfer};
use log_rows::{Ingest, LogRows};

/// Commits in the first chunk of a walk (`FIRST` in `ui/history/walk.rs`).
const FIRST: u32 = 300;
/// Commits per chunk after the first, while the list is short and once it is long.
const NEXT_SMALL: u32 = 5_000;
const NEXT_LARGE: u32 = 20_000;
/// The palette size and the lanes a list draws, as in the app.
pub const DRAWN_LANES: usize = 32;

/// How the window reaches the backend.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transport {
    /// In the same process (repositories on the Windows disk).
    Local,
    /// Through the agent's protocol: `tenon_backend::serve` on one end of an OS pipe and a
    /// `RemoteBackend` on the other, both in this process (a WSL repository, without the
    /// cost of `wsl.exe` itself).
    Agent,
}

/// Today's pipeline; see the module documentation.
#[derive(Debug)]
pub struct Baseline {
    name: &'static str,
    backend: Arc<dyn Backend>,
    repo: RepoId,
    query: LogQuery,
    /// The rows on screen.
    rows: LogRows,
    /// The rows of a walk that replaces the shown ones once it has read [`FIRST`].
    next_rows: Option<LogRows>,
    walk: Option<Walk>,
    counter: Option<JoinHandle<Result<u64>>>,
    wire: Option<Arc<Wire>>,
    server: Option<JoinHandle<()>>,
}

/// A walk in progress.
#[derive(Debug)]
struct Walk {
    session: LogSessionId,
    ingest: Ingest,
    pending: Option<JoinHandle<Result<LogChunk>>>,
    loaded: usize,
}

impl Baseline {
    /// Opens `repo` through `transport` and starts the walk of `query`.
    pub fn open_with(repo: &Path, query: &LogQuery, transport: Transport) -> Result<Self> {
        let local = LocalBackend::new(WatchConfig::default());
        let path = repo.to_string_lossy().into_owned();
        let (name, backend, wire, server): (_, Arc<dyn Backend>, _, _) = match transport {
            Transport::Local => ("baseline", Arc::new(local), None, None),
            Transport::Agent => {
                let (to_agent_read, to_agent_write) = std::io::pipe().map_err(Error::internal)?;
                let (from_agent_read, from_agent_write) =
                    std::io::pipe().map_err(Error::internal)?;
                let wire = Arc::new(Wire::default());
                let output = Counted::new(from_agent_write, Arc::clone(&wire), true);
                let input = to_agent_read;
                let server = std::thread::Builder::new()
                    .name("bench-agent".into())
                    .spawn(move || {
                        let _ = tenon_backend::serve(&local, input, output);
                    })
                    .map_err(Error::internal)?;
                let sent = Counted::new(to_agent_write, Arc::clone(&wire), false);
                let remote = RemoteBackend::connect(from_agent_read, sent)?;
                ("baseline-agent", Arc::new(remote), Some(wire), Some(server))
            }
        };
        let info = backend.open_repo(&path)?;
        let mut engine = Self {
            name,
            backend,
            repo: info.id,
            query: query.clone(),
            rows: LogRows::new(false),
            next_rows: None,
            walk: None,
            counter: None,
            wire,
            server,
        };
        engine.start()?;
        Ok(engine)
    }

    /// Starts a walk from the top, as History's `reload` does: the log session, the
    /// count beside it, and the first chunk.
    fn start(&mut self) -> Result<()> {
        if let Some(walk) = self.walk.take() {
            self.stop(walk);
        }
        let session = self.backend.log_start(self.repo, self.query.clone())?;
        let counter = {
            let backend = Arc::clone(&self.backend);
            let (repo, query) = (self.repo, self.query.clone());
            std::thread::Builder::new()
                .name("bench-count".into())
                .spawn(move || backend.log_count(repo, query))
                .map_err(Error::internal)?
        };
        self.counter = Some(counter);
        let pending = Some(self.request(session, FIRST)?);
        self.walk = Some(Walk {
            session,
            ingest: Ingest::new(false),
            pending,
            loaded: 0,
        });
        Ok(())
    }

    fn stop(&self, mut walk: Walk) {
        if let Some(pending) = walk.pending.take() {
            let _ = pending.join();
        }
        let _ = self.backend.log_stop(self.repo, walk.session);
    }

    fn request(&self, session: LogSessionId, limit: u32) -> Result<JoinHandle<Result<LogChunk>>> {
        let backend = Arc::clone(&self.backend);
        let repo = self.repo;
        std::thread::Builder::new()
            .name("bench-log-next".into())
            .spawn(move || backend.log_next(repo, session, limit))
            .map_err(Error::internal)
    }

    /// Takes the next chunk of the walk and appends it; returns false once no walk runs.
    fn pump(&mut self) -> Result<bool> {
        let Some(mut walk) = self.walk.take() else {
            return Ok(false);
        };
        let Some(pending) = walk.pending.take() else {
            return Ok(false);
        };
        let chunk = pending
            .join()
            .map_err(|_| Error::internal("log_next panicked"))??;
        // The walk goes on while this chunk is turned into rows.
        if !chunk.done {
            let limit = if walk.loaded < NEXT_LARGE as usize {
                NEXT_SMALL
            } else {
                NEXT_LARGE
            };
            walk.pending = Some(self.request(walk.session, limit)?);
        }
        let rows = walk.ingest.chunk(chunk.commits);
        walk.loaded += rows.len();
        self.take_count();
        match self.next_rows.as_mut() {
            Some(next) => {
                next.extend(rows);
                if next.len() >= FIRST as usize || chunk.done {
                    self.rows = self.next_rows.take().unwrap_or_default();
                }
            }
            None => self.rows.extend(rows),
        }
        if !chunk.done {
            self.walk = Some(walk);
        }
        Ok(true)
    }

    /// Makes room for the counted rows once the count is in, as the window does.
    fn take_count(&mut self) {
        if !self.counter.as_ref().is_some_and(JoinHandle::is_finished) {
            return;
        }
        let Some(counter) = self.counter.take() else {
            return;
        };
        if let Ok(Ok(total)) = counter.join() {
            let total = usize::try_from(total).unwrap_or(usize::MAX);
            match self.next_rows.as_mut() {
                Some(next) => next.reserve_total(total),
                None => self.rows.reserve_total(total),
            }
        }
    }
}

impl GraphEngine for Baseline {
    fn open(repo: &Path, query: &LogQuery) -> Result<Self> {
        Self::open_with(repo, query, Transport::Local)
    }

    fn name(&self) -> &'static str {
        self.name
    }

    fn first_screen(&mut self, rows: usize) -> Result<usize> {
        while (self.next_rows.is_some() || self.rows.len() < rows) && self.pump()? {}
        // What the list draws first.
        let _ = self.rows.graph(0..rows);
        Ok(self.rows.len())
    }

    fn full(&mut self) -> Result<usize> {
        while self.pump()? {}
        if let Some(counter) = self.counter.take() {
            let _ = counter.join();
        }
        Ok(self.rows.len())
    }

    fn update(&mut self) -> Result<()> {
        // A refs change reloads the same query: the shown rows stay until the new walk
        // has read as many as the first screen.
        self.next_rows = Some(LogRows::new(false));
        self.start()
    }

    fn len(&self) -> usize {
        self.rows.len()
    }

    fn rows(&mut self, range: Range<usize>) -> Result<Vec<Row>> {
        let range = range.start.min(self.rows.len())..range.end.min(self.rows.len());
        let layouts = self.rows.graph_full(range.clone());
        Ok(range
            .zip(layouts)
            .filter_map(|(ix, layout)| {
                let row = self.rows.get(ix)?;
                let author = row.author();
                Some(Row {
                    id: row.id(),
                    parents: row.parents(),
                    summary: row.summary().to_owned(),
                    author_name: author.name.clone(),
                    author_email: author.email.clone(),
                    author_time: row.signature().time,
                    layout: layout_of(layout),
                })
            })
            .collect())
    }

    fn show(&mut self, range: Range<usize>) -> Result<usize> {
        Ok(self.rows.graph(range).len())
    }

    fn memory(&self) -> Memory {
        let next = self.next_rows.as_ref().map_or(0, LogRows::heap_size);
        Memory {
            ui_bytes: (self.rows.heap_size() + next) as u64,
            agent_bytes: 0,
        }
    }

    fn transfer(&self) -> Transfer {
        self.wire
            .as_ref()
            .map(|wire| Transfer {
                frames: wire.frames.load(Ordering::Relaxed),
                bytes: wire.bytes.load(Ordering::Relaxed),
                bytes_sent: wire.sent.load(Ordering::Relaxed),
                ..Transfer::default()
            })
            .unwrap_or_default()
    }
}

impl Drop for Baseline {
    fn drop(&mut self) {
        if let Some(walk) = self.walk.take() {
            self.stop(walk);
        }
        if let Some(counter) = self.counter.take() {
            let _ = counter.join();
        }
        let _ = self.backend.close_repo(self.repo);
        // Dropping the remote end closes the agent's input, which ends `serve`.
        self.backend = Arc::new(LocalBackend::new(WatchConfig::default()));
        if let Some(server) = self.server.take() {
            let _ = server.join();
        }
    }
}

fn layout_of(row: graph::GraphRow) -> Layout {
    let anchor = |anchor: graph::Anchor| match anchor {
        graph::Anchor::Top => Anchor::Top,
        graph::Anchor::Center => Anchor::Center,
        graph::Anchor::Bottom => Anchor::Bottom,
    };
    let column = |column: usize| u32::try_from(column).unwrap_or(u32::MAX);
    Layout {
        column: column(row.column),
        color: column(row.color),
        is_merge: row.is_merge,
        segments: row
            .segments
            .into_iter()
            .map(|segment| Segment {
                from: (column(segment.from.0), anchor(segment.from.1)),
                to: (column(segment.to.0), anchor(segment.to.1)),
                color: column(segment.color),
            })
            .collect(),
    }
}

/// Bytes and frames that went over the agent's pipe.
#[derive(Debug, Default)]
struct Wire {
    frames: AtomicU64,
    bytes: AtomicU64,
    sent: AtomicU64,
}

/// A pipe end that counts what is written to it; on the agent's side it also counts the
/// frames (a u32 LE length, then the body).
#[derive(Debug)]
struct Counted<W> {
    inner: W,
    wire: Arc<Wire>,
    from_agent: bool,
    header: Vec<u8>,
    body_left: u64,
}

impl<W> Counted<W> {
    fn new(inner: W, wire: Arc<Wire>, from_agent: bool) -> Self {
        Self {
            inner,
            wire,
            from_agent,
            header: Vec::with_capacity(4),
            body_left: 0,
        }
    }

    fn count_frames(&mut self, mut bytes: &[u8]) {
        while !bytes.is_empty() {
            if self.body_left > 0 {
                let take = bytes
                    .len()
                    .min(usize::try_from(self.body_left).unwrap_or(usize::MAX));
                self.body_left -= take as u64;
                bytes = &bytes[take..];
                continue;
            }
            let take = (4 - self.header.len()).min(bytes.len());
            self.header.extend_from_slice(&bytes[..take]);
            bytes = &bytes[take..];
            if let Ok(header) = <[u8; 4]>::try_from(self.header.as_slice()) {
                self.body_left = u64::from(u32::from_le_bytes(header));
                self.header.clear();
                self.wire.frames.fetch_add(1, Ordering::Relaxed);
            }
        }
    }
}

impl<W: Write> Write for Counted<W> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let written = self.inner.write(buf)?;
        if self.from_agent {
            self.wire.bytes.fetch_add(written as u64, Ordering::Relaxed);
            self.count_frames(&buf[..written]);
        } else {
            self.wire.sent.fetch_add(written as u64, Ordering::Relaxed);
        }
        Ok(written)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.inner.flush()
    }
}

impl<W: Read> Read for Counted<W> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.inner.read(buf)
    }
}
