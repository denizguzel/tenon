//! A labeled form field.

use gpui_kit::component::{ActiveTheme as _, v_flex};
use gpui_kit::{
    AnyElement, App, ElementId, FontWeight, InteractiveElement as _, IntoElement, ParentElement,
    RenderOnce, Role, SharedString, StatefulInteractiveElement as _, Styled as _,
    TestSupportExt as _, Window, div, prelude::FluentBuilder as _,
};

/// A control with its label above it (`text_xs`, medium, muted, so the values stand out),
/// and an optional hint or error under it. The error replaces the hint.
#[derive(IntoElement)]
pub struct Field {
    label: SharedString,
    hint: Option<SharedString>,
    error: Option<SharedString>,
    children: Vec<AnyElement>,
}

impl Field {
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            hint: None,
            error: None,
            children: Vec::new(),
        }
    }

    /// Muted help under the control.
    pub fn hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    /// What is wrong with the value, in the danger color; shown instead of the hint.
    pub fn error(mut self, error: impl Into<SharedString>) -> Self {
        self.error = Some(error.into());
        self
    }
}

impl ParentElement for Field {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for Field {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let (muted, danger) = (theme.muted_foreground, theme.danger);
        let note = match (self.error, self.hint) {
            (Some(error), _) => Some((error, danger)),
            (None, Some(hint)) => Some((hint, muted)),
            (None, None) => None,
        };
        v_flex()
            .id(ElementId::from(SharedString::from(format!(
                "field-{}",
                self.label
            ))))
            .test_support()
            .role(Role::Group)
            .aria_label(self.label.clone())
            .w_full()
            .gap_1()
            .child(
                div()
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(muted)
                    .child(self.label),
            )
            .children(self.children)
            .when_some(note, |this, (text, color)| {
                this.child(div().text_xs().text_color(color).child(text))
            })
    }
}
