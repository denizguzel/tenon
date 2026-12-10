//! A header above a diff that scrolls away with it, so the two read as one page (the
//! Commit tab: the commit's details over its files). The diff scrolls in its own list,
//! which keeps its position to itself; instead of one scroll area, the wheel first
//! folds the header away, then scrolls the list, and on the way back up opens the header
//! once the list stops moving at its top.

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::component::diff::{DiffEvent, DiffState};
use gpui_kit::component::v_flex;
use gpui_kit::{
    AnyElement, App, Context, DispatchPhase, Entity, HitboxBehavior, IntoElement as _,
    ParentElement as _, Pixels, ScrollEvent, Styled as _, canvas, div, prelude::FluentBuilder as _,
    px,
};

/// How far the header is folded, shared between the view and its wheel listener.
#[derive(Default)]
pub(super) struct Fold {
    /// How much of the header is scrolled away, from 0 to `height`.
    offset: Cell<Pixels>,
    /// The header's full height, as last laid out.
    height: Cell<Pixels>,
    /// Set when the list moves; an upward wheel event that leaves it unset found the
    /// list at its top.
    list_moved: Cell<bool>,
}

impl Fold {
    /// Shows the whole header again, for a new commit.
    pub(super) fn reset(&self) {
        self.offset.set(px(0.));
    }

    /// Follows `list`'s scrolling; call once, when the view is made.
    pub(super) fn watch<V: 'static>(
        self: &Rc<Self>,
        list: &Entity<DiffState>,
        cx: &mut Context<V>,
    ) -> gpui_kit::Subscription {
        let fold = Rc::clone(self);
        cx.subscribe(list, move |_, _, event: &DiffEvent, _| {
            if matches!(event, DiffEvent::Scrolled) {
                fold.list_moved.set(true);
            }
        })
    }
}

/// `header` over `body` (which holds the list), folding as described above.
pub(super) fn fold_scroll(fold: &Rc<Fold>, header: AnyElement, body: AnyElement) -> AnyElement {
    let offset = fold.offset.get().min(fold.height.get());
    let measure = Rc::clone(fold);
    let wheel = Rc::clone(fold);
    v_flex()
        .size_full()
        .relative()
        // First, so its listener runs before the list's in the capture phase.
        .child(
            canvas(
                |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
                move |_, hitbox, window, _| {
                    let fold = Rc::clone(&wheel);
                    window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
                        if phase == DispatchPhase::Capture && hitbox.should_handle_scroll(window) {
                            on_wheel(&fold, event, window.line_height(), cx);
                        }
                    });
                },
            )
            .absolute()
            .size_full(),
        )
        .child(
            div()
                .flex_none()
                .w_full()
                .overflow_hidden()
                // Before the first layout the height is unknown; the header takes its own.
                .when(fold.height.get() > px(0.), |this| {
                    this.h(fold.height.get() - offset)
                })
                .child(
                    div().w_full().mt(-offset).relative().child(header).child(
                        canvas(
                            move |bounds, _, _| measure.height.set(bounds.size.height),
                            |_, _, _, _| {},
                        )
                        .absolute()
                        .size_full(),
                    ),
                ),
        )
        .child(div().flex_1().min_h_0().child(body))
        .into_any_element()
}

fn on_wheel(fold: &Rc<Fold>, event: &ScrollEvent, line_height: Pixels, cx: &mut App) {
    let delta = event.delta.pixel_delta(line_height);
    if delta.x.abs() > delta.y.abs() || delta.y == px(0.) {
        return;
    }
    let (offset, height) = (fold.offset.get(), fold.height.get());
    if delta.y < px(0.) {
        // Down: fold the header away first.
        if offset < height {
            fold.offset.set((offset - delta.y).min(height));
            cx.stop_propagation();
            cx.refresh_windows();
        }
        return;
    }
    if offset <= px(0.) {
        return;
    }
    // Up: the list goes first. Whether it moved is known once its scroll event has been
    // delivered, after this dispatch; two deferrals land after it.
    fold.list_moved.set(false);
    let fold = Rc::clone(fold);
    cx.defer(move |cx| {
        cx.defer(move |cx| {
            if !fold.list_moved.get() {
                fold.offset.set((fold.offset.get() - delta.y).max(px(0.)));
                cx.refresh_windows();
            }
        });
    });
}
