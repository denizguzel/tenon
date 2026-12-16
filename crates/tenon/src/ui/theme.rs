//! Tenon's themes live in `tenon_kit::theme` (the embedded Tenon Light and Tenon Dark,
//! the Light/Dark/System preference, zoom, font sizes and `TenonColors`). This module
//! re-exports them and ties the code font size to the diff settings.

pub(crate) use tenon_kit::theme::{
    TenonColors, appearance_changed, init, set_preference, zoom, zoomed,
};

/// Zooms the whole window, with the code font size from the diff settings.
pub(crate) fn set_zoom(zoom: f32, cx: &mut gpui_kit::App) {
    apply_font_sizes(cx);
    tenon_kit::theme::set_zoom(zoom, cx);
}

/// Applies the code font size from the diff settings (and with it the zoom and the other
/// theme adjustments, see `tenon_kit::theme::apply_font_sizes`).
pub(crate) fn apply_font_sizes(cx: &mut gpui_kit::App) {
    let size = super::diff_settings::get(cx).code_font_size;
    tenon_kit::theme::set_code_font_size(size, cx);
}
