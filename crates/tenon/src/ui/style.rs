//! Looks shared by several views: segmented switches, selectable list rows, pane bars,
//! status badges and placeholder text.

use gpui_kit::component::{ActiveTheme as _, StyledExt as _, h_flex};
use gpui_kit::{
    AnyElement, App, Div, Hsla, InteractiveElement, IntoElement as _, ParentElement as _, Styled,
    div, px, rems,
};

/// How faded a branch or tag that no remote has is drawn, next to its crossed-out cloud
/// (the sidebar's rows and History's badges).
pub(crate) const LOCAL_ONLY_OPACITY: f32 = 0.6;

/// The track of a segmented switch (Light/Dark/System, Local Changes/All Commits).
pub(super) fn segmented(cx: &App) -> Div {
    let theme = cx.theme();
    h_flex()
        .h(rems(1.875))
        .p_0p5()
        .gap_0p5()
        .rounded(theme.radius)
        .bg(theme.muted)
}

/// One segment of a [`segmented`] switch: raised when selected.
pub(super) fn segment<E: Styled + InteractiveElement>(element: E, selected: bool, cx: &App) -> E {
    let theme = cx.theme();
    let element = element
        .h_full()
        .px_3()
        .gap_1p5()
        .rounded(theme.radius)
        .text_sm()
        .cursor_pointer();
    if selected {
        element
            .bg(theme.background)
            .shadow_xs()
            .font_medium()
            .text_color(theme.foreground)
    } else {
        let hover = theme.foreground;
        element
            .text_color(theme.muted_foreground)
            .hover(move |this| this.text_color(hover))
    }
}

/// A row of a file list or tree: highlighted when selected (more strongly while the list
/// has the focus), tinted under the pointer otherwise.
pub(super) fn list_row<E: Styled + InteractiveElement>(
    element: E,
    selected: bool,
    focused: bool,
    cx: &App,
) -> E {
    let theme = cx.theme();
    let element = element.h_6().w_full().pl_2().pr_3p5().text_sm();
    match (selected, focused) {
        (true, true) => element.bg(theme.list_active),
        (true, false) => element.bg(theme.sidebar_accent),
        (false, _) => {
            let hover = theme.list_hover;
            element.hover(move |style| style.bg(hover))
        }
    }
}

/// The bar along the top of a pane (Unstaged, Staged, a conflicted file's actions); as tall
/// as the diff header beside it, so the two hairlines line up.
pub(super) fn pane_bar(cx: &App) -> Div {
    let theme = cx.theme();
    h_flex()
        .flex_none()
        .h_7()
        .px_2()
        .gap_1p5()
        .border_b_1()
        .border_color(theme.border)
        .bg(theme.background)
}

/// A file's status letter on a tint of `color`, at the end of its row; the caller adds the
/// letter.
pub(super) fn status_badge(color: Hsla, tint: f32) -> Div {
    div()
        .flex_none()
        .min_w_5()
        .h_4()
        .ml_1()
        .px_1()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(4.))
        .bg(color.opacity(tint))
        .text_xs()
        .font_semibold()
        .text_color(color)
}

/// A muted line in the middle of an empty pane ("Select a file", a failure).
pub(super) fn centered_text(text: String, theme: &gpui_kit::component::Theme) -> AnyElement {
    div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .p_4()
        .text_sm()
        .text_color(theme.muted_foreground)
        .child(text)
        .into_any_element()
}

/// Room for a row's button that shows while the row (in `group`) is hovered or selected.
pub(super) fn hover_slot(group: &gpui_kit::SharedString, selected: bool) -> Div {
    let slot = div().flex_none().w_6();
    if selected {
        slot
    } else {
        slot.invisible()
            .group_hover(group.clone(), |style| style.visible())
    }
}
