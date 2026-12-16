use gpui_kit::component::{ActiveTheme as _, Icon, h_flex};
use gpui_kit::{
    AnyElement, App, ElementId, InteractiveElement as _, IntoElement, ParentElement, RenderOnce,
    Role, StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, Window, div,
};

use super::Kind;
use crate::foundations::tokens::icon;
use crate::icons::Ph;

/// A boxed note inside content: rounded, tinted, with an icon.
#[derive(IntoElement)]
pub struct Callout {
    id: ElementId,
    kind: Kind,
    icon: Option<Ph>,
    body: AnyElement,
}

impl Callout {
    /// `body` may be a string or any rich element.
    pub fn new(id: impl Into<ElementId>, kind: Kind, body: impl IntoElement) -> Self {
        Self {
            id: id.into(),
            kind,
            icon: None,
            body: body.into_any_element(),
        }
    }

    /// Replaces the kind's default icon.
    pub fn icon(mut self, icon: Ph) -> Self {
        self.icon = Some(icon);
        self
    }
}

impl RenderOnce for Callout {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        h_flex()
            .id(self.id)
            .test_support()
            .role(Role::Group)
            .w_full()
            .items_start()
            .gap_2()
            .p_3()
            .rounded(theme.radius_lg)
            .border_1()
            .border_color(self.kind.outline(theme))
            .bg(self.kind.tint(theme))
            .text_sm()
            .child(
                div().flex_none().pt_0p5().child(
                    Icon::new(self.icon.unwrap_or_else(|| self.kind.icon()))
                        .size(icon::DEFAULT)
                        .text_color(self.kind.color(theme)),
                ),
            )
            .child(div().flex_1().min_w_0().child(self.body))
    }
}
