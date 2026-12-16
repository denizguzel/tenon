//! Indentation guides.

use gpui_kit::component::{ActiveTheme as _, h_flex};
use gpui_kit::{App, IntoElement, ParentElement as _, RenderOnce, Styled as _, Window, div};

use crate::foundations::tokens::{icon, stroke};

/// A tree's indentation: one column per level (an icon's width, so a child's disclosure sits
/// under its parent's), each with a thin line down its middle.
#[derive(Debug, IntoElement)]
pub struct IndentGuides {
    levels: usize,
}

impl IndentGuides {
    pub fn new(levels: usize) -> Self {
        Self { levels }
    }
}

impl RenderOnce for IndentGuides {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let color = cx.theme().border;
        h_flex()
            .flex_none()
            .h_full()
            .children((0..self.levels).map(move |_| {
                div()
                    .flex_none()
                    .w(icon::DEFAULT)
                    .h_full()
                    .flex()
                    .justify_center()
                    .child(div().w(stroke::HAIRLINE).h_full().bg(color))
            }))
    }
}
