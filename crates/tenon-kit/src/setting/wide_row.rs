//! [`WideRow`]: a setting whose control needs the whole width.

use gpui_kit::component::{ActiveTheme as _, v_flex};
use gpui_kit::{
    AnyElement, App, ElementId, InteractiveElement as _, IntoElement, ParentElement as _,
    RenderOnce, Role, SharedString, StatefulInteractiveElement as _, Styled as _,
    TestSupportExt as _, Window, div, prelude::FluentBuilder as _,
};

use super::row::{Description, caption};
use crate::foundations::Tint;

/// A setting in a [`super::SettingsGroup`] with its title and description on top and a
/// full-width control under them: a text area, a list of folders, a grid of choices.
#[derive(IntoElement)]
pub struct WideRow {
    id: ElementId,
    title: SharedString,
    description: Option<Description>,
    control: Option<AnyElement>,
    disabled: bool,
    highlighted: bool,
    query: Option<SharedString>,
}

impl WideRow {
    /// A row titled `title`; `id` must be unique on the page.
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            description: None,
            control: None,
            disabled: false,
            highlighted: false,
            query: None,
        }
    }

    /// One or more lines under the title saying what the setting does.
    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(Description::Text(description.into()));
        self
    }

    /// A description that is more than text.
    pub fn rich_description(mut self, description: impl IntoElement) -> Self {
        self.description = Some(Description::Element(description.into_any_element()));
        self
    }

    /// The control under the title, as wide as the row.
    pub fn control(mut self, control: impl IntoElement) -> Self {
        self.control = Some(control.into_any_element());
        self
    }

    /// Dims the row and ignores the mouse on it. Disable the control as well, so the
    /// keyboard cannot reach it either.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Tints the whole row, e.g. the setting a search result led to.
    pub fn highlighted(mut self, highlighted: bool) -> Self {
        self.highlighted = highlighted;
        self
    }

    /// Marks where `query` occurs in the title (ignoring case), for search results.
    pub fn highlight_matches(mut self, query: impl Into<SharedString>) -> Self {
        self.query = Some(query.into());
        self
    }
}

impl RenderOnce for WideRow {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let tint = cx.theme().list_active;
        let description_text = self.description.as_ref().and_then(Description::text);
        let row = v_flex()
            .id(self.id)
            .test_support()
            .role(Role::Group)
            .aria_label(self.title.clone())
            .when_some(description_text, |this, text| this.aria_description(text))
            .w_full()
            .px_2()
            .py_2()
            .gap_1p5();
        row.when(self.highlighted, |this| this.bg(tint))
            .when(self.disabled, |this| this.opacity(Tint::Disabled.alpha()))
            .child(caption(
                self.title,
                self.query.as_ref(),
                self.description,
                cx,
            ))
            .when_some(self.control, |this, control| {
                this.child(
                    div()
                        .relative()
                        .w_full()
                        .child(control)
                        .when(self.disabled, |this| {
                            this.child(div().absolute().inset_0().occlude())
                        }),
                )
            })
    }
}
