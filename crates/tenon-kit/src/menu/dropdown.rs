//! `DropdownButton`: a button that opens a [`Menu`].

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{Disableable as _, Sizable as _, Size};
use gpui_kit::{
    Anchor, App, ElementId, IntoElement, Rems, RenderOnce, SharedString, Styled as _, Window,
};

use super::{DropdownMenu as _, Menu};
use crate::controls::{ButtonKind, ButtonSize};
use crate::icons::Ph;

type OpenChange = std::rc::Rc<dyn Fn(bool, &mut Window, &mut App)>;

/// A button with a caret that opens a menu below it (the Pull options, a recent-messages
/// list, a picker). With a label it reads as a select; with only an icon it is a menu
/// button and needs `.tooltip(..)` as its accessible name.
#[derive(IntoElement)]
pub struct DropdownButton {
    id: ElementId,
    menu: Menu,
    label: Option<SharedString>,
    name: Option<SharedString>,
    icon: Option<Ph>,
    tooltip: Option<SharedString>,
    kind: ButtonKind,
    size: ButtonSize,
    caret: bool,
    full_width: bool,
    width: Option<Rems>,
    disabled: bool,
    anchor: Anchor,
    on_open_change: Option<OpenChange>,
}

impl DropdownButton {
    /// An outline, medium button with a caret. `id` must be unique among the siblings.
    pub fn new(id: impl Into<ElementId>, menu: Menu) -> Self {
        Self {
            id: id.into(),
            menu,
            label: None,
            name: None,
            icon: None,
            tooltip: None,
            kind: ButtonKind::Outline,
            size: ButtonSize::Medium,
            caret: true,
            full_width: false,
            width: None,
            disabled: false,
            anchor: Anchor::TopLeft,
            on_open_change: None,
        }
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn icon(mut self, icon: Ph) -> Self {
        self.icon = Some(icon);
        self
    }

    /// The accessible name when the label alone does not say what is picked ("Action of
    /// abc1234" for a label "pick").
    pub fn accessible_label(mut self, name: impl Into<SharedString>) -> Self {
        self.name = Some(name.into());
        self
    }

    /// The tooltip, and the accessible name when there is no label.
    pub fn tooltip(mut self, tooltip: impl Into<SharedString>) -> Self {
        self.tooltip = Some(tooltip.into());
        self
    }

    pub fn kind(mut self, kind: ButtonKind) -> Self {
        self.kind = kind;
        self
    }

    pub fn size(mut self, size: ButtonSize) -> Self {
        self.size = size;
        self
    }

    pub fn xsmall(self) -> Self {
        self.size(ButtonSize::XSmall)
    }

    pub fn small(self) -> Self {
        self.size(ButtonSize::Small)
    }

    /// Whether the caret shows (default) on a button with a label; an icon-only button never
    /// has one (it has no room), the icon says it opens a menu.
    pub fn caret(mut self, caret: bool) -> Self {
        self.caret = caret;
        self
    }

    /// As wide as its container, like a select in a form.
    pub fn full_width(mut self) -> Self {
        self.full_width = true;
        self
    }

    /// A fixed width, so a column of these lines up (a list's actions).
    pub fn width(mut self, width: Rems) -> Self {
        self.width = Some(width);
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// The button corner the menu hangs from; `TopRight` for a button at the right edge.
    pub fn anchor(mut self, anchor: Anchor) -> Self {
        self.anchor = anchor;
        self
    }

    /// Called with the new open state when the menu opens or closes.
    pub fn on_open_change(
        mut self,
        handler: impl Fn(bool, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_open_change = Some(std::rc::Rc::new(handler));
        self
    }
}

impl RenderOnce for DropdownButton {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let mut button = Button::new(self.id);
        button = match self.kind {
            ButtonKind::Primary => button.primary(),
            ButtonKind::Outline => button.outline(),
            ButtonKind::Ghost => button.ghost(),
            ButtonKind::Danger => button.danger(),
        };
        button = button
            .with_size(match self.size {
                ButtonSize::XSmall => Size::XSmall,
                ButtonSize::Small => Size::Small,
                ButtonSize::Medium => Size::Medium,
            })
            .dropdown_caret(self.caret && self.label.is_some())
            .disabled(self.disabled);
        if self.full_width {
            button = button.w_full();
        } else if let Some(width) = self.width {
            button = button.w(width);
        }
        if let Some(icon) = self.icon {
            button = button.icon(icon);
        }
        let name = self
            .name
            .or_else(|| self.label.clone())
            .or_else(|| self.tooltip.clone());
        if let Some(label) = self.label {
            button = button.label(label);
        }
        if let Some(name) = name {
            button = button.accessibility_label(name);
        }
        if let Some(tooltip) = self.tooltip {
            button = button.tooltip(tooltip);
        }
        let menu = self.menu;
        let mut popover = button
            .dropdown_menu_with_anchor(self.anchor, move |popup, window, cx| {
                menu.build(popup, window, cx)
            });
        if let Some(handler) = self.on_open_change {
            popover = popover.on_open_change(move |open, window, cx| handler(*open, window, cx));
        }
        popover
    }
}
