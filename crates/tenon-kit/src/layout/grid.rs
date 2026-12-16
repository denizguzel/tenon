//! `ActionRow` and `KeyValueGrid`.

use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::{
    AnyElement, App, IntoElement, ParentElement, Rems, RenderOnce, SharedString, Styled as _,
    Window, div, prelude::FluentBuilder as _,
};

use crate::foundations::tokens::{height, width};

/// Where an [`ActionRow`]'s buttons sit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ActionAlign {
    /// At the end (right).
    #[default]
    End,
    Start,
    /// Spread over the width.
    Between,
}

/// A row of buttons, aligned right by default (a form's Back and Continue, a card's
/// actions). `leading` adds content at the start (a status text) with the buttons at the end.
#[derive(IntoElement)]
pub struct ActionRow {
    align: ActionAlign,
    leading: Option<AnyElement>,
    children: Vec<AnyElement>,
}

impl ActionRow {
    pub fn new() -> Self {
        Self {
            align: ActionAlign::default(),
            leading: None,
            children: Vec::new(),
        }
    }

    pub fn align(mut self, align: ActionAlign) -> Self {
        self.align = align;
        self
    }

    pub fn leading(mut self, leading: impl IntoElement) -> Self {
        self.leading = Some(leading.into_any_element());
        self
    }
}

impl Default for ActionRow {
    fn default() -> Self {
        Self::new()
    }
}

impl ParentElement for ActionRow {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for ActionRow {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let row = h_flex().w_full().min_w_0().gap_2().items_center();
        let row = match (self.align, self.leading.is_some()) {
            (_, true) | (ActionAlign::Between, _) => row.justify_between(),
            (ActionAlign::End, false) => row.justify_end(),
            (ActionAlign::Start, false) => row.justify_start(),
        };
        row.children(self.leading)
            .child(h_flex().flex_none().gap_2().children(self.children))
    }
}

/// Keys in a muted column, values beside them: the remotes of a repository, the facts of a
/// commit. A value can be any element (several lines, links, buttons); the key lines up
/// with the value's first line.
#[derive(IntoElement)]
pub struct KeyValueGrid {
    key_width: Option<Rems>,
    rows: Vec<(SharedString, AnyElement)>,
}

impl KeyValueGrid {
    pub fn new() -> Self {
        Self {
            key_width: None,
            rows: Vec::new(),
        }
    }

    /// Fixes the key column's width (the same for every row, so values line up); without
    /// it a key takes its own width.
    pub fn key_width(mut self, width: Rems) -> Self {
        self.key_width = Some(width);
        self
    }

    /// The standard key column, [`width::KEY_COLUMN`].
    pub fn aligned(self) -> Self {
        self.key_width(width::KEY_COLUMN)
    }

    pub fn row(mut self, key: impl Into<SharedString>, value: impl IntoElement) -> Self {
        self.rows.push((key.into(), value.into_any_element()));
        self
    }
}

impl Default for KeyValueGrid {
    fn default() -> Self {
        Self::new()
    }
}

impl RenderOnce for KeyValueGrid {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        v_flex()
            .w_full()
            .min_w_0()
            .text_sm()
            .children(self.rows.into_iter().map(move |(key, value)| {
                h_flex()
                    .w_full()
                    .min_w_0()
                    .items_start()
                    .gap_4()
                    .child(
                        div()
                            .flex_none()
                            .min_h(height::ROW)
                            .flex()
                            .items_center()
                            .text_color(muted)
                            .when_some(self.key_width, |this, width| this.w(width))
                            .child(key),
                    )
                    .child(div().flex_1().min_w_0().child(value))
            }))
    }
}
