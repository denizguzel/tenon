//! `focus_ring`: the look of keyboard focus.

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::{App, Styled};

/// Draws keyboard focus on `element`: a 1px border in the theme's ring color while
/// `focused` is true (pass `focus_handle.is_focused(window) && window.last_input_was_keyboard()`).
/// The element must have a border width already or this adds one.
pub fn focus_ring<E: Styled>(element: E, focused: bool, cx: &App) -> E {
    if focused {
        element.border_1().border_color(cx.theme().ring)
    } else {
        element
    }
}
