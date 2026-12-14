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

use crate::graph::{Anchor, GraphLayout, GraphRow, Segment};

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

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    fn git(dir: &std::path::Path, args: &[&str]) -> String {
        let output = Command::new("git")
            .args(args)
            .current_dir(dir)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_AUTHOR_NAME", "Ada")
            .env("GIT_AUTHOR_EMAIL", "ada@example.com")
            .env("GIT_COMMITTER_NAME", "Ada")
            .env("GIT_COMMITTER_EMAIL", "ada@example.com")
            .output()
            .expect("git runs");
        assert!(output.status.success(), "git {args:?} failed");
        String::from_utf8_lossy(&output.stdout).into_owned()
    }

    /// The log of `dir` as `git log --date-order` lists it, like the backend's.
    fn summaries(dir: &std::path::Path) -> Vec<CommitSummary> {
        git(
            dir,
            &[
                "log",
                "--all",
                "--date-order",
                "--format=%H%x00%P%x00%an%x00%ae%x00%at%x00%s",
            ],
        )
        .lines()
        .map(|line| {
            let fields: Vec<&str> = line.split('\0').collect();
            CommitSummary {
                id: CommitId(fields[0].to_owned()),
                parents: fields[1]
                    .split_whitespace()
                    .map(|p| CommitId(p.to_owned()))
                    .collect(),
                author: Signature {
                    name: fields[2].to_owned(),
                    email: fields[3].to_owned(),
                    time: fields[4].parse().expect("a time"),
                    offset: 3600,
                },
                summary: fields[5].to_owned(),
            }
        })
        .collect()
    }

    /// A repository with a few branches merged back, by two authors.
    fn repo() -> tempfile::TempDir {
        let dir = tempfile::tempdir().expect("a temp dir");
        let path = dir.path();
        git(path, &["init", "-q", "-b", "main"]);
        let mut time = 1_700_000_000;
        let mut commit = |message: &str, author: &str| {
            time += 60;
            let date = format!("{time} +0100");
            let output = Command::new("git")
                .args(["commit", "-q", "--allow-empty", "-m", message])
                .current_dir(path)
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .env("GIT_AUTHOR_NAME", author)
                .env("GIT_AUTHOR_EMAIL", format!("{author}@example.com"))
                .env("GIT_COMMITTER_NAME", author)
                .env("GIT_COMMITTER_EMAIL", format!("{author}@example.com"))
                .env("GIT_AUTHOR_DATE", &date)
                .env("GIT_COMMITTER_DATE", &date)
                .status()
                .expect("git runs");
            assert!(output.success());
        };
        commit("root", "ada");
        for round in 0..6 {
            git(path, &["checkout", "-q", "-b", &format!("topic{round}")]);
            commit(&format!("topic {round} a"), "bob");
            commit(&format!("topic {round} b"), "ada");
            git(path, &["checkout", "-q", "main"]);
            commit(&format!("main {round}"), "ada");
            if round % 2 == 0 {
                let output = Command::new("git")
                    .args(["merge", "-q", "--no-ff", "-m"])
                    .arg(format!("merge {round}"))
                    .arg(format!("topic{round}"))
                    .current_dir(path)
                    .env("GIT_CONFIG_NOSYSTEM", "1")
                    .env("GIT_AUTHOR_NAME", "ada")
                    .env("GIT_AUTHOR_EMAIL", "ada@example.com")
                    .env("GIT_COMMITTER_NAME", "ada")
                    .env("GIT_COMMITTER_EMAIL", "ada@example.com")
                    .status()
                    .expect("git runs");
                assert!(output.success());
            }
        }
        dir
    }

    fn load(commits: &[CommitSummary], chunk: usize, flat: bool) -> LogRows {
        let mut ingest = Ingest::new(flat);
        let mut rows = LogRows::new(flat);
        for part in commits.chunks(chunk) {
            rows.extend(ingest.chunk(part.to_vec()));
        }
        rows
    }

    #[test]
    fn rows_give_back_what_went_in() {
        let dir = repo();
        let commits = summaries(dir.path());
        assert!(commits.len() > 20);
        let rows = load(&commits, 7, false);
        assert_eq!(rows.len(), commits.len());
        for (ix, commit) in commits.iter().enumerate() {
            let row = rows.get(ix).expect("loaded");
            assert_eq!(&row.to_summary(), commit);
            assert_eq!(row.short_id(7), commit.id.short(7));
            assert_eq!(rows.position(&commit.id), Some(ix));
        }
        assert_eq!(rows.authors().len(), 2, "authors are kept once each");
        assert!(rows.get(commits.len()).is_none());
        assert_eq!(rows.position(&CommitId("0".repeat(40))), None);
        assert_eq!(rows.position(&CommitId("abc".into())), None);
    }

    #[test]
    fn graph_from_checkpoints_matches_one_pass() {
        let dir = repo();
        let commits = summaries(dir.path());
        // Many copies of the same log make stretches longer than a checkpoint.
        let mut layout = GraphLayout::<CommitId>::new(PALETTE);
        let expected: Vec<GraphRow> = commits
            .iter()
            .map(|c| layout.push(&c.id, &c.parents))
            .collect();
        for chunk in [1, 5, 300] {
            let rows = load(&commits, chunk, false);
            assert_eq!(rows.graph(0..rows.len()), expected, "chunks of {chunk}");
            assert_eq!(rows.graph(3..9), expected[3..9]);
            assert_eq!(
                rows.max_lanes(),
                expected.iter().map(GraphRow::width).max().unwrap_or(1)
            );
        }
    }

    #[test]
    fn long_logs_lay_out_from_the_copy_before_the_window() {
        // A synthetic log of two interleaved lines, longer than several checkpoints.
        let id = |n: usize| CommitId(format!("{n:040x}"));
        let count = CHECKPOINT * 3 + 17;
        let commits: Vec<CommitSummary> = (0..count)
            .map(|n| CommitSummary {
                id: id(n),
                parents: if n + 2 < count {
                    vec![id(n + 2)]
                } else {
                    vec![]
                },
                author: Signature {
                    name: format!("a{}", n % 3),
                    email: format!("a{}@example.com", n % 3),
                    time: n as i64,
                    offset: 0,
                },
                summary: format!("commit {n}"),
            })
            .collect();
        let mut layout = GraphLayout::<CommitId>::new(PALETTE);
        let expected: Vec<GraphRow> = commits
            .iter()
            .map(|c| layout.push(&c.id, &c.parents))
            .collect();
        let rows = load(&commits, 1000, false);
        let window = CHECKPOINT * 2 - 5..CHECKPOINT * 2 + 40;
        assert_eq!(rows.graph(window.clone()), expected[window]);
        assert_eq!(rows.graph(count - 3..count + 10), expected[count - 3..]);
        assert_eq!(rows.authors().len(), 3);
        assert!(rows.heap_size() > 0);
    }

    #[test]
    fn matches_are_one_line() {
        let dir = repo();
        let commits = summaries(dir.path());
        let rows = load(&commits, 4, true);
        let graph = rows.graph(0..rows.len());
        assert!(graph.iter().all(|row| row.column == 0 && row.width() == 1));
        assert_eq!(graph[0].segments.len(), 1, "nothing above the first row");
        assert_eq!(graph[1].segments.len(), 2);
        assert_eq!(graph.last().map(|row| row.segments.len()), Some(1));
    }

    /// Streams the Linux kernel's log (or `TENON_BIG_REPO`) through the store and prints
    /// the time and the size: `cargo test -p tenon --release log_rows -- --ignored
    /// --nocapture`.
    #[test]
    #[ignore = "needs a large repository"]
    fn big_repository() {
        let path = std::env::var("TENON_BIG_REPO")
            .unwrap_or_else(|_| "/home/deniz/development/.ref/linux".into());
        let start = std::time::Instant::now();
        let commits = summaries(std::path::Path::new(&path));
        let read = start.elapsed();
        let start = std::time::Instant::now();
        let mut ingest = Ingest::new(false);
        let mut rows = LogRows::new(false);
        rows.reserve_total(commits.len());
        let mut chunks = commits.chunks(20_000);
        let mut slowest_extend = std::time::Duration::ZERO;
        let mut most_lanes = 0;
        for part in chunks.by_ref() {
            let chunk = ingest.chunk(part.to_vec());
            most_lanes = most_lanes.max(ingest.graph.lanes());
            let extend = std::time::Instant::now();
            rows.extend(chunk);
            slowest_extend = slowest_extend.max(extend.elapsed());
        }
        let ingested = start.elapsed();
        let start = std::time::Instant::now();
        let window = rows.len() / 2..rows.len() / 2 + 60;
        let graph = rows.graph(window);
        let laid_out = start.elapsed();
        println!(
            "ids {} MB, fixed {} MB, parents {} MB, text {} MB, index {} MB, checkpoints {} MB",
            rows.ids.capacity() / 1_000_000,
            rows.fixed.capacity() * std::mem::size_of::<Fixed>() / 1_000_000,
            rows.parents.capacity() / 1_000_000,
            rows.text.capacity() / 1_000_000,
            rows.index.capacity() * 13 / 1_000_000,
            rows.checkpoints
                .iter()
                .map(|c| c.lanes() * 28)
                .sum::<usize>()
                / 1_000_000,
        );
        println!(
            "{} rows: git {read:?}, ingest {ingested:?} (slowest extend {slowest_extend:?}), \
             {} MB, max lanes {}, open lanes at most {most_lanes}, {} checkpoints, \
             window graph {laid_out:?} ({} rows)",
            rows.len(),
            rows.heap_size() / 1_000_000,
            rows.max_lanes(),
            rows.checkpoints.len(),
            graph.len(),
        );
    }
}
