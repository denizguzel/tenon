//! History's rows when the backend keeps the whole graph (`Backend::graph_open`, used for
//! every query without filters): the window holds only the rows it fetched, in blocks of
//! [`BLOCK`] rows around the ones in view, and asks for more as the list scrolls. The
//! backend builds and updates the graph where the repository is (in the agent for WSL
//! repositories), so even the Linux kernel's 1.5 million commits cost the window a few
//! thousand rows.
//!
//! When the graph changes (`RepoEvent::GraphChanged`), the rows above the first changed
//! one stay. The new state is taken over only once the rows in view are fetched again, so
//! the list never shows empty rows for a moment; if the commit on top of the view moved
//! (new commits above it), [`GraphRows::try_commit`] says by how many rows so the view can
//! follow it.
//!
//! [`ListRows`] is what History holds: these rows, or [`LogRows`] for filtered queries
//! (and while a repository has no commit-graph file yet), behind one interface.

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::ops::Range;

use tenon_model::{CommitId, CommitSummary, GraphAnchor, GraphListRow, Signature};

use crate::graph::{Anchor, GraphRow, Segment};
use crate::log_rows::{self, LogRows};

/// Rows per fetch and per block held.
pub(crate) const BLOCK: usize = 128;
/// Blocks fetched beyond either end of the rows in view.
const PREFETCH_BLOCKS: usize = 2;
/// Blocks held at most; the ones drawn longest ago go first.
const KEPT_BLOCKS: usize = 64;
/// Positions of commits not held (found or selected) kept at most.
const MAX_FOUND: usize = 256;

/// A row as the list draws it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Row {
    pub(crate) summary: CommitSummary,
    pub(crate) cell: GraphRow,
}

impl Row {
    pub(crate) fn from_model(row: GraphListRow) -> Self {
        let anchor = |anchor: GraphAnchor| match anchor {
            GraphAnchor::Top => Anchor::Top,
            GraphAnchor::Center => Anchor::Center,
            GraphAnchor::Bottom => Anchor::Bottom,
        };
        let cell = row.cell;
        Self {
            summary: row.commit,
            cell: GraphRow {
                column: cell.column as usize,
                color: cell.color as usize,
                segments: cell
                    .segments
                    .iter()
                    .map(|segment| Segment {
                        from: (segment.from.0 as usize, anchor(segment.from.1)),
                        to: (segment.to.0 as usize, anchor(segment.to.1)),
                        color: segment.color as usize,
                    })
                    .collect(),
                is_merge: cell.is_merge,
            },
        }
    }
}

/// A new state of the graph, from `RepoEvent::GraphChanged`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Change {
    pub(crate) version: u64,
    pub(crate) len: usize,
    pub(crate) max_lanes: usize,
    /// Rows above it are the same as in the version before.
    pub(crate) first_changed: usize,
}

/// Rows to ask the backend for, read from graph `version`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Fetch {
    pub(crate) version: u64,
    pub(crate) rows: Range<usize>,
}

#[derive(Debug)]
struct Block {
    /// From the block's first row; fewer than [`BLOCK`] at the end of the graph, or when
    /// only the first rows of the block are known.
    rows: Vec<Row>,
    /// When it was last drawn, by [`GraphRows::clock`].
    used: Cell<u64>,
}

/// A change waiting for the rows in view.
#[derive(Debug)]
struct Pending {
    change: Change,
    /// Rows of the current version that stay: the ones above every change since.
    keep: usize,
    blocks: HashMap<usize, Vec<Row>>,
    requested: HashSet<usize>,
    /// The commit at the top of the view and its row now, to keep it there.
    anchor: Option<(CommitId, usize)>,
    /// How many rows that commit moved; `None` until known.
    shift: Option<isize>,
}

/// The fetched rows of a graph the backend keeps.
#[derive(Debug)]
pub(crate) struct GraphRows {
    version: u64,
    len: usize,
    /// The whole graph is known (`len` is its length, not only the first rows').
    complete: bool,
    max_lanes: usize,
    blocks: HashMap<usize, Block>,
    /// Blocks asked for and not back yet.
    requested: HashSet<usize>,
    /// The rows of the held commits.
    index: HashMap<CommitId, usize>,
    /// Rows the backend said commits are in (`Backend::graph_find`), for this version.
    found: HashMap<CommitId, usize>,
    clock: Cell<u64>,
    pending: Option<Pending>,
}

impl GraphRows {
    /// The rows `Backend::graph_open` answered with: the first rows of graph `version`,
    /// with its length and widest row once the whole graph is known.
    pub(crate) fn opened(version: u64, rows: Vec<Row>, shape: Option<(usize, usize)>) -> Self {
        let widest = rows.iter().map(|row| width(&row.cell)).max().unwrap_or(1);
        let mut this = Self {
            version,
            len: shape.map_or(rows.len(), |(len, _)| len),
            complete: shape.is_some(),
            max_lanes: shape.map_or(widest, |(_, lanes)| lanes).max(1),
            blocks: HashMap::new(),
            requested: HashSet::new(),
            index: HashMap::new(),
            found: HashMap::new(),
            clock: Cell::new(0),
            pending: None,
        };
        this.insert(version, 0, rows);
        this
    }

    #[cfg(test)]
    pub(crate) fn version(&self) -> u64 {
        self.version
    }

    /// Rows in the graph; only the first rows' count until [`Self::complete`].
    pub(crate) fn len(&self) -> usize {
        self.len
    }

    pub(crate) fn complete(&self) -> bool {
        self.complete
    }

    /// The widest row, in lanes.
    pub(crate) fn max_lanes(&self) -> usize {
        self.max_lanes
    }

    /// Row `row`, if it is held; marks its block as drawn.
    pub(crate) fn get(&self, row: usize) -> Option<&Row> {
        let block = self.blocks.get(&(row / BLOCK))?;
        let found = block.rows.get(row % BLOCK)?;
        block.used.set(self.tick());
        Some(found)
    }

    fn tick(&self) -> u64 {
        let now = self.clock.get() + 1;
        self.clock.set(now);
        now
    }

    /// The row of commit `id`, if it is held or was found.
    pub(crate) fn position(&self, id: &CommitId) -> Option<usize> {
        self.index
            .get(id)
            .or_else(|| self.found.get(id))
            .copied()
            .filter(|&row| row < self.len)
    }

    /// The backend found commit `id` in row `row` of graph `version`.
    pub(crate) fn remember(&mut self, version: u64, id: CommitId, row: usize) {
        if version == self.version {
            if self.found.len() >= MAX_FOUND {
                self.found.clear();
            }
            self.found.insert(id, row);
        }
    }

    /// Keeps knowing where commit `id` is (the selected one) after its rows are dropped.
    pub(crate) fn pin(&mut self, id: &CommitId) {
        if let Some(row) = self.index.get(id).copied() {
            self.remember(self.version, id.clone(), row);
        }
    }

    /// The cells of `range`, `None` for rows not held.
    pub(crate) fn cells(&self, range: Range<usize>) -> Vec<Option<GraphRow>> {
        range
            .map(|row| self.get(row).map(|row| row.cell.clone()))
            .collect()
    }

    /// What to fetch so that the rows `visible` (and a few blocks around them) are held;
    /// marks it as asked for. While a change waits, only what it needs.
    pub(crate) fn wanted(&mut self, visible: Range<usize>) -> Vec<Fetch> {
        if let Some(pending) = &mut self.pending {
            let Some(shift) = pending.shift else {
                return Vec::new();
            };
            let len = pending.change.len;
            let range = shifted(&visible, shift, len);
            let mut blocks = Vec::new();
            for block in blocks_of(&range) {
                let current = self.blocks.get(&block);
                if !pending_has(pending, current, block) && pending.requested.insert(block) {
                    blocks.push(block);
                }
            }
            return fetches(pending.change.version, &blocks, len);
        }
        let margin = PREFETCH_BLOCKS * BLOCK;
        let range =
            visible.start.saturating_sub(margin)..visible.end.saturating_add(margin).min(self.len);
        let mut blocks = Vec::new();
        for block in blocks_of(&range) {
            if !self.block_complete(block) && self.requested.insert(block) {
                blocks.push(block);
            }
        }
        fetches(self.version, &blocks, self.len)
    }

    fn block_complete(&self, block: usize) -> bool {
        self.blocks
            .get(&block)
            .is_some_and(|held| held.rows.len() >= block_len(self.len, block))
    }

    /// Rows from the backend: `rows` starting at row `start` of graph `version`.
    pub(crate) fn insert(&mut self, version: u64, start: usize, rows: Vec<Row>) {
        if let Some(pending) = &mut self.pending
            && pending.change.version == version
        {
            for (block, rows) in split(start, rows) {
                pending.requested.remove(&block);
                pending.blocks.insert(block, rows);
            }
            return;
        }
        if version != self.version {
            // Read before a change this list has taken over, or after one it has not
            // heard of yet: asked again later.
            for (block, _) in split(start, rows) {
                self.requested.remove(&block);
            }
            return;
        }
        let now = self.tick();
        for (block, rows) in split(start, rows) {
            self.requested.remove(&block);
            for (ix, row) in rows.iter().enumerate() {
                self.index
                    .insert(row.summary.id.clone(), block * BLOCK + ix);
            }
            if let Some(old) = self.blocks.insert(
                block,
                Block {
                    rows,
                    used: Cell::new(now),
                },
            ) {
                self.unindex(block, &old.rows);
            }
        }
        self.evict();
    }

    fn unindex(&mut self, block: usize, rows: &[Row]) {
        for (ix, row) in rows.iter().enumerate() {
            let at = block * BLOCK + ix;
            if self.index.get(&row.summary.id) == Some(&at)
                && self
                    .blocks
                    .get(&block)
                    .and_then(|held| held.rows.get(ix))
                    .is_none_or(|held| held.summary.id != row.summary.id)
            {
                self.index.remove(&row.summary.id);
            }
        }
    }

    /// Drops the blocks drawn longest ago beyond [`KEPT_BLOCKS`].
    fn evict(&mut self) {
        while self.blocks.len() > KEPT_BLOCKS {
            let Some(oldest) = self
                .blocks
                .iter()
                .min_by_key(|(_, held)| held.used.get())
                .map(|(block, _)| *block)
            else {
                return;
            };
            if let Some(old) = self.blocks.remove(&oldest) {
                self.unindex(oldest, &old.rows);
            }
        }
    }

    /// A fetch failed: it is asked again when the rows are wanted again, and a change
    /// waiting for it is taken over without them.
    pub(crate) fn failed(&mut self, fetch: &Fetch) -> Option<isize> {
        for block in blocks_of(&fetch.rows) {
            self.requested.remove(&block);
        }
        match &self.pending {
            Some(pending) if pending.change.version == fetch.version => {
                Some(self.commit().unwrap_or(0))
            }
            _ => None,
        }
    }

    /// Graph `change` happened; `top` is the first row in view. Returns a commit whose row
    /// in the new version the backend must find ([`Self::anchor_found`]) before the change
    /// is taken over: the one on top of the view, so it can stay there.
    pub(crate) fn change(&mut self, change: Change, top: usize) -> Option<CommitId> {
        let latest = self
            .pending
            .as_ref()
            .map_or(self.version, |pending| pending.change.version);
        if change.version <= latest {
            return None;
        }
        let pending = self.pending.take();
        let keep = pending.as_ref().map_or(change.first_changed, |pending| {
            pending.keep.min(change.first_changed)
        });
        let blocks = pending
            .map(|pending| {
                let mut blocks = pending.blocks;
                for (block, rows) in &mut blocks {
                    rows.truncate(change.first_changed.saturating_sub(block * BLOCK));
                }
                blocks.retain(|_, rows| !rows.is_empty());
                blocks
            })
            .unwrap_or_default();
        // The commit on top of the view moves only if it is at or below the first change.
        let anchor = (top > 0 && top >= keep)
            .then(|| self.get(top).map(|row| (row.summary.id.clone(), top)))
            .flatten();
        let find = anchor.as_ref().map(|(id, _)| id.clone());
        self.pending = Some(Pending {
            change,
            keep,
            blocks,
            requested: HashSet::new(),
            shift: anchor.is_none().then_some(0),
            anchor,
        });
        find
    }

    /// The backend found the commit [`Self::change`] asked for in row `row` (`None`: gone)
    /// of graph `version`.
    pub(crate) fn anchor_found(&mut self, version: u64, row: Option<usize>) {
        if let Some(pending) = &mut self.pending
            && pending.change.version == version
            && let Some((_, before)) = &pending.anchor
        {
            pending.shift = Some(row.map_or(0, |row| row as isize - *before as isize));
        }
    }

    /// Whether a change waits for rows.
    pub(crate) fn changing(&self) -> bool {
        self.pending.is_some()
    }

    /// Takes over the waiting change once the rows `visible` (moved by the shift) are
    /// held; returns by how many rows the view should move.
    pub(crate) fn try_commit(&mut self, visible: Range<usize>) -> Option<isize> {
        let pending = self.pending.as_ref()?;
        let shift = pending.shift?;
        let range = shifted(&visible, shift, pending.change.len);
        let ready =
            blocks_of(&range).all(|block| pending_has(pending, self.blocks.get(&block), block));
        if ready { self.commit() } else { None }
    }

    /// Takes over the waiting change with what is held.
    fn commit(&mut self) -> Option<isize> {
        let pending = self.pending.take()?;
        let change = pending.change;
        let keep = pending.keep;
        let mut blocks: HashMap<usize, Block> = std::mem::take(&mut self.blocks)
            .into_iter()
            .filter_map(|(block, mut held)| {
                held.rows.truncate(keep.saturating_sub(block * BLOCK));
                (!held.rows.is_empty()).then_some((block, held))
            })
            .collect();
        let now = self.tick();
        for (block, rows) in pending.blocks {
            let longer = blocks
                .get(&block)
                .is_none_or(|held| held.rows.len() <= rows.len());
            if longer {
                blocks.insert(
                    block,
                    Block {
                        rows,
                        used: Cell::new(now),
                    },
                );
            }
        }
        self.blocks = blocks;
        self.version = change.version;
        self.len = change.len;
        self.max_lanes = change.max_lanes.max(1);
        self.complete = true;
        self.requested.clear();
        self.found.retain(|_, row| *row < keep);
        self.index.clear();
        for (block, held) in &self.blocks {
            for (ix, row) in held.rows.iter().enumerate() {
                self.index
                    .insert(row.summary.id.clone(), block * BLOCK + ix);
            }
        }
        self.evict();
        Some(pending.shift.unwrap_or(0))
    }
}

/// Whether block `block` of the waiting change is held, fetched for it or kept from the
/// current rows.
fn pending_has(pending: &Pending, current: Option<&Block>, block: usize) -> bool {
    let need = block_len(pending.change.len, block);
    if pending
        .blocks
        .get(&block)
        .is_some_and(|rows| rows.len() >= need)
    {
        return true;
    }
    let kept = pending.keep.saturating_sub(block * BLOCK).min(need);
    kept >= need && current.is_some_and(|held| held.rows.len() >= need)
}

/// `range` moved by `shift` rows, within `len`.
fn shifted(range: &Range<usize>, shift: isize, len: usize) -> Range<usize> {
    let start = range.start.saturating_add_signed(shift).min(len);
    let end = range.end.saturating_add_signed(shift).min(len).max(start);
    start..end
}

fn blocks_of(range: &Range<usize>) -> impl Iterator<Item = usize> {
    let first = range.start / BLOCK;
    let end = if range.is_empty() {
        first
    } else {
        range.end.div_ceil(BLOCK)
    };
    first..end
}

/// Rows in block `block` of a graph of `len` rows.
fn block_len(len: usize, block: usize) -> usize {
    len.saturating_sub(block * BLOCK).min(BLOCK)
}

/// `blocks` (sorted) as requests, neighbours joined.
fn fetches(version: u64, blocks: &[usize], len: usize) -> Vec<Fetch> {
    let mut out: Vec<Fetch> = Vec::new();
    for &block in blocks {
        let rows = block * BLOCK..((block + 1) * BLOCK).min(len);
        match out.last_mut() {
            Some(last) if last.rows.end == rows.start => last.rows.end = rows.end,
            _ => out.push(Fetch { version, rows }),
        }
    }
    out
}

/// `rows` from row `start`, cut into blocks; a first block that starts inside a block is
/// dropped (fetches always start at a block).
fn split(start: usize, rows: Vec<Row>) -> Vec<(usize, Vec<Row>)> {
    if !start.is_multiple_of(BLOCK) {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut rows = rows.into_iter().peekable();
    let mut block = start / BLOCK;
    while rows.peek().is_some() {
        out.push((block, rows.by_ref().take(BLOCK).collect()));
        block += 1;
    }
    out
}

/// Lanes a cell touches.
fn width(cell: &GraphRow) -> usize {
    cell.segments
        .iter()
        .flat_map(|segment| [segment.from.0, segment.to.0])
        .chain([cell.column])
        .max()
        .map_or(1, |max| max + 1)
}

/// History's rows: the windows of a graph the backend keeps, or every row of a log read
/// in full (filtered queries).
#[derive(Debug)]
pub(crate) enum ListRows {
    Log(LogRows),
    Graph(GraphRows),
}

impl Default for ListRows {
    fn default() -> Self {
        Self::Log(LogRows::new(false))
    }
}

impl ListRows {
    pub(crate) fn len(&self) -> usize {
        match self {
            Self::Log(rows) => rows.len(),
            Self::Graph(rows) => rows.len(),
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        match self {
            Self::Log(rows) => rows.is_empty(),
            Self::Graph(rows) => rows.len() == 0,
        }
    }

    /// The widest graph row, in lanes.
    pub(crate) fn max_lanes(&self) -> usize {
        match self {
            Self::Log(rows) => rows.max_lanes(),
            Self::Graph(rows) => rows.max_lanes(),
        }
    }

    /// The row of commit `id`, if it is known.
    pub(crate) fn position(&self, id: &CommitId) -> Option<usize> {
        match self {
            Self::Log(rows) => rows.position(id),
            Self::Graph(rows) => rows.position(id),
        }
    }

    /// Row `row`, if it is held.
    pub(crate) fn get(&self, row: usize) -> Option<RowRef<'_>> {
        match self {
            Self::Log(rows) => rows.get(row).map(RowRef::Log),
            Self::Graph(rows) => rows.get(row).map(RowRef::Graph),
        }
    }

    /// The row of commit `id` as a full summary, if it is held.
    pub(crate) fn summary(&self, id: &CommitId) -> Option<CommitSummary> {
        match self {
            Self::Log(rows) => rows.summary(id),
            Self::Graph(rows) => rows
                .position(id)
                .and_then(|row| rows.get(row))
                .map(|row| row.summary.clone()),
        }
    }

    /// The graph cells of `range`; `None` for rows not held.
    pub(crate) fn cells(&self, range: Range<usize>) -> Vec<Option<GraphRow>> {
        match self {
            Self::Log(rows) => {
                let len = range.len();
                let mut cells: Vec<Option<GraphRow>> =
                    rows.graph(range).into_iter().map(Some).collect();
                cells.resize(len, None);
                cells
            }
            Self::Graph(rows) => rows.cells(range),
        }
    }

    pub(crate) fn graph(&self) -> Option<&GraphRows> {
        match self {
            Self::Graph(rows) => Some(rows),
            Self::Log(_) => None,
        }
    }

    pub(crate) fn graph_mut(&mut self) -> Option<&mut GraphRows> {
        match self {
            Self::Graph(rows) => Some(rows),
            Self::Log(_) => None,
        }
    }
}

/// One held row of either kind.
#[derive(Clone, Copy)]
pub(crate) enum RowRef<'a> {
    Log(log_rows::Row<'a>),
    Graph(&'a Row),
}

impl<'a> RowRef<'a> {
    pub(crate) fn id(&self) -> CommitId {
        match self {
            Self::Log(row) => row.id(),
            Self::Graph(row) => row.summary.id.clone(),
        }
    }

    /// The first `len` hex digits of the id.
    pub(crate) fn short_id(&self, len: usize) -> String {
        match self {
            Self::Log(row) => row.short_id(len),
            Self::Graph(row) => row.summary.id.short(len).to_owned(),
        }
    }

    pub(crate) fn parents(&self) -> Vec<CommitId> {
        match self {
            Self::Log(row) => row.parents(),
            Self::Graph(row) => row.summary.parents.clone(),
        }
    }

    /// The first line of the message.
    pub(crate) fn summary(&self) -> &'a str {
        match self {
            Self::Log(row) => row.summary(),
            Self::Graph(row) => &row.summary.summary,
        }
    }

    pub(crate) fn author_name(&self) -> &'a str {
        match self {
            Self::Log(row) => &row.author().name,
            Self::Graph(row) => &row.summary.author.name,
        }
    }

    pub(crate) fn author_email(&self) -> &'a str {
        match self {
            Self::Log(row) => &row.author().email,
            Self::Graph(row) => &row.summary.author.email,
        }
    }

    /// The author with the time of the commit.
    pub(crate) fn signature(&self) -> Signature {
        match self {
            Self::Log(row) => row.signature(),
            Self::Graph(row) => row.summary.author.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    use std::process::Command;
    use std::time::{Duration, Instant};

    use tenon_backend::{Backend, LocalBackend};
    use tenon_model::{LogQuery, RepoEvent};

    /// Commit `n` as a row; `new` ones are told apart from the old ones.
    fn commit(n: usize) -> Row {
        Row {
            summary: CommitSummary {
                id: CommitId(format!("{n:040x}")),
                parents: Vec::new(),
                author: Signature {
                    name: "Ada".into(),
                    email: "ada@example.com".into(),
                    time: n as i64,
                    offset: 0,
                },
                summary: format!("commit {n}"),
            },
            cell: GraphRow {
                column: n % 3,
                color: 0,
                segments: Vec::new(),
                is_merge: false,
            },
        }
    }

    /// Rows `range` of a graph whose row `r` shows commit `ids(r)`.
    fn rows(range: Range<usize>, ids: impl Fn(usize) -> usize) -> Vec<Row> {
        range.map(|row| commit(ids(row))).collect()
    }

    fn all(len: usize) -> GraphRows {
        let mut store = GraphRows::opened(1, rows(0..BLOCK, |r| r), Some((len, 3)));
        let mut start = BLOCK;
        while start < len {
            let end = (start + BLOCK).min(len);
            store.insert(1, start, rows(start..end, |r| r));
            start = end;
        }
        store
    }

    #[test]
    fn fetches_the_blocks_around_the_view_once() {
        let mut store = GraphRows::opened(1, rows(0..BLOCK, |r| r), Some((1000, 3)));
        assert_eq!(store.len(), 1000);
        assert_eq!(store.max_lanes(), 3);
        let wanted = store.wanted(0..30);
        assert_eq!(
            wanted,
            [Fetch {
                version: 1,
                rows: BLOCK..3 * BLOCK
            }]
        );
        assert!(store.wanted(0..30).is_empty(), "asked for already");
        store.insert(1, BLOCK, rows(BLOCK..3 * BLOCK, |r| r));
        assert_eq!(
            store.get(200).map(|row| row.summary.summary.clone()),
            Some("commit 200".into())
        );
        assert_eq!(store.position(&commit(300).summary.id), Some(300));
        assert!(store.get(400).is_none());
        assert_eq!(
            store.cells(383..386).iter().filter(|c| c.is_some()).count(),
            1
        );
        // The end of the graph: the last block is short.
        let wanted = store.wanted(970..1000);
        assert_eq!(
            wanted,
            [Fetch {
                version: 1,
                rows: 5 * BLOCK..1000
            }]
        );
        store.insert(1, 5 * BLOCK, rows(5 * BLOCK..1000, |r| r));
        assert!(store.wanted(970..1000).is_empty());
        assert_eq!(
            store.get(999).map(|row| row.summary.id.clone()),
            Some(commit(999).summary.id)
        );
    }

    #[test]
    fn rows_of_other_versions_and_failed_fetches_are_asked_again() {
        let mut store = GraphRows::opened(1, rows(0..BLOCK, |r| r), Some((1000, 3)));
        let wanted = store.wanted(0..30);
        // Read after a change the list has not heard of yet.
        store.insert(2, BLOCK, rows(BLOCK..3 * BLOCK, |r| r + 7));
        assert!(store.get(BLOCK).is_none());
        assert_eq!(store.wanted(0..30), wanted);
        assert_eq!(store.failed(&wanted[0]), None);
        assert_eq!(store.wanted(0..30), wanted);
    }

    #[test]
    fn new_commits_on_top_keep_the_commit_in_view_where_it_is() {
        let mut store = all(1000);
        // Three commits on top: every row moves down by three.
        let change = Change {
            version: 2,
            len: 1003,
            max_lanes: 4,
            first_changed: 0,
        };
        let anchor = store.change(change, 500);
        assert_eq!(anchor, Some(commit(500).summary.id));
        assert!(store.changing());
        // Nothing to fetch before the backend says where the commit went.
        assert!(store.wanted(500..530).is_empty());
        assert_eq!(store.try_commit(500..530), None);
        store.anchor_found(2, Some(503));
        let wanted = store.wanted(500..530);
        assert_eq!(
            wanted,
            [Fetch {
                version: 2,
                rows: 3 * BLOCK..5 * BLOCK
            }]
        );
        // The old rows show until the new ones are back.
        assert_eq!(
            store.get(500).map(|row| row.summary.id.clone()),
            Some(commit(500).summary.id)
        );
        let moved = |r: usize| if r < 3 { 5000 + r } else { r - 3 };
        store.insert(2, 3 * BLOCK, rows(3 * BLOCK..5 * BLOCK, moved));
        assert_eq!(store.try_commit(500..530), Some(3));
        assert!(!store.changing());
        assert_eq!(store.len(), 1003);
        assert_eq!(store.max_lanes(), 4);
        assert_eq!(
            store.get(503).map(|row| row.summary.id.clone()),
            Some(commit(500).summary.id)
        );
        assert_eq!(store.position(&commit(500).summary.id), Some(503));
        // Rows of the old version are gone.
        assert!(store.get(0).is_none());
        assert_eq!(store.position(&commit(0).summary.id), None);
        store.insert(2, 0, rows(0..BLOCK, moved));
        assert_eq!(
            store.get(0).map(|row| row.summary.summary.clone()),
            Some("commit 5000".into())
        );
        assert_eq!(store.version(), 2);
    }

    #[test]
    fn rows_above_the_first_change_stay() {
        let mut store = all(1000);
        let change = Change {
            version: 2,
            len: 990,
            max_lanes: 3,
            first_changed: 600,
        };
        // The view is above the change: taken over at once.
        assert_eq!(store.change(change, 0), None);
        assert_eq!(store.try_commit(0..30), Some(0));
        assert_eq!(store.len(), 990);
        assert!(store.get(599).is_some());
        assert!(store.get(600).is_none());
        let wanted = store.wanted(590..620);
        assert_eq!(
            wanted,
            [Fetch {
                version: 2,
                rows: 4 * BLOCK..7 * BLOCK
            }]
        );
    }

    #[test]
    fn changes_while_one_waits_add_up() {
        let mut store = all(1000);
        let first = Change {
            version: 2,
            len: 1001,
            max_lanes: 3,
            first_changed: 700,
        };
        let second = Change {
            version: 3,
            len: 1002,
            max_lanes: 3,
            first_changed: 300,
        };
        assert_eq!(store.change(first, 650), None, "above the first change");
        // The view at 650 still waits for block 5 of version 2.
        assert!(store.changing());
        assert_eq!(store.change(second, 650), Some(commit(650).summary.id));
        // A late answer for the version replaced is ignored.
        store.anchor_found(2, Some(700));
        assert!(store.wanted(650..680).is_empty());
        store.anchor_found(3, Some(651));
        let wanted = store.wanted(650..680);
        assert_eq!(
            wanted,
            [Fetch {
                version: 3,
                rows: 5 * BLOCK..6 * BLOCK
            }]
        );
        store.insert(3, 5 * BLOCK, rows(5 * BLOCK..6 * BLOCK, |r| r + 1));
        assert_eq!(store.try_commit(650..680), Some(1));
        assert_eq!(store.len(), 1002);
        assert!(store.get(299).is_some());
        assert!(store.get(300).is_none(), "below the earliest change");
    }

    #[test]
    fn keeps_the_blocks_drawn_last() {
        let len = (KEPT_BLOCKS + 10) * BLOCK;
        let mut store = all(len);
        assert!(store.blocks.len() <= KEPT_BLOCKS);
        // The last blocks inserted are held; drawing an old one keeps it.
        assert!(store.get(len - 1).is_some());
        let kept = store.blocks.keys().min().copied().unwrap_or_default() * BLOCK;
        assert!(store.get(kept).is_some());
        store.insert(1, 0, rows(0..BLOCK, |r| r));
        assert!(store.get(kept).is_some());
        // The block drawn longest ago went instead.
        assert!(store.position(&commit(kept + BLOCK).summary.id).is_none());
        // A pinned commit's row stays known.
        store.pin(&commit(len - 1).summary.id);
        for block in 0..KEPT_BLOCKS {
            store.insert(
                1,
                block * BLOCK,
                rows(block * BLOCK..(block + 1) * BLOCK, |r| r),
            );
        }
        assert!(store.get(len - 1).is_none());
        assert_eq!(store.position(&commit(len - 1).summary.id), Some(len - 1));
    }

    fn git(dir: &Path, args: &[&str], time: u64) {
        let date = format!("@{time} +0000");
        let output = Command::new("git")
            .args(["-c", "user.name=Ada", "-c", "user.email=ada@example.com"])
            .args(["-c", "commit.gpgsign=false"])
            .args(args)
            .current_dir(dir)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_AUTHOR_DATE", &date)
            .env("GIT_COMMITTER_DATE", &date)
            .output()
            .expect("git runs");
        assert!(output.status.success(), "git {args:?} failed");
    }

    /// A repository with many branches open at once, merged back in turn.
    fn repo() -> tempfile::TempDir {
        let dir = tempfile::tempdir().expect("a temp dir");
        let path = dir.path();
        git(path, &["init", "-q", "-b", "main"], 0);
        let mut time = 1_700_000_000;
        let commit = |message: &str, time: &mut u64| {
            *time += 60;
            git(
                path,
                &["commit", "-q", "--allow-empty", "-m", message],
                *time,
            );
        };
        commit("root", &mut time);
        for round in 0..40 {
            git(path, &["checkout", "-q", "-b", &format!("topic{round}")], 0);
            commit(&format!("topic {round} a"), &mut time);
            git(path, &["checkout", "-q", "main"], 0);
            commit(&format!("main {round}"), &mut time);
            if round % 3 == 2 {
                for merged in round - 2..=round {
                    time += 60;
                    let topic = format!("topic{merged}");
                    let message = format!("merge {merged}");
                    git(
                        path,
                        &["merge", "-q", "--no-ff", "-m", &message, &topic],
                        time,
                    );
                }
            }
        }
        git(path, &["commit-graph", "write", "--reachable"], 0);
        dir
    }

    /// The graph the backend keeps gives exactly the rows and lanes of today's log read
    /// in full ([`LogRows`]).
    #[test]
    fn matches_todays_log_and_layout() {
        let dir = repo();
        let backend = LocalBackend::new(tenon_watch::WatchConfig::default());
        let events = backend.subscribe();
        let repo = backend
            .open_repo(dir.path().to_str().expect("a path"))
            .expect("opens")
            .id;

        let session = backend
            .log_start(repo, LogQuery::default())
            .expect("a walk");
        let chunk = backend.log_next(repo, session, 100_000).expect("a chunk");
        let mut ingest = log_rows::Ingest::new(false);
        let mut today = LogRows::new(false);
        today.extend(ingest.chunk(chunk.commits));

        let opened = backend
            .graph_open(repo, LogQuery::default(), 10, 32)
            .expect("a graph");
        let deadline = Instant::now() + Duration::from_secs(20);
        let shape = match opened.shape {
            Some(shape) => shape,
            None => loop {
                let left = deadline.saturating_duration_since(Instant::now());
                match events.recv_timeout(left).expect("the graph is built") {
                    RepoEvent::GraphChanged(change) if change.session == opened.session => {
                        break change.shape;
                    }
                    _ => {}
                }
            },
        };
        let len = today.len();
        assert_eq!(shape.len as usize, len);
        assert_eq!(shape.max_lanes as usize, today.max_lanes());
        assert!(today.max_lanes() >= 4);
        let fetched = backend
            .graph_rows(repo, opened.session, 0..len as u64)
            .expect("rows");
        let store = GraphRows::opened(
            fetched.version,
            fetched.rows.into_iter().map(Row::from_model).collect(),
            Some((len, shape.max_lanes as usize)),
        );
        let first: Vec<Row> = opened.rows.into_iter().map(Row::from_model).collect();
        assert_eq!(first.len(), 10);
        for (row, cell) in today.graph(0..len).into_iter().enumerate() {
            let held = store.get(row).cloned().expect("held");
            let want = today.get(row).expect("a row");
            assert_eq!(held.summary.id, want.id(), "row {row}");
            assert_eq!(held.summary.parents, want.parents(), "row {row}");
            assert_eq!(held.summary.summary, want.summary(), "row {row}");
            assert_eq!(held.summary.author, want.signature(), "row {row}");
            assert_eq!(held.cell, cell, "lanes of row {row}");
            if let Some(early) = first.get(row) {
                assert_eq!(early, &held, "first row {row}");
            }
        }
    }
}
