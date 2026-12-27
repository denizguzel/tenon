//! `StatusDot`: a colored dot before a short status text.

use gpui_kit::component::{ActiveTheme as _, h_flex};
use gpui_kit::{
    App, IntoElement, ParentElement as _, RenderOnce, SharedString, Styled as _, Window, div,
    prelude::FluentBuilder as _,
};

use super::Tone;
use super::tokens::icon;

/// A dot in a tone's color before a short text: "● Git 2.56.0 from PATH", "● On". The text
/// keeps its parent's size and color, so the same piece fits a muted description and a
/// stat's value; the text says the state, so the color is never the only signal.
#[derive(Debug, IntoElement)]
pub struct StatusDot {
    tone: Tone,
    label: SharedString,
    wrap: bool,
}

impl StatusDot {
    pub fn new(tone: Tone, label: impl Into<SharedString>) -> Self {
        Self {
            tone,
            label: label.into(),
            wrap: false,
        }
    }

    /// Lets a long text (a path, an error) run onto more lines instead of cutting it short.
    pub fn wrap(mut self, wrap: bool) -> Self {
        self.wrap = wrap;
        self
    }
}

impl RenderOnce for StatusDot {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let color = self.tone.color(cx.theme());
        h_flex()
            .min_w_0()
            .gap_1p5()
            .map(|this| match self.wrap {
                // The dot stays beside the first line.
                true => this.items_start(),
                false => this.items_center(),
            })
            .child(
                div()
                    .flex_none()
                    .size(icon::DOT)
                    .rounded_full()
                    .bg(color)
                    .when(self.wrap, |this| this.mt_1p5()),
            )
            .child(
                div()
                    .min_w_0()
                    .when(!self.wrap, |this| this.truncate())
                    .child(self.label),
            )
    }
}
