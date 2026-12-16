//! Text roles: the few looks text has, as helpers that return a styled `Div`.
//!
//! One size per role (`docs/DESIGN.md` section 1): titles `text_base` semibold, body
//! `text_sm`, captions and descriptions `text_xs` muted, labels `text_sm` medium, mono for
//! SHAs, paths in errors and code.

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::{App, Div, ParentElement as _, SharedString, Styled as _, div};

use gpui_kit::component::StyledExt as _;

/// A dialog or page title: `text_base`, semibold.
pub fn title(text: impl Into<SharedString>) -> Div {
    div().text_base().font_semibold().child(text.into())
}

/// The default UI text: `text_sm`.
pub fn body(text: impl Into<SharedString>) -> Div {
    div().text_sm().child(text.into())
}

/// The name of a field or a row: `text_sm`, medium.
pub fn label(text: impl Into<SharedString>) -> Div {
    div().text_sm().font_medium().child(text.into())
}

/// A description under a label, metadata, hints: `text_xs`, muted.
pub fn caption(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_xs()
        .text_color(cx.theme().muted_foreground)
        .child(text.into())
}

/// Secondary text at body size: `text_sm`, muted.
pub fn muted(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_sm()
        .text_color(cx.theme().muted_foreground)
        .child(text.into())
}

/// The code font at `text_xs`: SHAs, patterns, paths in error details.
pub fn mono(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_xs()
        .font_family(cx.theme().mono_font_family.clone())
        .child(text.into())
}
