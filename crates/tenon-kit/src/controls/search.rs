//! The search field.

use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _};
use gpui_kit::{
    App, DefiniteLength, Entity, IntoElement, ParentElement as _, RenderOnce, SharedString,
    Styled as _, Window, div, prelude::FluentBuilder as _,
};

use crate::foundations::Kbd;
use crate::foundations::tokens::icon;
use crate::icons::Ph;

/// The field's height.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SearchSize {
    /// Filters in panes, sidebars and toolbars.
    #[default]
    Small,
    /// A search that is the point of a page or a dialog (the licenses list, Preferences).
    Medium,
}

/// An input with a magnifier in front, a clear button while it has text and, while it is
/// empty, an optional shortcut hint at its end (a [`Kbd`]). The caller makes the
/// [`InputState`] (with its placeholder), which also identifies the field, and listens to
/// its events. Fixed widths use [`crate::foundations::tokens::width::SEARCH_FIELD`].
#[derive(IntoElement)]
pub struct SearchField {
    state: Entity<InputState>,
    label: SharedString,
    size: SearchSize,
    width: Option<DefiniteLength>,
    hint: Option<SharedString>,
    bordered: bool,
    disabled: bool,
}

impl SearchField {
    /// `label` is the accessible name ("Filter references").
    pub fn new(state: &Entity<InputState>, label: impl Into<SharedString>) -> Self {
        Self {
            state: state.clone(),
            label: label.into(),
            size: SearchSize::default(),
            width: None,
            hint: None,
            bordered: true,
            disabled: false,
        }
    }

    pub fn size(mut self, size: SearchSize) -> Self {
        self.size = size;
        self
    }

    /// A fixed width; without one the field fills its parent.
    pub fn width(mut self, width: impl Into<DefiniteLength>) -> Self {
        self.width = Some(width.into());
        self
    }

    /// A shortcut such as `Ctrl+F`, shown as key caps at the end while the field is empty.
    pub fn hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    /// Without the border and fill, for a field inside a bar that frames it.
    pub fn borderless(mut self) -> Self {
        self.bordered = false;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

impl RenderOnce for SearchField {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let empty = self.state.read(cx).value().is_empty();
        let muted = cx.theme().muted_foreground;
        let input = Input::new(&self.state)
            .aria_label(self.label)
            .prefix(
                Icon::new(Ph::MagnifyingGlass)
                    .size(icon::SMALL)
                    .text_color(muted),
            )
            .cleanable(true)
            .appearance(self.bordered)
            .disabled(self.disabled)
            .when(self.size == SearchSize::Small, |this| this.small())
            .when_some(self.hint.filter(|_| empty), |this, hint| {
                this.suffix(Kbd::new(&hint))
            });
        let frame = match self.width {
            Some(width) => div().w(width).flex_none(),
            None => div().w_full(),
        };
        frame.child(input)
    }
}
