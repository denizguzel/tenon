//! The top of a dialog.

use gpui_kit::component::{ActiveTheme as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::{
    App, FontWeight, IntoElement, ParentElement as _, RenderOnce, SharedString, Styled as _,
    Window, div, prelude::FluentBuilder as _,
};

use crate::foundations::{IconTile, Tone};
use crate::icons::Ph;

/// A dialog's title, large and semibold, with a one-line hint under it, optionally after
/// an icon tile saying what the dialog does. Give it to `Dialog::title`.
#[derive(Debug, IntoElement)]
pub struct DialogHeading {
    title: SharedString,
    hint: Option<SharedString>,
    icon: Option<Ph>,
}

impl DialogHeading {
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            hint: None,
            icon: None,
        }
    }

    /// One line of muted text under the title.
    pub fn hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    /// A large accent [`IconTile`] with `icon` before the text.
    pub fn icon(mut self, icon: Ph) -> Self {
        self.icon = Some(icon);
        self
    }
}

impl RenderOnce for DialogHeading {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let text = v_flex()
            .min_w_0()
            // Room for the dialog's own close button.
            .pr_6()
            .gap_0p5()
            .child(div().text_lg().font_semibold().child(self.title))
            .when_some(self.hint, |this, hint| {
                this.child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::NORMAL)
                        .text_color(theme.muted_foreground)
                        .child(hint),
                )
            });
        h_flex()
            .items_center()
            .gap_3()
            .when_some(self.icon, |this, icon| {
                this.child(IconTile::new(icon).large().tone(Tone::Accent))
            })
            .child(text)
    }
}
