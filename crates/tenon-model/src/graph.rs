//! History's commit graph as the backend keeps it: the window asks for the rows it shows
//! (`Backend::graph_open`, `graph_rows`, `graph_find`) and hears when they change
//! ([`crate::RepoEvent::GraphChanged`]).

use serde::{Deserialize, Serialize};

use crate::{CommitSummary, Error, RepoId};

/// A graph the backend keeps for one window and one query; see `Backend::graph_open`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct GraphSessionId(pub u64);

/// Where a line starts or ends inside a row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GraphAnchor {
    /// The top edge of the row.
    Top,
    /// The dot's vertical center.
    Center,
    /// The bottom edge of the row.
    Bottom,
}

/// A straight or diagonal line inside one row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct GraphSegment {
    pub from: (u32, GraphAnchor),
    pub to: (u32, GraphAnchor),
    /// Index into the lane palette.
    pub color: u32,
}

/// The graph cell of one row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GraphCell {
    /// Column of the commit's dot.
    pub column: u32,
    /// Palette index of the dot.
    pub color: u32,
    /// The lines through the row.
    pub segments: Vec<GraphSegment>,
    /// Whether the commit is a merge (drawn as a different dot).
    pub is_merge: bool,
}

/// One row of History's list: the commit and its graph cell.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GraphListRow {
    pub commit: CommitSummary,
    pub cell: GraphCell,
}

/// How big a complete graph is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GraphShape {
    /// Rows in all.
    pub len: u64,
    /// The widest row, in lanes.
    pub max_lanes: u32,
}

/// What `Backend::graph_open` answers as soon as the first rows are known.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GraphOpened {
    pub session: GraphSessionId,
    /// Which state of the graph `rows` belong to: 0 for the first rows while the whole
    /// graph is still being built, then one more for every change.
    pub version: u64,
    /// The first rows.
    pub rows: Vec<GraphListRow>,
    /// `None` while the whole graph is still being built; a
    /// [`crate::RepoEvent::GraphChanged`] follows when it is.
    pub shape: Option<GraphShape>,
}

/// Rows of a graph, from `Backend::graph_rows`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GraphRows {
    /// The state of the graph the rows were read from; see [`GraphOpened::version`].
    pub version: u64,
    pub shape: Option<GraphShape>,
    /// The row of `rows[0]`.
    pub start: u64,
    pub rows: Vec<GraphListRow>,
}

/// Where a commit is in a graph, from `Backend::graph_find`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct GraphPosition {
    pub version: u64,
    /// `None` when the graph does not show the commit.
    pub row: Option<u64>,
}

/// A graph changed: it was built, or brought up to date after the refs moved.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GraphChange {
    pub repo: RepoId,
    pub session: GraphSessionId,
    /// The new state; rows read before carry a lower one.
    pub version: u64,
    pub shape: GraphShape,
    /// Rows above this one are the same as in the previous version (the same commits with
    /// the same cells); every row from here on may differ.
    pub first_changed: u64,
}

/// A graph could not be built or brought up to date.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GraphFailure {
    pub repo: RepoId,
    pub session: GraphSessionId,
    pub error: Error,
}
