//! History's commit graph without filters: every commit the log shows, in the log's
//! order, with its lane layout, built once and then kept up to date as refs move.
//!
//! [`Graph::open`] reads the repository's commit-graph file into compact arrays (a
//! [`dag::Dag`] of node numbers instead of object ids), walks it in exactly the order of
//! today's log (`tenon-git`'s `log_walk`, see [`order`]) and lays every row out with
//! today's lane rules at a constant cost per row ([`layout`]), keeping a copy of the lane
//! state every few hundred rows. [`Graph::rows`] then lays out any window of rows from the
//! copy before it, and [`Graph::summaries`] reads subjects and authors only for the rows
//! asked for. [`Graph::update`] re-reads the refs, reads only the commits it does not
//! know, walks again (tens of milliseconds even for 1.5 million commits) and lays out
//! again only from the first changed row until the lane state matches the old one.
//!
//! The result is always what a build from scratch gives; see [`Graph::update`] for why.
//! Filtered logs (path, search, authors, dates, file types) are not handled here: they
//! read every commit's contents anyway and keep today's path.

mod cache;
mod dag;
mod layout;
mod lazy;
mod order;
mod quick;
mod refs;

use std::collections::HashSet;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use gix::ObjectId;
use gix::bstr::ByteSlice;
use gix::commitgraph::Graph as CommitGraph;
use tenon_model::{CommitId, CommitSummary, Error, LogOrder, LogQuery, Result, Signature};

pub use layout::{Anchor, GraphRow, Segment};

use dag::{Dag, NONE};
use layout::Checkpoints;

/// What the graph shows: [`LogQuery`] without paging and filters.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GraphQuery {
    pub order: LogOrder,
    /// Full ref names to start from instead of every branch, tag and `HEAD`.
    pub only: Vec<String>,
    /// Full ref names left out of the starting points.
    pub hidden: Vec<String>,
    /// Follow only first parents; rows list only their first parent.
    pub first_parent: bool,
    /// Also start from every commit the reflogs of `HEAD` and the branches name.
    pub reflog: bool,
}

impl GraphQuery {
    /// The graph part of `query`; an error if it filters (path, search, authors, dates,
    /// file types), which this crate does not do. Paging is ignored.
    pub fn from_log_query(query: &LogQuery) -> Result<Self> {
        let filtered = query.path.as_deref().is_some_and(|p| !p.is_empty())
            || query.search.as_deref().is_some_and(|s| !s.is_empty())
            || !query.authors.is_empty()
            || query.since.is_some()
            || query.until.is_some()
            || !query.file_types.is_empty();
        if filtered {
            return Err(Error::internal(
                "the commit graph engine does not filter; use the log walk",
            ));
        }
        Ok(Self {
            order: query.order,
            only: query.only.clone(),
            hidden: query.hidden.clone(),
            first_parent: query.first_parent,
            reflog: query.reflog,
        })
    }
}

/// How the layout is kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Options {
    /// Lane colors, 1 to 256.
    pub palette: u32,
    /// Rows between two copies of the lane state: laying out a window starts at the copy
    /// before it, so this bounds the work per window (about 20 ns per row).
    pub checkpoint_every: u32,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            palette: 8,
            checkpoint_every: 512,
        }
    }
}

/// How many rows [`Graph::save`] keeps for [`Graph::cached_first_screen`].
pub const FIRST_SCREEN_ROWS: usize = 256;

/// A row as the list shows it: the commit and its graph cell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScreenRow {
    pub summary: CommitSummary,
    pub graph: GraphRow,
}

/// What [`Graph::update`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Update {
    /// Whether any row changed.
    pub changed: bool,
    /// Whether everything was built again from the repository (its commit-graph file,
    /// shallow boundary or replaced objects changed).
    pub rebuilt: bool,
    /// Rows before and after.
    pub old_len: usize,
    pub new_len: usize,
    /// The first row that differs from before (the old and new rows above it are the
    /// same commits with the same layout); `new_len` if none.
    pub first_changed: usize,
    /// Commits read that the graph did not know.
    pub new_commits: usize,
    /// Rows laid out again.
    pub relaid_rows: usize,
}

/// Where the last [`Graph::open`] or [`Graph::update`] spent its time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Timings {
    /// Reading the commit-graph file into the commit arrays (open and rebuilds only).
    pub dag: Duration,
    /// Reading the refs and the commits the arrays lacked.
    pub refs: Duration,
    /// The walk (row order) and the row index.
    pub walk: Duration,
    /// The lane layout.
    pub layout: Duration,
    /// The first screen of an update, before the full walk.
    pub screen: Duration,
}

/// The commit graph of one repository for one [`GraphQuery`].
#[derive(Debug)]
pub struct Graph {
    path: PathBuf,
    repo: gix::Repository,
    query: GraphQuery,
    options: Options,
    dag: Dag,
    tips: Vec<ObjectId>,
    /// The rows, by node.
    order: Vec<u32>,
    /// Each node's row; [`NONE`] for nodes the log does not show.
    row_of: Vec<u32>,
    /// Bit `n`: node `n` has a child in the walk.
    has_child: Vec<u64>,
    saved: Checkpoints,
    timings: Timings,
}

impl Graph {
    /// Builds the graph of the repository at `path` (a working tree or a git directory).
    ///
    /// Reads the commit-graph file into the commit arrays on other threads while this one
    /// reads the refs (and sets up gix's object store), then walks and lays out side by side.
    pub fn open(path: &Path, query: GraphQuery, options: Options) -> Result<Self> {
        Self::open_inner(path, query, options, 0, 0, None::<fn(Vec<ScreenRow>)>).map(|(g, _)| g)
    }

    /// [`Graph::open`], handing the first `rows` rows (with the lines of the first `drawn`
    /// columns) to `on_screen` as soon as they are known: on the Linux kernel a few
    /// milliseconds after the start, while the whole graph takes about a hundred. The rows
    /// are exactly the opened graph's first rows; see [`Graph::first_screen`].
    pub fn open_streaming(
        path: &Path,
        query: GraphQuery,
        options: Options,
        rows: usize,
        drawn: u32,
        on_screen: impl FnOnce(Vec<ScreenRow>),
    ) -> Result<Self> {
        let (graph, unused) = Self::open_inner(path, query, options, rows, drawn, Some(on_screen))?;
        if let Some(on_screen) = unused {
            on_screen(graph.screen(rows, drawn)?);
        }
        Ok(graph)
    }

    /// [`Graph::open`]; with `on_screen`, also computes the first screen lazily while the
    /// commit arrays are built and hands it over, or returns `on_screen` if it could not.
    fn open_inner<F: FnOnce(Vec<ScreenRow>)>(
        path: &Path,
        query: GraphQuery,
        options: Options,
        rows: usize,
        drawn: u32,
        mut on_screen: Option<F>,
    ) -> Result<(Self, Option<F>)> {
        let mut timings = Timings::default();
        let clock = Instant::now();
        let repo = open_repo(path)?;
        let (source, graph) = dag::Source::of(&repo)?;
        let graph = graph.map(Arc::new);
        let lazy_possible = lazy_possible(&query, &source, graph.as_deref());
        let (dag, tips) = std::thread::scope(|scope| {
            let dag_repo = repo.clone();
            let dag_graph = graph.clone();
            let dag = scope.spawn(move || Dag::build_from(&dag_repo, source, dag_graph));
            let objects = quick::Quick::open(repo.objects.store_ref().path());
            let empty = HashSet::new();
            let known = refs::Known {
                dag: None,
                graph: graph.as_deref(),
                previous: &[],
                non_commits: &empty,
            };
            let found = refs::tips(&repo, known, &query, Some(&objects));
            if let Ok((tips, _)) = &found {
                if lazy_possible
                    && let Some(graph) = graph.as_deref()
                    && on_screen.is_some()
                    && let Ok(Some(screen)) =
                        lazy_screen(&repo, &objects, graph, tips, &query, options, rows, drawn)
                    && let Some(on_screen) = on_screen.take()
                {
                    on_screen(screen);
                }
                // Set up the object store for what comes next (commits outside the file,
                // subjects) while the arrays are still being built.
                if let Some(tip) = tips.first() {
                    let _ = repo.try_find_header(*tip);
                }
            }
            let dag = dag
                .join()
                .unwrap_or_else(|_| Err(Error::internal("reading the commit-graph file panicked")));
            (dag, found)
        });
        let mut dag = dag?;
        let (tips, non_commits) = tips?;
        dag.non_commits.extend(non_commits);
        timings.dag = clock.elapsed();
        let clock = Instant::now();
        let tip_nodes = ensure_all(&repo, &mut dag, &tips)?;
        timings.refs = clock.elapsed();
        let clock = Instant::now();
        let (walk, saved) = walk_and_lay_out(&dag, &tip_nodes, &query, options)?;
        let order = walk.rows;
        let has_child = walk.has_child;
        let mut row_of = vec![NONE; dag.len()];
        for (row, &node) in order.iter().enumerate() {
            row_of[node as usize] = row as u32;
        }
        timings.walk = clock.elapsed();
        let graph = Self {
            path: path.to_path_buf(),
            repo,
            query,
            options,
            dag,
            tips,
            order,
            row_of,
            has_child,
            saved,
            timings,
        };
        Ok((graph, on_screen))
    }

    /// The first `rows` rows of the graph [`Graph::open`] would build, computed without
    /// building it: the refs, then the date-ordered walk counted lazily ([`lazy`]) over the
    /// commit-graph file, read only where the walk goes, and the subjects read without
    /// setting up gix's object store ([`quick`]). `None` when that is not possible: no
    /// commit-graph file (or one gix ignores), topological order, unusable generation
    /// numbers.
    pub fn first_screen(
        path: &Path,
        query: &GraphQuery,
        options: Options,
        rows: usize,
        drawn: u32,
    ) -> Result<Option<Vec<ScreenRow>>> {
        cold_walk(path, query, |repo, objects, graph, tips| {
            lazy_screen(repo, objects, graph, tips, query, options, rows, drawn)
        })
    }

    /// For checks: the ids of the first `rows` rows as [`Graph::first_screen`] walks them,
    /// and whether the lazy walk had to start over counting everything.
    #[doc(hidden)]
    pub fn first_ids(
        path: &Path,
        query: &GraphQuery,
        rows: usize,
    ) -> Result<Option<(Vec<ObjectId>, bool)>> {
        cold_walk(path, query, |repo, objects, graph, tips| {
            lazy_walk(
                repo,
                objects,
                graph,
                tips,
                query,
                rows,
                |commits, nodes, exact| {
                    Ok((nodes.iter().map(|&n| commits.oid(n)).collect(), exact))
                },
            )
        })
    }

    /// For checks: whether the lazily counted walk over this graph's commit arrays gives
    /// exactly its rows, every one (and whether it had to start over).
    #[doc(hidden)]
    pub fn check_lazy(&self) -> Result<(bool, bool)> {
        if !self.dag.levels_valid || self.query.order != LogOrder::Date {
            return Ok((true, false));
        }
        let tips: Vec<u32> = self
            .tips
            .iter()
            .filter_map(|id| self.dag.lookup(id))
            .collect();
        let mut walk = lazy::Lazy::new(lazy::DagCommits(&self.dag), tips, self.query.first_parent)?;
        let rows = walk.take(usize::MAX)?;
        Ok((rows == self.order, walk.exact))
    }

    /// The first `rows` rows as the list shows them.
    pub fn screen(&self, rows: usize, drawn: u32) -> Result<Vec<ScreenRow>> {
        let rows = rows.min(self.len());
        let summaries = self.summaries(0..rows)?;
        let cells = self.rows(0..rows, drawn);
        Ok(summaries
            .into_iter()
            .zip(cells)
            .map(|(summary, graph)| ScreenRow { summary, graph })
            .collect())
    }

    /// Opens the graph from `cache_file` (written by [`Graph::save`]) if it is usable, and
    /// brings it up to date with [`Graph::update`]; builds it from the repository
    /// otherwise. Returns whether the file was used. Either way the result equals
    /// [`Graph::open`].
    pub fn open_cached(
        path: &Path,
        query: GraphQuery,
        options: Options,
        cache_file: &Path,
    ) -> Result<(Self, bool)> {
        let clock = Instant::now();
        let repo = open_repo(path)?;
        let (source, graph) = dag::Source::of(&repo)?;
        let graph = graph.map(Arc::new);
        let loaded = cache::load(cache_file, |r| {
            let saved_query = read_query(r)?;
            let palette = r.u32()?;
            let every = r.u32()?;
            let dag = Dag::load(r, graph)?;
            let tips = r.oids()?;
            let order = r.u32s()?;
            let has_child = r.u64s()?;
            let n = dag.len();
            if order.iter().any(|&node| node as usize >= n) || has_child.len() != n.div_ceil(64) {
                return Err(Error::internal("the graph cache file is damaged"));
            }
            let saved = Checkpoints::read(r, order.len(), n, palette.clamp(1, 256))?;
            Ok((
                saved_query,
                palette,
                every,
                dag,
                tips,
                order,
                has_child,
                saved,
            ))
        });
        let Some((saved_query, palette, every, dag, tips, order, has_child, saved)) = loaded else {
            return Ok((Self::open(path, query, options)?, false));
        };
        let same = saved_query == query
            && palette == options.palette
            && every == options.checkpoint_every
            && dag.source.as_ref() == Some(&source);
        if !same {
            return Ok((Self::open(path, query, options)?, false));
        }
        let mut row_of = vec![NONE; dag.len()];
        for (row, &node) in order.iter().enumerate() {
            row_of[node as usize] = row as u32;
        }
        let loaded_in = clock.elapsed();
        let mut graph = Self {
            path: path.to_path_buf(),
            repo,
            query,
            options,
            dag,
            tips,
            order,
            row_of,
            has_child,
            saved,
            timings: Timings::default(),
        };
        graph.update()?;
        graph.timings.dag = loaded_in;
        Ok((graph, true))
    }

    /// The first `rows` rows (at most [`FIRST_SCREEN_ROWS`]) as [`Graph::save`] left them
    /// in `cache_file`, if the repository still shows exactly those: its commit facts come
    /// from the same place and every ref still leads to the same commits. Reads a small
    /// file and the refs, no object: a few milliseconds on the Linux kernel, for showing
    /// the list at once while [`Graph::open_cached`] loads the rest.
    pub fn cached_first_screen(
        path: &Path,
        query: &GraphQuery,
        options: Options,
        cache_file: &Path,
        rows: usize,
    ) -> Result<Option<Vec<ScreenRow>>> {
        let loaded = cache::load(&head_file(cache_file), |r| {
            let saved_query = read_query(r)?;
            let palette = r.u32()?;
            let every = r.u32()?;
            let source = dag::Source::read(r)?;
            let tips = r.oids()?;
            let non_commits = r.oids()?;
            let count = r.len()?;
            let mut screen = Vec::new();
            for _ in 0..count {
                screen.push(read_screen_row(r)?);
            }
            Ok((
                saved_query,
                palette,
                every,
                source,
                tips,
                non_commits,
                screen,
            ))
        });
        let Some((saved_query, palette, every, source, tips, non_commits, mut screen)) = loaded
        else {
            return Ok(None);
        };
        if saved_query != *query || palette != options.palette || every != options.checkpoint_every
        {
            return Ok(None);
        }
        let repo = open_repo(path)?;
        if dag::Source::of(&repo)?.0 != source
            || !refs::unchanged(&repo, query, &tips, &non_commits)?
        {
            return Ok(None);
        }
        screen.truncate(rows);
        Ok(Some(screen))
    }

    /// Saves the graph to `cache_file` for [`Graph::open_cached`] (written to a temporary
    /// file first, then renamed over it), and its first rows next to it for
    /// [`Graph::cached_first_screen`].
    pub fn save(&self, cache_file: &Path) -> Result<()> {
        let rows = FIRST_SCREEN_ROWS.min(self.len());
        let summaries = self.summaries(0..rows)?;
        let cells = self.rows(0..rows, u32::MAX);
        let mut non_commits: Vec<ObjectId> = self.dag.non_commits.iter().copied().collect();
        non_commits.sort();
        if let Some(source) = &self.dag.source {
            cache::save(&head_file(cache_file), |w| {
                write_query(w, &self.query);
                w.u32(self.options.palette);
                w.u32(self.options.checkpoint_every);
                source.write(w);
                w.oids(&self.tips);
                w.oids(&non_commits);
                w.len(rows);
                for (summary, cell) in summaries.iter().zip(&cells) {
                    write_screen_row(w, summary, cell);
                }
            })?;
        }
        cache::save(cache_file, |w| {
            write_query(w, &self.query);
            w.u32(self.options.palette);
            w.u32(self.options.checkpoint_every);
            self.dag.write(w);
            w.oids(&self.tips);
            w.u32s(&self.order);
            w.u64s(&self.has_child);
            self.saved.write(w);
        })
    }

    /// Where the last open or update spent its time.
    pub fn timings(&self) -> Timings {
        self.timings
    }

    /// Brings the graph up to date with the repository: re-reads every ref (nothing is
    /// assumed about what changed), reads the commits it does not know yet, walks again
    /// and lays out again from the first changed row.
    ///
    /// The result equals [`Graph::open`] on the repository as it is now:
    /// - the [`Dag`] only holds what never changes for an object id (parents, committer
    ///   time), and is built again whenever where gix reads those from changes (the
    ///   commit-graph file is rewritten, the shallow boundary moves, objects are replaced);
    /// - the walk is always done in full (it is not incremental: gix's order among equal
    ///   committer times depends on the whole history of its heap, so no shortcut can
    ///   promise the same order), on arrays that are mostly in walk order, about 40 ms for
    ///   the Linux kernel's 1.5 million commits;
    /// - the layout is a deterministic machine fed one row at a time, so where the new
    ///   rows end like the old ones and the state before such a row equals the saved state
    ///   before the same row of the old layout, everything after is the same and the old
    ///   copies are reused (moved by the change in length).
    pub fn update(&mut self) -> Result<Update> {
        self.update_streaming(0, 0, |_| {})
    }

    /// [`Graph::update`], handing the first `rows` rows of the updated graph (with the lines
    /// of the first `drawn` columns) to `on_screen` as soon as they are known: when the
    /// walk changed, as soon as the new walk has its first `rows` rows (after counting
    /// children, a few milliseconds in), before the rest of the walk and the layout. Not
    /// called when `rows` is 0.
    pub fn update_streaming(
        &mut self,
        rows: usize,
        drawn: u32,
        on_screen: impl FnOnce(Vec<ScreenRow>),
    ) -> Result<Update> {
        // The open repository sees new refs (it re-reads `packed-refs` and loose refs when
        // they change) and new objects (its object store looks again when an object is
        // not found); opening it again would load the pack indexes again (15 ms on the
        // kernel).
        let (source, _) = dag::Source::of(&self.repo)?;
        let old_len = self.order.len();
        if self.dag.source.as_ref() != Some(&source) {
            let mut on_screen = Some(on_screen);
            let fresh = Graph::open_streaming(
                &self.path,
                self.query.clone(),
                self.options,
                rows,
                drawn,
                |screen| {
                    if rows > 0
                        && let Some(f) = on_screen.take()
                    {
                        f(screen);
                    }
                },
            )?;
            let first_changed = self
                .order
                .iter()
                .zip(&fresh.order)
                .take_while(|(a, b)| self.dag.oid(**a) == fresh.dag.oid(**b))
                .count();
            *self = fresh;
            return Ok(Update {
                changed: true,
                rebuilt: true,
                old_len,
                new_len: self.order.len(),
                first_changed,
                new_commits: 0,
                relaid_rows: self.order.len(),
            });
        }
        self.timings = Timings::default();
        let clock = Instant::now();
        let known = self.dag.len();
        let (tips, non_commits) = refs::tips(
            &self.repo,
            refs::Known {
                dag: Some(&self.dag),
                graph: self.dag.graph(),
                previous: &self.tips,
                non_commits: &self.dag.non_commits,
            },
            &self.query,
            None,
        )?;
        self.dag.non_commits.extend(non_commits);
        let tip_nodes = ensure_all(&self.repo, &mut self.dag, &tips)?;
        let new_commits = self.dag.len() - known;
        self.timings.refs = clock.elapsed();
        if tips == self.tips || self.same_walk(&tips) {
            // The same starting points over the same commits, or refs moved between
            // commits the walk already passes through: the same rows.
            self.tips = tips;
            if rows > 0 {
                on_screen(self.screen(rows, drawn)?);
            }
            return Ok(Update {
                old_len,
                new_len: old_len,
                first_changed: old_len,
                new_commits,
                ..Update::default()
            });
        }
        let mut on_screen = Some(on_screen);
        let clock = Instant::now();
        let first_parent = self.query.first_parent;
        let dag = &self.dag;
        let old_order = &self.order;
        let old_saved = &self.saved;
        let options = self.options;
        let query_order = self.query.order;
        // The first rows go to `on_screen` as soon as the walk has them.
        let mut first: Vec<u32> = Vec::new();
        let repo = &self.repo;
        let walk = order::order_with(
            dag,
            &tip_nodes,
            query_order,
            first_parent,
            rows,
            &mut |chunk| {
                if rows == 0 || on_screen.is_none() {
                    return;
                }
                first.extend_from_slice(&chunk[..chunk.len().min(rows - first.len())]);
                if first.len() == rows
                    && let Some(screen) = screen_of(dag, repo, options, first_parent, &first, drawn)
                    && let Some(f) = on_screen.take()
                {
                    self.timings.screen = clock.elapsed();
                    f(screen);
                }
            },
        )?;
        self.timings.walk = clock.elapsed();
        let clock = Instant::now();
        let (saved, relaid) = layout::relay_out(
            old_order,
            old_saved,
            &walk.rows,
            |node| shown(dag, node, first_parent),
            options.palette,
            options.checkpoint_every,
        );
        self.timings.layout = clock.elapsed();
        let order = walk.rows;
        self.has_child = walk.has_child;
        let first_changed = self
            .order
            .iter()
            .zip(&order)
            .take_while(|(a, b)| a == b)
            .count();
        self.row_of.resize(self.dag.len(), NONE);
        for &node in &self.order[first_changed.min(old_len)..] {
            self.row_of[node as usize] = NONE;
        }
        for (row, &node) in order.iter().enumerate().skip(first_changed) {
            self.row_of[node as usize] = row as u32;
        }
        self.tips = tips;
        self.order = order;
        self.saved = saved;
        if rows > 0
            && let Some(f) = on_screen.take()
        {
            f(self.screen(rows, drawn)?);
        }
        Ok(Update {
            changed: first_changed < self.order.len() || old_len != self.order.len(),
            rebuilt: false,
            old_len,
            new_len: self.order.len(),
            first_changed,
            new_commits,
            relaid_rows: relaid.rows,
        })
    }

    /// Whether starting from `tips` instead of the last walk's gives the same walk: every
    /// new starting point is a commit the walk shows with a child in it, and every dropped
    /// one has a child in it. Such commits are not where gix's walk starts (it only queues
    /// tips nothing in the walk leads to), and what they reach stays reached (through the
    /// child, which some other starting point reaches), so the rows stay the same.
    fn same_walk(&self, tips: &[ObjectId]) -> bool {
        let inside = |id: &ObjectId| {
            self.dag.lookup(id).is_some_and(|node| {
                order::bit(&self.has_child, node)
                    && self.row_of.get(node as usize).is_some_and(|&r| r != NONE)
            })
        };
        let (mut i, mut j) = (0, 0);
        let (old, new) = (&self.tips, tips);
        while i < old.len() || j < new.len() {
            match (old.get(i), new.get(j)) {
                (Some(a), Some(b)) if a == b => {
                    i += 1;
                    j += 1;
                }
                (Some(a), b) if b.is_none_or(|b| a < b) => {
                    if !inside(a) {
                        return false;
                    }
                    i += 1;
                }
                (_, Some(b)) => {
                    if !inside(b) {
                        return false;
                    }
                    j += 1;
                }
                _ => return false,
            }
        }
        true
    }

    /// The number of rows.
    pub fn len(&self) -> usize {
        self.order.len()
    }

    pub fn is_empty(&self) -> bool {
        self.order.is_empty()
    }

    /// The widest row, in lanes.
    pub fn max_lanes(&self) -> usize {
        self.saved.max_width() as usize
    }

    /// The query the graph shows.
    pub fn query(&self) -> &GraphQuery {
        &self.query
    }

    /// The commit in `row`.
    pub fn id(&self, row: usize) -> Option<ObjectId> {
        self.order.get(row).map(|&node| self.dag.oid(node))
    }

    /// The parents `row` lists (first parent first; only that one with `first_parent`).
    pub fn parents(&self, row: usize) -> Vec<ObjectId> {
        self.order.get(row).map_or_else(Vec::new, |&node| {
            shown(&self.dag, node, self.query.first_parent)
                .iter()
                .map(|&p| self.dag.oid(p))
                .collect()
        })
    }

    /// The row of commit `id`, if the graph shows it.
    pub fn row_of(&self, id: &gix::oid) -> Option<usize> {
        let node = self.dag.lookup(id)?;
        let row = *self.row_of.get(node as usize)?;
        (row != NONE).then_some(row as usize)
    }

    /// The row of the commit with the full hex id `id`, if the graph shows it.
    pub fn row_of_commit(&self, id: &CommitId) -> Option<usize> {
        let id = ObjectId::from_hex(id.0.as_bytes()).ok()?;
        self.row_of(&id)
    }

    /// The graph cells of rows `range` (clamped to the rows), with the lines that touch
    /// the first `drawn` columns (`u32::MAX` for every line).
    pub fn rows(&self, range: Range<usize>, drawn: u32) -> Vec<GraphRow> {
        let first_parent = self.query.first_parent;
        layout::rows(
            &self.order,
            &self.saved,
            |node| shown(&self.dag, node, first_parent),
            self.options.palette,
            range,
            drawn,
        )
    }

    /// The list rows of `range` (clamped): id, parents, author and subject, read from the
    /// objects now, like today's log.
    pub fn summaries(&self, range: Range<usize>) -> Result<Vec<CommitSummary>> {
        let end = range.end.min(self.order.len());
        let start = range.start.min(end);
        let mut out = Vec::with_capacity(end - start);
        for row in start..end {
            let id = self.dag.oid(self.order[row]);
            let commit = self.repo.find_commit(id).map_err(Error::internal)?;
            let decoded = commit.decode().map_err(Error::internal)?;
            out.push(summary_of(id, &self.parents(row), &decoded)?);
        }
        Ok(out)
    }

    /// Bytes held: the commit arrays, the rows and the layout copies.
    pub fn heap_bytes(&self) -> usize {
        self.dag.heap_bytes()
            + (self.order.capacity() + self.row_of.capacity()) * 4
            + self.saved.heap_bytes()
            + self.tips.capacity() * std::mem::size_of::<ObjectId>()
    }

    /// How many lane-state copies the layout keeps.
    pub fn checkpoints(&self) -> usize {
        self.saved.len()
    }
}

/// A file name for the cache of `repo`'s graph for `query`, unique per repository and
/// query: put it in the application's cache folder.
pub fn cache_file_name(repo: &Path, query: &GraphQuery) -> String {
    let mut w = cache::Writer::default();
    let repo = std::fs::canonicalize(repo).unwrap_or_else(|_| repo.to_path_buf());
    w.str(&repo.to_string_lossy());
    write_query(&mut w, query);
    // FNV-1a over the key.
    let hash = w.bytes.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)
    });
    format!("graph-{hash:016x}.bin")
}

fn head_file(cache_file: &Path) -> PathBuf {
    cache_file.with_extension("head")
}

fn oid_of(id: &CommitId) -> ObjectId {
    ObjectId::from_hex(id.0.as_bytes()).unwrap_or_else(|_| ObjectId::null(gix::hash::Kind::Sha1))
}

fn write_screen_row(w: &mut cache::Writer, summary: &CommitSummary, cell: &GraphRow) {
    w.oids(&[oid_of(&summary.id)]);
    let parents: Vec<ObjectId> = summary.parents.iter().map(oid_of).collect();
    w.oids(&parents);
    w.str(&summary.author.name);
    w.str(&summary.author.email);
    w.u64(summary.author.time as u64);
    w.u32(summary.author.offset as u32);
    w.str(&summary.summary);
    w.u32(cell.column);
    w.u32(cell.color);
    w.u8(u8::from(cell.is_merge));
    w.len(cell.segments.len());
    let anchor = |a: Anchor| match a {
        Anchor::Top => 0,
        Anchor::Center => 1,
        Anchor::Bottom => 2,
    };
    for segment in &cell.segments {
        w.u32(segment.from.0);
        w.u8(anchor(segment.from.1));
        w.u32(segment.to.0);
        w.u8(anchor(segment.to.1));
        w.u32(segment.color);
    }
}

fn read_screen_row(r: &mut cache::Reader<'_>) -> Result<ScreenRow> {
    let damaged = || Error::internal("the graph cache file is damaged");
    let id = r.oids()?.into_iter().next().ok_or_else(damaged)?;
    let parents = r.oids()?;
    let name = r.str()?;
    let email = r.str()?;
    let time = r.u64()? as i64;
    let offset = r.u32()? as i32;
    let summary = r.str()?;
    let column = r.u32()?;
    let color = r.u32()?;
    let is_merge = r.u8()? != 0;
    let count = r.len()?;
    let anchor = |r: &mut cache::Reader<'_>| -> Result<Anchor> {
        Ok(match r.u8()? {
            0 => Anchor::Top,
            1 => Anchor::Center,
            _ => Anchor::Bottom,
        })
    };
    let mut segments = Vec::new();
    for _ in 0..count {
        let from = (r.u32()?, anchor(r)?);
        let to = (r.u32()?, anchor(r)?);
        let color = r.u32()?;
        segments.push(Segment { from, to, color });
    }
    Ok(ScreenRow {
        summary: CommitSummary {
            id: CommitId(id.to_string()),
            parents: parents.iter().map(|p| CommitId(p.to_string())).collect(),
            author: Signature {
                name,
                email,
                time,
                offset,
            },
            summary,
        },
        graph: GraphRow {
            column,
            color,
            segments,
            is_merge,
        },
    })
}

fn write_query(w: &mut cache::Writer, query: &GraphQuery) {
    w.u8(match query.order {
        LogOrder::Date => 0,
        LogOrder::Topological => 1,
    });
    w.u8(u8::from(query.first_parent));
    w.u8(u8::from(query.reflog));
    for list in [&query.only, &query.hidden] {
        w.len(list.len());
        for name in list {
            w.str(name);
        }
    }
}

fn read_query(r: &mut cache::Reader<'_>) -> Result<GraphQuery> {
    let order = match r.u8()? {
        0 => LogOrder::Date,
        _ => LogOrder::Topological,
    };
    let first_parent = r.u8()? != 0;
    let reflog = r.u8()? != 0;
    let mut lists = [Vec::new(), Vec::new()];
    for list in &mut lists {
        for _ in 0..r.len()? {
            list.push(r.str()?);
        }
    }
    let [only, hidden] = lists;
    Ok(GraphQuery {
        order,
        only,
        hidden,
        first_parent,
        reflog,
    })
}

fn open_repo(path: &Path) -> Result<gix::Repository> {
    let mut repo = gix::open(path).map_err(Error::internal)?;
    repo.object_cache_size_if_unset(4 * 1024 * 1024);
    Ok(repo)
}

/// Whether [`lazy_walk`] can produce the first rows.
fn lazy_possible(query: &GraphQuery, source: &dag::Source, graph: Option<&CommitGraph>) -> bool {
    query.order == LogOrder::Date
        && source.walks_file_only()
        && graph.is_some_and(|g| g.generation_numbers_available())
}

/// Opens the repository at `path` and runs `walk` with its commit-graph file and starting
/// points, if [`lazy_possible`].
fn cold_walk<T>(
    path: &Path,
    query: &GraphQuery,
    walk: impl FnOnce(&gix::Repository, &quick::Quick, &CommitGraph, &[ObjectId]) -> Result<Option<T>>,
) -> Result<Option<T>> {
    let repo = open_repo(path)?;
    let (source, graph) = dag::Source::of(&repo)?;
    if !lazy_possible(query, &source, graph.as_ref()) {
        return Ok(None);
    }
    let Some(graph) = graph else {
        return Ok(None);
    };
    let objects = quick::Quick::open(repo.objects.store_ref().path());
    let empty = HashSet::new();
    let known = refs::Known {
        dag: None,
        graph: Some(&graph),
        previous: &[],
        non_commits: &empty,
    };
    let (tips, _) = refs::tips(&repo, known, query, Some(&objects))?;
    let out = walk(&repo, &objects, &graph, &tips);
    // Unmapping the commit-graph file takes milliseconds once the walk touched it.
    let _ = std::thread::Builder::new().spawn(move || drop((graph, repo)));
    out
}

/// The first `rows` rows of the date-ordered walk from `tips`, counted lazily over the
/// commit-graph file; `None` if the lazy walk failed (the full walk then decides).
fn lazy_walk<T>(
    repo: &gix::Repository,
    objects: &quick::Quick,
    graph: &CommitGraph,
    tips: &[ObjectId],
    query: &GraphQuery,
    rows: usize,
    finish: impl FnOnce(&mut lazy::FileCommits<'_>, Vec<u32>, bool) -> Result<T>,
) -> Result<Option<T>> {
    let read = |id: ObjectId| read_commit(repo, objects, id);
    let mut commits = lazy::FileCommits::new(graph, &read);
    let mut tip_nodes = Vec::with_capacity(tips.len());
    for &tip in tips {
        match commits.node_of(tip) {
            Ok(Some(node)) => tip_nodes.push(node),
            Ok(None) => {}
            Err(_) => return Ok(None),
        }
    }
    let Ok(mut walk) = lazy::Lazy::new(commits, tip_nodes, query.first_parent) else {
        return Ok(None);
    };
    let Ok(nodes) = walk.take(rows) else {
        return Ok(None);
    };
    let exact = walk.exact;
    finish(&mut walk.src, nodes, exact).map(Some)
}

/// The first screen from [`lazy_walk`]: lines and summaries.
#[allow(clippy::too_many_arguments)]
fn lazy_screen(
    repo: &gix::Repository,
    objects: &quick::Quick,
    graph: &CommitGraph,
    tips: &[ObjectId],
    query: &GraphQuery,
    options: Options,
    rows: usize,
    drawn: u32,
) -> Result<Option<Vec<ScreenRow>>> {
    lazy_walk(
        repo,
        objects,
        graph,
        tips,
        query,
        rows,
        |commits, nodes, _| {
            let hash = repo.object_hash();
            let mut lanes = layout::Lanes::new(options.palette);
            let mut screen = Vec::with_capacity(nodes.len());
            for node in nodes {
                let mut parents = lazy::Commits::parents(commits, node)?;
                if query.first_parent {
                    parents.truncate(1);
                }
                let graph_row = lanes.row(node, &parents, drawn);
                let id = commits.oid(node);
                let parent_ids: Vec<ObjectId> = parents.iter().map(|&p| commits.oid(p)).collect();
                let summary = match objects.read(&id) {
                    Some((gix::object::Kind::Commit, data)) => {
                        let decoded = gix::objs::CommitRef::from_bytes(&data, hash)
                            .map_err(Error::internal)?;
                        summary_of(id, &parent_ids, &decoded)?
                    }
                    _ => {
                        let commit = repo.find_commit(id).map_err(Error::internal)?;
                        let decoded = commit.decode().map_err(Error::internal)?;
                        summary_of(id, &parent_ids, &decoded)?
                    }
                };
                screen.push(ScreenRow {
                    summary,
                    graph: graph_row,
                });
            }
            Ok(screen)
        },
    )
}

/// The nodes of `tips` (sorted by id), reading commits the [`Dag`] lacks.
fn ensure_all(repo: &gix::Repository, dag: &mut Dag, tips: &[ObjectId]) -> Result<Vec<u32>> {
    let mut nodes = Vec::with_capacity(tips.len());
    for &tip in tips {
        if let Some(node) = dag.ensure(repo, tip)? {
            nodes.push(node);
        }
    }
    Ok(nodes)
}

/// Walks the [`Dag`] from `tips` and lays the rows out on another thread as they come.
fn walk_and_lay_out(
    dag: &Dag,
    tips: &[u32],
    query: &GraphQuery,
    options: Options,
) -> Result<(order::Walk, Checkpoints)> {
    let first_parent = query.first_parent;
    std::thread::scope(|scope| {
        let (sender, receiver) = std::sync::mpsc::channel::<Vec<u32>>();
        let layout = scope.spawn(move || {
            let mut builder = layout::Builder::new(options.palette, options.checkpoint_every);
            for rows in receiver {
                builder.push(&rows, |node| shown(dag, node, first_parent));
            }
            builder.finish()
        });
        let walk = order::order_with(dag, tips, query.order, first_parent, 0, &mut |rows| {
            let _ = sender.send(rows.to_vec());
        });
        drop(sender);
        let saved = layout
            .join()
            .map_err(|_| Error::internal("laying out the graph panicked"))?;
        Ok((walk?, saved))
    })
}

/// The rows of `nodes`, the first rows of a walk, as a screen of rows with the lines of
/// the first `drawn` columns; `None` if a commit cannot be read.
fn screen_of(
    dag: &Dag,
    repo: &gix::Repository,
    options: Options,
    first_parent: bool,
    nodes: &[u32],
    drawn: u32,
) -> Option<Vec<ScreenRow>> {
    let mut lanes = layout::Lanes::new(options.palette);
    let mut screen = Vec::with_capacity(nodes.len());
    for &node in nodes {
        let parents = shown(dag, node, first_parent);
        let graph = lanes.row(node, parents, drawn);
        let id = dag.oid(node);
        let parent_ids: Vec<ObjectId> = parents.iter().map(|&p| dag.oid(p)).collect();
        let commit = repo.find_commit(id).ok()?;
        let decoded = commit.decode().ok()?;
        let summary = summary_of(id, &parent_ids, &decoded).ok()?;
        screen.push(ScreenRow { summary, graph });
    }
    Some(screen)
}

/// A row of the list from its commit.
fn summary_of(
    id: ObjectId,
    parents: &[ObjectId],
    decoded: &gix::objs::CommitRef<'_>,
) -> Result<CommitSummary> {
    let summary = decoded
        .message
        .lines()
        .next()
        .unwrap_or_default()
        .to_str_lossy()
        .trim()
        .to_string();
    let author = decoded.author().map_err(Error::internal)?;
    let time = author.time().unwrap_or_default();
    Ok(CommitSummary {
        id: CommitId(id.to_string()),
        parents: parents.iter().map(|p| CommitId(p.to_string())).collect(),
        author: Signature {
            name: author.name.to_str_lossy().into_owned(),
            email: author.email.to_str_lossy().into_owned(),
            time: time.seconds,
            offset: time.offset,
        },
        summary,
    })
}

/// A commit outside the commit-graph file: its committer time and parents (read like
/// [`Dag`] reads them), or `None` if `id` is not a commit.
fn read_commit(
    repo: &gix::Repository,
    objects: &quick::Quick,
    id: ObjectId,
) -> Result<Option<(i64, Vec<ObjectId>)>> {
    use gix::objs::commit::ref_iter::Token;
    let parse = |data: &[u8]| -> Result<(i64, Vec<ObjectId>)> {
        let mut parents = Vec::new();
        let mut time = 0;
        for token in gix::objs::CommitRefIter::from_bytes(data, repo.object_hash()) {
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
    };
    match objects.read(&id) {
        Some((gix::object::Kind::Commit, data)) => return parse(&data).map(Some),
        Some(_) => return Ok(None),
        None => {}
    }
    match repo.try_find_object(id).map_err(Error::internal)? {
        Some(object) if object.kind == gix::object::Kind::Commit => parse(&object.data).map(Some),
        _ => Ok(None),
    }
}

/// The parents row `node` lists and its lane layout follows.
fn shown(dag: &Dag, node: u32, first_parent: bool) -> &[u32] {
    let parents = dag.shown_parents(node);
    if first_parent && parents.len() > 1 {
        &parents[..1]
    } else {
        parents
    }
}
