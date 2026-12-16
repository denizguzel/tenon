//! `GraphCell`: one row's piece of the commit graph, painted from plain lane data.
//!
//! The layout (which column a commit sits in, which lines cross its row) is computed by the
//! app or the backend; the kit only paints it. Lines are straight within a lane and quarter
//! arcs between lanes, with a radius of half the row height (`docs/DESIGN.md`, section 5).

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::{
    App, BorderStyle, Bounds, Hsla, IntoElement, PathBuilder, Pixels, Rems, RenderOnce,
    Styled as _, Window, canvas, point, px, quad, rems,
};

use crate::foundations::tokens::{height, width};
use crate::theme::TenonColors;

// The graph's geometry stays here: only `GraphCell` and `GraphMetrics` draw lanes. Its column's
// widest size is `tokens::width::GRAPH_MAX`, beside History's other columns.
/// The distance between two lanes.
pub const LANE_PITCH: Rems = rems(0.875);
/// The room left and right of the lanes (`px_2`).
pub const GRAPH_PADDING: Rems = rems(0.5);

/// Stroke width of the lanes, in pixels at 100% zoom.
const STROKE: f32 = 1.5;
/// Side of a commit node: a small square with rounded corners, Tenon's tenon.
const NODE: f32 = 9.;
/// Side of the frame around the HEAD commit's node.
const HEAD_FRAME: f32 = 15.;
/// Corner radius of a node: small, so it reads as a square and not as a dot.
const CORNER: f32 = 1.5;

/// Where a line starts or ends inside a row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GraphAnchor {
    /// The row's top edge.
    Top,
    /// The node's vertical center.
    Center,
    /// The row's bottom edge.
    Bottom,
}

/// A line inside one row, from a lane at one anchor to a lane at another.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GraphSegment {
    pub from: (usize, GraphAnchor),
    pub to: (usize, GraphAnchor),
    /// Lane color index, see [`TenonColors::lane`].
    pub color: usize,
}

impl GraphSegment {
    pub fn new(from: (usize, GraphAnchor), to: (usize, GraphAnchor), color: usize) -> Self {
        Self { from, to, color }
    }
}

/// What crosses one row of the graph: the commit's column and color and every line.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GraphLanes {
    /// The node's column.
    pub column: usize,
    /// The node's lane color index.
    pub color: usize,
    pub segments: Vec<GraphSegment>,
    /// A merge commit gets a framed node.
    pub is_merge: bool,
}

impl GraphLanes {
    /// The number of columns the row touches.
    pub fn width(&self) -> usize {
        self.segments
            .iter()
            .flat_map(|segment| [segment.from.0, segment.to.0])
            .chain([self.column])
            .max()
            .map_or(1, |max| max + 1)
    }

    /// The row above the newest commit that stands for uncommitted changes: one line from
    /// the node down into the commit below, in `column`.
    pub fn uncommitted(column: usize, color: usize) -> Self {
        Self {
            column,
            color,
            segments: vec![GraphSegment::new(
                (column, GraphAnchor::Center),
                (column, GraphAnchor::Bottom),
                color,
            )],
            is_merge: false,
        }
    }
}

/// How a row's node looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GraphNode {
    /// A filled square.
    #[default]
    Commit,
    /// A merge commit: a frame filled with the row's background.
    Merge,
    /// The checked-out commit: its node (filled, or framed for a merge) in a larger frame.
    Head,
    /// The uncommitted changes: a hollow frame, everything in the muted color.
    Uncommitted,
}

impl GraphNode {
    /// The node of a commit that is or is not HEAD and is or is not a merge.
    pub fn of(is_head: bool, is_merge: bool) -> Self {
        match (is_head, is_merge) {
            (true, _) => GraphNode::Head,
            (false, true) => GraphNode::Merge,
            (false, false) => GraphNode::Commit,
        }
    }
}

/// The graph's geometry in pixels, resolved against the window's rem size. Pure, so the
/// placement is tested without a window.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GraphMetrics {
    pub pitch: Pixels,
    pub padding: Pixels,
    pub max_width: Pixels,
}

impl GraphMetrics {
    pub fn new(rem: Pixels) -> Self {
        Self {
            pitch: LANE_PITCH.to_pixels(rem),
            padding: GRAPH_PADDING.to_pixels(rem),
            max_width: width::GRAPH_MAX.to_pixels(rem),
        }
    }

    /// For the window's current rem size.
    pub fn of(window: &Window) -> Self {
        Self::new(window.rem_size())
    }

    /// The width of a graph column showing `lanes` lanes (at least one), capped.
    pub fn width(&self, lanes: usize) -> Pixels {
        (self.padding * 2. + self.pitch * lanes.max(1) as f32).min(self.max_width)
    }

    /// How many lanes a column `width` wide shows (at least one).
    pub fn fits(&self, width: Pixels) -> usize {
        (((width - self.padding * 2.) / self.pitch).floor().max(0.) as usize).max(1)
    }

    /// The x of lane `column`'s center, from the cell's left edge at `origin`.
    pub fn x(&self, origin: Pixels, column: usize) -> Pixels {
        origin + self.padding + self.pitch * column as f32 + self.pitch / 2.
    }
}

/// One row's graph cell: lanes in and out, the node, colors by lane index. As wide as
/// [`GraphMetrics::width`] of [`GraphCell::columns`] (give every row of a list the same,
/// its most lanes) and as tall as the row ([`height::COMMIT_ROW`] by default). Lines of
/// lanes past the width are left out and a node past it sits at the edge, so a history
/// with hundreds of lanes open still fits.
#[derive(IntoElement)]
pub struct GraphCell {
    lanes: GraphLanes,
    node: GraphNode,
    columns: usize,
    row_height: Rems,
    background: Option<Hsla>,
}

impl GraphCell {
    pub fn new(lanes: GraphLanes) -> Self {
        let columns = lanes.width();
        Self {
            node: GraphNode::of(false, lanes.is_merge),
            lanes,
            columns,
            row_height: height::COMMIT_ROW,
            background: None,
        }
    }

    /// The node's look; by default a commit or, for [`GraphLanes::is_merge`], a merge.
    pub fn node(mut self, node: GraphNode) -> Self {
        self.node = node;
        self
    }

    /// The number of lanes the column is wide for: the most any row of the list has.
    pub fn columns(mut self, columns: usize) -> Self {
        self.columns = columns.max(1);
        self
    }

    /// The row's height, which the arcs' radius follows.
    pub fn row_height(mut self, row_height: Rems) -> Self {
        self.row_height = row_height;
        self
    }

    /// What is visible behind the row (its selection or hover fill over the background):
    /// the inside of framed nodes. The theme's background by default.
    pub fn background(mut self, background: Hsla) -> Self {
        self.background = Some(background);
        self
    }
}

impl RenderOnce for GraphCell {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let metrics = GraphMetrics::of(window);
        let width = metrics.width(self.columns);
        let theme = cx.theme();
        let paint = Paint {
            colors: TenonColors::get(cx),
            background: self.background.unwrap_or(theme.background),
            muted: theme.muted_foreground,
            metrics,
            zoom: crate::theme::zoom(cx),
        };
        let (lanes, node) = (self.lanes, self.node);
        canvas(
            |_, _, _| (),
            move |bounds, (), window, _: &mut App| paint.cell(&lanes, node, bounds, window),
        )
        .flex_none()
        .w(width)
        .h(self.row_height)
    }
}

/// What every cell of a frame paints with.
#[derive(Clone, Copy)]
struct Paint {
    colors: TenonColors,
    background: Hsla,
    muted: Hsla,
    metrics: GraphMetrics,
    zoom: f32,
}

impl Paint {
    fn cell(
        &self,
        lanes: &GraphLanes,
        node: GraphNode,
        bounds: Bounds<Pixels>,
        window: &mut Window,
    ) {
        let metrics = self.metrics;
        let stroke = px(STROKE * self.zoom);
        let top = bounds.origin.y;
        let bottom = top + bounds.size.height;
        let center = top + bounds.size.height / 2.;
        let y = |anchor: GraphAnchor| match anchor {
            GraphAnchor::Top => top,
            GraphAnchor::Center => center,
            GraphAnchor::Bottom => bottom,
        };
        let half = bounds.size.height / 2.;
        let fits = metrics.fits(bounds.size.width);
        let hollow = node == GraphNode::Uncommitted;
        for segment in lanes
            .segments
            .iter()
            .filter(|segment| segment.from.0 < fits && segment.to.0 < fits)
        {
            let color = if hollow {
                self.muted
            } else {
                self.colors.lane(segment.color)
            };
            let (x1, y1) = (
                metrics.x(bounds.origin.x, segment.from.0),
                y(segment.from.1),
            );
            let (x2, y2) = (metrics.x(bounds.origin.x, segment.to.0), y(segment.to.1));
            let mut builder = PathBuilder::stroke(stroke);
            builder.move_to(point(x1, y1));
            if segment.from.0 == segment.to.0 {
                builder.line_to(point(x2, y2));
            } else {
                // Quarter arcs with radius = half the row height (less when the lanes are
                // closer), joined to the lane and the node by straight pieces.
                let direction = if x2 > x1 { 1. } else { -1. };
                let radius = half.min((x2 - x1).abs());
                match (segment.from.1, segment.to.1) {
                    (GraphAnchor::Top, GraphAnchor::Center) => {
                        builder.line_to(point(x1, center - radius));
                        builder.curve_to(point(x1 + radius * direction, center), point(x1, center));
                        builder.line_to(point(x2, center));
                    }
                    (GraphAnchor::Center, GraphAnchor::Bottom) => {
                        builder.line_to(point(x2 - radius * direction, center));
                        builder.curve_to(point(x2, center + radius), point(x2, center));
                        builder.line_to(point(x2, bottom));
                    }
                    _ => builder.line_to(point(x2, y2)),
                }
            }
            if let Ok(path) = builder.build() {
                window.paint_path(path, color);
            }
        }

        let node_x = metrics.x(bounds.origin.x, lanes.column.min(fits - 1));
        let color = if hollow {
            self.muted
        } else {
            self.colors.lane(lanes.color)
        };
        let square = |side: f32, fill: Hsla, border: Pixels| {
            let size = px(side * self.zoom);
            quad(
                Bounds::new(
                    point(node_x - size / 2., center - size / 2.),
                    gpui_kit::size(size, size),
                ),
                // The HEAD frame keeps the node's proportions.
                px(CORNER * self.zoom * side / NODE),
                fill,
                border,
                color,
                BorderStyle::Solid,
            )
        };
        let background = self.background;
        match node {
            GraphNode::Commit => window.paint_quad(square(NODE, color, px(0.))),
            GraphNode::Merge => window.paint_quad(square(NODE, background, stroke)),
            GraphNode::Uncommitted => window.paint_quad(square(NODE + 1., background, stroke)),
            GraphNode::Head => {
                window.paint_quad(square(HEAD_FRAME, background, stroke));
                if lanes.is_merge {
                    window.paint_quad(square(NODE, background, stroke));
                } else {
                    window.paint_quad(square(NODE, color, px(0.)));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn metrics() -> GraphMetrics {
        // At rem 16: pitch 14, padding 8, max 192.
        GraphMetrics::new(px(16.))
    }

    #[test]
    fn widths_grow_with_lanes_up_to_the_cap() {
        let m = metrics();
        assert_eq!(m.width(0), px(30.));
        assert_eq!(m.width(1), px(30.));
        assert_eq!(m.width(3), px(58.));
        assert_eq!(m.width(100), px(192.));
    }

    #[test]
    fn a_capped_column_fits_fewer_lanes() {
        let m = metrics();
        assert_eq!(m.fits(m.width(3)), 3);
        assert_eq!(m.fits(m.width(100)), 12);
        assert_eq!(m.fits(px(0.)), 1);
    }

    #[test]
    fn lanes_are_centered_in_their_pitch() {
        let m = metrics();
        assert_eq!(m.x(px(100.), 0), px(115.));
        assert_eq!(m.x(px(100.), 2), px(143.));
    }

    #[test]
    fn row_width_counts_every_column_touched() {
        let lanes = GraphLanes {
            column: 0,
            color: 0,
            segments: vec![GraphSegment::new(
                (0, GraphAnchor::Center),
                (2, GraphAnchor::Bottom),
                1,
            )],
            is_merge: true,
        };
        assert_eq!(lanes.width(), 3);
        assert_eq!(GraphLanes::default().width(), 1);
        assert_eq!(GraphLanes::uncommitted(1, 4).width(), 2);
    }

    #[test]
    fn nodes_follow_head_and_merge() {
        assert_eq!(GraphNode::of(true, true), GraphNode::Head);
        assert_eq!(GraphNode::of(false, true), GraphNode::Merge);
        assert_eq!(GraphNode::of(false, false), GraphNode::Commit);
    }
}
