//! The rows of History's commit list, kept compact so a history of millions of commits
//! (the Linux kernel has 1.5 million) fits in a few hundred megabytes and stays quick to
//! append to while it streams in.
//!
//! A row is a binary id, an offset into one arena of parent ids, one into one arena of
//! subjects, an interned author and the author's time. The graph's lines are not kept per
//! row: [`Ingest`] lays the rows out as they arrive and keeps a copy of the layout's state
//! every [`CHECKPOINT`] rows, and [`LogRows::graph`] lays out the rows on screen again from
//! the copy before them.
//!
//! The work is split in two so the window's thread does little: [`Ingest::chunk`] turns a
//! chunk of [`CommitSummary`]s into a [`Chunk`] (anywhere, typically on a background
//! thread), and [`LogRows::extend`] only appends it.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;

use tenon_model::{CommitId, CommitSummary, Signature};

use super::graph::{Anchor, GraphLayout, GraphRow, Segment};

/// Rows between two copies of the graph layout's state. A copy holds every open lane
/// (up to 700 on the Linux kernel), and laying out the rows in view starts from the copy
/// before them, so this trades memory against the work per screen.
pub(crate) const CHECKPOINT: usize = 512;
/// Lanes the list can draw: its graph column is at most 12rem, 14 lanes; lines between
/// lanes further right are left out.
const DRAWN_LANES: usize = 32;
/// Lane colors; the history view's palette has this many.
pub(crate) const PALETTE: usize = 8;
/// How many laid-out stretches of [`CHECKPOINT`] rows [`LogRows::graph`] keeps.
const CACHED_BLOCKS: usize = 6;

/// What the graph knows a commit by: the first 20 bytes of its id (all of a SHA-1 id).
type Key = [u8; 20];

/// An author as the rows share it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Author {
    pub(crate) name: String,
    pub(crate) email: String,
}

/// The fixed-size part of a row.
#[derive(Debug, Clone, Copy)]
struct Fixed {
    time: i64,
    offset: i32,
    author: u32,
    /// Where the row's subject ends in [`LogRows::text`] (it starts where the previous
    /// row's ends).
    summary_end: u32,
    /// Where the row's parents end in [`LogRows::parents`], in bytes.
    parents_end: u32,
}

/// A chunk of rows ready to append; see [`Ingest::chunk`].
#[derive(Debug, Default)]
pub(crate) struct Chunk {
    id_len: usize,
    ids: Vec<u8>,
    /// Offsets relative to this chunk.
    fixed: Vec<Fixed>,
    parents: Vec<u8>,
    text: String,
    /// Authors first seen in this chunk, in the order of their numbers.
    new_authors: Vec<Author>,
    /// Layout states before rows `k * CHECKPOINT` that fall into this chunk.
    checkpoints: Vec<GraphLayout<Key>>,
    /// The widest row so far, in lanes.
    max_lanes: usize,
}

impl Chunk {
    pub(crate) fn len(&self) -> usize {
        self.fixed.len()
    }
}

/// Turns arriving commits into [`Chunk`]s: interns authors and lays out the graph. Keep
/// one per log, feed it every chunk in order and append the results to one [`LogRows`].
#[derive(Debug)]
pub(crate) struct Ingest {
    /// A list of matches (a search or a filter): the graph is one line through the rows,
    /// not the commits' own parents.
    flat: bool,
    id_len: usize,
    rows: usize,
    /// Author numbers by email, then name.
    authors: HashMap<String, Vec<(String, u32)>>,
    author_count: u32,
    graph: GraphLayout<Key>,
    max_lanes: usize,
    parents: Vec<Key>,
}

impl Ingest {
    pub(crate) fn new(flat: bool) -> Self {
        Self {
            flat,
            id_len: 0,
            rows: 0,
            authors: HashMap::new(),
            author_count: 0,
            graph: GraphLayout::new(PALETTE),
            max_lanes: 1,
            parents: Vec::new(),
        }
    }

    /// The next commits of the log, as rows to append.
    pub(crate) fn chunk(&mut self, commits: Vec<CommitSummary>) -> Chunk {
        if self.id_len == 0
            && let Some(first) = commits.first()
        {
            self.id_len = first.id.0.len() / 2;
        }
        let id_len = self.id_len;
        let mut chunk = Chunk {
            id_len,
            ids: Vec::with_capacity(commits.len() * id_len),
            fixed: Vec::with_capacity(commits.len()),
            ..Chunk::default()
        };
        for commit in commits {
            if self.rows.is_multiple_of(CHECKPOINT) {
                chunk.checkpoints.push(self.graph.clone());
            }
            let start = chunk.ids.len();
            push_hex(&mut chunk.ids, &commit.id.0, id_len);
            let id = key(&chunk.ids[start..]);
            self.parents.clear();
            for parent in &commit.parents {
                let start = chunk.parents.len();
                push_hex(&mut chunk.parents, &parent.0, id_len);
                self.parents.push(key(&chunk.parents[start..]));
            }
            if !self.flat {
                let width = self.graph.advance(&id, &self.parents);
                self.max_lanes = self.max_lanes.max(width);
            }
            let author = self.author(commit.author.name, commit.author.email, &mut chunk);
            chunk.text.push_str(&commit.summary);
            chunk.fixed.push(Fixed {
                time: commit.author.time,
                offset: commit.author.offset,
                author,
                summary_end: offset_u32(chunk.text.len()),
                parents_end: offset_u32(chunk.parents.len()),
            });
            self.rows += 1;
        }
        chunk.max_lanes = self.max_lanes;
        chunk
    }

    fn author(&mut self, name: String, email: String, chunk: &mut Chunk) -> u32 {
        if let Some(known) = self.authors.get(&email)
            && let Some((_, number)) = known.iter().find(|(known, _)| *known == name)
        {
            return *number;
        }
        let number = self.author_count;
        self.author_count += 1;
        chunk.new_authors.push(Author {
            name: name.clone(),
            email: email.clone(),
        });
        self.authors.entry(email).or_default().push((name, number));
        number
    }
}

/// A laid-out stretch of rows: its first row, how many, and their cells.
type LaidOut = (usize, usize, Rc<[GraphRow]>);

/// The loaded rows of the commit list.
#[derive(Debug, Default)]
pub(crate) struct LogRows {
    flat: bool,
    id_len: usize,
    ids: Vec<u8>,
    fixed: Vec<Fixed>,
    parents: Vec<u8>,
    text: String,
    authors: Vec<Author>,
    /// Row numbers by the first eight bytes of their ids; rows whose eight bytes another
    /// row has already are in `collisions`.
    index: HashMap<u64, u32>,
    collisions: Vec<u32>,
    checkpoints: Vec<GraphLayout<Key>>,
    max_lanes: usize,
    /// Laid-out stretches of rows: (first row, rows laid out, the rows).
    graph_cache: RefCell<Vec<LaidOut>>,
}

impl LogRows {
    /// No rows yet; `flat` as for [`Ingest::new`], which must be the same.
    pub(crate) fn new(flat: bool) -> Self {
        Self {
            flat,
            max_lanes: 1,
            ..Self::default()
        }
    }

    pub(crate) fn len(&self) -> usize {
        self.fixed.len()
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.fixed.is_empty()
    }

    /// The widest graph row so far, in lanes.
    pub(crate) fn max_lanes(&self) -> usize {
        self.max_lanes
    }

    /// Makes room for `rows` rows in all, so a long log does not move its arrays around
    /// as often while it streams in.
    pub(crate) fn reserve_total(&mut self, rows: usize) {
        let more = rows.saturating_sub(self.len());
        self.fixed.reserve(more);
        self.ids.reserve(more * self.id_len.max(20));
        self.index.reserve(more);
    }

    /// Appends the rows of `chunk`, the next one of the same [`Ingest`].
    pub(crate) fn extend(&mut self, chunk: Chunk) {
        if chunk.fixed.is_empty() {
            return;
        }
        if self.id_len == 0 {
            self.id_len = chunk.id_len;
        }
        let base = self.len();
        let text_base = offset_u32(self.text.len());
        let parents_base = offset_u32(self.parents.len());
        self.ids.extend_from_slice(&chunk.ids);
        self.parents.extend_from_slice(&chunk.parents);
        self.text.push_str(&chunk.text);
        self.fixed.extend(chunk.fixed.iter().map(|fixed| Fixed {
            summary_end: fixed.summary_end + text_base,
            parents_end: fixed.parents_end + parents_base,
            ..*fixed
        }));
        self.authors.extend(chunk.new_authors);
        self.checkpoints.extend(chunk.checkpoints);
        self.max_lanes = self.max_lanes.max(chunk.max_lanes);
        for row in base..self.len() {
            let short = short_key(self.id_bytes(row));
            let row = offset_u32(row);
            if let Some(&known) = self.index.get(&short) {
                if known != row {
                    self.collisions.push(row);
                }
            } else {
                self.index.insert(short, row);
            }
        }
        // The last stretch laid out may have grown, and a flat row draws a line down to
        // the next row once there is one.
        self.graph_cache
            .borrow_mut()
            .retain(|(start, rows, _)| start + rows < base);
    }

    fn id_bytes(&self, row: usize) -> &[u8] {
        &self.ids[row * self.id_len..(row + 1) * self.id_len]
    }

    /// The row of commit `id`, if it is loaded.
    pub(crate) fn position(&self, id: &CommitId) -> Option<usize> {
        if self.id_len == 0 || id.0.len() != self.id_len * 2 {
            return None;
        }
        let mut bytes = Vec::with_capacity(self.id_len);
        push_hex(&mut bytes, &id.0, self.id_len);
        let found = |row: u32| self.id_bytes(row as usize) == bytes.as_slice();
        if let Some(&row) = self.index.get(&short_key(&bytes))
            && found(row)
        {
            return Some(row as usize);
        }
        self.collisions
            .iter()
            .copied()
            .find(|&row| found(row))
            .map(|row| row as usize)
    }

    /// Row `row`, if it is loaded.
    pub(crate) fn get(&self, row: usize) -> Option<Row<'_>> {
        (row < self.len()).then_some(Row { rows: self, row })
    }

    /// The row of commit `id` as a full summary, if it is loaded.
    pub(crate) fn summary(&self, id: &CommitId) -> Option<CommitSummary> {
        self.position(id)
            .and_then(|row| self.get(row))
            .map(|row| row.to_summary())
    }

    /// The authors seen so far; [`Row::author_number`] indexes it.
    #[cfg_attr(
        not(test),
        allow(dead_code, reason = "for tallies over the loaded rows")
    )]
    pub(crate) fn authors(&self) -> &[Author] {
        &self.authors
    }

    /// The graph cells of `range`, laid out again from the copy of the layout before it.
    pub(crate) fn graph(&self, range: Range<usize>) -> Vec<GraphRow> {
        let range = range.start.min(self.len())..range.end.min(self.len());
        let mut out = Vec::with_capacity(range.len());
        let mut row = range.start;
        while row < range.end {
            let block = self.block(row / CHECKPOINT * CHECKPOINT);
            let (start, rows) = (block.0, &block.1);
            let end = (start + rows.len()).min(range.end);
            out.extend_from_slice(&rows[row - start..end - start]);
            if end <= row {
                break;
            }
            row = end;
        }
        out
    }

    /// The laid-out rows from `start` (a multiple of [`CHECKPOINT`]) to the end of its
    /// stretch or of the loaded rows.
    fn block(&self, start: usize) -> (usize, Rc<[GraphRow]>) {
        let end = (start + CHECKPOINT).min(self.len());
        let mut cache = self.graph_cache.borrow_mut();
        if let Some(found) = cache
            .iter()
            .position(|(s, n, _)| *s == start && s + n == end)
        {
            let entry = cache.remove(found);
            let rows = Rc::clone(&entry.2);
            cache.push(entry);
            return (start, rows);
        }
        let rows: Rc<[GraphRow]> = if self.flat {
            (start..end).map(|row| self.flat_row(row)).collect()
        } else {
            let mut layout = self
                .checkpoints
                .get(start / CHECKPOINT)
                .cloned()
                .unwrap_or_else(|| GraphLayout::new(PALETTE));
            let mut parents = Vec::new();
            (start..end)
                .map(|row| {
                    parents.clear();
                    let bytes = self.parent_bytes(row);
                    parents.extend(bytes.chunks_exact(self.id_len).map(key));
                    layout.push_drawn(&key(self.id_bytes(row)), &parents, DRAWN_LANES)
                })
                .collect()
        };
        cache.retain(|(s, _, _)| *s != start);
        if cache.len() >= CACHED_BLOCKS {
            cache.remove(0);
        }
        cache.push((start, end - start, Rc::clone(&rows)));
        (start, rows)
    }

    /// A row of a list of matches: one line through the rows, in the first color.
    fn flat_row(&self, row: usize) -> GraphRow {
        let mut segments = Vec::new();
        if row > 0 {
            segments.push(Segment {
                from: (0, Anchor::Top),
                to: (0, Anchor::Center),
                color: 0,
            });
        }
        if row + 1 < self.len() {
            segments.push(Segment {
                from: (0, Anchor::Center),
                to: (0, Anchor::Bottom),
                color: 0,
            });
        }
        GraphRow {
            column: 0,
            color: 0,
            segments,
            is_merge: false,
        }
    }

    fn parent_bytes(&self, row: usize) -> &[u8] {
        let start = match row {
            0 => 0,
            _ => self.fixed[row - 1].parents_end as usize,
        };
        &self.parents[start..self.fixed[row].parents_end as usize]
    }

    /// About how many bytes the rows take, for logs and tests.
    pub(crate) fn heap_size(&self) -> usize {
        let checkpoints: usize = self
            .checkpoints
            .iter()
            .map(|layout| layout.lanes() * std::mem::size_of::<Option<(Key, u32)>>() + 32)
            .sum();
        self.ids.capacity()
            + self.fixed.capacity() * std::mem::size_of::<Fixed>()
            + self.parents.capacity()
            + self.text.capacity()
            + self.index.capacity() * (std::mem::size_of::<(u64, u32)>() + 1)
            + self
                .authors
                .iter()
                .map(|a| a.name.len() + a.email.len() + 48)
                .sum::<usize>()
            + checkpoints
    }
}

/// One loaded row.
#[derive(Clone, Copy)]
pub(crate) struct Row<'a> {
    rows: &'a LogRows,
    row: usize,
}

impl<'a> Row<'a> {
    pub(crate) fn id(&self) -> CommitId {
        CommitId(hex(self.rows.id_bytes(self.row)))
    }

    /// The first `len` hex digits of the id.
    pub(crate) fn short_id(&self, len: usize) -> String {
        let bytes = self.rows.id_bytes(self.row);
        let mut text = hex(&bytes[..len.div_ceil(2).min(bytes.len())]);
        text.truncate(len);
        text
    }

    pub(crate) fn parents(&self) -> Vec<CommitId> {
        self.rows
            .parent_bytes(self.row)
            .chunks_exact(self.rows.id_len.max(1))
            .map(|bytes| CommitId(hex(bytes)))
            .collect()
    }

    /// The first line of the message.
    pub(crate) fn summary(&self) -> &'a str {
        let fixed = &self.rows.fixed;
        let start = match self.row {
            0 => 0,
            row => fixed[row - 1].summary_end as usize,
        };
        &self.rows.text[start..fixed[self.row].summary_end as usize]
    }

    /// The author's number in [`LogRows::authors`].
    #[cfg_attr(
        not(test),
        allow(dead_code, reason = "for tallies over the loaded rows")
    )]
    pub(crate) fn author_number(&self) -> usize {
        self.rows.fixed[self.row].author as usize
    }

    pub(crate) fn author(&self) -> &'a Author {
        &self.rows.authors[self.author_number()]
    }

    /// The author with the time of the commit.
    pub(crate) fn signature(&self) -> Signature {
        let fixed = &self.rows.fixed[self.row];
        let author = self.author();
        Signature {
            name: author.name.clone(),
            email: author.email.clone(),
            time: fixed.time,
            offset: fixed.offset,
        }
    }

    pub(crate) fn to_summary(self) -> CommitSummary {
        CommitSummary {
            id: self.id(),
            parents: self.parents(),
            author: self.signature(),
            summary: self.summary().to_owned(),
        }
    }
}

/// Appends the bytes of hex id `text`, `len` of them (zeros for what is not hex).
fn push_hex(out: &mut Vec<u8>, text: &str, len: usize) {
    let digit = |c: u8| match c {
        b'0'..=b'9' => c - b'0',
        b'a'..=b'f' => c - b'a' + 10,
        b'A'..=b'F' => c - b'A' + 10,
        _ => 0,
    };
    let text = text.as_bytes();
    out.extend((0..len).map(|ix| {
        let high = text.get(ix * 2).copied().map_or(0, digit);
        let low = text.get(ix * 2 + 1).copied().map_or(0, digit);
        high << 4 | low
    }));
}

fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        text.push(DIGITS[usize::from(byte >> 4)] as char);
        text.push(DIGITS[usize::from(byte & 15)] as char);
    }
    text
}

fn key(bytes: &[u8]) -> Key {
    let mut key = [0; 20];
    let len = bytes.len().min(20);
    key[..len].copy_from_slice(&bytes[..len]);
    key
}

fn short_key(bytes: &[u8]) -> u64 {
    let mut short = [0; 8];
    let len = bytes.len().min(8);
    short[..len].copy_from_slice(&bytes[..len]);
    u64::from_le_bytes(short)
}

/// An offset into one of the arenas; they stay below 4 GiB (a 1.5 million commit history
/// takes about 100 MB of subjects).
fn offset_u32(offset: usize) -> u32 {
    u32::try_from(offset).unwrap_or(u32::MAX)
}

// ---- Added for the benchmark; everything above is the app's file without its tests. ----

impl LogRows {
    /// Every line of `range`, not only the ones the list draws ([`DRAWN_LANES`]): laid out
    /// again from the copy of the layout before `range.start`, like [`LogRows::graph`]
    /// but without the limit on lanes, so two layouts can be compared in full.
    pub(crate) fn graph_full(&self, range: Range<usize>) -> Vec<GraphRow> {
        let range = range.start.min(self.len())..range.end.min(self.len());
        if self.flat {
            return range.map(|row| self.flat_row(row)).collect();
        }
        if range.is_empty() || self.id_len == 0 {
            return Vec::new();
        }
        let from = range.start / CHECKPOINT * CHECKPOINT;
        let mut layout = self
            .checkpoints
            .get(from / CHECKPOINT)
            .cloned()
            .unwrap_or_else(|| GraphLayout::new(PALETTE));
        let mut out = Vec::with_capacity(range.len());
        let mut parents = Vec::new();
        for row in from..range.end {
            parents.clear();
            parents.extend(self.parent_bytes(row).chunks_exact(self.id_len).map(key));
            let id = key(self.id_bytes(row));
            if row < range.start {
                layout.advance(&id, &parents);
            } else {
                out.push(layout.push_drawn(&id, &parents, usize::MAX));
            }
        }
        out
    }
}
