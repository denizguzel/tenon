//! Button presets.

use std::rc::Rc;

use crate::foundations::tokens::icon;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{Disableable as _, Icon, Selectable, Sizable as _, Size};
use gpui_kit::{
    Action, App, ClickEvent, ElementId, Hsla, IntoElement, ParentElement as _, RenderOnce,
    SharedString, Styled as _, Window, div, rems,
};

use crate::icons::Ph;

/// The look of a button, by how much the action matters.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ButtonKind {
    /// The one action a view is about (Commit, Save).
    Primary,
    /// A regular action with a hairline border.
    #[default]
    Outline,
    /// A quiet action without a frame: toolbars, row actions.
    Ghost,
    /// A destructive action (Delete, Discard).
    Danger,
}

/// A button's height. `Medium` is the dialogs' (`h_8`), `Small` the header's (`h_6`),
/// `XSmall` the in-pane icon buttons' (`h_5`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ButtonSize {
    XSmall,
    Small,
    #[default]
    Medium,
}

impl ButtonSize {
    fn kit(self) -> Size {
        match self {
            ButtonSize::XSmall => Size::XSmall,
            ButtonSize::Small => Size::Small,
            ButtonSize::Medium => Size::Medium,
        }
    }
}

fn with_kind(button: Button, kind: ButtonKind) -> Button {
    match kind {
        ButtonKind::Primary => button.primary(),
        ButtonKind::Outline => button.outline(),
        ButtonKind::Ghost => button.ghost(),
        ButtonKind::Danger => button.danger(),
    }
}

type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// A tooltip with the key binding of an action, kept until the button is built.
struct TooltipAction {
    text: SharedString,
    action: Box<dyn Action>,
    context: Option<&'static str>,
}

impl TooltipAction {
    fn new(
        text: impl Into<SharedString>,
        action: &dyn Action,
        context: Option<&'static str>,
    ) -> Self {
        Self {
            text: text.into(),
            action: action.boxed_clone(),
            context,
        }
    }

    fn apply(self, button: Button) -> Button {
        button.tooltip_with_action(self.text, self.action.as_ref(), self.context)
    }
}

/// A button with a text label and optionally an icon in front of it. For an action that
/// reads as text (in a footer, a description), use [`super::Link`].
///
/// With [`Self::caret`] it reads as a picker (a filter, a row's action) and it is
/// [`Selectable`], so it can be the trigger of a gpui-kit `Popover`, which marks it open.
#[derive(IntoElement)]
pub struct ActionButton {
    id: ElementId,
    label: SharedString,
    icon: Option<Ph>,
    icon_color: Option<Hsla>,
    caret: bool,
    kind: ButtonKind,
    size: ButtonSize,
    disabled: bool,
    loading: bool,
    selected: bool,
    full_width: bool,
    tooltip: Option<SharedString>,
    tooltip_action: Option<TooltipAction>,
    accessible_label: Option<SharedString>,
    on_click: Option<ClickHandler>,
}

impl ActionButton {
    /// An outline, medium button. `id` must be unique among the siblings.
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            icon: None,
            icon_color: None,
            caret: false,
            kind: ButtonKind::default(),
            size: ButtonSize::default(),
            disabled: false,
            loading: false,
            selected: false,
            full_width: false,
            tooltip: None,
            tooltip_action: None,
            accessible_label: None,
            on_click: None,
        }
    }

    pub fn primary(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self::new(id, label).kind(ButtonKind::Primary)
    }

    pub fn outline(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self::new(id, label).kind(ButtonKind::Outline)
    }

    pub fn ghost(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self::new(id, label).kind(ButtonKind::Ghost)
    }

    pub fn danger(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self::new(id, label).kind(ButtonKind::Danger)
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

    pub fn medium(self) -> Self {
        self.size(ButtonSize::Medium)
    }

    /// An icon before the label.
    pub fn icon(mut self, icon: Ph) -> Self {
        self.icon = Some(icon);
        self
    }

    /// The icon's own color (the label keeps the button's), for an icon that carries a
    /// meaning: a green plus before Stage.
    pub fn icon_color(mut self, color: impl Into<Hsla>) -> Self {
        self.icon_color = Some(color.into());
        self
    }

    /// A caret after the label, for a button that opens a menu or a panel of choices
    /// (History's filters, a row's action).
    pub fn caret(mut self, caret: bool) -> Self {
        self.caret = caret;
        self
    }

    /// Greyed out and not clickable.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Shows a spinner and ignores clicks while `true`.
    pub fn loading(mut self, loading: bool) -> Self {
        self.loading = loading;
        self
    }

    /// Drawn pressed, for a button whose menu or panel is open, or a toggle that is on.
    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    /// As wide as its container, for the one action of a narrow column.
    pub fn full_width(mut self) -> Self {
        self.full_width = true;
        self
    }

    /// A tooltip, for a label that does not say everything (why it is disabled).
    pub fn tooltip(mut self, tooltip: impl Into<SharedString>) -> Self {
        self.tooltip = Some(tooltip.into());
        self
    }

    /// A tooltip that also shows the key binding of `action` (looked up in `context`).
    pub fn tooltip_action(
        mut self,
        tooltip: impl Into<SharedString>,
        action: &dyn Action,
        context: Option<&'static str>,
    ) -> Self {
        self.tooltip_action = Some(TooltipAction::new(tooltip, action, context));
        self
    }

    /// The accessible name when it differs from the visible label.
    pub fn accessible_label(mut self, label: impl Into<SharedString>) -> Self {
        self.accessible_label = Some(label.into());
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for ActionButton {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let full_width = self.full_width;
        let mut button = with_kind(Button::new(self.id), self.kind)
            .with_size(self.size.kit())
            .label(self.label.clone())
            .accessibility_label(self.accessible_label.unwrap_or(self.label))
            .disabled(self.disabled)
            .loading(self.loading)
            .selected(self.selected)
            .dropdown_caret(self.caret);

        if let Some(icon) = self.icon {
            button = match self.icon_color {
                Some(color) => button.icon(Icon::new(icon).text_color(color)),
                None => button.icon(icon),
            };
        }
        if let Some(tooltip) = self.tooltip {
            button = button.tooltip(tooltip);
        }
        if let Some(tip) = self.tooltip_action {
            button = tip.apply(button);
        }
        if let Some(handler) = self.on_click {
            button = button.on_click(move |event, window, cx| handler(event, window, cx));
        }
        if full_width {
            button = button.w_full();
        }
        button
    }
}

impl Selectable for ActionButton {
    fn selected(self, selected: bool) -> Self {
        ActionButton::selected(self, selected)
    }

    fn is_selected(&self) -> bool {
        self.selected
    }
}

/// An icon-only button, ghost by default and extra small (`h_5`, the compact size of tab
/// close buttons and status retries). The label is required: it is the tooltip and the
/// accessible name.
///
/// [`Self::stop_propagation`] keeps its click from reaching the row or tab it sits on.
#[derive(IntoElement)]
pub struct IconButton {
    id: ElementId,
    icon: Ph,
    icon_color: Option<Hsla>,
    label: SharedString,
    kind: ButtonKind,
    size: ButtonSize,
    disabled: bool,
    loading: bool,
    selected: bool,
    dot: bool,
    stop_propagation: bool,
    tooltip_action: Option<TooltipAction>,
    accessible_label: Option<SharedString>,
    on_click: Option<ClickHandler>,
}

impl IconButton {
    /// `label` is the tooltip and the accessible name ("Remove folder").
    pub fn new(id: impl Into<ElementId>, icon: Ph, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            icon,
            icon_color: None,
            label: label.into(),
            kind: ButtonKind::Ghost,
            size: ButtonSize::XSmall,
            disabled: false,
            loading: false,
            selected: false,
            dot: false,
            stop_propagation: false,
            tooltip_action: None,
            accessible_label: None,
            on_click: None,
        }
    }

    pub fn kind(mut self, kind: ButtonKind) -> Self {
        self.kind = kind;
        self
    }

    /// The icon's color instead of the button's (muted arrows, an accent plus).
    pub fn icon_color(mut self, color: impl Into<Hsla>) -> Self {
        self.icon_color = Some(color.into());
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

    pub fn medium(self) -> Self {
        self.size(ButtonSize::Medium)
    }

    /// Keeps a click from reaching the element under the button (a tab's close button, a
    /// row's action), which would otherwise select it too.
    pub fn stop_propagation(mut self) -> Self {
        self.stop_propagation = true;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn loading(mut self, loading: bool) -> Self {
        self.loading = loading;
        self
    }

    /// A tooltip that also shows the key binding of `action` (looked up in `context`),
    /// instead of the plain label.
    pub fn tooltip_action(
        mut self,
        tooltip: impl Into<SharedString>,
        action: &dyn Action,
        context: Option<&'static str>,
    ) -> Self {
        self.tooltip_action = Some(TooltipAction::new(tooltip, action, context));
        self
    }

    /// The accessible name when it differs from the tooltip.
    pub fn accessible_label(mut self, label: impl Into<SharedString>) -> Self {
        self.accessible_label = Some(label.into());
        self
    }

    /// Drawn pressed: a toggle that is on (the sidebar toggle while the sidebar shows).
    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    /// A small accent dot on the top right corner: what the button opens holds something
    /// while it is closed (filters that apply while the filter bar is hidden).
    pub fn dot(mut self, dot: bool) -> Self {
        self.dot = dot;
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for IconButton {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let mut button = with_kind(Button::new(self.id), self.kind)
            .with_size(self.size.kit())
            .icon(match self.icon_color {
                Some(color) => Icon::new(self.icon).text_color(color),
                None => Icon::from(self.icon),
            })
            .tooltip(self.label.clone())
            .accessibility_label(self.accessible_label.unwrap_or(self.label))
            .disabled(self.disabled)
            .loading(self.loading)
            .selected(self.selected);
        if let Some(tip) = self.tooltip_action {
            button = tip.apply(button);
        }

        let stop = self.stop_propagation;
        if let Some(handler) = self.on_click {
            button = button.on_click(move |event, window, cx| {
                if stop {
                    cx.stop_propagation();
                }
                handler(event, window, cx)
            });
        }
        if !self.dot {
            return button.into_any_element();
        }
        div()
            .relative()
            .flex_none()
            .child(button)
            .child(
                div()
                    .absolute()
                    .top(rems(0.125))
                    .right(rems(0.125))
                    .size(icon::DOT)
                    .rounded_full()
                    .bg(cx.theme().primary),
            )
            .into_any_element()
    }
}

impl Selectable for IconButton {
    fn selected(self, selected: bool) -> Self {
        IconButton::selected(self, selected)
    }

    fn is_selected(&self) -> bool {
        self.selected
    }
}
