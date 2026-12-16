//! The named dialog widths.

use gpui_kit::{App, Pixels};

use crate::theme::zoomed;

/// How wide a dialog is. Every dialog uses one of these instead of its own number.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum DialogWidth {
    /// 420: a question or one short field.
    Small,
    /// 520: the default for forms.
    #[default]
    Form,
    /// 680: forms with side by side columns, or long values.
    Wide,
    /// 860: large modals with lists and previews.
    Large,
}

impl DialogWidth {
    /// The width in pixels at 100% zoom.
    pub const fn base(self) -> f32 {
        match self {
            Self::Small => 420.,
            Self::Form => 520.,
            Self::Wide => 680.,
            Self::Large => 860.,
        }
    }

    /// The width at the window's zoom, to give to `Dialog::w`.
    pub fn pixels(self, cx: &App) -> Pixels {
        zoomed(self.base(), cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn widths_grow() {
        let all = [
            DialogWidth::Small,
            DialogWidth::Form,
            DialogWidth::Wide,
            DialogWidth::Large,
        ];
        assert!(all.windows(2).all(|pair| pair[0].base() < pair[1].base()));
        assert_eq!(DialogWidth::default().base(), 520.);
    }
}
