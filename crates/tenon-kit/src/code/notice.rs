//! What a diff shows instead of lines: a binary file, a file too large to show.

use gpui_kit::component::{ActiveTheme as _, Icon, StyledExt as _, h_flex};
use gpui_kit::{
    AnyElement, App, ElementId, InteractiveElement as _, IntoElement, ParentElement as _,
    RenderOnce, Role, SharedString, StatefulInteractiveElement as _, Styled as _,
    TestSupportExt as _, Window, div, prelude::FluentBuilder as _,
};

use super::colors::DiffColors;
use crate::feedback::EmptyState;
use crate::foundations::tokens::icon;
use crate::icons::Ph;

/// The parts both notices share.
struct Notice {
    id: ElementId,
    icon: Ph,
    title: SharedString,
    description: Option<SharedString>,
    detail: Option<SharedString>,
    action: Option<AnyElement>,
    inline: bool,
}

impl Notice {
    fn new(id: ElementId, icon: Ph, title: SharedString) -> Self {
        Self {
            id,
            icon,
            title,
            description: None,
            detail: None,
            action: None,
            inline: false,
        }
    }

    fn render(self, cx: &App) -> AnyElement {
        if !self.inline {
            let description = match (self.description, self.detail) {
                (Some(description), Some(detail)) => Some(format!("{description} {detail}").into()),
                (description, detail) => description.or(detail),
            };
            let mut state = EmptyState::new(self.id, self.title).icon(self.icon);
            if let Some(description) = description {
                state = state.description(description);
            }
            if let Some(action) = self.action {
                state = state.action(action);
            }
            return state.into_any_element();
        }
        let theme = cx.theme();
        h_flex()
            .id(self.id)
            .test_support()
            .role(Role::Group)
            .aria_label(self.title.clone())
            .w_full()
            .h_8()
            .px_3()
            .gap_2()
            .bg(DiffColors::get(cx).filler)
            .text_sm()
            .child(
                Icon::new(self.icon)
                    .size(icon::SMALL)
                    .flex_none()
                    .text_color(theme.muted_foreground),
            )
            .child(div().flex_none().font_medium().child(self.title))
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_2()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .children(
                        self.description
                            .map(|text| div().min_w_0().truncate().child(text)),
                    )
                    .children(self.detail.map(|text| div().flex_none().child(text))),
            )
            .when_some(self.action, |this, action| this.child(action))
            .into_any_element()
    }
}

/// A binary file in place of its diff: the full form fills the pane (an empty state with a
/// file icon); [`BinaryFilePlaceholder::inline`] is one row inside a diff of several files.
#[derive(IntoElement)]
pub struct BinaryFilePlaceholder(Notice);

impl BinaryFilePlaceholder {
    /// `title`: "Binary file".
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Self {
        Self(Notice::new(id.into(), Ph::File, title.into()))
    }

    /// One more sentence ("Its contents cannot be shown as text.").
    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.0.description = Some(description.into());
        self
    }

    /// The sizes before and after, as the caller formats them ("12 KB → 14 KB").
    pub fn sizes(mut self, sizes: impl Into<SharedString>) -> Self {
        self.0.detail = Some(sizes.into());
        self
    }

    /// One small button (Open, Show in folder).
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.0.action = Some(action.into_any_element());
        self
    }

    /// One row in a list of files instead of the whole pane.
    pub fn inline(mut self, inline: bool) -> Self {
        self.0.inline = inline;
        self
    }
}

impl RenderOnce for BinaryFilePlaceholder {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        self.0.render(cx)
    }
}

/// A file too large to show its diff without freezing the window: what happened, the size
/// and limit, and a button to show it anyway. Full or [`LargeFileNotice::inline`].
#[derive(IntoElement)]
pub struct LargeFileNotice(Notice);

impl LargeFileNotice {
    /// `title`: "This diff is too large to show".
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Self {
        Self(Notice::new(id.into(), Ph::Warning, title.into()))
    }

    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.0.description = Some(description.into());
        self
    }

    /// The size, as the caller formats it ("24 MB").
    pub fn size(mut self, size: impl Into<SharedString>) -> Self {
        self.0.detail = Some(size.into());
        self
    }

    /// Usually "Show anyway" ([`crate::controls::ActionButton`], small).
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.0.action = Some(action.into_any_element());
        self
    }

    pub fn inline(mut self, inline: bool) -> Self {
        self.0.inline = inline;
        self
    }
}

impl RenderOnce for LargeFileNotice {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        self.0.render(cx)
    }
}
