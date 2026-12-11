//! Drawing helpers of the history list: the graph cell of a row and the ref badges.

use crate::ui::icons::Ph;
use gpui_kit::component::{Icon, StyledExt as _, h_flex};
use std::rc::Rc;

use gpui_kit::{
    AnyElement, App, BorderStyle, Bounds, ClickEvent, ElementId, Hsla, InteractiveElement as _,
    IntoElement, ParentElement as _, PathBuilder, Pixels, StatefulInteractiveElement as _,
    Styled as _, Window, canvas, div, point, px, quad, rems,
};

use crate::commits::{RefKind, RefLabel};
use crate::graph::{Anchor, GraphRow};
use crate::i18n::fl;
use crate::ui::theme::TenonColors;

/// Stroke width of the lanes.
const STROKE: f32 = 1.5;
/// Side of a commit node: a small square with rounded corners, Tenon's tenon.
const DOT: f32 = 9.;
/// Side of the frame around the HEAD commit's node.
const HEAD_RING: f32 = 15.;
/// Corner radius of the nodes: small, so they read as squares and not as dots.
const CORNER: f32 = 1.5;

/// Geometry shared by all graph cells of a list, resolved against the window's rem size.
#[derive(Clone, Copy)]
pub(super) struct GraphMetrics {
    pub(super) pitch: Pixels,
    pub(super) height: Pixels,
    pub(super) pad: Pixels,
}

impl GraphMetrics {
    pub(super) fn new(window: &Window) -> Self {
        let rem = window.rem_size();
        Self {
            pitch: rems(0.875).to_pixels(rem),
            // h_7
            height: rems(1.75).to_pixels(rem),
            // px_2
            pad: rems(0.5).to_pixels(rem),
        }
    }

    /// The width of a graph column showing `lanes` lanes, capped at 12rem.
    pub(super) fn width(&self, lanes: usize, window: &Window) -> Pixels {
        let cap = rems(12.).to_pixels(window.rem_size());
        (self.pad * 2. + self.pitch * lanes.max(1) as f32).min(cap)
    }

    fn x(&self, origin: Pixels, column: usize) -> Pixels {
        origin + self.pad + self.pitch * column as f32 + self.pitch / 2.
    }
}

/// What the dot of a row looks like.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum DotStyle {
    Normal,
    /// A merge commit: a ring.
    Merge,
    /// The checked-out commit: the dot gets an outer ring.
    Head,
    /// The synthetic "uncommitted changes" row: a hollow dot.
    Hollow,
}

/// The graph cell of one row. `background` is what lies behind the row (the ring's inside).
pub(super) fn graph_cell(
    row: GraphRow,
    dot: DotStyle,
    metrics: GraphMetrics,
    width: Pixels,
    colors: TenonColors,
    background: Hsla,
    muted: Hsla,
) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _: &mut App| {
            let top = bounds.origin.y;
            let bottom = top + bounds.size.height;
            let center = top + bounds.size.height / 2.;
            let y = |anchor: Anchor| match anchor {
                Anchor::Top => top,
                Anchor::Center => center,
                Anchor::Bottom => bottom,
            };
            let half = bounds.size.height / 2.;
            for segment in &row.segments {
                let color = if dot == DotStyle::Hollow {
                    muted
                } else {
                    colors.lane(segment.color)
                };
                let (x1, y1) = (
                    metrics.x(bounds.origin.x, segment.from.0),
                    y(segment.from.1),
                );
                let (x2, y2) = (metrics.x(bounds.origin.x, segment.to.0), y(segment.to.1));
                let mut builder = PathBuilder::stroke(px(STROKE));
                builder.move_to(point(x1, y1));
                if segment.from.0 == segment.to.0 {
                    builder.line_to(point(x2, y2));
                } else {
                    // Quarter arcs with radius = half the row height (less when the lanes
                    // are closer), joined to the lane and the dot by straight pieces.
                    let direction = if x2 > x1 { 1. } else { -1. };
                    let radius = half.min((x2 - x1).abs());
                    match (segment.from.1, segment.to.1) {
                        (Anchor::Top, Anchor::Center) => {
                            builder.line_to(point(x1, center - radius));
                            builder.curve_to(
                                point(x1 + radius * direction, center),
                                point(x1, center),
                            );
                            builder.line_to(point(x2, center));
                        }
                        (Anchor::Center, Anchor::Bottom) => {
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

            let cx = metrics.x(bounds.origin.x, row.column);
            let dot_color = if dot == DotStyle::Hollow {
                muted
            } else {
                colors.lane(row.color)
            };
            let circle = |diameter: f32, fill: Hsla, border: f32, border_color: Hsla| {
                let size = px(diameter);
                quad(
                    Bounds::new(
                        point(cx - size / 2., center - size / 2.),
                        gpui_kit::size(size, size),
                    ),
                    // The HEAD frame keeps the node's proportions.
                    px(CORNER * diameter / DOT),
                    fill,
                    px(border),
                    border_color,
                    BorderStyle::Solid,
                )
            };
            match dot {
                DotStyle::Normal => window.paint_quad(circle(DOT, dot_color, 0., dot_color)),
                DotStyle::Merge => {
                    window.paint_quad(circle(DOT, background, STROKE, dot_color));
                }
                DotStyle::Hollow => {
                    window.paint_quad(circle(DOT + 1., background, STROKE, dot_color));
                }
                DotStyle::Head => {
                    window.paint_quad(circle(HEAD_RING, background, STROKE, dot_color));
                    if row.is_merge {
                        window.paint_quad(circle(DOT, background, STROKE, dot_color));
                    } else {
                        window.paint_quad(circle(DOT, dot_color, 0., dot_color));
                    }
                }
            }
        },
    )
    .w(width)
    .h(metrics.height)
    .flex_none()
}

/// Checks out a ref by name; a double click on a badge calls it.
pub(super) type CheckoutRef = Rc<dyn Fn(String, &mut Window, &mut App)>;

/// The badges for a commit's refs: at most three, then a neutral `+N`. With `checkout`, a
/// double click on a branch, remote branch or tag badge checks it out; `id` keeps the
/// badges' element ids apart (the commit, plus where the badges are).
pub(super) fn ref_badges(
    labels: &[RefLabel],
    colors: TenonColors,
    theme: &gpui_kit::component::Theme,
    max: usize,
    id: &str,
    checkout: Option<&CheckoutRef>,
) -> Vec<AnyElement> {
    let mut badges: Vec<AnyElement> = labels
        .iter()
        .take(max)
        .enumerate()
        .map(|(ix, label)| {
            let badge = ref_badge(label, colors, theme);
            // HEAD is checked out already; a stash is not something to check out.
            let target = match label.kind {
                RefKind::Branch | RefKind::Remote | RefKind::Tag => Some(label.name.clone()),
                RefKind::Head | RefKind::Stash => None,
            };
            match (checkout, target) {
                (Some(checkout), Some(target)) => {
                    let checkout = Rc::clone(checkout);
                    badge
                        .id(ElementId::Name(format!("ref-badge-{id}-{ix}").into()))
                        .on_click(move |event: &ClickEvent, window, cx| {
                            // The second click checks out this ref instead of the row's
                            // default; the first still selects the row.
                            if event.click_count() == 2 {
                                cx.stop_propagation();
                                checkout(target.clone(), window, cx);
                            }
                        })
                        .into_any_element()
                }
                _ => badge.into_any_element(),
            }
        })
        .collect();
    if labels.len() > max {
        let more: usize = labels.len() - max;
        badges.push(
            badge_frame(
                theme.muted_foreground,
                gpui_kit::transparent_black(),
                theme.border,
            )
            .child(fl!("history-more-refs", count = more))
            .into_any_element(),
        );
    }
    badges
}

fn badge_frame(foreground: Hsla, background: Hsla, border: Hsla) -> gpui_kit::Div {
    h_flex()
        .flex_none()
        .h(rems(1.125))
        .px_2()
        .gap_1()
        .rounded_full()
        .border_1()
        .border_color(border)
        .bg(background)
        .text_color(foreground)
        .text_xs()
        .font_semibold()
        .items_center()
}

fn ref_badge(
    label: &RefLabel,
    colors: TenonColors,
    theme: &gpui_kit::component::Theme,
) -> gpui_kit::Div {
    let (icon, frame) = match label.kind {
        RefKind::Head => (
            Ph::Check,
            badge_frame(
                theme.primary_foreground,
                colors.head_badge,
                colors.head_badge,
            ),
        ),
        RefKind::Branch => (
            Ph::GitBranch,
            badge_frame(
                theme.foreground,
                colors.badge_background,
                colors.badge_border,
            ),
        ),
        // A remote branch without a local one: the same pill as a local branch, told apart by
        // its cloud icon (a transparent pill read as disabled next to the filled ones).
        RefKind::Remote => (
            Ph::Cloud,
            badge_frame(
                theme.foreground,
                colors.badge_background,
                colors.badge_border,
            ),
        ),
        // Tags and stashes keep the neutral frame of a branch; only their icon is colored,
        // so the accent stays the one strong color in the list.
        RefKind::Tag | RefKind::Stash => (
            if label.kind == RefKind::Tag {
                Ph::Tag
            } else {
                Ph::Archive
            },
            badge_frame(
                theme.foreground,
                colors.badge_background,
                colors.badge_border,
            ),
        ),
    };
    let icon_color = match label.kind {
        RefKind::Tag => Some(colors.tag_foreground),
        RefKind::Stash => Some(colors.stash_foreground),
        _ => None,
    };
    let icon = Icon::new(icon).size_3();
    let mut frame = frame.child(match icon_color {
        Some(color) => icon.text_color(color),
        None => icon,
    });
    if label.in_sync_remote.is_some() {
        frame = frame.child(Icon::new(Ph::Cloud).size_3());
    }
    frame.child(
        div()
            .max_w(rems(14.))
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis()
            .child(label.name.clone()),
    )
}
