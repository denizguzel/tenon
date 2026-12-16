//! A key and an editable value.

use std::rc::Rc;

use super::ClickHandler;
use gpui_kit::TestSupportExt as _;
use gpui_kit::component::{ActiveTheme as _, h_flex};
use gpui_kit::{
    AnyElement, App, ClickEvent, ElementId, InteractiveElement as _, IntoElement, ParentElement,
    Rems, RenderOnce, Role, SharedString, StatefulInteractiveElement as _, Styled as _, Window,
    div, prelude::FluentBuilder as _,
};

use crate::controls::IconButton;
use crate::foundations::tokens::width;
use crate::icons::Ph;

/// A row of a config list: the key in mono (`user.name`), a value element the caller
/// supplies (an input, a switch, text) and a remove button.
#[derive(IntoElement)]
pub struct KeyValueRow {
    id: ElementId,
    key: SharedString,
    value: Option<AnyElement>,
    key_width: Rems,
    bordered: bool,
    remove: Option<(SharedString, ClickHandler)>,
}

impl KeyValueRow {
    pub fn new(id: impl Into<ElementId>, key: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            key: key.into(),
            value: None,
            key_width: width::KEY_COLUMN,
            bordered: false,
            remove: None,
        }
    }

    pub fn value(mut self, value: impl IntoElement) -> Self {
        self.value = Some(value.into_any_element());
        self
    }

    /// The key column's width ([`width::KEY_COLUMN`] by default), so values line up down a
    /// list.
    pub fn key_width(mut self, key_width: Rems) -> Self {
        self.key_width = key_width;
        self
    }

    /// A hairline above the row.
    pub fn border_top(mut self, bordered: bool) -> Self {
        self.bordered = bordered;
        self
    }

    /// Shows the remove button; `label` is its tooltip and accessible label.
    pub fn on_remove(
        mut self,
        label: impl Into<SharedString>,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.remove = Some((label.into(), Rc::new(handler)));
        self
    }
}

impl RenderOnce for KeyValueRow {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let remove_id = (self.id.clone(), "remove");
        h_flex()
            .id(self.id)
            .test_support()
            .role(Role::ListItem)
            .aria_label(self.key.clone())
            .w_full()
            .min_h_8()
            .pl_3()
            .pr_1()
            .py_1()
            .gap_3()
            .when(self.bordered, |this| {
                this.border_t_1().border_color(theme.border)
            })
            .child(
                div()
                    .flex_none()
                    .w(self.key_width)
                    .truncate()
                    .font_family(theme.mono_font_family.clone())
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child(self.key),
            )
            .child(div().flex_1().min_w_0().text_sm().children(self.value))
            .when_some(self.remove, |this, (label, handler)| {
                this.child(
                    IconButton::new(remove_id, Ph::X, label)
                        .on_click(move |event, window, cx| handler(event, window, cx)),
                )
            })
    }
}
