//! The first rows of the date-ordered walk, without walking the whole history first.
//!
//! [`crate::order`] replays gix's walk after counting, for every commit, its children in
//! the walk ("indegree"). Counting needs the whole history, but a commit's count is final
//! as soon as all its children are counted, and every child has a higher generation number
//! than its parent. So, like git's own incremental topological walk, this counts lazily:
//! commits are expanded highest generation first, and before a commit's count is used, every
//! commit with a higher generation that the walk reaches is expanded.
//!
//! One thing does not fit: gix puts every starting point whose count is one into its heap
//! before the first pop, and whether an old tag has a child in the walk is only known once
//! the walk gets down to it. Starting points whose count is not final yet are kept aside
//! ("uncertain"); one whose count turns out to be one goes into the heap when that is
//! known. The heap then holds what gix's holds, but possibly laid out differently, and a
//! binary heap's layout only matters when the top is tied. So while any starting point is
//! uncertain or went in late, every pop must be strictly newer than everything else in the
//! heap and than every uncertain starting point (an uncertain one as new as the top is
//! resolved first). Then gix's heap pops the same commit: by induction both heaps hold the
//! same commits apart from uncertain starting points older than the top. If the top is
//! tied, the walk starts over exactly (counting everything first, which is gix's walk
//! itself) and skips the rows it already returned, checking that they are the same.
//!
//! Only date order is walked this way; topological order uses the full walk.

use std::collections::{BinaryHeap, HashMap};

use gix::ObjectId;
use gix::commitgraph::{Graph as CommitGraph, Position};
use tenon_model::{Error, Result};

use crate::dag::{Dag, MISSING, NONE};
use crate::order::Ready;

/// Commits by node number, as the lazy walk reads them.
pub(crate) trait Commits {
    fn time(&self, node: u32) -> i64;
    /// A generation number: higher than every parent's.
    fn level(&self, node: u32) -> u64;
    /// Nodes known so far (node numbers are below this).
    fn len(&self) -> usize;
    /// The parents of `node`, the first first, reading them if needed.
    fn parents(&mut self, node: u32) -> Result<Vec<u32>>;
}

/// A lazily counted date-order walk.
pub(crate) struct Lazy<C> {
    pub(crate) src: C,
    tips: Vec<u32>,
    first_parent: bool,
    indegree: Vec<u32>,
    expanded: Vec<bool>,
    /// Reached commits not expanded yet, highest generation first.
    sweep: BinaryHeap<(u64, u32)>,
    heap: BinaryHeap<Ready>,
    /// Starting points whose count is not final yet.
    uncertain: Vec<u32>,
    /// Whether a starting point went into the heap after the first pop.
    deviated: bool,
    /// Every row returned so far.
    out: Vec<u32>,
    /// After a restart: rows of `out` still to be produced again.
    replay: usize,
    /// Whether the walk restarted counting everything.
    pub(crate) exact: bool,
}

impl<C: Commits> Lazy<C> {
    /// The walk from `tips` (in gix's order: sorted by object id, without duplicates).
    pub(crate) fn new(src: C, tips: Vec<u32>, first_parent: bool) -> Result<Self> {
        let mut walk = Self {
            src,
            tips,
            first_parent,
            indegree: Vec::new(),
            expanded: Vec::new(),
            sweep: BinaryHeap::new(),
            heap: BinaryHeap::new(),
            uncertain: Vec::new(),
            deviated: false,
            out: Vec::new(),
            replay: 0,
            exact: false,
        };
        walk.start(false)?;
        Ok(walk)
    }

    fn grow(&mut self) {
        let n = self.src.len();
        if self.indegree.len() < n {
            self.indegree.resize(n, 0);
            self.expanded.resize(n, false);
        }
    }

    fn start(&mut self, exact: bool) -> Result<()> {
        self.grow();
        self.indegree.fill(0);
        self.expanded.fill(false);
        self.sweep.clear();
        self.heap.clear();
        self.uncertain.clear();
        self.deviated = false;
        self.exact = exact;
        let mut distinct = Vec::with_capacity(self.tips.len());
        for ix in 0..self.tips.len() {
            let tip = self.tips[ix];
            if self.indegree[tip as usize] == 0 {
                self.indegree[tip as usize] = 1;
                self.sweep.push((self.src.level(tip), tip));
                distinct.push(tip);
            }
        }
        // (`uncertain` is empty here, so expanding resolves nothing behind our back.)
        if exact {
            self.expand_to(0)?;
        }
        // The starting points already certain go in first, in gix's order.
        let frontier = self.frontier();
        let mut later = Vec::new();
        for tip in distinct {
            if self.src.level(tip) >= frontier {
                if self.indegree[tip as usize] == 1 {
                    self.heap.push(Ready {
                        time: self.src.time(tip),
                        node: tip,
                    });
                }
            } else {
                later.push(tip);
            }
        }
        later.sort_by_key(|&tip| self.src.level(tip));
        self.uncertain = later;
        Ok(())
    }

    /// The highest generation among reached commits not expanded yet.
    fn frontier(&self) -> u64 {
        self.sweep.peek().map_or(0, |&(level, _)| level)
    }

    /// Expands every reached commit with a generation above `level`: afterwards the count of
    /// every commit at or above `level` is final.
    fn expand_to(&mut self, level: u64) -> Result<()> {
        while let Some(&(g, node)) = self.sweep.peek() {
            if g <= level {
                break;
            }
            self.sweep.pop();
            if self.expanded[node as usize] {
                continue;
            }
            self.expanded[node as usize] = true;
            let mut parents = self.src.parents(node)?;
            if self.first_parent {
                parents.truncate(1);
            }
            self.grow();
            for parent in parents {
                if parent == NONE {
                    return Err(Error::internal("a parent commit is missing"));
                }
                let pl = self.src.level(parent);
                if pl >= g {
                    return Err(Error::internal("inconsistent generation numbers"));
                }
                let d = &mut self.indegree[parent as usize];
                if *d == 0 {
                    *d = 2;
                    self.sweep.push((pl, parent));
                } else {
                    *d += 1;
                }
            }
        }
        // Starting points whose count became final.
        let frontier = self.frontier();
        while let Some(&tip) = self.uncertain.last() {
            if self.src.level(tip) < frontier {
                break;
            }
            self.uncertain.pop();
            if self.indegree[tip as usize] == 1 {
                self.heap.push(Ready {
                    time: self.src.time(tip),
                    node: tip,
                });
                self.deviated = true;
            }
        }
        Ok(())
    }

    /// Whether the heap's top is tied with another commit in it.
    fn tied(&self) -> bool {
        let data = self.heap.as_slice();
        let Some(top) = data.first() else {
            return false;
        };
        data.get(1..3)
            .unwrap_or(&data[1..])
            .iter()
            .any(|r| r.time == top.time)
    }

    /// The next row.
    pub(crate) fn next_row(&mut self) -> Result<Option<u32>> {
        loop {
            // An uncertain starting point as new as the top is resolved first.
            if let Some(&newest) = self.uncertain.iter().max_by_key(|&&tip| self.src.time(tip)) {
                let top = self.heap.peek().map(|r| r.time);
                if top.is_none_or(|t| self.src.time(newest) >= t) {
                    let level = self.src.level(newest);
                    self.expand_to(level)?;
                    continue;
                }
            }
            if self.heap.is_empty() {
                return Ok(None);
            }
            if (self.deviated || !self.uncertain.is_empty()) && self.tied() {
                self.replay = self.out.len();
                self.start(true)?;
                continue;
            }
            let Some(Ready { node, .. }) = self.heap.pop() else {
                return Ok(None);
            };
            self.indegree[node as usize] = 0;
            let mut parents = self.src.parents(node)?;
            if self.first_parent {
                parents.truncate(1);
            }
            for parent in parents {
                let level = self.src.level(parent);
                self.expand_to(level)?;
                let d = &mut self.indegree[parent as usize];
                *d -= 1;
                if *d == 1 {
                    self.heap.push(Ready {
                        time: self.src.time(parent),
                        node: parent,
                    });
                }
            }
            if self.replay > 0 {
                let ix = self.out.len() - self.replay;
                if self.out[ix] != node {
                    return Err(Error::internal("the lazy walk diverged after a restart"));
                }
                self.replay -= 1;
                continue;
            }
            self.out.push(node);
            return Ok(Some(node));
        }
    }

    /// Up to `rows` rows (fewer if the walk ends).
    pub(crate) fn take(&mut self, rows: usize) -> Result<Vec<u32>> {
        let mut out = Vec::with_capacity(rows.min(4096));
        while out.len() < rows {
            match self.next_row()? {
                Some(node) => out.push(node),
                None => break,
            }
        }
        Ok(out)
    }
}

/// The [`Dag`] as the lazy walk reads it.
pub(crate) struct DagCommits<'a>(pub(crate) &'a Dag);

impl Commits for DagCommits<'_> {
    fn time(&self, node: u32) -> i64 {
        self.0.time[node as usize]
    }

    fn level(&self, node: u32) -> u64 {
        self.0.key(node)
    }

    fn len(&self) -> usize {
        self.0.len()
    }

    fn parents(&mut self, node: u32) -> Result<Vec<u32>> {
        if self.0.flags[node as usize] & MISSING != 0 {
            return Err(Error::internal(format!(
                "commit {} is missing",
                self.0.oid(node)
            )));
        }
        Ok(self.0.parents(node).to_vec())
    }
}

/// Reads a commit outside the commit-graph file: its committer time and parents, or
/// `None` if the object is not a commit.
pub(crate) type ReadCommit<'a> = dyn Fn(ObjectId) -> Result<Option<(i64, Vec<ObjectId>)>> + 'a;

#[derive(Debug, Clone, Copy)]
enum Key {
    Pos(u32),
    Extra(usize),
}

/// The commit-graph file read only where the walk goes, plus the commits outside it.
pub(crate) struct FileCommits<'a> {
    graph: &'a CommitGraph,
    read: &'a ReadCommit<'a>,
    key: Vec<Key>,
    time: Vec<i64>,
    /// Corrected commit dates if `dated`, topological levels otherwise.
    level: Vec<u64>,
    dated: bool,
    parents: Vec<Option<Vec<u32>>>,
    by_pos: HashMap<u32, u32>,
    by_id: HashMap<ObjectId, u32>,
    extra: Vec<ObjectId>,
}

impl<'a> FileCommits<'a> {
    pub(crate) fn new(graph: &'a CommitGraph, read: &'a ReadCommit<'a>) -> Self {
        Self {
            graph,
            read,
            key: Vec::new(),
            time: Vec::new(),
            level: Vec::new(),
            dated: graph.corrected_commit_dates_available(),
            parents: Vec::new(),
            by_pos: HashMap::new(),
            by_id: HashMap::new(),
            extra: Vec::new(),
        }
    }

    /// The id of `node`.
    pub(crate) fn oid(&self, node: u32) -> ObjectId {
        match self.key[node as usize] {
            Key::Pos(pos) => self.graph.id_at(Position(pos)).to_owned(),
            Key::Extra(ix) => self.extra[ix],
        }
    }

    fn at_pos(&mut self, pos: u32) -> Result<u32> {
        if let Some(&node) = self.by_pos.get(&pos) {
            return Ok(node);
        }
        let commit = self.graph.commit_at(Position(pos));
        let level = if self.dated {
            commit
                .corrected_commit_date()
                .map_err(Error::internal)?
                .ok_or_else(|| Error::internal("a corrected commit date is missing"))?
        } else {
            u64::from(commit.generation())
        };
        let node = self.key.len() as u32;
        self.key.push(Key::Pos(pos));
        self.time
            .push(i64::try_from(commit.committer_timestamp()).unwrap_or(i64::MAX));
        self.level.push(level);
        self.parents.push(None);
        self.by_pos.insert(pos, node);
        Ok(node)
    }

    fn known(&self, id: &ObjectId) -> bool {
        self.graph.lookup(id).is_some() || self.by_id.contains_key(id)
    }

    /// The node of commit `id`, reading it (and its ancestors outside the file) if
    /// needed; `None` if `id` is not a commit.
    pub(crate) fn node_of(&mut self, id: ObjectId) -> Result<Option<u32>> {
        if let Some(pos) = self.graph.lookup(id) {
            return self.at_pos(pos.0).map(Some);
        }
        if let Some(&node) = self.by_id.get(&id) {
            return Ok(Some(node));
        }
        let mut pending: HashMap<ObjectId, (i64, Vec<ObjectId>)> = HashMap::new();
        let mut stack = vec![id];
        while let Some(&top) = stack.last() {
            if self.known(&top) {
                stack.pop();
                continue;
            }
            if let std::collections::hash_map::Entry::Vacant(slot) = pending.entry(top) {
                match (self.read)(top)? {
                    Some(commit) => {
                        slot.insert(commit);
                    }
                    None if top == id => return Ok(None),
                    None => {
                        return Err(Error::internal(format!("commit {top} is missing")));
                    }
                }
            }
            let (time, parents) = &pending[&top];
            if let Some(next) = parents.iter().find(|p| !self.known(p)) {
                if stack.contains(next) {
                    return Err(Error::internal(format!(
                        "commit {next} is its own ancestor"
                    )));
                }
                stack.push(*next);
                continue;
            }
            let (time, parents) = (*time, parents.clone());
            let mut nodes = Vec::with_capacity(parents.len());
            for parent in parents {
                let node = match self.graph.lookup(parent) {
                    Some(pos) => self.at_pos(pos.0)?,
                    None => self.by_id[&parent],
                };
                nodes.push(node);
            }
            let above = nodes
                .iter()
                .map(|&p| self.level[p as usize].saturating_add(1))
                .max()
                .unwrap_or(1);
            let level = if self.dated {
                above.max(time.max(0) as u64)
            } else {
                above
            };
            let node = self.key.len() as u32;
            self.key.push(Key::Extra(self.extra.len()));
            self.extra.push(top);
            self.time.push(time);
            self.level.push(level);
            self.parents.push(Some(nodes));
            self.by_id.insert(top, node);
            pending.remove(&top);
            stack.pop();
        }
        Ok(self.by_id.get(&id).copied())
    }
}

impl Commits for FileCommits<'_> {
    fn time(&self, node: u32) -> i64 {
        self.time[node as usize]
    }

    fn level(&self, node: u32) -> u64 {
        self.level[node as usize]
    }

    fn len(&self) -> usize {
        self.key.len()
    }

    fn parents(&mut self, node: u32) -> Result<Vec<u32>> {
        if let Some(parents) = &self.parents[node as usize] {
            return Ok(parents.clone());
        }
        let Key::Pos(pos) = self.key[node as usize] else {
            return Ok(Vec::new());
        };
        let positions: Vec<u32> = self
            .graph
            .commit_at(Position(pos))
            .iter_parents()
            .map(|p| p.map(|p| p.0).map_err(Error::internal))
            .collect::<Result<_>>()?;
        let nodes: Vec<u32> = positions
            .into_iter()
            .map(|p| self.at_pos(p))
            .collect::<Result<_>>()?;
        self.parents[node as usize] = Some(nodes.clone());
        Ok(nodes)
    }
}
