//! The commit DAG every query of one repository walks: each commit's committer time,
//! generation number and parents, by a node number of our own.
//!
//! Node numbers are stable for the life of a [`Dag`]: a cold build numbers the commits of
//! the commit-graph file newest first (so a date-ordered walk reads the arrays almost
//! front to back), and commits learned later (new since the file was written, or a
//! repository without one) are appended. Only facts that never change for an object id
//! are kept (parents, committer time, generation), so a [`Dag`] stays valid while refs
//! move; see [`Source`] for what does invalidate it. The ids of the commit-graph's
//! commits are not copied: a node keeps its position in the file, which stays mapped.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use gix::ObjectId;
use gix::objs::FindExt;
use tenon_model::{Error, Result};

use gix::commitgraph::{Graph as CommitGraph, Position};

use crate::cache::{Reader, Writer, decode_i64s, decode_u32s};

/// No node.
pub(crate) const NONE: u32 = u32::MAX;

/// The walk does not go past this commit: a shallow clone's boundary.
pub(crate) const SHALLOW: u8 = 1;
/// The object is not in the repository: a parent beyond a shallow boundary, or a broken
/// repository. Never shown; reaching one in a walk is an error.
pub(crate) const MISSING: u8 = 2;

/// Where the walk's commit facts come from, and so what a [`Dag`] built from them stays
/// valid for. gix reads committer times from the commit-graph file when it has the commit
/// and from the object otherwise, and ignores the file in shallow repositories and with
/// replaced objects; when any of that changes, the [`Dag`] is built again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Source {
    /// The trailing checksum of `objects/info/commit-graph`, if gix uses it.
    graph_file: Option<Vec<u8>>,
    /// The chain file of a split commit-graph, if gix uses it.
    graph_chain: Option<Vec<u8>>,
    /// Whether gix walks with a commit-graph at all.
    uses_graph: bool,
    /// The shallow boundary.
    shallow: Vec<ObjectId>,
    /// `refs/replace/*`, names and targets.
    replace: Vec<(String, ObjectId)>,
}

impl Source {
    pub(crate) fn of(repo: &gix::Repository) -> Result<(Self, Option<gix::commitgraph::Graph>)> {
        let graph = repo.commit_graph_if_enabled().map_err(Error::internal)?;
        let info = repo.objects.store_ref().path().join("info");
        let (graph_file, graph_chain) = if graph.is_some() {
            (
                trailer(&info.join("commit-graph")),
                std::fs::read(info.join("commit-graphs").join("commit-graph-chain")).ok(),
            )
        } else {
            (None, None)
        };
        let mut shallow: Vec<ObjectId> = repo
            .shallow_commits()
            .map_err(Error::internal)?
            .map(|commits| commits.iter().copied().collect())
            .unwrap_or_default();
        shallow.sort();
        let mut replace = Vec::new();
        let refs = repo.references().map_err(Error::internal)?;
        for reference in refs.prefixed("refs/replace/").map_err(Error::internal)? {
            let reference = reference.map_err(Error::internal)?;
            if let Some(id) = reference.try_id() {
                replace.push((reference.name().as_bstr().to_string(), id.detach()));
            }
        }
        replace.sort();
        Ok((
            Self {
                graph_file,
                graph_chain,
                uses_graph: graph.is_some(),
                shallow,
                replace,
            },
            graph,
        ))
    }
}

impl Source {
    /// Whether gix walks with the commit-graph file alone: it uses one, and neither a
    /// shallow boundary nor replaced objects change what it says.
    pub(crate) fn walks_file_only(&self) -> bool {
        self.uses_graph && self.shallow.is_empty() && self.replace.is_empty()
    }

    pub(crate) fn write(&self, w: &mut Writer) {
        for part in [&self.graph_file, &self.graph_chain] {
            match part {
                Some(bytes) => {
                    w.u8(1);
                    w.bytes(bytes);
                }
                None => w.u8(0),
            }
        }
        w.u8(u8::from(self.uses_graph));
        w.oids(&self.shallow);
        w.len(self.replace.len());
        for (name, id) in &self.replace {
            w.str(name);
            w.oids(std::slice::from_ref(id));
        }
    }

    pub(crate) fn read(r: &mut Reader<'_>) -> Result<Self> {
        let mut part = || -> Result<Option<Vec<u8>>> {
            Ok(match r.u8()? {
                0 => None,
                _ => Some(r.bytes()?.to_vec()),
            })
        };
        let graph_file = part()?;
        let graph_chain = part()?;
        let uses_graph = r.u8()? != 0;
        let shallow = r.oids()?;
        let count = r.len()?;
        let mut replace = Vec::new();
        for _ in 0..count {
            let name = r.str()?;
            let id = r.oids()?.into_iter().next().ok_or_else(damaged)?;
            replace.push((name, id));
        }
        Ok(Self {
            graph_file,
            graph_chain,
            uses_graph,
            shallow,
            replace,
        })
    }
}

fn damaged() -> Error {
    Error::internal("the graph cache file is damaged")
}

/// The last 20 bytes of a file (a commit-graph file's checksum), read without reading the
/// rest.
fn trailer(path: &Path) -> Option<Vec<u8>> {
    use std::io::{Read, Seek, SeekFrom};
    let mut file = std::fs::File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    file.seek(SeekFrom::Start(len.checked_sub(20)?)).ok()?;
    let mut buf = vec![0; 20];
    file.read_exact(&mut buf).ok()?;
    // The length and modification time guard against a file rewritten with equal content
    // but, say, other generation data.
    buf.extend_from_slice(&len.to_le_bytes());
    Some(buf)
}

/// The ordering key of a commit (see [`Dag::level`]).
fn key_of(dated: bool, time: i64, level: u32) -> u64 {
    if dated {
        time.max(0) as u64 + u64::from(level)
    } else {
        u64::from(level)
    }
}

/// The commits, by node number.
#[derive(Default)]
pub(crate) struct Dag {
    /// The commit-graph file the first `base` nodes come from (kept mapped).
    graph: Option<Arc<CommitGraph>>,
    /// The position in that file of each of the first `base` nodes.
    pos: Vec<u32>,
    /// The node at each position of the file.
    node_of_pos: Vec<u32>,
    /// The ids of the nodes from `base` on.
    extra: Vec<ObjectId>,
    pub(crate) time: Vec<i64>,
    /// With `dated`, how far the corrected commit date (generation number v2: the latest
    /// of the commit's time and one more than each parent's) is ahead of the time;
    /// otherwise the topological level. Either way [`Dag::key`] is higher than every walked
    /// parent's.
    pub(crate) level: Vec<u32>,
    /// Whether `level` holds corrected commit dates.
    pub(crate) dated: bool,
    /// Node `n`'s parents are `parents[parent_start[n]..parent_start[n + 1]]`, the first
    /// parent first.
    pub(crate) parent_start: Vec<u32>,
    pub(crate) parents: Vec<u32>,
    pub(crate) flags: Vec<u8>,
    /// Nodes below this number came from the commit-graph file (newest first); the others
    /// were appended, each after its parents.
    pub(crate) base: u32,
    /// Whether `level` can be trusted (the file's generation numbers were all consistent).
    pub(crate) levels_valid: bool,
    /// Appended nodes by id.
    recent: HashMap<ObjectId, u32>,
    /// Objects refs lead to that are not commits (tags of trees, say).
    pub(crate) non_commits: HashSet<ObjectId>,
    /// What shallow commits list as parents (their walked parents are none).
    shown_parents: HashMap<u32, Vec<u32>>,
    /// What the facts came from.
    pub(crate) source: Option<Source>,
    /// The shallow boundary as a set, for loading.
    shallow: Vec<ObjectId>,
    /// Where the repository's objects are, for messages.
    git_dir: PathBuf,
}

impl std::fmt::Debug for Dag {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Dag")
            .field("nodes", &self.len())
            .field("base", &self.base)
            .field("levels_valid", &self.levels_valid)
            .finish_non_exhaustive()
    }
}

impl Dag {
    /// Every commit of the repository's commit-graph file `graph` (if gix uses one; see
    /// [`Source::of`]), newest first; commits outside it are added by [`Dag::ensure`] as
    /// walks need them.
    pub(crate) fn build_from(
        repo: &gix::Repository,
        source: Source,
        graph: Option<Arc<CommitGraph>>,
    ) -> Result<Self> {
        let mut dag = Dag {
            shallow: source.shallow.clone(),
            source: Some(source),
            git_dir: repo.git_dir().to_path_buf(),
            levels_valid: true,
            dated: graph
                .as_ref()
                .is_none_or(|g| g.corrected_commit_dates_available()),
            parent_start: vec![0],
            ..Dag::default()
        };
        if let Some(graph) = graph {
            dag.load_graph(graph)?;
        }
        Ok(dag)
    }

    fn load_graph(&mut self, graph: Arc<CommitGraph>) -> Result<()> {
        let g: &CommitGraph = &graph;
        let n = g.num_commits() as usize;
        let threads = threads_for(n);
        let chunk = n.div_ceil(threads).max(1);
        let failed = AtomicBool::new(false);
        let bad_levels = AtomicBool::new(!g.generation_numbers_available());
        let dated = self.dated;

        // By position (the file's order, read front to back): times, generations and the
        // first two parents; the rest of an octopus merge's parents on the side.
        let mut pos_time = vec![0i64; n];
        let mut pos_level = vec![0u32; n];
        let mut pos_par = vec![NONE; 2 * n];
        let octopus: HashMap<u32, Vec<u32>> = std::thread::scope(|scope| {
            let handles: Vec<_> = pos_time
                .chunks_mut(chunk)
                .zip(pos_level.chunks_mut(chunk))
                .zip(pos_par.chunks_mut(2 * chunk))
                .enumerate()
                .map(|(ix, ((time, level), par))| {
                    let (failed, bad_levels) = (&failed, &bad_levels);
                    scope.spawn(move || {
                        let from = ix * chunk;
                        let mut more = Vec::new();
                        for k in 0..time.len() {
                            let pos = (from + k) as u32;
                            let commit = g.commit_at(Position(pos));
                            time[k] =
                                i64::try_from(commit.committer_timestamp()).unwrap_or(i64::MAX);
                            let ok = if dated {
                                match commit.corrected_commit_date() {
                                    Ok(Some(date)) => match u32::try_from(
                                        date.wrapping_sub(commit.committer_timestamp()),
                                    ) {
                                        Ok(ahead) if date >= commit.committer_timestamp() => {
                                            level[k] = ahead;
                                            true
                                        }
                                        _ => false,
                                    },
                                    _ => false,
                                }
                            } else {
                                level[k] = commit.generation();
                                level[k] != 0 && level[k] < GEN_INFINITY
                            };
                            if !ok {
                                bad_levels.store(true, Ordering::Relaxed);
                            }
                            let mut rest = Vec::new();
                            for (j, parent) in commit.iter_parents().enumerate() {
                                let Ok(parent) = parent else {
                                    failed.store(true, Ordering::Relaxed);
                                    break;
                                };
                                if j < 2 {
                                    par[2 * k + j] = parent.0;
                                } else {
                                    rest.push(parent.0);
                                }
                            }
                            if !rest.is_empty() {
                                more.push((pos, rest));
                            }
                        }
                        more
                    })
                })
                .collect();
            handles
                .into_iter()
                .flat_map(|h| h.join().unwrap_or_default())
                .collect()
        });
        if failed.load(Ordering::Relaxed) {
            return Err(Error::internal("the commit-graph file is damaged"));
        }

        // Node numbers: newest first; equal times by position, so the numbering is the
        // same every time the file is read.
        let pos = newest_first(&pos_time, threads);
        let mut node_of_pos = vec![0u32; n];

        // By node: times, generations and parent counts, then the parents.
        let mut time = vec![0i64; n];
        let mut level = vec![0u32; n];
        let mut count = vec![0u32; n + 1];
        let parents_of = |p: usize| {
            let first = pos_par[2 * p..2 * p + 2]
                .iter()
                .copied()
                .filter(|&q| q != NONE);
            let rest = if pos_par[2 * p + 1] != NONE {
                octopus.get(&(p as u32)).map(Vec::as_slice).unwrap_or(&[])
            } else {
                &[]
            };
            first.chain(rest.iter().copied())
        };
        std::thread::scope(|scope| {
            // The inverse of `pos`, a range of positions per thread.
            for (ix, slots) in node_of_pos.chunks_mut(chunk).enumerate() {
                let pos = &pos;
                scope.spawn(move || {
                    let from = (ix * chunk) as u32;
                    let to = from + slots.len() as u32;
                    for (node, &p) in pos.iter().enumerate() {
                        if p >= from && p < to {
                            slots[(p - from) as usize] = node as u32;
                        }
                    }
                });
            }
            for (ix, ((time, level), count)) in time
                .chunks_mut(chunk)
                .zip(level.chunks_mut(chunk))
                .zip(count[..n].chunks_mut(chunk))
                .enumerate()
            {
                let (pos, pos_time, pos_level, bad_levels) =
                    (&pos, &pos_time, &pos_level, &bad_levels);
                let parents_of = &parents_of;
                scope.spawn(move || {
                    let from = ix * chunk;
                    let mut bad = false;
                    for k in 0..time.len() {
                        let p = pos[from + k] as usize;
                        time[k] = pos_time[p];
                        level[k] = pos_level[p];
                        let mut c = 0;
                        let mine = key_of(dated, time[k], level[k]);
                        for q in parents_of(p) {
                            c += 1;
                            let q = q as usize;
                            bad |= key_of(dated, pos_time[q], pos_level[q]) >= mine;
                        }
                        count[k] = c;
                    }
                    if bad {
                        bad_levels.store(true, Ordering::Relaxed);
                    }
                });
            }
        });
        let mut at = 0u32;
        for c in &mut count {
            let d = *c;
            *c = at;
            at = at
                .checked_add(d)
                .ok_or_else(|| Error::internal("more than 4 billion parents"))?;
        }
        let parent_start = count;
        let mut parents = vec![0u32; at as usize];
        std::thread::scope(|scope| {
            let mut rest: &mut [u32] = &mut parents;
            let mut from = 0;
            while from < n {
                let to = (from + chunk).min(n);
                let len = (parent_start[to] - parent_start[from]) as usize;
                let (mine, others) = rest.split_at_mut(len);
                rest = others;
                let (pos, node_of_pos, parents_of) = (&pos, &node_of_pos, &parents_of);
                scope.spawn(move || {
                    let mut at = 0;
                    for &p in &pos[from..to] {
                        for q in parents_of(p as usize) {
                            mine[at] = node_of_pos[q as usize];
                            at += 1;
                        }
                    }
                });
                from = to;
            }
        });

        self.graph = Some(graph);
        self.pos = pos;
        self.node_of_pos = node_of_pos;
        self.time = time;
        self.level = level;
        self.parent_start = parent_start;
        self.parents = parents;
        self.flags = vec![0; n];
        self.base = len_u32(n)?;
        self.levels_valid = !bad_levels.load(Ordering::Relaxed);
        Ok(())
    }

    pub(crate) fn len(&self) -> usize {
        self.time.len()
    }

    /// A number higher than every walked parent's (if `levels_valid`): the corrected
    /// commit date or the topological level.
    pub(crate) fn key(&self, node: u32) -> u64 {
        key_of(
            self.dated,
            self.time[node as usize],
            self.level[node as usize],
        )
    }

    /// The id of `node`.
    pub(crate) fn oid(&self, node: u32) -> ObjectId {
        match (&self.graph, node < self.base) {
            (Some(graph), true) => graph.id_at(Position(self.pos[node as usize])).to_owned(),
            _ => self.extra[(node - self.base) as usize],
        }
    }

    /// The commit-graph file the nodes come from.
    pub(crate) fn graph(&self) -> Option<&CommitGraph> {
        self.graph.as_deref()
    }

    pub(crate) fn parents(&self, node: u32) -> &[u32] {
        let n = node as usize;
        &self.parents[self.parent_start[n] as usize..self.parent_start[n + 1] as usize]
    }

    /// The parents the log lists for `node`: the walked ones, or for a shallow commit the
    /// ones beyond the boundary.
    pub(crate) fn shown_parents(&self, node: u32) -> &[u32] {
        if self.flags[node as usize] & SHALLOW != 0
            && let Some(parents) = self.shown_parents.get(&node)
        {
            return parents;
        }
        self.parents(node)
    }

    /// The node of `id`, if known.
    pub(crate) fn lookup(&self, id: &gix::oid) -> Option<u32> {
        if let Some(graph) = &self.graph
            && let Some(pos) = graph.lookup(id)
        {
            return self.node_of_pos.get(pos.0 as usize).copied();
        }
        self.recent.get(id).copied()
    }

    pub(crate) fn push(
        &mut self,
        id: ObjectId,
        time: i64,
        parents: &[u32],
        flags: u8,
    ) -> Result<u32> {
        let node = len_u32(self.len())?;
        if self.parent_start.is_empty() {
            self.parent_start.push(0);
        }
        let above = parents
            .iter()
            .filter(|&&p| p != NONE)
            .map(|&p| self.key(p).saturating_add(1))
            .max()
            .unwrap_or(1);
        let level = if self.dated {
            let at = time.max(0) as u64;
            match u32::try_from(above.saturating_sub(at)) {
                Ok(ahead) => ahead,
                Err(_) => {
                    self.levels_valid = false;
                    0
                }
            }
        } else {
            match u32::try_from(above) {
                Ok(level) => level,
                Err(_) => {
                    self.levels_valid = false;
                    0
                }
            }
        };
        self.extra.push(id);
        self.time.push(time);
        self.level.push(level);
        self.flags.push(flags);
        self.parents.extend_from_slice(parents);
        self.parent_start.push(len_u32(self.parents.len())?);
        self.recent.insert(id, node);
        Ok(node)
    }

    /// The node of commit `id`, reading it (and every ancestor not known yet) from the
    /// commit-graph file or the object database if needed. `Ok(None)` if `id` is not a
    /// commit.
    pub(crate) fn ensure(&mut self, repo: &gix::Repository, id: ObjectId) -> Result<Option<u32>> {
        if let Some(node) = self.lookup(&id) {
            return Ok((self.flags[node as usize] & MISSING == 0).then_some(node));
        }
        // Is it a commit at all? (Tags may point at trees and blobs.)
        if self.graph().and_then(|g| g.lookup(id)).is_none() {
            match repo.try_find_header(id).map_err(Error::internal)? {
                Some(header) if header.kind() == gix::object::Kind::Commit => {}
                _ => return Ok(None),
            }
        }
        // Read the unknown commits depth first; a node is added once its parents are.
        let mut buf = Vec::new();
        let mut pending: HashMap<ObjectId, (i64, Vec<ObjectId>, u8)> = HashMap::new();
        let mut stack = vec![id];
        let mut shallow_parents = Vec::new();
        while let Some(&top) = stack.last() {
            if self.lookup(&top).is_some() {
                stack.pop();
                continue;
            }
            if let std::collections::hash_map::Entry::Vacant(entry) = pending.entry(top) {
                let (time, parents) = self.read(repo, top, &mut buf)?;
                let flags = if self.shallow.binary_search(&top).is_ok() {
                    SHALLOW
                } else {
                    0
                };
                entry.insert((time, parents, flags));
            }
            let (time, parents, flags) = &pending[&top];
            if *flags & SHALLOW == 0
                && let Some(next) = parents.iter().find(|p| self.lookup(p).is_none())
            {
                if stack.contains(next) {
                    return Err(Error::internal(format!(
                        "commit {next} is its own ancestor"
                    )));
                }
                stack.push(*next);
                continue;
            }
            let (time, parents, flags) = (*time, parents.clone(), *flags);
            let parent_nodes: Vec<u32> = if flags & SHALLOW != 0 {
                // Parents beyond the boundary are listed but never walked; resolved once
                // everything walkable is in.
                shallow_parents.push((top, parents));
                Vec::new()
            } else {
                parents
                    .iter()
                    .map(|p| self.lookup(p).unwrap_or(NONE))
                    .collect()
            };
            self.push(top, time, &parent_nodes, flags)?;
            pending.remove(&top);
            stack.pop();
        }
        // Shallow commits list their real parents (the log shows them), which the walk
        // never reaches: missing nodes unless the objects happen to be known.
        for (child, parents) in shallow_parents {
            let mut nodes = Vec::with_capacity(parents.len());
            for parent in parents {
                let node = match self.lookup(&parent) {
                    Some(node) => node,
                    // Present after all (another branch reaches it): a commit like any.
                    None => match self.ensure(repo, parent)? {
                        Some(node) => node,
                        None => self.push(parent, 0, &[], MISSING)?,
                    },
                };
                nodes.push(node);
            }
            if let Some(child) = self.lookup(&child) {
                self.shown_parents.insert(child, nodes);
            }
        }
        Ok(self.lookup(&id))
    }

    /// The committer time and parents of commit `id`, from the commit-graph file when it
    /// has the commit (like gix's walk) and from the object otherwise.
    fn read(
        &self,
        repo: &gix::Repository,
        id: ObjectId,
        buf: &mut Vec<u8>,
    ) -> Result<(i64, Vec<ObjectId>)> {
        if let Some(graph) = self.graph()
            && let Some(commit) = graph.commit_by_id(id)
        {
            let time = i64::try_from(commit.committer_timestamp()).unwrap_or(i64::MAX);
            let mut parents = Vec::new();
            for parent in commit.iter_parents() {
                let parent = parent.map_err(Error::internal)?;
                parents.push(graph.id_at(parent).to_owned());
            }
            return Ok((time, parents));
        }
        let missing = || {
            Error::internal(format!(
                "commit {id} is missing from {}",
                self.git_dir.display()
            ))
        };
        let iter = repo
            .objects
            .find_commit_iter(&id, buf)
            .map_err(|_| missing())?;
        let mut parents = Vec::new();
        let mut time = 0;
        for token in iter {
            use gix::objs::commit::ref_iter::Token;
            match token.map_err(Error::internal)? {
                Token::Tree { .. } | Token::Author { .. } => {}
                Token::Parent { id } => parents.push(id),
                Token::Committer { signature } => {
                    time = signature.seconds();
                    break;
                }
                _ => break,
            }
        }
        Ok((time, parents))
    }

    /// Saves the arrays. Nodes from the commit-graph file are saved as positions in it,
    /// which [`Dag::load`] only accepts with the same file (see [`Source`]).
    pub(crate) fn write(&self, w: &mut Writer) {
        match &self.source {
            Some(source) => {
                w.u8(1);
                source.write(w);
            }
            None => w.u8(0),
        }
        w.str(&self.git_dir.to_string_lossy());
        w.u32(self.base);
        w.u8(u8::from(self.levels_valid));
        w.u8(u8::from(self.dated));
        w.u32s(&self.pos);
        w.oids(&self.extra);
        w.i64s(&self.time);
        w.u32s(&self.level);
        w.u32s(&self.parent_start);
        w.u32s(&self.parents);
        w.bytes(&self.flags);
        let mut shown: Vec<(&u32, &Vec<u32>)> = self.shown_parents.iter().collect();
        shown.sort();
        w.len(shown.len());
        for (node, parents) in shown {
            w.u32(*node);
            w.u32s(parents);
        }
        let mut non_commits: Vec<ObjectId> = self.non_commits.iter().copied().collect();
        non_commits.sort();
        w.oids(&non_commits);
    }

    /// Reads what [`Dag::write`] saved, checking that every number is in range; `graph` is
    /// the commit-graph file the saved positions refer to.
    pub(crate) fn load(r: &mut Reader<'_>, graph: Option<Arc<CommitGraph>>) -> Result<Self> {
        let source = match r.u8()? {
            0 => None,
            _ => Some(Source::read(r)?),
        };
        let git_dir = PathBuf::from(r.str()?);
        let base = r.u32()?;
        let levels_valid = r.u8()? != 0;
        let dated = r.u8()? != 0;
        // The large arrays are decoded side by side.
        let raw_pos = r.array(4)?;
        let extra = r.oids()?;
        let raw_time = r.array(8)?;
        let raw_level = r.array(4)?;
        let raw_start = r.array(4)?;
        let raw_parents = r.array(4)?;
        let flags = r.bytes()?.to_vec();
        let (pos, time, level, parent_start, parents) = std::thread::scope(|scope| {
            let time = scope.spawn(|| decode_i64s(raw_time));
            let level = scope.spawn(|| decode_u32s(raw_level));
            let start = scope.spawn(|| decode_u32s(raw_start));
            let parents = scope.spawn(|| decode_u32s(raw_parents));
            let pos = decode_u32s(raw_pos);
            (pos, time.join(), level.join(), start.join(), parents.join())
        });
        let failed = |_| Error::internal("reading the graph cache panicked");
        let time = time.map_err(failed)?;
        let level = level.map_err(failed)?;
        let parent_start = parent_start.map_err(failed)?;
        let parents = parents.map_err(failed)?;
        let n = time.len();
        let in_range = |v: u32| (v as usize) < n || v == NONE;
        let graph_len = graph.as_ref().map_or(0, |g| g.num_commits() as usize);
        let consistent = base as usize == pos.len()
            && pos.len() == graph_len
            && pos.len() + extra.len() == n
            && level.len() == n
            && flags.len() == n
            && parent_start.len() == n + 1
            && parent_start.first() == Some(&0)
            && parent_start.windows(2).all(|w| w[0] <= w[1])
            && parent_start.last().map(|&l| l as usize) == Some(parents.len())
            && parents.iter().all(|&p| in_range(p));
        if !consistent {
            return Err(damaged());
        }
        let mut node_of_pos = vec![NONE; pos.len()];
        for (node, &p) in pos.iter().enumerate() {
            match node_of_pos.get_mut(p as usize) {
                Some(slot) if *slot == NONE => *slot = node as u32,
                _ => return Err(damaged()),
            }
        }
        let count = r.len()?;
        let mut shown_parents = HashMap::new();
        for _ in 0..count {
            let node = r.u32()?;
            let parents = r.u32s()?;
            if (node as usize) >= n || !parents.iter().all(|&p| (p as usize) < n) {
                return Err(damaged());
            }
            shown_parents.insert(node, parents);
        }
        let non_commits = r.oids()?.into_iter().collect();
        let shallow = source
            .as_ref()
            .map(|s| s.shallow.clone())
            .unwrap_or_default();
        let recent = extra
            .iter()
            .enumerate()
            .map(|(ix, id)| (*id, base + ix as u32))
            .collect();
        Ok(Self {
            graph,
            pos,
            node_of_pos,
            extra,
            time,
            level,
            parent_start,
            parents,
            flags,
            base,
            levels_valid,
            dated,
            recent,
            non_commits,
            shown_parents,
            source,
            shallow,
            git_dir,
        })
    }

    /// Bytes held (the mapped commit-graph file not counted).
    pub(crate) fn heap_bytes(&self) -> usize {
        self.extra.capacity() * std::mem::size_of::<ObjectId>()
            + self.time.capacity() * 8
            + (self.pos.capacity()
                + self.node_of_pos.capacity()
                + self.level.capacity()
                + self.parent_start.capacity()
                + self.parents.capacity())
                * 4
            + self.flags.capacity()
            + self.recent.capacity() * (std::mem::size_of::<ObjectId>() + 4 + 8)
    }
}

/// Generation numbers at or above this are "infinity" (not computed) in commit-graph files.
const GEN_INFINITY: u32 = 0x3FFF_FFFF;

/// Every position, newest first, equal times by position.
///
/// A sample sort on `(distance from the newest time, position)` packed into a `u64`: a
/// sample picks a key range for each thread, every thread gathers and sorts the keys in
/// its range, and the ranges, in order, are the result.
fn newest_first(times: &[i64], threads: usize) -> Vec<u32> {
    let n = times.len();
    let Some(&max) = times.iter().max() else {
        return Vec::new();
    };
    let key = |p: usize| -> Option<u64> {
        let distance = u32::try_from(max.abs_diff(times[p])).ok()?;
        Some(u64::from(distance) << 32 | p as u64)
    };
    if threads <= 1 || times.iter().any(|&t| max.abs_diff(t) > u64::from(u32::MAX)) {
        let mut by_time: Vec<u32> = (0..n as u32).collect();
        by_time.sort_by(|&a, &b| times[b as usize].cmp(&times[a as usize]));
        return by_time;
    }
    // Splitters from every 64th key.
    let mut sample: Vec<u64> = (0..n).step_by(64).filter_map(key).collect();
    sample.sort_unstable();
    let mut bounds: Vec<u64> = (1..threads)
        .map(|j| sample[j * sample.len() / threads])
        .collect();
    bounds.insert(0, 0);
    bounds.push(u64::MAX);
    let parts: Vec<Vec<u32>> = std::thread::scope(|scope| {
        let handles: Vec<_> = bounds
            .windows(2)
            .map(|w| {
                let (lo, hi) = (w[0], w[1]);
                let key = &key;
                scope.spawn(move || {
                    let mut mine: Vec<u64> = (0..n)
                        .filter_map(key)
                        .filter(|&k| k >= lo && k < hi)
                        .collect();
                    mine.sort_unstable();
                    mine.into_iter().map(|k| k as u32).collect::<Vec<u32>>()
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().unwrap_or_default())
            .collect()
    });
    let mut out = Vec::with_capacity(n);
    for part in parts {
        out.extend_from_slice(&part);
    }
    out
}

/// Threads for a pass over `n` commits.
pub(crate) fn threads_for(n: usize) -> usize {
    if n < 100_000 {
        1
    } else {
        std::thread::available_parallelism()
            .map_or(1, |t| t.get())
            .clamp(1, 16)
    }
}

pub(crate) fn len_u32(len: usize) -> Result<u32> {
    u32::try_from(len)
        .ok()
        .filter(|&n| n != NONE)
        .ok_or_else(|| Error::internal("more than 4 billion commits"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_parallel_sort_equals_a_plain_one() {
        let mut x: u64 = 11;
        let mut next = move || {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x
        };
        for round in 0..60 {
            let n = (next() % 5000) as usize;
            let spread = [3, 1000, 1 << 40][round % 3];
            let times: Vec<i64> = (0..n).map(|_| (next() % spread) as i64 - 500).collect();
            let mut expected: Vec<u32> = (0..n as u32).collect();
            expected.sort_by(|&a, &b| times[b as usize].cmp(&times[a as usize]));
            for threads in [1, 2, 5, 16] {
                assert_eq!(newest_first(&times, threads), expected, "round {round}");
            }
        }
    }
}
