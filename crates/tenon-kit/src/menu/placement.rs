//! Where a popup goes: next to its trigger, flipped to the other side when there is no room,
//! and only as a last resort shifted.
//!
//! gpui-kit's own popover places its surface with a corner anchor and then clamps it into the
//! window, so a trigger near the bottom or the right edge gets a menu slid over it instead of
//! beside it. [`Floating`] is the placement every popup of Tenon goes through: it measures the
//! popup, tries the preferred side of the target, then the opposite one, and aligns to the
//! target's leading or trailing edge the same way. [`resolve`] is the pure part, tested.

use std::{cell::Cell, rc::Rc};

use gpui_kit::{
    Anchor, AnyElement, App, Bounds, Display, Element, GlobalElementId, HitboxBehavior,
    InspectorElementId, LayoutId, ParentElement, Pixels, Point, Position, Size, Style, Window,
    point, px,
};

/// Gap kept between a popup and the window's edge.
pub const WINDOW_MARGIN: Pixels = px(8.);

/// Gap between a popup and its trigger.
pub const TRIGGER_GAP: Pixels = px(4.);

/// Where a popup of `size` goes for `anchor` (its own corner that touches `target`:
/// `TopLeft` hangs it below the target, left-aligned; `BottomRight` puts it above,
/// right-aligned; `LeftCenter` to the right of the target, centered), inside a window of
/// `viewport` that is kept `margin` clear. `offset` is the gap to the target.
///
/// The preferred side is used when the popup fits there, the opposite side when it fits
/// there, and otherwise the side with more room, clamped into the window. Along the other
/// axis the preferred alignment is used when it fits, the opposite edge's alignment when that
/// fits, and otherwise the popup is shifted. A popup that fits on neither side of a target
/// is the only case that can overlap it.
pub fn resolve(
    anchor: Anchor,
    target: Bounds<Pixels>,
    size: Size<Pixels>,
    viewport: Size<Pixels>,
    offset: Pixels,
    margin: Pixels,
) -> Bounds<Pixels> {
    let f = |value: Pixels| f32::from(value);
    let (tx, ty, tw, th) = (
        f(target.origin.x),
        f(target.origin.y),
        f(target.size.width),
        f(target.size.height),
    );
    let (w, h) = (f(size.width), f(size.height));
    let (vw, vh) = (f(viewport.width), f(viewport.height));
    let (offset, margin) = (f(offset), f(margin));

    let (horizontal_main, after, align) = match anchor {
        Anchor::TopLeft => (false, true, Align::Start),
        Anchor::TopCenter => (false, true, Align::Center),
        Anchor::TopRight => (false, true, Align::End),
        Anchor::BottomLeft => (false, false, Align::Start),
        Anchor::BottomCenter => (false, false, Align::Center),
        Anchor::BottomRight => (false, false, Align::End),
        Anchor::LeftCenter => (true, true, Align::Center),
        Anchor::RightCenter => (true, false, Align::Center),
    };
    let (x, y) = if horizontal_main {
        (
            main_axis(after, tx, tx + tw, w, offset, margin, vw - margin),
            cross_axis(align, ty, ty + th, h, margin, vh - margin),
        )
    } else {
        (
            cross_axis(align, tx, tx + tw, w, margin, vw - margin),
            main_axis(after, ty, ty + th, h, offset, margin, vh - margin),
        )
    };
    Bounds::new(point(px(x), px(y)), size)
}

#[derive(Clone, Copy, PartialEq)]
enum Align {
    Start,
    Center,
    End,
}

fn clamp(start: f32, len: f32, low: f32, high: f32) -> f32 {
    start.min(high - len).max(low)
}

/// The start of a popup of `len` placed after (or before) the target along an axis.
fn main_axis(
    after: bool,
    target_start: f32,
    target_end: f32,
    len: f32,
    offset: f32,
    low: f32,
    high: f32,
) -> f32 {
    let below = target_end + offset;
    let above = target_start - offset - len;
    let fits_below = below + len <= high;
    let fits_above = above >= low;
    let (preferred_fits, other_fits) = if after {
        (fits_below, fits_above)
    } else {
        (fits_above, fits_below)
    };
    let use_after = if preferred_fits {
        after
    } else if other_fits {
        !after
    } else {
        // Neither side fits whole: the one with more room, shifted into the window.
        high - below >= target_start - offset - low
    };
    let start = if use_after { below } else { above };
    clamp(start, len, low, high)
}

/// The start of a popup of `len` aligned to the target along an axis.
fn cross_axis(
    align: Align,
    target_start: f32,
    target_end: f32,
    len: f32,
    low: f32,
    high: f32,
) -> f32 {
    let start_aligned = target_start;
    let end_aligned = target_end - len;
    let centered = (target_start + target_end - len) / 2.;
    let fits = |start: f32| start >= low && start + len <= high;
    let preferred = match align {
        Align::Start => start_aligned,
        Align::End => end_aligned,
        Align::Center => centered,
    };
    let start = if fits(preferred) {
        preferred
    } else {
        match align {
            Align::Start if fits(end_aligned) => end_aligned,
            Align::End if fits(start_aligned) => start_aligned,
            _ => preferred,
        }
    };
    clamp(start, len, low, high)
}

/// An element that places its children as a popup next to `target`, see [`resolve`]. The
/// target can be a trigger's bounds, or a point (a zero-sized `Bounds`) for something that
/// opens where the pointer is. It lays out absolutely and wraps no element of its own, so it
/// goes inside a `deferred(..)`.
pub struct Floating {
    anchor: Anchor,
    target: Bounds<Pixels>,
    tracked: Option<Rc<Cell<Bounds<Pixels>>>>,
    offset: Pixels,
    margin: Pixels,
    occlude: bool,
    children: Vec<AnyElement>,
}

#[doc(hidden)]
pub struct FloatingState {
    child_layout_ids: Vec<LayoutId>,
}

impl Floating {
    /// A popup whose `anchor` corner touches `target`.
    pub fn new(anchor: Anchor, target: Bounds<Pixels>) -> Self {
        Self {
            anchor,
            target,
            tracked: None,
            offset: TRIGGER_GAP,
            margin: WINDOW_MARGIN,
            occlude: false,
            children: Vec::new(),
        }
    }

    /// A popup next to a point, below and to the right of it when there is room (the
    /// pointer of a menu that opens where it was pressed).
    pub fn at(position: Point<Pixels>) -> Self {
        Self::new(
            Anchor::TopLeft,
            Bounds::new(position, Size::new(px(0.), px(0.))),
        )
        .offset(px(0.))
    }

    /// Reads the target's bounds when the popup is laid out, so a trigger that was measured
    /// later in the same frame is followed.
    pub fn tracked(mut self, target: Rc<Cell<Bounds<Pixels>>>) -> Self {
        self.tracked = Some(target);
        self
    }

    /// The gap to the target, 4px by default.
    pub fn offset(mut self, offset: Pixels) -> Self {
        self.offset = offset;
        self
    }

    /// Blocks the mouse for what the popup covers.
    pub fn occlude(mut self) -> Self {
        self.occlude = true;
        self
    }
}

impl ParentElement for Floating {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl Element for Floating {
    type RequestLayoutState = FloatingState;
    type PrepaintState = ();

    fn id(&self) -> Option<gpui_kit::ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let child_layout_ids = self
            .children
            .iter_mut()
            .map(|child| child.request_layout(window, cx))
            .collect::<Vec<_>>();
        let layout_id = window.request_layout(
            Style {
                position: Position::Absolute,
                display: Display::Flex,
                ..Style::default()
            },
            child_layout_ids.iter().copied(),
            cx,
        );
        (layout_id, FloatingState { child_layout_ids })
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        state: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) {
        if state.child_layout_ids.is_empty() {
            return;
        }
        let mut child_min = point(Pixels::MAX, Pixels::MAX);
        let mut child_max = Point::default();
        for id in &state.child_layout_ids {
            let child = window.layout_bounds(*id);
            child_min = child_min.min(&child.origin);
            child_max = child_max.max(&child.bottom_right());
        }
        let size: Size<Pixels> = (child_max - child_min).into();
        let target = self.tracked.as_ref().map_or(self.target, |cell| cell.get());
        let anchor = gpui_kit::base::logical_anchor(
            self.anchor,
            gpui_kit::base::LayoutDirection::global(cx),
        );
        let placed = resolve(
            anchor,
            target,
            size,
            window.viewport_size(),
            self.offset,
            self.margin,
        );
        if self.occlude {
            window.insert_hitbox(placed, HitboxBehavior::BlockMouse);
        }
        let shift = placed.origin - bounds.origin;
        let shift = point(shift.x.round(), shift.y.round());
        window.with_element_offset(shift, |window| {
            for child in &mut self.children {
                child.prepaint(window, cx);
            }
        });
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        _: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        for child in &mut self.children {
            child.paint(window, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const VIEWPORT: Size<Pixels> = Size {
        width: px(800.),
        height: px(600.),
    };

    fn target(x: f32, y: f32, w: f32, h: f32) -> Bounds<Pixels> {
        Bounds::new(point(px(x), px(y)), Size::new(px(w), px(h)))
    }

    fn popup(w: f32, h: f32) -> Size<Pixels> {
        Size::new(px(w), px(h))
    }

    fn place(anchor: Anchor, target: Bounds<Pixels>, popup: Size<Pixels>) -> Bounds<Pixels> {
        resolve(anchor, target, popup, VIEWPORT, px(4.), px(8.))
    }

    #[test]
    fn opens_below_and_left_aligned_when_there_is_room() {
        let at = place(
            Anchor::TopLeft,
            target(100., 100., 80., 24.),
            popup(200., 150.),
        );
        assert_eq!(at.origin, point(px(100.), px(128.)));
    }

    #[test]
    fn flips_above_when_there_is_no_room_below() {
        let at = place(
            Anchor::TopLeft,
            target(100., 560., 80., 24.),
            popup(200., 150.),
        );
        assert_eq!(at.origin, point(px(100.), px(406.)));
        assert!(at.bottom() <= px(560.));
    }

    #[test]
    fn flips_to_the_trailing_edge_at_the_right_of_the_window() {
        let at = place(
            Anchor::TopLeft,
            target(700., 100., 80., 24.),
            popup(200., 150.),
        );
        assert_eq!(at.right(), px(780.));
        let at = place(
            Anchor::TopRight,
            target(20., 100., 80., 24.),
            popup(200., 150.),
        );
        assert_eq!(at.left(), px(20.));
    }

    #[test]
    fn bottom_right_corner_flips_both_ways_and_never_covers_the_trigger() {
        let trigger = target(750., 570., 30., 24.);
        let at = place(Anchor::TopLeft, trigger, popup(220., 130.));
        assert_eq!(at.right(), px(780.));
        assert_eq!(at.bottom(), px(566.));
        assert!(!at.intersects(&trigger));
    }

    #[test]
    fn shifts_only_when_neither_alignment_fits() {
        let at = place(
            Anchor::TopLeft,
            target(100., 100., 10., 24.),
            popup(900., 50.),
        );
        assert_eq!(at.left(), px(8.));
    }

    #[test]
    fn a_bottom_anchor_prefers_above_and_flips_below() {
        let at = place(
            Anchor::BottomLeft,
            target(100., 300., 80., 24.),
            popup(200., 100.),
        );
        assert_eq!(at.bottom(), px(296.));
        let at = place(
            Anchor::BottomLeft,
            target(100., 20., 80., 24.),
            popup(200., 100.),
        );
        assert_eq!(at.top(), px(48.));
    }

    #[test]
    fn a_pointer_opens_the_popup_at_it_and_flips_around_it() {
        let at = resolve(
            Anchor::TopLeft,
            target(700., 560., 0., 0.),
            popup(200., 100.),
            VIEWPORT,
            px(0.),
            px(8.),
        );
        assert_eq!(at.right(), px(700.));
        assert_eq!(at.bottom(), px(560.));
    }

    #[test]
    fn a_popup_taller_than_both_sides_takes_the_larger_one_and_is_clamped() {
        let at = place(
            Anchor::TopLeft,
            target(100., 200., 80., 24.),
            popup(200., 500.),
        );
        assert!(at.top() >= px(8.));
        assert!(at.bottom() <= px(592.));
    }

    #[test]
    fn side_anchors_open_beside_the_target() {
        let at = place(
            Anchor::LeftCenter,
            target(100., 300., 40., 24.),
            popup(100., 60.),
        );
        assert_eq!(at.left(), px(144.));
        let at = place(
            Anchor::LeftCenter,
            target(720., 300., 40., 24.),
            popup(100., 60.),
        );
        assert_eq!(at.right(), px(716.));
    }
}
