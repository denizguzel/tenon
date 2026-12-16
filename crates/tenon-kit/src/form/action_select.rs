//! A compact select for the action of a list row.

use std::rc::Rc;

use gpui_kit::{App, ElementId, IntoElement, Rems, RenderOnce, SharedString, Window, rems};

use crate::menu::{DropdownButton, Menu};

type Change = Rc<dyn Fn(usize, &mut Window, &mut App)>;

/// The width of an [`ActionSelect`]'s button: the longest rebase action and the caret. Only
/// this select is that wide.
const ACTION_WIDTH: Rems = rems(6.);

/// A small outline button showing the current choice and a caret, which opens a menu of all
/// of them with a check on the current one: the action of a row in the interactive rebase
/// list (pick, reword, edit, squash, fixup, drop). A [`DropdownButton`] over a [`Menu`]; the
/// button and its menu take focus and keys as gpui-kit's own do.
#[derive(IntoElement)]
pub struct ActionSelect {
    id: ElementId,
    label: SharedString,
    options: Vec<SharedString>,
    selected: usize,
    disabled: bool,
    width: Rems,
    on_change: Option<Change>,
}

impl ActionSelect {
    /// `label` is the accessible name ("Action of abc1234"); `selected` indexes `options`.
    pub fn new(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        options: impl IntoIterator<Item = impl Into<SharedString>>,
        selected: usize,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            options: options.into_iter().map(Into::into).collect(),
            selected,
            disabled: false,
            width: ACTION_WIDTH,
            on_change: None,
        }
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn width(mut self, width: Rems) -> Self {
        self.width = width;
        self
    }

    /// Called with the index of the option picked.
    pub fn on_change(mut self, handler: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for ActionSelect {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let current = self.options.get(self.selected).cloned().unwrap_or_default();
        let handler = self.on_change;
        let menu =
            Menu::new().radio_group(self.options, self.selected, move |index, window, cx| {
                if let Some(handler) = &handler {
                    handler(index, window, cx);
                }
            });
        DropdownButton::new(self.id, menu)
            .xsmall()
            .width(self.width)
            .label(current)
            .accessible_label(self.label)
            .disabled(self.disabled)
    }
}
