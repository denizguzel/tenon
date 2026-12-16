//! `Split`: two panes with a draggable divider.

use std::rc::Rc;

use gpui_kit::component::resizable::resize_handle;
use gpui_kit::{
    AnyElement, App, AppContext as _, Axis, Context, DragMoveEvent, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, RenderOnce, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div, prelude::FluentBuilder as _, px,
    relative, rems,
};

/// How far from the middle a divider snaps to it, in rems.
const SNAP: f32 = 1.5;
/// The most a [`SplitSize::Content`] pane takes of the split.
const CONTENT_MAX: f32 = 0.6;

/// What the first pane's size is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SplitSize {
    /// A share of the split, 0 to 1 (History's list over its details).
    Fraction(f32),
    /// A width or height in rems (the repository sidebar), so it follows the zoom.
    Rems(f32),
    /// Pixels, as the window reports them (the app divides by the zoom before saving and
    /// multiplies after loading).
    Pixels(f32),
    /// As much as the content needs, up to 60%, until the divider is first dragged.
    Content,
}

/// Callback with the new size while the divider is dragged or reset.
type ResizeHandler = Rc<dyn Fn(SplitSize, &mut Window, &mut App)>;

/// What is dragged: the divider of the split with this id. A split only follows its own.
#[derive(Clone)]
struct SplitDrag(SharedString);

impl Render for SplitDrag {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

/// The limits a drag keeps to, all in rems except `snap_middle`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Limits {
    pub min_first: f32,
    pub min_second: f32,
    pub max_first: Option<f32>,
    pub snap_middle: bool,
}

/// The size a pointer at `pos` (pixels from the split's start) makes, or `None` when the
/// split is too small for both minimums or nothing changed. `total` and `rem` are pixels.
pub(crate) fn resolve(
    pos: f32,
    total: f32,
    rem: f32,
    current: SplitSize,
    limits: Limits,
) -> Option<SplitSize> {
    let min = limits.min_first * rem;
    let mut max = total - limits.min_second * rem;
    if let Some(cap) = limits.max_first {
        max = max.min(cap * rem);
    }
    if total <= 0. || rem <= 0. || max < min {
        return None;
    }
    let pos = pos.clamp(min, max);
    let next = match current {
        SplitSize::Rems(_) => SplitSize::Rems(pos / rem),
        SplitSize::Pixels(_) => SplitSize::Pixels(pos),
        SplitSize::Fraction(_) | SplitSize::Content => {
            if limits.snap_middle && (pos - total / 2.).abs() < rem * SNAP {
                SplitSize::Fraction(0.5)
            } else {
                SplitSize::Fraction(pos / total)
            }
        }
    };
    let same = match (current, next) {
        (SplitSize::Fraction(a), SplitSize::Fraction(b)) => (a - b).abs() <= f32::EPSILON,
        (SplitSize::Rems(a), SplitSize::Rems(b)) => (a - b).abs() <= 0.01,
        (SplitSize::Pixels(a), SplitSize::Pixels(b)) => (a - b).abs() < 0.5,
        _ => false,
    };
    (!same).then_some(next)
}

/// Two panes side by side (`horizontal`) or one over the other (`vertical`) with a divider
/// that follows the pointer while it is dragged. The caller owns the size: it passes the
/// current [`SplitSize`] and keeps the one `on_resize` reports (persist it there, for every
/// tab or for one). A double click on the divider reports the `default_size`, if set.
/// Minimums keep both panes usable; `snap_middle` snaps a [`SplitSize::Fraction`] to 0.5.
///
/// Hover, pressed and dragging states of the divider come from gpui-kit's resize handle.
#[derive(IntoElement)]
pub struct Split {
    id: SharedString,
    axis: Axis,
    first: AnyElement,
    second: AnyElement,
    size: SplitSize,
    default_size: Option<SplitSize>,
    limits: Limits,
    label: Option<SharedString>,
    on_resize: Option<ResizeHandler>,
}

impl Split {
    fn new(
        id: impl Into<SharedString>,
        axis: Axis,
        first: impl IntoElement,
        second: impl IntoElement,
    ) -> Self {
        Self {
            id: id.into(),
            axis,
            first: first.into_any_element(),
            second: second.into_any_element(),
            size: SplitSize::Fraction(0.5),
            default_size: None,
            limits: Limits {
                min_first: 8.,
                min_second: 8.,
                max_first: None,
                snap_middle: false,
            },
            label: None,
            on_resize: None,
        }
    }

    /// `first` left of `second`.
    pub fn horizontal(
        id: impl Into<SharedString>,
        first: impl IntoElement,
        second: impl IntoElement,
    ) -> Self {
        Self::new(id, Axis::Horizontal, first, second)
    }

    /// `first` above `second`.
    pub fn vertical(
        id: impl Into<SharedString>,
        first: impl IntoElement,
        second: impl IntoElement,
    ) -> Self {
        Self::new(id, Axis::Vertical, first, second)
    }

    /// The first pane's current size.
    pub fn size(mut self, size: SplitSize) -> Self {
        self.size = size;
        self
    }

    /// The size a double click on the divider goes back to.
    pub fn default_size(mut self, size: SplitSize) -> Self {
        self.default_size = Some(size);
        self
    }

    /// The least the first pane keeps, in rems (default 8).
    pub fn min_first(mut self, rems: f32) -> Self {
        self.limits.min_first = rems;
        self
    }

    /// The least the second pane keeps, in rems (default 8).
    pub fn min_second(mut self, rems: f32) -> Self {
        self.limits.min_second = rems;
        self
    }

    /// The most the first pane grows to, in rems.
    pub fn max_first(mut self, rems: f32) -> Self {
        self.limits.max_first = Some(rems);
        self
    }

    /// Snaps a fractional divider to the middle when it comes within 1.5 rem of it.
    pub fn snap_middle(mut self, snap: bool) -> Self {
        self.limits.snap_middle = snap;
        self
    }

    /// The divider's accessible label ("Resize sidebar"); the id when unset.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Called with the new size as the divider moves and when it is reset.
    pub fn on_resize(
        mut self,
        handler: impl Fn(SplitSize, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_resize = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for Split {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let Split {
            id,
            axis,
            first,
            second,
            size,
            default_size,
            limits,
            label,
            on_resize,
        } = self;
        let horizontal = axis == Axis::Horizontal;
        let own = id.clone();
        let report = on_resize.clone();
        let label = label.unwrap_or_else(|| id.clone());

        let mut handle = resize_handle::<SplitDrag, SplitDrag>(
            SharedString::from(format!("{id}-divider")),
            axis,
        )
        .role(Role::Splitter)
        .aria_label(label)
        .on_drag(SplitDrag(id.clone()), |drag, _, _, cx| {
            cx.stop_propagation();
            cx.new(|_| drag.clone())
        });
        if let (Some(default), Some(report)) = (default_size, on_resize) {
            handle = handle.on_click(move |event, window, cx| {
                if event.click_count() >= 2 {
                    report(default, window, cx);
                }
            });
        }

        let first_pane = div()
            .flex_none()
            .min_w_0()
            .min_h_0()
            .map(|this| {
                if horizontal {
                    this.h_full().min_w(rems(limits.min_first))
                } else {
                    this.w_full().min_h(rems(limits.min_first))
                }
            })
            .map(|this| match (size, horizontal) {
                (SplitSize::Fraction(f), true) => this.w(relative(f.clamp(0., 1.))),
                (SplitSize::Fraction(f), false) => this.h(relative(f.clamp(0., 1.))),
                (SplitSize::Pixels(p), true) => this.w(px(p)),
                (SplitSize::Pixels(p), false) => this.h(px(p)),
                (SplitSize::Rems(r), true) => this.w(rems(r)),
                (SplitSize::Rems(r), false) => this.h(rems(r)),
                (SplitSize::Content, true) => this.max_w(relative(CONTENT_MAX)),
                (SplitSize::Content, false) => this.max_h(relative(CONTENT_MAX)),
            })
            .child(first);

        let second_pane = div()
            .relative()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .map(|this| {
                if horizontal {
                    this.h_full().min_w(rems(limits.min_second))
                } else {
                    this.w_full().min_h(rems(limits.min_second))
                }
            })
            .child(second)
            .child(handle);

        let container = div()
            .id(id)
            .size_full()
            .min_w_0()
            .min_h_0()
            .flex()
            .when(!horizontal, |this| this.flex_col())
            .on_drag_move(move |event: &DragMoveEvent<SplitDrag>, window, cx| {
                if event.drag(cx).0 != own {
                    return;
                }
                let Some(report) = report.as_ref() else {
                    return;
                };
                let (pos, total) = if horizontal {
                    (
                        event.event.position.x - event.bounds.left(),
                        event.bounds.size.width,
                    )
                } else {
                    (
                        event.event.position.y - event.bounds.top(),
                        event.bounds.size.height,
                    )
                };
                let rem = window.rem_size().as_f32();
                if let Some(next) = resolve(pos.as_f32(), total.as_f32(), rem, size, limits) {
                    report(next, window, cx);
                }
            });
        container.child(first_pane).child(second_pane)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIMITS: Limits = Limits {
        min_first: 8.,
        min_second: 8.,
        max_first: None,
        snap_middle: false,
    };

    #[test]
    fn fraction_follows_the_pointer() {
        let next = resolve(300., 1000., 10., SplitSize::Fraction(0.5), LIMITS);
        assert_eq!(next, Some(SplitSize::Fraction(0.3)));
    }

    #[test]
    fn minimums_clamp() {
        let low = resolve(10., 1000., 10., SplitSize::Fraction(0.5), LIMITS);
        assert_eq!(low, Some(SplitSize::Fraction(0.08)));
        let high = resolve(990., 1000., 10., SplitSize::Fraction(0.5), LIMITS);
        assert_eq!(high, Some(SplitSize::Fraction(0.92)));
    }

    #[test]
    fn too_small_for_both_minimums_does_nothing() {
        assert_eq!(
            resolve(50., 100., 10., SplitSize::Fraction(0.5), LIMITS),
            None
        );
    }

    #[test]
    fn rems_report_rems_and_respect_the_cap() {
        let capped = Limits {
            max_first: Some(30.),
            ..LIMITS
        };
        assert_eq!(
            resolve(200., 2000., 10., SplitSize::Rems(12.), capped),
            Some(SplitSize::Rems(20.))
        );
        assert_eq!(
            resolve(900., 2000., 10., SplitSize::Rems(12.), capped),
            Some(SplitSize::Rems(30.))
        );
    }

    #[test]
    fn pixels_report_pixels() {
        assert_eq!(
            resolve(300., 1000., 10., SplitSize::Pixels(200.), LIMITS),
            Some(SplitSize::Pixels(300.))
        );
    }

    #[test]
    fn snaps_to_the_middle_only_when_asked() {
        let snap = Limits {
            snap_middle: true,
            ..LIMITS
        };
        assert_eq!(
            resolve(505., 1000., 10., SplitSize::Fraction(0.3), snap),
            Some(SplitSize::Fraction(0.5))
        );
        assert_eq!(
            resolve(505., 1000., 10., SplitSize::Fraction(0.3), LIMITS),
            Some(SplitSize::Fraction(0.505))
        );
    }

    #[test]
    fn content_becomes_a_fraction_and_unchanged_reports_nothing() {
        assert_eq!(
            resolve(400., 1000., 10., SplitSize::Content, LIMITS),
            Some(SplitSize::Fraction(0.4))
        );
        assert_eq!(
            resolve(400., 1000., 10., SplitSize::Fraction(0.4), LIMITS),
            None
        );
    }
}
