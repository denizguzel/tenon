//! Pointer dragging across a surface, for the swipe handle and the opacity slider.

use std::rc::Rc;

use gpui_kit::{
    App, CursorStyle, DispatchPhase, ElementId, HitboxBehavior, IntoElement, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Styled as _, Window, canvas,
};

/// Called with the pointer's place across the surface, from 0 (left edge) to 1.
pub(crate) type FractionHandler = Rc<dyn Fn(f32, &mut Window, &mut App)>;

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
