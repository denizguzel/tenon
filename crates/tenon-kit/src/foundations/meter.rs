//! `Meter`: a thin usage bar.

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::{
    App, IntoElement, ParentElement as _, RenderOnce, Styled as _, Window, div, relative,
};

use super::tokens::height;
use crate::theme::TenonColors;

/// A share of a whole as a bar: the track on the neutral well, the fill in the accent, or
/// in the warning color once the share reaches the warn threshold.
#[derive(Debug, IntoElement)]
pub struct Meter {
    value: f32,
    warn_at: Option<f32>,
}

impl Meter {
    /// `value` is 0..=1; anything else is clamped (NaN counts as 0).
    pub fn new(value: f32) -> Self {
        Self {
            value: clamp_share(value),
            warn_at: None,
        }
    }

    /// The share from which the fill turns to the warning color.
    pub fn warn_at(mut self, threshold: f32) -> Self {
        self.warn_at = Some(clamp_share(threshold));
        self
    }

    /// Whether the fill is in its warning state.
    pub fn is_warning(&self) -> bool {
        self.warn_at
            .is_some_and(|threshold| self.value >= threshold)
    }
}

/// `value` kept within 0..=1; NaN becomes 0.
pub fn clamp_share(value: f32) -> f32 {
    if value.is_nan() {
        0.
    } else {
        value.clamp(0., 1.)
    }
}

impl RenderOnce for Meter {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let fill = if self.is_warning() {
            theme.warning
        } else {
            theme.primary
        };
        div()
            .w_full()
            .h(height::METER)
            .rounded_full()
            .overflow_hidden()
            .bg(TenonColors::get(cx).well)
            .child(div().h_full().w(relative(self.value)).bg(fill))
    }
}

#[cfg(test)]
mod tests {
    use super::{Meter, clamp_share};

    #[test]
    fn clamps() {
        assert_eq!(clamp_share(-1.), 0.);
        assert_eq!(clamp_share(2.), 1.);
        assert_eq!(clamp_share(f32::NAN), 0.);
        assert_eq!(clamp_share(0.5), 0.5);
    }

    #[test]
    fn warns_from_threshold() {
        assert!(!Meter::new(0.7).warn_at(0.8).is_warning());
        assert!(Meter::new(0.8).warn_at(0.8).is_warning());
        assert!(!Meter::new(1.).is_warning());
    }
}
