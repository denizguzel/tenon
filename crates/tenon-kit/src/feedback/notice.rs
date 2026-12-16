use gpui_kit::component::{ActiveTheme as _, Icon, StyledExt as _, h_flex, v_flex};
use gpui_kit::{
    AnyElement, App, ElementId, InteractiveElement as _, IntoElement, ParentElement as _,
    RenderOnce, Role, SharedString, StatefulInteractiveElement as _, Styled as _,
    TestSupportExt as _, Window, div, prelude::FluentBuilder as _,
};

use super::Kind;
use crate::foundations::tokens::icon;
use crate::icons::Ph;

/// A boxed note with a title, a body and a row of actions: what a [`super::Callout`] is
/// when it asks the user to do something (git missing, a setup step). The body and the
/// actions wrap.
#[derive(IntoElement)]
pub struct Notice {
    id: ElementId,
    kind: Kind,
    icon: Option<Ph>,
    title: SharedString,
    body: Option<AnyElement>,
    actions: Vec<AnyElement>,
}

impl Notice {
    pub fn new(id: impl Into<ElementId>, kind: Kind, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            kind,
            icon: None,
            title: title.into(),
            body: None,
            actions: Vec::new(),
        }
    }

    /// Replaces the kind's default icon.
    pub fn icon(mut self, icon: Ph) -> Self {
        self.icon = Some(icon);
        self
    }

    /// The explanation under the title: a string or any rich element.
    pub fn body(mut self, body: impl IntoElement) -> Self {
        self.body = Some(body.into_any_element());
        self
    }

    /// Adds an action under the body, usually a small [`crate::controls::ActionButton`].
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.actions.push(action.into_any_element());
        self
    }
}

impl RenderOnce for Notice {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        h_flex()
            .id(self.id)
            .test_support()
            .role(Role::Group)
            .aria_label(self.title.clone())
            .w_full()
            .items_start()
            .gap_3()
            .p_3()
            .rounded(theme.radius_lg)
            .border_1()
            .border_color(self.kind.outline(theme))
            .bg(self.kind.tint(theme))
            .child(
                div().flex_none().pt_0p5().child(
                    Icon::new(self.icon.unwrap_or_else(|| self.kind.icon()))
                        .size(icon::DEFAULT)
                        .text_color(self.kind.color(theme)),
                ),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_2()
                    .text_sm()
                    .child(div().font_semibold().child(self.title))
                    .when_some(self.body, |col, body| {
                        col.child(div().text_color(theme.muted_foreground).child(body))
                    })
                    .when(!self.actions.is_empty(), |col| {
                        col.child(h_flex().flex_wrap().gap_2().children(self.actions))
                    }),
            )
    }
}
