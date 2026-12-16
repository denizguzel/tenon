//! `CountPill`: a number on a small pill, one recipe for the rail, the toolbar and tabs.

use gpui_kit::component::{ActiveTheme as _, StyledExt as _};
use gpui_kit::{
    App, IntoElement, ParentElement as _, RenderOnce, SharedString, Styled as _, Window, div, rems,
};

use super::tokens::{Tint, font, height, space};

/// The default cap: counts above show as `999+`.
pub const DEFAULT_CAP: usize = 999;

/// `count` as shown, capped: `7`, `999`, `999+`.
pub fn count_text(count: usize, cap: usize) -> String {
    if count > cap {
        format!("{cap}+")
    } else {
        count.to_string()
    }
}

/// Where a pill sits, which sets its look.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CountKind {
    /// On the view rail's icons: accent fill, 1rem.
    #[default]
    Rail,
    /// On a toolbar button (Pull, Push): accent fill, a little smaller.
    Toolbar,
    /// Inside a tab or a group header: a tint of the text color, square-ish.
    Tab,
}

/// A count on a pill. A count of 0 draws nothing unless [`CountPill::show_zero`] is set. The
/// caller positions it (absolutely, over an icon, or in a row).
#[derive(Debug, IntoElement)]
pub struct CountPill {
    count: usize,
    cap: usize,
    kind: CountKind,
    show_zero: bool,
}

impl CountPill {
    /// A pill for `count`, in the [`CountKind::Rail`] look.
    pub fn new(count: usize) -> Self {
        Self {
            count,
            cap: DEFAULT_CAP,
            kind: CountKind::default(),
            show_zero: false,
        }
    }

    pub fn kind(mut self, kind: CountKind) -> Self {
        self.kind = kind;
        self
    }

    /// The largest count shown as itself.
    pub fn cap(mut self, cap: usize) -> Self {
        self.cap = cap;
        self
    }

    pub fn show_zero(mut self, show_zero: bool) -> Self {
        self.show_zero = show_zero;
        self
    }
}

impl RenderOnce for CountPill {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        if self.count == 0 && !self.show_zero {
            return div().into_any_element();
        }
        let theme = cx.theme();
        let text: SharedString = count_text(self.count, self.cap).into();
        let pill = div()
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .font_semibold()
            .child(text);
        match self.kind {
            CountKind::Rail => pill
                .min_w(height::BADGE_SMALL)
                .h(height::BADGE_SMALL)
                .px_1()
                .rounded_full()
                .text_size(font::COUNT)
                .bg(theme.primary)
                .text_color(theme.primary_foreground),
            CountKind::Toolbar => pill
                .min_w(height::COUNT_TOOLBAR)
                .h(height::COUNT_TOOLBAR)
                .px(rems(space::XS))
                .rounded_full()
                .text_size(font::COUNT)
                .bg(theme.primary)
                .text_color(theme.primary_foreground),
            CountKind::Tab => pill
                .h(height::BADGE_SMALL)
                .min_w(height::BADGE_SMALL)
                .px_1()
                .rounded(theme.radius)
                .text_xs()
                .bg(Tint::Strong.of(theme.foreground))
                .text_color(theme.foreground),
        }
        .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::count_text;

    #[test]
    fn caps() {
        assert_eq!(count_text(0, 999), "0");
        assert_eq!(count_text(999, 999), "999");
        assert_eq!(count_text(1000, 999), "999+");
        assert_eq!(count_text(100, 99), "99+");
    }
}
