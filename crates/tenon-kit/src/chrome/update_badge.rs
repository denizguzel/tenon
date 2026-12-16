//! The update offer in the title bar, and the other small badges the shell draws by hand.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Sizable as _, StyledExt as _, h_flex};
use gpui_kit::{
    App, ClickEvent, ElementId, IntoElement, ParentElement as _, RenderOnce, SharedString,
    Styled as _, Window, deferred, div,
};

use super::metrics::DEV_DOT;
use crate::controls::ActionButton;
use crate::foundations::Tint;
use crate::foundations::tokens::stroke;
use crate::icons::Ph;
use crate::menu::{DropdownMenu as _, Menu};

/// Where an update is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum UpdateStage {
    /// A newer release is found; a click opens its notes.
    #[default]
    Available,
    /// Downloading and swapping in: a spinner, no clicks.
    Installing,
    /// Installed; a click restarts into it.
    Ready,
}

/// The title bar's primary badge offering the update.
#[derive(IntoElement)]
pub struct UpdateBadge {
    id: ElementId,
    label: SharedString,
    stage: UpdateStage,
    tooltip: Option<SharedString>,
    on_click: Option<super::OnClick>,
}

impl UpdateBadge {
    /// `label` matches the stage ("Update", "Installing…", "Restart to update").
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            stage: UpdateStage::default(),
            tooltip: None,
            on_click: None,
        }
    }

    pub fn stage(mut self, stage: UpdateStage) -> Self {
        self.stage = stage;
        self
    }

    pub fn tooltip(mut self, tooltip: impl Into<SharedString>) -> Self {
        self.tooltip = Some(tooltip.into());
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(std::rc::Rc::new(handler));
        self
    }
}

impl RenderOnce for UpdateBadge {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let mut button = ActionButton::primary(self.id, self.label)
            .xsmall()
            .icon(match self.stage {
                UpdateStage::Ready => Ph::ArrowsClockwise,
                _ => Ph::ArrowLineDown,
            })
            .loading(self.stage == UpdateStage::Installing)
            .disabled(self.stage == UpdateStage::Installing);
        if let Some(tooltip) = self.tooltip {
            button = button.tooltip(tooltip);
        }
        if let Some(handler) = self.on_click {
            button = button.on_click(move |event, window, cx| handler(event, window, cx));
        }
        button
    }
}

/// The badge of a development build: a dot and "dev · branch · commit" in the warning color,
/// outlined so it does not look like a button wanting attention; a menu of shortcuts. The
/// app decides when to show it (never in a release build).
#[derive(IntoElement)]
pub struct DevBadge {
    id: ElementId,
    label: SharedString,
    tooltip: Option<SharedString>,
    menu: Option<Menu>,
}

impl DevBadge {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            tooltip: None,
            menu: None,
        }
    }

    /// The build's details, one per line.
    pub fn tooltip(mut self, tooltip: impl Into<SharedString>) -> Self {
        self.tooltip = Some(tooltip.into());
        self
    }

    pub fn menu(mut self, menu: Menu) -> Self {
        self.menu = Some(menu);
        self
    }
}

impl RenderOnce for DevBadge {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let warning = cx.theme().warning;
        let mut button = Button::new(self.id)
            .ghost()
            .xsmall()
            .border_1()
            .border_color(Tint::Disabled.of(warning))
            .text_color(warning)
            .child(
                h_flex()
                    .gap_1p5()
                    .child(div().size(DEV_DOT).rounded_full().bg(warning))
                    .child(self.label.clone()),
            )
            .accessibility_label(self.label);
        if let Some(tooltip) = self.tooltip {
            button = button.tooltip(tooltip);
        }
        match self.menu {
            Some(menu) => button
                .dropdown_menu(move |popup, window, cx| menu.build(popup, window, cx))
                .into_any_element(),
            None => button.into_any_element(),
        }
    }
}

/// The line along a development window's top edge, drawn over the title bar. Place it as a
/// child of the window's relative root.
#[derive(IntoElement)]
pub struct DevStripe;

impl RenderOnce for DevStripe {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        deferred(
            div()
                .absolute()
                .top_0()
                .left_0()
                .right_0()
                .h(stroke::MARKER)
                .bg(cx.theme().warning),
        )
    }
}

/// The window-wide overlay shown while files are dragged onto it: a tinted veil with a
/// dashed frame, an icon and a line saying what a drop does ("Drop a folder to open it as a
/// repository"). The caller shows it while a drag is over the window and handles the drop.
#[derive(IntoElement)]
pub struct DropOverlay {
    title: SharedString,
    hint: Option<SharedString>,
}

impl DropOverlay {
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            hint: None,
        }
    }

    pub fn hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.hint = Some(hint.into());
        self
    }
}

impl RenderOnce for DropOverlay {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(Tint::Strong.of(theme.background))
            .child(
                gpui_kit::component::v_flex()
                    .items_center()
                    .gap_2()
                    .p_8()
                    .rounded(theme.radius_lg)
                    .border_2()
                    .border_dashed()
                    .border_color(theme.drag_border)
                    .bg(theme.drop_target)
                    .child(
                        gpui_kit::component::Icon::new(Ph::FolderOpen)
                            .size(crate::foundations::tokens::icon::EMPTY_STATE)
                            .text_color(theme.primary),
                    )
                    .child(div().text_base().font_semibold().child(self.title))
                    .children(self.hint.map(|hint| {
                        div()
                            .text_sm()
                            .text_color(theme.muted_foreground)
                            .child(hint)
                    })),
            )
    }
}

/// The zoom level in the title bar ("110%"): a small ghost button that resets to 100%.
#[derive(IntoElement)]
pub struct ZoomIndicator {
    id: ElementId,
    text: SharedString,
    tooltip: SharedString,
    on_click: Option<super::OnClick>,
}

impl ZoomIndicator {
    /// `text` is the level as the language writes it; `tooltip` says a click resets it.
    pub fn new(
        id: impl Into<ElementId>,
        text: impl Into<SharedString>,
        tooltip: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            text: text.into(),
            tooltip: tooltip.into(),
            on_click: None,
        }
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(std::rc::Rc::new(handler));
        self
    }
}

impl RenderOnce for ZoomIndicator {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let mut button = ActionButton::ghost(self.id, self.text)
            .xsmall()
            .tooltip(self.tooltip);
        if let Some(handler) = self.on_click {
            button = button.on_click(move |event, window, cx| handler(event, window, cx));
        }
        button
    }
}
