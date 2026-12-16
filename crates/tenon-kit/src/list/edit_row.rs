//! A row of editable fields side by side, with a remove button, and its header.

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
use crate::foundations::tokens::height;
use crate::icons::Ph;

/// How wide a field of an [`EditRow`] is.
#[derive(Debug, Clone, Copy, PartialEq)]
enum FieldWidth {
    /// Shares what the fixed fields leave.
    Flex,
    Fixed(Rems),
}

/// A row of a list the user edits in place (hosting servers: host, kind, web address):
/// fields side by side in columns, and a remove button at the end. The fields are the
/// caller's elements (inputs, selects); a row and its [`EditRow::header`] given the same
/// widths line up. Meant for the settings group's `GroupRow::custom`.
#[derive(IntoElement)]
pub struct EditRow {
    id: ElementId,
    label: SharedString,
    fields: Vec<(FieldWidth, AnyElement)>,
    header: bool,
    remove: Option<(SharedString, ClickHandler)>,
}

impl EditRow {
    /// `label` is the row's accessible name ("Servers: git.example.com").
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            fields: Vec::new(),
            header: false,
            remove: None,
        }
    }

    /// The row of column titles above the rows: the fields are texts (or any elements),
    /// drawn small and muted, and the remove button's place stays empty. Not interactive.
    pub fn header(id: impl Into<ElementId>) -> Self {
        let mut row = Self::new(id, SharedString::default());
        row.header = true;
        row
    }

    /// A field that shares the remaining width.
    pub fn field(mut self, field: impl IntoElement) -> Self {
        self.fields
            .push((FieldWidth::Flex, field.into_any_element()));
        self
    }

    /// A field of a fixed `width` (a select).
    pub fn fixed_field(mut self, width: Rems, field: impl IntoElement) -> Self {
        self.fields
            .push((FieldWidth::Fixed(width), field.into_any_element()));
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

impl RenderOnce for EditRow {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let header = self.header;
        let remove_id = (self.id.clone(), "remove");
        let fields = self.fields.into_iter().map(|(width, field)| match width {
            FieldWidth::Flex => div().flex_1().min_w_0().child(field),
            FieldWidth::Fixed(width) => div().flex_none().w(width).child(field),
        });
        let row = h_flex()
            .w_full()
            .flex_1()
            .min_w_0()
            .gap_2()
            .children(fields);
        if header {
            return row
                .text_xs()
                .text_color(muted)
                .child(div().flex_none().w(height::ICON_BUTTON_SMALL))
                .into_any_element();
        }
        row.id(self.id)
            .role(Role::ListItem)
            .aria_label(self.label)
            .when_some(self.remove, |this, (label, handler)| {
                this.child(
                    IconButton::new(remove_id, Ph::Trash, label)
                        .on_click(move |event, window, cx| handler(event, window, cx)),
                )
            })
            .test_support()
            .into_any_element()
    }
}
