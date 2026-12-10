//! Scrollbars on lists: always shown and draggable (the theme sets
//! `ScrollbarMode::Always`, see `theme.rs`).

use gpui_kit::component::scroll::Scrollbar;
use gpui_kit::{
    AnyElement, IntoElement, ParentElement as _, Styled as _, UniformListScrollHandle, div,
};

/// `list`, a `uniform_list` tracking `handle`, with a vertical scrollbar over its right edge.
pub(super) fn with_scrollbar(
    list: impl IntoElement,
    handle: &UniformListScrollHandle,
) -> AnyElement {
    div()
        .relative()
        .size_full()
        .child(list)
        .child(Scrollbar::vertical(handle))
        .into_any_element()
}
