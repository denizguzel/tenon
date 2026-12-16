use gpui_kit::component::{ActiveTheme as _, Icon, StyledExt as _, v_flex};
use gpui_kit::{
    AnyElement, App, ElementId, InteractiveElement as _, IntoElement, ParentElement, RenderOnce,
    Role, SharedString, StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, Window,
    div, prelude::FluentBuilder as _,
};

use crate::foundations::Tint;
use crate::foundations::tokens::{icon, width};
use crate::icons::Ph;

/// What a view shows when it has nothing to show.
///
/// The full form is a centered column: icon, title, description and one optional action.
/// [`EmptyState::line`] is the compact form, one muted line, for panes that only say
/// "Select a file".
#[derive(IntoElement)]
pub struct EmptyState {
    id: ElementId,
    icon: Option<Ph>,
    title: Option<SharedString>,
    description: Option<SharedString>,
    action: Option<AnyElement>,
    compact: bool,
}

impl EmptyState {
    /// The full form with a title.
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            icon: None,
            title: Some(title.into()),
            description: None,
            action: None,
            compact: false,
        }
    }

    /// The compact form: one muted line centered in its parent, like a pane's "Select a file".
    pub fn line(id: impl Into<ElementId>, text: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            icon: None,
            title: None,
            description: Some(text.into()),
            action: None,
            compact: true,
        }
    }

    pub fn icon(mut self, icon: Ph) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// One default (not primary) small [`crate::controls::ActionButton`], passed ready-made.
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.action = Some(action.into_any_element());
        self
    }
}

impl RenderOnce for EmptyState {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let base = div()
            .id(self.id)
            .test_support()
            .role(Role::Group)
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .p_4();
        if self.compact {
            return base
                .text_sm()
                .text_color(theme.muted_foreground)
                .children(self.description);
        }
        base.child(
            v_flex()
                .items_center()
                .gap_1p5()
                .max_w(width::EMPTY_STATE)
                .text_center()
                .when_some(self.icon, |this, icon| {
                    this.child(
                        div().pb_1().child(
                            Icon::new(icon)
                                .size(icon::EMPTY_STATE)
                                .text_color(Tint::Faded.of(theme.muted_foreground)),
                        ),
                    )
                })
                .children(
                    self.title
                        .map(|title| div().text_sm().font_semibold().child(title)),
                )
                .when_some(self.description, |this, text| {
                    this.child(
                        div()
                            .text_sm()
                            .text_color(theme.muted_foreground)
                            .child(text),
                    )
                })
                .children(self.action.map(|action| div().pt_2().child(action))),
        )
    }
}
