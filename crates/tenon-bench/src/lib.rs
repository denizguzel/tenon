//! Benchmarks and a correctness oracle for History's commit graph, end to end: from the
//! repository on disk to rows whose lanes are laid out and can be drawn.
//!
//! Every graph engine (today's pipeline in [`baseline`], a new one beside it) implements
//! [`GraphEngine`]; the `graph-bench` binary drives engines through the same scenarios
//! (opening a large history, then a new commit, a fetch, a force-push and so on), measures
//! time, memory and bytes over the pipe, and checks after every change that the engine's
//! updated graph is identical, row by row, to a graph built from scratch.
//!
//! A developer tool: never a dependency of a shipped crate.

pub mod baseline;
pub mod engines;
pub mod measure;
pub mod new_engine;
pub mod oracle;
pub mod report;
pub mod scenario;

use std::ops::Range;
use std::path::Path;
use std::time::Duration;

use serde::{Deserialize, Serialize};
pub use tenon_model::{CommitId, LogOrder, LogQuery, Result};

/// One way of building History's commit graph, driven by the benchmark.
///
/// The harness calls, in this order: [`open`](GraphEngine::open), then
/// [`first_screen`](GraphEngine::first_screen) and [`full`](GraphEngine::full), each
/// timed from the start of `open`. For a change it then edits the repository on disk with
/// the git CLI and calls [`update`](GraphEngine::update), [`first_screen`] and [`full`]
/// again, timed from the start of `update`. [`rows`](GraphEngine::rows) is for the oracle
/// and is not timed. Everything runs on one thread; an engine may start threads of its
/// own.
///
/// What the graph shows is what [`LogQuery`] asks for; the benchmark uses its default
/// (every branch, remote branch and tag plus `HEAD`, date order) unless told otherwise,
/// and leaves the filters (path, search, authors, file types) empty. An engine may
/// refuse a query it does not support with an error.
///
/// [`first_screen`]: GraphEngine::first_screen
/// [`full`]: GraphEngine::full
pub trait GraphEngine {
    /// Starts showing the history of the repository at `repo` (a working tree or a
    /// `.git` directory). May do all the work at once or start it and return.
    fn open(repo: &Path, query: &LogQuery) -> Result<Self>
    where
        Self: Sized;

    /// A short name for reports, such as `baseline`.
    fn name(&self) -> &'static str;

    /// Blocks until the first `rows` rows (or every row, when there are fewer) can be
    /// drawn: their ids, parents, summaries, authors and lane layout. Returns how many
    /// rows are known so far (at least that many, unless the history is shorter).
    fn first_screen(&mut self, rows: usize) -> Result<usize>;

    /// Blocks until the layout of every row is known, so that any row can be drawn
    /// without more reading. Returns the number of rows.
    fn full(&mut self) -> Result<usize>;

    /// The repository changed on disk (commits, refs, packs). Brings the graph up to
    /// date, or starts to: after this, [`GraphEngine::first_screen`] and
    /// [`GraphEngine::full`] wait for the new state. The engine finds out by itself what
    /// changed; it is not told which refs moved, and it must not miss any change: the
    /// result must equal a graph built from scratch.
    fn update(&mut self) -> Result<()>;

    /// The number of rows known so far.
    fn len(&self) -> usize;

    /// Whether no row is known.
    fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Rows `range` (clamped to the known rows) in a form two builds can be compared in:
    /// every line of the layout, not only the lanes a list would draw. Not timed; may be
    /// slow.
    fn rows(&mut self, range: Range<usize>) -> Result<Vec<Row>>;

    /// Lays out rows `range` the way the list would draw them (only the lanes it shows),
    /// for timing a jump to any place in the history. Returns how many rows it laid out.
    fn show(&mut self, range: Range<usize>) -> Result<usize> {
        self.rows(range).map(|rows| rows.len())
    }

    /// The engine's own count of the bytes it holds for the graph.
    fn memory(&self) -> Memory;

    /// What went between the agent and the window so far (zero for an engine that runs in
    /// one process without encoding anything).
    fn transfer(&self) -> Transfer {
        Transfer::default()
    }
}

/// Where a line starts or ends inside a row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Anchor {
    /// The top edge of the row.
    Top,
    /// The dot's vertical center.
    Center,
    /// The bottom edge of the row.
    Bottom,
}

/// A straight or diagonal line inside one row, from one (column, anchor) to another.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Segment {
    pub from: (u32, Anchor),
    pub to: (u32, Anchor),
    /// Index into the lane palette.
    pub color: u32,
}

/// The graph cell of one row.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Layout {
    /// Column of the commit's dot.
    pub column: u32,
    /// Palette index of the dot.
    pub color: u32,
    /// Whether the commit is drawn as a merge.
    pub is_merge: bool,
    /// Every line crossing the row, in any order; see [`Row::normalized`].
    pub segments: Vec<Segment>,
}

/// One row of the commit list, as the oracle compares it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Row {
    pub id: CommitId,
    /// In order, the first parent first.
    pub parents: Vec<CommitId>,
    /// The first line of the message.
    pub summary: String,
    pub author_name: String,
    pub author_email: String,
    /// The author's time, seconds since the Unix epoch.
    pub author_time: i64,
    pub layout: Layout,
}

impl Row {
    /// The row with its segments sorted, so the order an engine emits them in does not
    /// matter.
    pub fn normalized(mut self) -> Self {
        self.layout.segments.sort_unstable();
        self
    }
}

/// Bytes an engine holds, by its own count.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Memory {
    /// On the window's side: rows, layout state, indexes.
    pub ui_bytes: u64,
    /// In the agent (the backend), kept between calls.
    pub agent_bytes: u64,
}

/// What went from the agent to the window (and back), counted the way it would go over
/// the agent's pipe.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Transfer {
    /// Frames from the agent.
    pub frames: u64,
    /// Bytes from the agent, frame headers included.
    pub bytes: u64,
    /// Bytes to the agent.
    pub bytes_sent: u64,
    /// Time spent encoding frames, when the engine measures it.
    pub encode: Duration,
    /// Time spent decoding frames, when the engine measures it.
    pub decode: Duration,
}

impl Transfer {
    /// What was transferred since `earlier`.
    pub fn since(&self, earlier: &Transfer) -> Transfer {
        Transfer {
            frames: self.frames.saturating_sub(earlier.frames),
            bytes: self.bytes.saturating_sub(earlier.bytes),
            bytes_sent: self.bytes_sent.saturating_sub(earlier.bytes_sent),
            encode: self.encode.saturating_sub(earlier.encode),
            decode: self.decode.saturating_sub(earlier.decode),
        }
    }
}
