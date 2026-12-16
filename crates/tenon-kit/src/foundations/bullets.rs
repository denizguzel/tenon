//! `BulletList`: short points with a quiet dot before each.

use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::{
    App, IntoElement, ParentElement as _, RenderOnce, SharedString, Styled as _, Window, div,
};

/// A list of short points, each with a small muted dot on the first line (what a consent
/// dialog lists). The points are plain body text; they wrap under themselves.
#[derive(IntoElement)]
pub struct BulletList {
    items: Vec<SharedString>,
}

impl BulletList {
    pub fn new<S: Into<SharedString>>(items: impl IntoIterator<Item = S>) -> Self {
        Self {
            items: items.into_iter().map(Into::into).collect(),
        }
    }
}

impl RenderOnce for BulletList {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let dot = cx.theme().muted_foreground;
        v_flex()
            .gap_2()
            .children(self.items.into_iter().map(|item| {
                h_flex()
                    .items_start()
                    .gap_2()
                    .child(
                        // A zero-width space gives the dot's box a text line's height, so the
                        // dot sits on the middle of the first line.
                        h_flex()
                            .flex_none()
                            .items_center()
                            .text_sm()
                            .child(div().size_1().rounded_full().bg(dot))
                            .child("\u{200b}"),
                    )
                    .child(div().flex_1().min_w_0().text_sm().child(item))
            }))
    }
}
