//! Inline validation under a control.

use gpui_kit::component::{ActiveTheme as _, Icon, h_flex};
use gpui_kit::{
    App, IntoElement, ParentElement as _, RenderOnce, SharedString, Styled as _, Window,
};

use crate::foundations::tokens::icon;
use crate::icons::Ph;

/// What a message says about the value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Validation {
    /// Help: muted, no icon.
    #[default]
    Hint,
    /// The value works but may not be what is meant (warning).
    Warning,
    /// The value is wrong (danger).
    Error,
    /// The value checked out (success).
    Valid,
}

impl Validation {
    /// The icon in front of the text, if the level has one.
    pub fn icon(self) -> Option<Ph> {
        match self {
            Validation::Hint => None,
            Validation::Warning => Some(Ph::Warning),
            Validation::Error => Some(Ph::XCircle),
            Validation::Valid => Some(Ph::CheckCircle),
        }
    }
}

/// A line of `text_xs` under a control, colored by its [`Validation`] with an icon for
/// everything but a hint.
#[derive(IntoElement)]
pub struct ValidationMessage {
    level: Validation,
    text: SharedString,
}

impl ValidationMessage {
    pub fn new(level: Validation, text: impl Into<SharedString>) -> Self {
        Self {
            level,
            text: text.into(),
        }
    }

    pub fn hint(text: impl Into<SharedString>) -> Self {
        Self::new(Validation::Hint, text)
    }

    pub fn warning(text: impl Into<SharedString>) -> Self {
        Self::new(Validation::Warning, text)
    }

    pub fn error(text: impl Into<SharedString>) -> Self {
        Self::new(Validation::Error, text)
    }

    pub fn valid(text: impl Into<SharedString>) -> Self {
        Self::new(Validation::Valid, text)
    }
}

impl RenderOnce for ValidationMessage {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let color = match self.level {
            Validation::Hint => theme.muted_foreground,
            Validation::Warning => theme.warning,
            Validation::Error => theme.danger,
            Validation::Valid => theme.success,
        };
        h_flex()
            .gap_1()
            .items_start()
            .text_xs()
            .text_color(color)
            .children(
                self.level
                    .icon()
                    .map(|ph| Icon::new(ph).size(icon::SMALL).text_color(color)),
            )
            .child(self.text)
    }
}
