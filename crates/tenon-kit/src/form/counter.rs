//! The length counter of a subject line.

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::{App, IntoElement, ParentElement as _, RenderOnce, Styled as _, Window, div};

/// How a text compares with its limits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LengthLevel {
    /// Within the soft limit.
    Normal,
    /// Past the soft limit (git's convention keeps a subject within 50).
    Long,
    /// Past the hard limit (72).
    TooLong,
}

/// The level of `count` characters against a soft and a hard limit (a text exactly at a
/// limit is still within it).
pub fn length_level(count: usize, soft: usize, hard: usize) -> LengthLevel {
    if count > hard {
        LengthLevel::TooLong
    } else if count > soft {
        LengthLevel::Long
    } else {
        LengthLevel::Normal
    }
}

/// A character count that turns warning past `soft` and danger past `hard`.
#[derive(IntoElement)]
pub struct LengthCounter {
    count: usize,
    soft: usize,
    hard: usize,
}

impl LengthCounter {
    pub fn new(count: usize, soft: usize, hard: usize) -> Self {
        Self { count, soft, hard }
    }
}

impl RenderOnce for LengthCounter {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let color = match length_level(self.count, self.soft, self.hard) {
            LengthLevel::Normal => theme.muted_foreground,
            LengthLevel::Long => theme.warning,
            LengthLevel::TooLong => theme.danger,
        };
        div()
            .text_xs()
            .text_color(color)
            .child(self.count.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels() {
        assert_eq!(length_level(0, 50, 72), LengthLevel::Normal);
        assert_eq!(length_level(50, 50, 72), LengthLevel::Normal);
        assert_eq!(length_level(51, 50, 72), LengthLevel::Long);
        assert_eq!(length_level(72, 50, 72), LengthLevel::Long);
        assert_eq!(length_level(73, 50, 72), LengthLevel::TooLong);
    }
}
