//! Checks shared by the tests: the engine against today's log walk and layout, and an
//! updated graph against one built from scratch.

#![allow(dead_code, unreachable_pub, clippy::unwrap_used)]

pub mod reference;

use std::path::Path;

use tenon_graph::{Graph, GraphQuery, GraphRow, Options};
use tenon_model::{CommitSummary, LogQuery};

use reference::{GraphLayout, RefSegment};

/// Today's log of `query`, every commit.
pub fn log_walk(dir: &Path, query: &LogQuery) -> Vec<CommitSummary> {
    let repo = tenon_git::GitRepo::discover(dir).unwrap();
    let mut out = Vec::new();
    repo.log_walk(query, 0, |step| {
        if let tenon_git::LogStep::Match { summary, .. } = step {
            out.push(summary);
        }
        true
    })
    .unwrap();
    out
}

/// `row` in today's layout's terms.
pub fn as_reference(row: &GraphRow) -> reference::GraphRow {
    reference::GraphRow {
        column: row.column as usize,
        color: row.color as usize,
        segments: row
            .segments
            .iter()
            .map(|s| RefSegment {
                from: (s.from.0 as usize, s.from.1),
                to: (s.to.0 as usize, s.to.1),
                color: s.color as usize,
            })
            .collect(),
        is_merge: row.is_merge,
    }
}

/// Asserts that `graph` shows exactly today's log of `query` (order, parents, subjects,
/// authors) with exactly today's layout, every line and the drawn lines only.
pub fn assert_matches_today(dir: &Path, graph: &Graph, query: &LogQuery) {
    let today = log_walk(dir, query);
    let ids: Vec<String> = (0..graph.len())
        .map(|row| graph.id(row).unwrap().to_string())
        .collect();
    let expected: Vec<String> = today.iter().map(|c| c.id.0.clone()).collect();
    assert_eq!(ids, expected, "order");
    let summaries = graph.summaries(0..graph.len()).unwrap();
    assert_eq!(summaries, today, "rows");

    for drawn in [u32::MAX, 2] {
        let mut layout = GraphLayout::new(8);
        let rows = graph.rows(0..graph.len(), drawn);
        assert_eq!(rows.len(), today.len());
        let mut widths = GraphLayout::new(8);
        let mut widest = 0;
        for (ix, commit) in today.iter().enumerate() {
            let parents: Vec<String> = commit.parents.iter().map(|p| p.0.clone()).collect();
            let want = layout.push_drawn(&commit.id.0, &parents, drawn as usize);
            assert_eq!(as_reference(&rows[ix]), want, "row {ix} (drawn {drawn})");
            widest = widest.max(widths.advance(&commit.id.0, &parents));
        }
        assert_eq!(graph.max_lanes(), widest, "widest row");
        // Any window laid out alone gives the same rows.
        for start in [0, 1, graph.len() / 3, graph.len().saturating_sub(5)] {
            let window = graph.rows(start..start + 7, drawn);
            assert_eq!(
                window,
                rows[start.min(rows.len())..(start + 7).min(rows.len())]
            );
        }
    }
}

/// Asserts that `graph` (after updates) equals a graph built from scratch now.
pub fn assert_same_as_fresh(dir: &Path, graph: &Graph) {
    let fresh = Graph::open(dir, graph.query().clone(), options()).unwrap();
    assert_same(graph, &fresh);
}

pub fn assert_same(graph: &Graph, fresh: &Graph) {
    assert_eq!(graph.len(), fresh.len(), "rows");
    for row in 0..graph.len() {
        assert_eq!(graph.id(row), fresh.id(row), "row {row}");
        assert_eq!(
            graph.parents(row),
            fresh.parents(row),
            "parents of row {row}"
        );
    }
    assert_eq!(
        graph.rows(0..graph.len(), u32::MAX),
        fresh.rows(0..fresh.len(), u32::MAX),
        "layout"
    );
    assert_eq!(graph.max_lanes(), fresh.max_lanes(), "widest row");
    for row in 0..graph.len() {
        let id = graph.id(row).unwrap();
        assert_eq!(graph.row_of(&id), Some(row));
    }
}

/// Small copies so that tests cross many checkpoints.
pub fn options() -> Options {
    Options {
        palette: 8,
        checkpoint_every: 4,
    }
}

pub fn open(dir: &Path, query: &LogQuery) -> Graph {
    Graph::open(dir, GraphQuery::from_log_query(query).unwrap(), options()).unwrap()
}

/// Updates `graph` with the first screen streamed, and asserts that the streamed rows are
/// the updated graph's first rows, for a few screen sizes.
pub fn update_streaming(graph: &mut Graph, rows: usize) {
    let mut screen = None;
    graph
        .update_streaming(rows, u32::MAX, |rows| screen = Some(rows))
        .unwrap();
    let screen = screen.expect("the first screen is always handed on");
    assert_eq!(
        screen,
        graph.screen(rows, u32::MAX).unwrap(),
        "streamed update screen"
    );
}

/// Asserts that the first screens computed without building the graph, for every size,
/// are `graph`'s first rows, and that the lazily counted walk over its arrays gives all
/// its rows.
pub fn assert_streaming(dir: &Path, graph: &Graph) {
    let (same, _) = graph.check_lazy().unwrap();
    assert!(same, "lazy walk over the arrays");
    let query = graph.query();
    let len = graph.len();
    if let Some((ids, _)) = Graph::first_ids(dir, query, usize::MAX).unwrap() {
        let all: Vec<_> = (0..len).map(|row| graph.id(row).unwrap()).collect();
        assert_eq!(ids, all, "lazy walk over the commit-graph file");
    }
    for rows in [1, 2, 3, 7, len / 2, len, len + 5] {
        let Some(screen) = Graph::first_screen(dir, query, options(), rows, u32::MAX).unwrap()
        else {
            return;
        };
        assert_eq!(
            screen,
            graph.screen(rows, u32::MAX).unwrap(),
            "first {rows} rows"
        );
        let drawn = Graph::first_screen(dir, query, options(), rows, 2)
            .unwrap()
            .unwrap();
        assert_eq!(
            drawn,
            graph.screen(rows, 2).unwrap(),
            "first {rows} rows, 2 lanes"
        );
    }
}
