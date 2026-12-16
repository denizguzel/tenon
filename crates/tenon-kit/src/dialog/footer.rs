//! A dialog's buttons.

use gpui_kit::component::{
    ActiveTheme as _,
    dialog::{DialogAction, DialogClose, DialogFooter as KitFooter},
    h_flex,
};
use gpui_kit::{
    AnyElement, App, IntoElement, ParentElement as _, RenderOnce, SharedString, Styled as _,
    Window, div, prelude::FluentBuilder as _, px,
};

use super::DIALOG_PADDING;
use crate::controls::{ActionButton, ButtonKind};
use crate::foundations::tokens::radius;
use crate::theme::TenonColors;

/// A dialog's buttons on a band of their own: it reaches the dialog's edges and bottom, on
/// [`TenonColors::band`] under a hairline (a muted fill would vanish on the dark popover),
/// so the card reads as content above its actions. The buttons are [`ActionButton`]s.
///
/// - [`Self::confirm`]: Cancel (ghost), then the action at the right, which confirms the
///   dialog (`Dialog::on_ok`). [`Self::enabled`] greys it out; [`Self::danger`] makes it
///   destructive.
/// - [`Self::close`]: a lone Close (ghost, or primary with [`Self::primary`]) for dialogs that only show something.
/// - [`Self::start`]: content at the left of the band (a checkbox, a status, a link).
/// - [`Self::secondary`]: one more button before the actions (Copy beside Close).
///
/// Give it to `Dialog::footer`. Its negative margins undo gpui-kit's 16px padding.
#[derive(IntoElement)]
pub struct DialogFooter {
    cancel: Option<SharedString>,
    action: Option<SharedString>,
    close: Option<SharedString>,
    enabled: bool,
    danger: bool,
    primary_close: bool,
    start: Option<AnyElement>,
    secondary: Option<AnyElement>,
    bleed: bool,
}

impl DialogFooter {
    fn empty() -> Self {
        Self {
            cancel: None,
            action: None,
            close: None,
            enabled: true,
            danger: false,
            primary_close: false,
            start: None,
            secondary: None,
            bleed: true,
        }
    }

    /// Cancel and the action, with the texts to show.
    pub fn confirm(cancel: impl Into<SharedString>, action: impl Into<SharedString>) -> Self {
        Self {
            cancel: Some(cancel.into()),
            action: Some(action.into()),
            ..Self::empty()
        }
    }

    /// Only a Close button.
    pub fn close(close: impl Into<SharedString>) -> Self {
        Self {
            close: Some(close.into()),
            ..Self::empty()
        }
    }

    /// Whether the action can be pressed; `true` by default.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Marks the action as destructive (Delete, Force push).
    pub fn danger(mut self, danger: bool) -> Self {
        self.danger = danger;
        self
    }

    /// Draws a lone Close as the primary button, for a dialog whose only action is to be
    /// done with it (an output, About). No effect on [`Self::confirm`].
    pub fn primary(mut self, primary: bool) -> Self {
        self.primary_close = primary;
        self
    }

    /// Content at the left edge of the band.
    pub fn start(mut self, content: impl IntoElement) -> Self {
        self.start = Some(content.into_any_element());
        self
    }

    /// A button of its own next to the actions, before them (Copy beside Close).
    pub fn secondary(mut self, button: impl IntoElement) -> Self {
        self.secondary = Some(button.into_any_element());
        self
    }

    /// Whether the band reaches over the dialog's 16px padding (`true` by default). Turn it
    /// off to draw the footer outside a dialog, as the gallery does.
    pub fn bleed(mut self, bleed: bool) -> Self {
        self.bleed = bleed;
        self
    }
}

/// Keeps a button at its natural width; `DialogClose` and `DialogAction` fill the footer
/// otherwise, which makes the primary button a wide slab.
fn slot(button: impl IntoElement) -> impl IntoElement {
    div().flex_none().min_w_20().child(button)
}

impl RenderOnce for DialogFooter {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let edge = px(DIALOG_PADDING);
        let mut buttons = KitFooter::new();
        if let Some(button) = self.secondary {
            buttons = buttons.child(slot(button));
        }
        if let Some(label) = self.close {
            let kind = if self.primary_close {
                ButtonKind::Primary
            } else {
                ButtonKind::Ghost
            };
            buttons = buttons.child(slot(
                DialogClose::new().child(ActionButton::new("dialog-close", label).kind(kind)),
            ));
        }
        if let Some(label) = self.cancel {
            buttons = buttons.child(slot(
                DialogClose::new().child(ActionButton::ghost("dialog-cancel", label)),
            ));
        }
        if let Some(label) = self.action {
            let kind = if self.danger {
                ButtonKind::Danger
            } else {
                ButtonKind::Primary
            };
            buttons = buttons.child(slot(
                DialogAction::new().child(
                    ActionButton::new("dialog-ok", label)
                        .kind(kind)
                        .disabled(!self.enabled),
                ),
            ));
        }
        h_flex()
            .items_center()
            .gap_3()
            .when(self.bleed, |this| this.mx(-edge).mb(-edge).mt_1())
            .px(edge)
            .py_3()
            .bg(TenonColors::of(theme).band)
            .border_t_1()
            .border_color(theme.border)
            .rounded_b(radius::inner(theme.radius_lg))
            .when_some(self.start, |this, start| {
                this.child(div().flex_1().min_w_0().child(start))
            })
            .child(div().flex().flex_1().justify_end().child(buttons))
    }
}
