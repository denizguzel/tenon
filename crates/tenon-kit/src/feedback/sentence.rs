//! A status in a plain sentence.

use gpui_kit::TestSupportExt as _;
use gpui_kit::component::{ActiveTheme as _, Icon, StyledExt as _, h_flex, v_flex};
use gpui_kit::{
    AnyElement, App, ElementId, InteractiveElement as _, IntoElement, ParentElement as _,
    RenderOnce, Role, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
    prelude::FluentBuilder as _,
};

use crate::foundations::Tone;
use crate::foundations::tokens::{Tint, icon};
use crate::icons::Ph;

/// What happened, as one sentence with a mark in front: a round tinted badge holding an icon
/// (a check for fine, a prohibition for something held back), the sentence in medium weight,
/// an optional action after it (a [`crate::controls::Link`] such as Show) and a muted line
/// below that says why.
///
/// For the answers a dialog gives at a glance: "No file was left out.", "2 values masked
/// before sending. Show". The mark's color is the [`Tone`] ([`Tone::Success`] for fine,
/// [`Tone::Warning`] for held back, [`Tone::Muted`] for neutral facts).
#[derive(IntoElement)]
pub struct StatusSentence {
    id: ElementId,
    icon: Ph,
    tone: Tone,
    text: SharedString,
    detail: Option<SharedString>,
    action: Option<AnyElement>,
}

impl StatusSentence {
    /// `text` is also the accessible name.
    pub fn new(id: impl Into<ElementId>, icon: Ph, text: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            icon,
            tone: Tone::Success,
            text: text.into(),
            detail: None,
            action: None,
        }
    }

    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }

    /// A muted line under the sentence.
    pub fn detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    /// Something after the sentence on its line, usually a link.
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.action = Some(action.into_any_element());
        self
    }
}

impl RenderOnce for StatusSentence {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let color = self.tone.color(theme);
        h_flex()
            .id(self.id)
            .test_support()
            .role(Role::Group)
            .aria_label(self.text.clone())
            .w_full()
            .items_start()
            .gap_2p5()
            .child(
                div()
                    .flex_none()
                    .size_5()
                    .rounded_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(Tint::Selected.of(color))
                    .text_color(color)
                    .child(Icon::new(self.icon).size(icon::BADGE)),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(
                        h_flex()
                            .flex_wrap()
                            .items_baseline()
                            .gap_x_1p5()
                            .text_sm()
                            .child(div().font_medium().child(self.text))
                            .children(self.action),
                    )
                    .when_some(self.detail, |this, detail| {
                        this.child(
                            div()
                                .text_xs()
                                .text_color(theme.muted_foreground)
                                .child(detail),
                        )
                    }),
            )
    }
}
