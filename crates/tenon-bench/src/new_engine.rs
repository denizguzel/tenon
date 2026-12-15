//! The new graph engine (`tenon-graph`) as a [`GraphEngine`].
//!
//! It models the engine running in the agent: the agent holds the commit arrays, the rows
//! and the lane copies; the window asks for the rows it shows and holds only those. What
//! would cross the pipe is counted as the postcard size of those rows (one frame per
//! request), and the window's memory as the last window it received.
//!
//! `open` and `update` run on a thread of their own (`Graph::open_streaming`,
//! `Graph::update_streaming`), which hands the first [`STREAMED`] rows over as soon as
//! they are known; `first_screen` waits for those, `full` for the thread.

use std::ops::Range;
use std::path::Path;
use std::sync::mpsc;
use std::thread::JoinHandle;
use std::time::Instant;

use tenon_graph::{Graph, GraphQuery, Options, ScreenRow};
use tenon_model::{Error, LogQuery, Result};

use crate::{Anchor, GraphEngine, Layout, Memory, Row, Segment, Transfer};

/// Columns the list draws (`DRAWN_LANES` in the window's `log_rows.rs`).
const DRAWN: u32 = 32;

/// Rows streamed before the whole graph is ready (the benchmark's default first screen).
const STREAMED: usize = 100;

#[allow(
    clippy::large_enum_variant,
    reason = "one per engine; boxing buys nothing"
)]
enum State {
    Ready(Graph),
    Pending {
        screen: mpsc::Receiver<Vec<ScreenRow>>,
        done: JoinHandle<Result<Graph>>,
    },
    Gone,
}

pub struct NewEngine {
    state: State,
    transfer: Transfer,
    /// Bytes of the last window sent to the window.
    shown: u64,
    /// Rows known so far.
    known: usize,
    memory: Memory,
}

impl std::fmt::Debug for NewEngine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NewEngine")
            .field("known", &self.known)
            .finish_non_exhaustive()
    }
}

impl NewEngine {
    /// The graph, once the thread is done.
    fn graph(&mut self) -> Result<&mut Graph> {
        if let State::Pending { .. } = self.state {
            let State::Pending { done, .. } = std::mem::replace(&mut self.state, State::Gone)
            else {
                unreachable!()
            };
            let graph = done
                .join()
                .map_err(|_| Error::internal("the graph thread panicked"))??;
            self.known = graph.len();
            self.memory.agent_bytes = graph.heap_bytes() as u64;
            self.state = State::Ready(graph);
        }
        match &mut self.state {
            State::Ready(graph) => Ok(graph),
            _ => Err(Error::internal("no graph")),
        }
    }

    fn start(
        &mut self,
        work: impl FnOnce(&mut dyn FnMut(Vec<ScreenRow>)) -> Result<Graph> + Send + 'static,
    ) {
        let (sender, screen) = mpsc::channel();
        let done = std::thread::spawn(move || {
            let mut send = move |rows: Vec<ScreenRow>| {
                let _ = sender.send(rows);
            };
            work(&mut send)
        });
        self.state = State::Pending { screen, done };
    }

    /// Rows `range` as the window would receive them: the commit, its parents, author and
    /// subject, and its graph cell with the lines of the first `drawn` columns.
    fn window(&mut self, range: Range<usize>, drawn: u32) -> Result<Vec<Row>> {
        let graph = self.graph()?;
        let end = range.end.min(graph.len());
        let start = range.start.min(end);
        let cells = graph.rows(start..end, drawn);
        let summaries = graph.summaries(start..end)?;
        Ok(to_rows(summaries.into_iter().zip(cells)))
    }

    /// Counts `rows` as one frame from the agent.
    fn send(&mut self, rows: &[Row]) {
        let clock = Instant::now();
        let bytes = postcard::to_allocvec(rows).map_or(0, |b| b.len() as u64);
        self.transfer.encode += clock.elapsed();
        self.transfer.frames += 1;
        self.transfer.bytes += bytes + 4;
        // A request: the range, a few bytes.
        self.transfer.bytes_sent += 4 + 16;
        self.shown = bytes;
    }
}

fn to_rows(
    rows: impl Iterator<Item = (tenon_model::CommitSummary, tenon_graph::GraphRow)>,
) -> Vec<Row> {
    rows.map(|(summary, cell)| Row {
        id: summary.id,
        parents: summary.parents,
        summary: summary.summary,
        author_name: summary.author.name,
        author_email: summary.author.email,
        author_time: summary.author.time,
        layout: Layout {
            column: cell.column,
            color: cell.color,
            is_merge: cell.is_merge,
            segments: cell
                .segments
                .iter()
                .map(|s| Segment {
                    from: (s.from.0, anchor(s.from.1)),
                    to: (s.to.0, anchor(s.to.1)),
                    color: s.color,
                })
                .collect(),
        },
    })
    .collect()
}

fn anchor(a: tenon_graph::Anchor) -> Anchor {
    match a {
        tenon_graph::Anchor::Top => Anchor::Top,
        tenon_graph::Anchor::Center => Anchor::Center,
        tenon_graph::Anchor::Bottom => Anchor::Bottom,
    }
}

impl GraphEngine for NewEngine {
    fn open(repo: &Path, query: &LogQuery) -> Result<Self> {
        let query = GraphQuery::from_log_query(query)?;
        let repo = repo.to_path_buf();
        let mut engine = Self {
            state: State::Gone,
            transfer: Transfer::default(),
            shown: 0,
            known: 0,
            memory: Memory::default(),
        };
        engine.start(move |send| {
            Graph::open_streaming(&repo, query, Options::default(), STREAMED, DRAWN, send)
        });
        Ok(engine)
    }

    fn name(&self) -> &'static str {
        "new"
    }

    fn first_screen(&mut self, rows: usize) -> Result<usize> {
        if rows <= STREAMED
            && let State::Pending { screen, .. } = &self.state
            && let Ok(streamed) = screen.recv()
        {
            let window = to_rows(
                streamed
                    .into_iter()
                    .take(rows)
                    .map(|row| (row.summary, row.graph)),
            );
            self.send(&window);
            self.known = self.known.max(window.len());
            return Ok(window.len());
        }
        let window = self.window(0..rows, DRAWN)?;
        self.send(&window);
        Ok(self.known)
    }

    fn full(&mut self) -> Result<usize> {
        Ok(self.graph()?.len())
    }

    fn update(&mut self) -> Result<()> {
        self.graph()?;
        let State::Ready(mut graph) = std::mem::replace(&mut self.state, State::Gone) else {
            return Err(Error::internal("no graph"));
        };
        self.start(move |send| {
            graph.update_streaming(STREAMED, DRAWN, send)?;
            Ok(graph)
        });
        Ok(())
    }

    fn len(&self) -> usize {
        self.known
    }

    fn rows(&mut self, range: Range<usize>) -> Result<Vec<Row>> {
        self.window(range, u32::MAX)
    }

    fn show(&mut self, range: Range<usize>) -> Result<usize> {
        let window = self.window(range, DRAWN)?;
        self.send(&window);
        Ok(window.len())
    }

    fn memory(&self) -> Memory {
        Memory {
            ui_bytes: self.shown,
            agent_bytes: self.memory.agent_bytes,
        }
    }

    fn transfer(&self) -> Transfer {
        self.transfer
    }
}
