//! The number stepper.

use std::rc::Rc;

use gpui_kit::component::{ActiveTheme as _, Icon, h_flex};
use gpui_kit::{
    App, ElementId, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, Window, div,
    prelude::FluentBuilder as _,
};

use crate::foundations::Tint;
use crate::foundations::tokens::{height, icon, width};
use crate::icons::Ph;

/// The value after `direction` (+1 or -1) steps of `step` from `value`, kept within
/// `min..=max`. A `value` outside the range snaps to it first, so a stale value never makes
/// a step go the wrong way.
pub fn step_value(value: i32, direction: i32, step: i32, min: i32, max: i32) -> i32 {
    let (min, max) = (min.min(max), max.max(min));
    value
        .clamp(min, max)
        .saturating_add(direction.signum().saturating_mul(step.max(1)))
        .clamp(min, max)
}

type ChangeHandler = Rc<dyn Fn(i32, &mut Window, &mut App)>;

/// A number with a − and a + button at its sides (the code font size). The caller keeps the
/// value and passes it back in; `on_change` gets the next one, already within the range.
#[derive(IntoElement)]
pub struct Stepper {
    id: ElementId,
    value: i32,
    decrease_label: SharedString,
    increase_label: SharedString,
    value_label: Option<SharedString>,
    min: i32,
    max: i32,
    step: i32,
    disabled: bool,
    on_change: Option<ChangeHandler>,
}

impl Stepper {
    /// `decrease_label` and `increase_label` name the two buttons ("Decrease code font
    /// size"); they are the buttons' accessible names and tooltips.
    pub fn new(
        id: impl Into<ElementId>,
        value: i32,
        decrease_label: impl Into<SharedString>,
        increase_label: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            value,
            decrease_label: decrease_label.into(),
            increase_label: increase_label.into(),
            value_label: None,
            min: i32::MIN,
            max: i32::MAX,
            step: 1,
            disabled: false,
            on_change: None,
        }
    }

    /// The range the value stays within.
    pub fn range(mut self, min: i32, max: i32) -> Self {
        self.min = min;
        self.max = max;
        self
    }

    /// How much one click changes the value (at least 1).
    pub fn step(mut self, step: i32) -> Self {
        self.step = step.max(1);
        self
    }

    /// The accessible name of the value in the middle ("Code font size").
    pub fn value_label(mut self, label: impl Into<SharedString>) -> Self {
        self.value_label = Some(label.into());
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn on_change(mut self, handler: impl Fn(i32, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for Stepper {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let (min, max) = (self.min.min(self.max), self.max.max(self.min));
        let value = self.value;
        let button = |suffix: &'static str, glyph: Ph, label: SharedString, direction: i32| {
            let can_step = !self.disabled
                && if direction < 0 {
                    value > min
                } else {
                    value < max
                };
            let hover = theme.list_hover;
            let (foreground, muted) = (theme.foreground, theme.muted_foreground);
            let step = self.step;
            let handler = self.on_change.clone();
            div()
                .id((self.id.clone(), suffix))
                .test_support()
                .role(Role::Button)
                .aria_label(label.clone())
                .flex()
                .items_center()
                .justify_center()
                .size(height::STEPPER)
                .text_color(muted)
                .when(can_step, |this| {
                    this.cursor_pointer()
                        .hover(move |style| style.bg(hover).text_color(foreground))
                })
                .when(!can_step, |this| {
                    this.opacity(Tint::Disabled.alpha()).cursor_default()
                })
                .when_some(handler.filter(|_| can_step), |this, handler| {
                    this.on_click(move |_, window, cx| {
                        handler(step_value(value, direction, step, min, max), window, cx)
                    })
                })
                .tooltip(move |window, cx| {
                    gpui_kit::component::tooltip::Tooltip::new(label.clone()).build(window, cx)
                })
                .child(Icon::new(glyph).size(icon::SMALL))
        };
        h_flex()
            .id(self.id.clone())
            .flex_none()
            .items_center()
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.input)
            .overflow_hidden()
            .child(button(
                "decrease",
                Ph::Minus,
                self.decrease_label.clone(),
                -1,
            ))
            .child(
                div()
                    .id((self.id.clone(), "value"))
                    .test_support()
                    .role(Role::SpinButton)
                    .when_some(self.value_label.clone(), |this, label| {
                        this.aria_label(label)
                    })
                    .flex()
                    .items_center()
                    .justify_center()
                    .min_w(width::STEPPER_VALUE)
                    .h(height::STEPPER)
                    .px_1()
                    .border_x_1()
                    .border_color(theme.input)
                    .text_sm()
                    .text_color(theme.foreground)
                    .child(value.to_string()),
            )
            .child(button("increase", Ph::Plus, self.increase_label.clone(), 1))
    }
}

#[cfg(test)]
mod tests {
    use super::step_value;

    #[test]
    fn steps_within_range() {
        assert_eq!(step_value(13, 1, 1, 9, 24), 14);
        assert_eq!(step_value(13, -1, 2, 9, 24), 11);
    }

    #[test]
    fn stops_at_the_ends() {
        assert_eq!(step_value(24, 1, 1, 9, 24), 24);
        assert_eq!(step_value(9, -1, 1, 9, 24), 9);
        assert_eq!(step_value(23, 1, 5, 9, 24), 24);
    }

    #[test]
    fn stale_values_snap_into_range() {
        assert_eq!(step_value(100, -1, 1, 9, 24), 23);
        assert_eq!(step_value(0, 1, 1, 9, 24), 10);
        assert_eq!(step_value(i32::MAX, 1, 1, 0, i32::MAX), i32::MAX);
    }

    #[test]
    fn zero_step_counts_as_one_and_swapped_range_is_fixed() {
        assert_eq!(step_value(5, 1, 0, 0, 10), 6);
        assert_eq!(step_value(5, 1, 1, 10, 0), 6);
    }
}
