use gpui_kit::{
    AnyElement, App, InteractiveElement as _, IntoElement, ParentElement, RenderOnce, Styled as _,
    Window, div, prelude::FluentBuilder as _,
};

use crate::foundations::Tint;

/// Shows its content faded ([`Tint::Dimmed`]) and not clickable while `dimmed` is on (a
/// feature that is off), and unchanged otherwise. The kit's one way to switch content off:
/// [`crate::setting::SettingsGroup::dimmed`] and a [`super::StatusCard`]'s stats use it. Pointer input is blocked; keyboard focus is not, so keep
/// the content's own controls disabled where that matters.
#[derive(IntoElement)]
pub struct Dimmed {
    dimmed: bool,
    content: AnyElement,
}

impl Dimmed {
    pub fn new(dimmed: bool, content: impl IntoElement) -> Self {
        Self {
            dimmed,
            content: content.into_any_element(),
        }
    }
}

impl RenderOnce for Dimmed {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        div()
            .relative()
            .w_full()
            .when(self.dimmed, |this| this.opacity(Tint::Dimmed.alpha()))
            .child(self.content)
            .when(self.dimmed, |this| {
                this.child(div().absolute().top_0().left_0().size_full().occlude())
            })
    }
}
