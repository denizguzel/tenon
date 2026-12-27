//! Pointer dragging across a surface, for the swipe handle and the opacity slider.

use std::rc::Rc;

use gpui_kit::{
    App, CursorStyle, DispatchPhase, ElementId, HitboxBehavior, IntoElement, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, ScrollHandle, Styled as _, Window,
    canvas, point, px,
};

/// Called with the pointer's place across the surface, from 0 (left edge) to 1.
pub(crate) type FractionHandler = Rc<dyn Fn(f32, &mut Window, &mut App)>;

/// Clamps a GPUI scroll offset (`<= 0`) to `[-max_offset, 0]` on both axes.
pub(crate) fn clamp_scroll_offset(
    offset: Point<Pixels>,
    max_offset: Point<Pixels>,
) -> Point<Pixels> {
    let min_x = -f32::from(max_offset.x).max(0.);
    let min_y = -f32::from(max_offset.y).max(0.);
    point(
        px(f32::from(offset.x).clamp(min_x, 0.)),
        px(f32::from(offset.y).clamp(min_y, 0.)),
    )
}

/// An invisible pan surface over a scrollable picture area. Drags `handle` (and an optional
/// paired `peer` handle, kept in sync) on middle-button drag always, and on left-button drag
/// when `allow_left` is true and the content overflows.
pub(crate) fn pan_surface(
    id: impl Into<ElementId>,
    handle: ScrollHandle,
    peer: Option<ScrollHandle>,
    allow_left: bool,
) -> impl IntoElement {
    #[derive(Clone, Copy, Default)]
    struct PanState {
        button: Option<MouseButton>,
        start_pos: Point<Pixels>,
        start_offset: Point<Pixels>,
    }

    let id = id.into();
    canvas(
        move |bounds, window, cx| {
            let state = window.use_keyed_state(id.clone(), cx, |_, _| PanState::default());
            (window.insert_hitbox(bounds, HitboxBehavior::Normal), state)
        },
        move |_, (hitbox, state), window, cx| {
            let max = handle.max_offset();
            let scrollable = max.x > px(0.5) || max.y > px(0.5);
            let active = state.read(cx).button.is_some();
            if active {
                window.set_cursor_style(CursorStyle::ClosedHand, &hitbox);
            } else if allow_left && scrollable {
                window.set_cursor_style(CursorStyle::OpenHand, &hitbox);
            }

            let down_state = state.clone();
            let down_handle = handle.clone();
            window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                if phase != DispatchPhase::Bubble || !hitbox.is_hovered(window) {
                    return;
                }
                let max = down_handle.max_offset();
                let scrollable = max.x > px(0.5) || max.y > px(0.5);
                let ok = match event.button {
                    MouseButton::Middle => scrollable,
                    MouseButton::Left => allow_left && scrollable,
                    _ => false,
                };
                if ok {
                    down_state.update(cx, |pan, _| {
                        pan.button = Some(event.button);
                        pan.start_pos = event.position;
                        pan.start_offset = down_handle.offset();
                    });
                }
            });

            let move_state = state.clone();
            let move_handle = handle.clone();
            let move_peer = peer.clone();
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                if phase != DispatchPhase::Bubble {
                    return;
                }
                let pan = *move_state.read(cx);
                let Some(button) = pan.button else {
                    return;
                };
                if event.pressed_button != Some(button) {
                    move_state.update(cx, |pan, _| pan.button = None);
                    return;
                }
                let delta = event.position - pan.start_pos;
                let next = clamp_scroll_offset(pan.start_offset + delta, move_handle.max_offset());
                move_handle.set_offset(next);
                if let Some(peer) = &move_peer {
                    peer.set_offset(clamp_scroll_offset(next, peer.max_offset()));
                }
            });

            window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                if phase == DispatchPhase::Bubble && state.read(cx).button == Some(event.button) {
                    state.update(cx, |pan, _| pan.button = None);
                }
            });
        },
    )
    .absolute()
    .size_full()
}

/// Where `x` lies between `left` and `left + width`, from 0 to 1.
pub(crate) fn fraction(x: f32, left: f32, width: f32) -> f32 {
    if width <= 0. {
        return 0.;
    }
    ((x - left) / width).clamp(0., 1.)
}

/// An invisible layer over its (relatively positioned) parent that reports a press or drag
/// that starts on it. The drag goes on while the button is held, also outside the layer.
/// `id` keys the drag state and must be unique among the parent's children.
pub(crate) fn drag_surface(
    id: impl Into<ElementId>,
    cursor: CursorStyle,
    on_fraction: FractionHandler,
) -> impl IntoElement {
    let id = id.into();
    canvas(
        move |bounds, window, cx| {
            let dragging = window.use_keyed_state(id.clone(), cx, |_, _| false);
            (
                bounds,
                window.insert_hitbox(bounds, HitboxBehavior::Normal),
                dragging,
            )
        },
        move |_, (bounds, hitbox, dragging), window, _| {
            window.set_cursor_style(cursor, &hitbox);
            let place = move |x: gpui_kit::Pixels| {
                fraction(
                    f32::from(x),
                    f32::from(bounds.origin.x),
                    f32::from(bounds.size.width),
                )
            };
            let (down_state, handler) = (dragging.clone(), Rc::clone(&on_fraction));
            window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                if phase == DispatchPhase::Bubble
                    && event.button == MouseButton::Left
                    && hitbox.is_hovered(window)
                {
                    down_state.update(cx, |dragging, _| *dragging = true);
                    handler(place(event.position.x), window, cx);
                }
            });
            let (move_state, handler) = (dragging.clone(), Rc::clone(&on_fraction));
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                if phase != DispatchPhase::Bubble || !*move_state.read(cx) {
                    return;
                }
                if event.pressed_button == Some(MouseButton::Left) {
                    handler(place(event.position.x), window, cx);
                } else {
                    move_state.update(cx, |dragging, _| *dragging = false);
                }
            });
            window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                if phase == DispatchPhase::Bubble && event.button == MouseButton::Left {
                    dragging.update(cx, |dragging, _| *dragging = false);
                }
            });
        },
    )
    .absolute()
    .size_full()
}

#[cfg(test)]
mod tests {
    use super::fraction;

    #[test]
    fn fraction_is_clamped() {
        assert_eq!(fraction(150., 100., 100.), 0.5);
        assert_eq!(fraction(50., 100., 100.), 0.);
        assert_eq!(fraction(500., 100., 100.), 1.);
        assert_eq!(fraction(10., 0., 0.), 0.);
    }
}
