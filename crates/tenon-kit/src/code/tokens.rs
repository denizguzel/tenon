//! The code area's sizes and the metrics of the code font. They stay here because they
//! measure code in the code font, which only this area lays out; bars and headers use
//! [`crate::foundations::tokens::height`] (`ROW`, `PANE_HEADER`, so their hairlines meet a
//! pane's) and the gutter's bars [`crate::foundations::tokens::stroke`].

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::{App, Font, Pixels, Rems, Window, font, rems};

/// The line height of code as a multiple of the code font size (the kit's diff uses the
/// same), so code reads alike in the diff, a file and the merge editor.
pub const LINE_HEIGHT: f32 = 1.6;

/// A code character's width as a share of the font size, for when the font cannot be
/// measured.
pub const CHAR_WIDTH: f32 = 0.6;

/// A line number column's padding (both sides together), in rems.
pub const NUMBER_PADDING: Rems = rems(0.75);

/// The column for the `+`/`−` sign.
pub const SIGN_COLUMN: Rems = rems(1.);

/// The slot for a line's selection checkbox.
pub const CHECKBOX_SLOT: Rems = rems(1.25);

/// The gap between two merge columns, where a conflict's take and ignore buttons stand.
pub const MERGE_GUTTER: Rems = rems(3.25);

/// Blame's column left of the code.
pub const BLAME_COLUMN: Rems = rems(18.);

/// The height of a preview's band of pictures above its text (an SVG).
pub const PICTURE_BAND: Rems = rems(18.);

/// The sizes code is laid out with in a window, from the code font size and the zoom.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CodeMetrics {
    /// The code font's size.
    pub font_size: Pixels,
    /// One line's height.
    pub line_height: Pixels,
    /// The width of one character of the code font.
    pub char_width: Pixels,
    /// The window's rem, for paddings.
    pub rem: Pixels,
}

impl CodeMetrics {
    /// The metrics in `window`: the code font size follows the zoom through the rem, as
    /// in the kit's diff.
    pub fn new(window: &Window, cx: &App) -> Self {
        let theme = cx.theme();
        let rem = window.rem_size();
        let font_size = rem * (f32::from(theme.mono_font_size) / 16.);
        let code_font: Font = font(theme.mono_font_family.clone());
        let text = cx.text_system();
        let char_width = text
            .ch_width(text.resolve_font(&code_font), font_size)
            .unwrap_or(font_size * CHAR_WIDTH);
        Self::with(rem, font_size, char_width)
    }

    /// Metrics from known sizes, where no window is at hand (tests, rows laid out ahead).
    pub fn with(rem: Pixels, font_size: Pixels, char_width: Pixels) -> Self {
        Self {
            font_size,
            line_height: font_size * LINE_HEIGHT,
            char_width,
            rem,
        }
    }

    /// The width of a line number column for numbers up to `digits` digits.
    pub fn number_width(&self, digits: usize) -> Pixels {
        self.char_width * digits.max(1) as f32 + NUMBER_PADDING.to_pixels(self.rem)
    }
}

/// How many digits `largest` has: size a gutter once for the file's last line number, so
/// its width never jumps while scrolling.
pub fn digits(largest: usize) -> usize {
    let mut digits = 1;
    let mut rest = largest / 10;
    while rest > 0 {
        digits += 1;
        rest /= 10;
    }
    digits
}

#[cfg(test)]
mod tests {
    use gpui_kit::px;

    use super::*;

    #[test]
    fn counts_digits() {
        assert_eq!(digits(0), 1);
        assert_eq!(digits(9), 1);
        assert_eq!(digits(10), 2);
        assert_eq!(digits(999), 3);
        assert_eq!(digits(1000), 4);
        assert_eq!(digits(usize::MAX), usize::MAX.to_string().len());
    }

    #[test]
    fn number_column_grows_with_digits() {
        let metrics = CodeMetrics::with(px(15.), px(13.), px(8.));
        assert_eq!(metrics.line_height, px(13. * LINE_HEIGHT));
        assert!(metrics.number_width(4) > metrics.number_width(3));
        assert_eq!(metrics.number_width(0), metrics.number_width(1));
    }
}
