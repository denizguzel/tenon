//! The order of the rows: exactly the order of gix's topological walk (`Sorting::DateOrder`
//! or `Sorting::TopoOrder`), which today's log uses.
//!
//! gix's walk keeps, for every commit, one plus the number of its children in the walk
//! (its "indegree"); a commit is ready once that drops to one, that is when all its
//! children have been shown. Date order keeps the ready commits in a binary heap keyed by
//! committer time alone, so among equal times the heap's own layout decides; topological
//! order keeps them on a stack, the tips sorted by time first. Both are replayed here
//! operation by operation, with the same heap, on node numbers instead of object ids:
//! that gives the same order, ties included. (git breaks such ties by insertion order, so
//! `git log --date-order` can differ from gix and from this where committer times are
//! equal; on the Linux kernel there are about 1,250 such pops.)
//!
//! gix finds the indegrees lazily, down to the lowest generation number among the tips;
//! the result is the full count, which is what is computed here in one pass.

use std::cmp::Ordering;
use std::collections::BinaryHeap;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering as AtomicOrdering};

use tenon_model::{Error, LogOrder, Result};

use crate::dag::{Dag, MISSING, NONE, threads_for};

/// A ready commit in the date-order heap, ordered by time alone like gix's queue.
pub(crate) struct Ready {
    pub(crate) time: i64,
    pub(crate) node: u32,
}

impl PartialEq for Ready {
    fn eq(&self, other: &Self) -> bool {
        self.time == other.time
    }
}
impl Eq for Ready {}
impl PartialOrd for Ready {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for Ready {
    fn cmp(&self, other: &Self) -> Ordering {
        self.time.cmp(&other.time)
    }
}

/// The queue of ready commits.
enum Queue {
    Date(BinaryHeap<Ready>),
    Topo(Vec<(i64, u32)>),
}

impl Queue {
    fn push(&mut self, time: i64, node: u32) {
        match self {
            Queue::Date(heap) => heap.push(Ready { time, node }),
            Queue::Topo(stack) => stack.push((time, node)),
        }
    }

    fn pop(&mut self) -> Option<u32> {
        match self {
            Queue::Date(heap) => heap.pop().map(|ready| ready.node),
            Queue::Topo(stack) => stack.pop().map(|(_, node)| node),
        }
    }
}

/// The parents the walk follows from `node`.
fn walked(dag: &Dag, node: u32, first_parent: bool) -> &[u32] {
    let parents = dag.parents(node);
    if first_parent && parents.len() > 1 {
        &parents[..1]
    } else {
        parents
    }
}

/// One plus the number of children in the walk of every commit the walk reaches, zero for
/// the others.
///
/// Node numbers mostly run from children to parents, so this sweeps the nodes in that
/// order and expands every reached one when the sweep gets there, which reads the arrays
/// front to back; a parent the sweep has already passed (clock skew) is expanded at once,
/// with everything it reaches that the sweep has passed.
fn indegrees(dag: &Dag, tips: &[u32], first_parent: bool) -> Result<Vec<u32>> {
    let threads = threads_for(dag.len());
    if threads > 1
        && let Some(indegree) = counted(dag, tips, first_parent, threads)
    {
        return Ok(indegree);
    }
    swept(dag, tips, first_parent)
}

/// [`indegrees`] for large graphs: every commit's children are counted in parallel, then
/// the commits no starting point reaches are taken out, from the childless ones that are
/// not starting points down (the children of an unreached commit are all unreached, so
/// these are exactly the unreached ones). `None` if some commit is missing or lacks a
/// parent, where only [`swept`] tells whether the walk gets there.
fn counted(dag: &Dag, tips: &[u32], first_parent: bool, threads: usize) -> Option<Vec<u32>> {
    let n = dag.len();
    let children: Vec<AtomicU32> = (0..n).map(|_| AtomicU32::new(0)).collect();
    let usable = AtomicBool::new(true);
    let chunk = n.div_ceil(threads).max(1);
    std::thread::scope(|scope| {
        for from in (0..n).step_by(chunk) {
            let (children, usable) = (&children, &usable);
            scope.spawn(move || {
                for node in from..(from + chunk).min(n) {
                    if dag.flags[node] & MISSING != 0 {
                        usable.store(false, AtomicOrdering::Relaxed);
                        return;
                    }
                    for &parent in walked(dag, node as u32, first_parent) {
                        match children.get(parent as usize) {
                            Some(count) => {
                                count.fetch_add(1, AtomicOrdering::Relaxed);
                            }
                            None => {
                                usable.store(false, AtomicOrdering::Relaxed);
                                return;
                            }
                        }
                    }
                }
            });
        }
    });
    if !usable.load(AtomicOrdering::Relaxed) {
        return None;
    }
    let mut indegree: Vec<u32> = children.into_iter().map(AtomicU32::into_inner).collect();
    let mut tip = vec![false; n];
    for &t in tips {
        tip[t as usize] = true;
    }
    const UNREACHED: u32 = u32::MAX;
    let mut unreached: Vec<u32> = (0..n as u32)
        .filter(|&node| indegree[node as usize] == 0 && !tip[node as usize])
        .collect();
    while let Some(node) = unreached.pop() {
        indegree[node as usize] = UNREACHED;
        for &parent in walked(dag, node, first_parent) {
            let d = &mut indegree[parent as usize];
            *d -= 1;
            if *d == 0 && !tip[parent as usize] {
                unreached.push(parent);
            }
        }
    }
    for d in &mut indegree {
        *d = if *d == UNREACHED { 0 } else { *d + 1 };
    }
    Some(indegree)
}

/// [`indegrees`] by sweeping from the starting points.
fn swept(dag: &Dag, tips: &[u32], first_parent: bool) -> Result<Vec<u32>> {
    let n = dag.len() as u32;
    let base = dag.base.min(n);
    // The sweep's order: the appended nodes newest first (they were appended parents
    // first), then the commit-graph's nodes (numbered newest first).
    let seq = |node: u32| -> u32 {
        if node >= base {
            n - 1 - node
        } else {
            (n - base) + node
        }
    };
    let mut indegree = vec![0u32; n as usize];
    let mut expanded = vec![false; n as usize];
    for &tip in tips {
        indegree[tip as usize] = 1;
    }
    let mut late: Vec<u32> = Vec::new();
    let expand =
        |node: u32, sweep: u32, indegree: &mut Vec<u32>, late: &mut Vec<u32>| -> Result<()> {
            if dag.flags[node as usize] & MISSING != 0 {
                return Err(Error::internal(format!(
                    "commit {} is missing",
                    dag.oid(node)
                )));
            }
            for &parent in walked(dag, node, first_parent) {
                if parent == NONE {
                    return Err(Error::internal("a parent commit is missing"));
                }
                let d = &mut indegree[parent as usize];
                if *d == 0 {
                    *d = 2;
                    if seq(parent) <= sweep {
                        late.push(parent);
                    }
                } else {
                    *d += 1;
                }
            }
            Ok(())
        };
    for node in (base..n).rev().chain(0..base) {
        if indegree[node as usize] == 0 || expanded[node as usize] {
            continue;
        }
        let at = seq(node);
        expanded[node as usize] = true;
        expand(node, at, &mut indegree, &mut late)?;
        while let Some(back) = late.pop() {
            if !expanded[back as usize] {
                expanded[back as usize] = true;
                expand(back, at, &mut indegree, &mut late)?;
            }
        }
    }
    Ok(indegree)
}

/// A walk: its rows, and which commits have a child in it.
#[derive(Debug, Default)]
pub(crate) struct Walk {
    pub(crate) rows: Vec<u32>,
    /// Bit `n`: node `n` is the walked parent of a commit in the walk.
    pub(crate) has_child: Vec<u64>,
}

/// Bit `node` of `bits`.
pub(crate) fn bit(bits: &[u64], node: u32) -> bool {
    bits.get(node as usize / 64)
        .is_some_and(|word| word & (1 << (node % 64)) != 0)
}

/// Rows per chunk [`order_with`] hands on.
pub(crate) const CHUNK: usize = 16 * 1024;

/// Every commit reachable from `tips` (in gix's tip order: sorted by object id, without
/// duplicates), in the walk's order, handing the first `first` rows (unless 0), then every [`CHUNK`] rows (and
/// the last few) to `emit` as soon as they are known, so that the layout can run beside
/// the walk.
pub(crate) fn order_with(
    dag: &Dag,
    tips: &[u32],
    sort: LogOrder,
    first_parent: bool,
    first: usize,
    emit: &mut dyn FnMut(&[u32]),
) -> Result<Walk> {
    let mut indegree = indegrees(dag, tips, first_parent)?;
    let mut has_child = vec![0u64; dag.len().div_ceil(64)];
    let mut count = 0;
    for (node, &d) in indegree.iter().enumerate() {
        if d != 0 {
            count += 1;
            if d > 1 {
                has_child[node / 64] |= 1 << (node % 64);
            }
        }
    }

    let mut queue = match sort {
        LogOrder::Date => Queue::Date(BinaryHeap::new()),
        LogOrder::Topological => Queue::Topo(Vec::new()),
    };
    for &tip in tips {
        if indegree[tip as usize] == 1 {
            queue.push(dag.time[tip as usize], tip);
        }
    }
    if let Queue::Topo(stack) = &mut queue {
        stack.sort_by_key(|entry| entry.0);
    }
    let mut out = Vec::with_capacity(count);
    let mut sent = 0;
    while let Some(node) = queue.pop() {
        out.push(node);
        if out.len() - sent == CHUNK || (sent == 0 && out.len() == first) {
            emit(&out[sent..]);
            sent = out.len();
        }
        indegree[node as usize] = 0;
        for &parent in walked(dag, node, first_parent) {
            let d = &mut indegree[parent as usize];
            *d -= 1;
            if *d == 1 {
                queue.push(dag.time[parent as usize], parent);
            }
        }
    }
    if sent < out.len() {
        emit(&out[sent..]);
    }
    Ok(Walk {
        rows: out,
        has_child,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use gix::ObjectId;

    #[test]
    fn counting_children_in_parallel_equals_the_sweep() {
        let mut x: u64 = 5;
        let mut next = move || {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x
        };
        for round in 0..200 {
            let n = 1 + (next() % 300) as usize;
            let mut dag = Dag::default();
            for i in 0..n {
                let mut parents = Vec::new();
                if i > 0 {
                    for _ in 0..[0, 1, 1, 1, 2, 3][(next() % 6) as usize] {
                        let parent = (next() % i as u64) as u32;
                        if !parents.contains(&parent) {
                            parents.push(parent);
                        }
                    }
                }
                let mut id = [0u8; 20];
                id[..8].copy_from_slice(&(i as u64).to_be_bytes());
                let time = (next() % 50) as i64;
                dag.push(ObjectId::from(id), time, &parents, 0).unwrap();
            }
            let mut tips: Vec<u32> = (0..1 + next() % 5)
                .map(|_| (next() % n as u64) as u32)
                .collect();
            tips.sort_unstable();
            tips.dedup();
            for first_parent in [false, true] {
                let expected = swept(&dag, &tips, first_parent).unwrap();
                for threads in [1, 3, 8] {
                    assert_eq!(
                        counted(&dag, &tips, first_parent, threads),
                        Some(expected.clone()),
                        "round {round}"
                    );
                }
            }
        }
    }
}
