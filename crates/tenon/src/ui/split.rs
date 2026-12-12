//! Splits with a draggable divider, for panes inside a view: top/bottom (Local Changes'
//! Unstaged/Staged lists, the Commit tab's details over its files) and a left pane of a
//! set width (the repository sidebar). The kit's resizable group only reports a size
//! once the drag ends and cannot snap while dragging; these follow the pointer.

use gpui_kit::component::{h_flex, resizable::resize_handle, v_flex};
use gpui_kit::{
    AppContext as _, Axis, Context, DragMoveEvent, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, SharedString, Styled as _, Window, div,
    prelude::FluentBuilder as _, relative, rems,
};

/// What is dragged: the divider of the split with this id. Each split only follows its
/// own divider.
#[derive(Clone)]
pub(super) struct SplitDrag(SharedString);

impl Render for SplitDrag {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

/// A vertical split: the top pane takes `fraction` of the height (with `None`, as much
/// as its content needs, up to 60%, until the divider is first dragged), each pane keeps
/// at least `min_rems`, and with `snap_middle` the divider snaps to the middle within
/// 1.5 rem of it.
#[derive(Clone, Copy)]
pub(super) struct Vertical {
    pub id: &'static str,
    pub fraction: Option<f32>,
    pub min_rems: f32,
    pub snap_middle: bool,
}

/// `top` over `bottom` as `split` says; while the divider is dragged, `set` gets the new
/// fraction.
pub(super) fn vertical<V: 'static>(
    split: Vertical,
    top: impl IntoElement,
    bottom: impl IntoElement,
    set: impl Fn(&mut V, f32) + 'static,
    cx: &mut Context<V>,
) -> impl IntoElement {
    let Vertical {
        id,
        fraction,
        min_rems,
        snap_middle,
    } = split;
    let key = SharedString::from(id);
    let own = key.clone();
    v_flex()
        .id(id)
        .size_full()
        .on_drag_move(
            cx.listener(move |this, event: &DragMoveEvent<SplitDrag>, window, cx| {
                if event.drag(cx).0 != own {
                    return;
                }
                let bounds = event.bounds;
                let height = bounds.size.height;
                let rem = window.rem_size();
                let min = rem * min_rems;
                if height <= min * 2. {
                    return;
                }
                let y = (event.event.position.y - bounds.top()).clamp(min, height - min);
                let split = if snap_middle && (y - height / 2.).abs() < rem * 1.5 {
                    0.5
                } else {
                    y.as_f32() / height.as_f32()
                };
                if fraction.is_none_or(|fraction| (split - fraction).abs() > f32::EPSILON) {
                    set(this, split);
                    cx.notify();
                }
            }),
        )
        .child(
            div()
                .w_full()
                .min_h_0()
                .map(|this| match fraction {
                    Some(fraction) => this.h(relative(fraction)),
                    None => this.flex_none().max_h(relative(0.6)),
                })
                .child(top),
        )
        .child(
            div()
                .relative()
                .w_full()
                .flex_1()
                .min_h_0()
                .child(bottom)
                .child(
                    resize_handle::<SplitDrag, SplitDrag>(
                        SharedString::from(format!("{id}-divider")),
                        Axis::Vertical,
                    )
                    .on_drag(SplitDrag(key), |drag, _, _, cx| {
                        cx.stop_propagation();
                        cx.new(|_| drag.clone())
                    }),
                ),
        )
}

/// A left pane `width` rem wide (between `min_rems` and `max_rems`) beside the rest.
#[derive(Clone, Copy)]
pub(super) struct Horizontal {
    pub id: &'static str,
    pub width: f32,
    pub min_rems: f32,
    pub max_rems: f32,
}

/// `left` beside `right` as `split` says; while the divider is dragged `set` gets the
/// new width in rem. The drag has ended once `cx.has_active_drag()` is false again.
pub(super) fn horizontal<V: 'static>(
    split: Horizontal,
    left: impl IntoElement,
    right: impl IntoElement,
    set: impl Fn(&mut V, f32) + 'static,
    cx: &mut Context<V>,
) -> impl IntoElement {
    let Horizontal {
        id,
        width,
        min_rems,
        max_rems,
    } = split;
    let key = SharedString::from(id);
    let own = key.clone();
    h_flex()
        .id(id)
        .size_full()
        .min_h_0()
        .items_start()
        .on_drag_move(
            cx.listener(move |this, event: &DragMoveEvent<SplitDrag>, window, cx| {
                if event.drag(cx).0 != own {
                    return;
                }
                let x = event.event.position.x - event.bounds.left();
                let new = (x / window.rem_size()).clamp(min_rems, max_rems);
                if (new - width).abs() > 0.01 {
                    set(this, new);
                    cx.notify();
                }
            }),
        )
        .child(div().flex_none().w(rems(width)).h_full().child(left))
        .child(
            div()
                .relative()
                .flex_1()
                .min_w_0()
                .h_full()
                .child(right)
                .child(
                    resize_handle::<SplitDrag, SplitDrag>(
                        SharedString::from(format!("{id}-divider")),
                        Axis::Horizontal,
                    )
                    .on_drag(SplitDrag(key), |drag, _, _, cx| {
                        cx.stop_propagation();
                        cx.new(|_| drag.clone())
                    }),
                ),
        )
}
