//! `CountPill`: a number on a small pill, one recipe for the rail, the toolbar and tabs.

use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme as _, StyledExt as _};
use gpui_kit::{
    App, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div, rems,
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

/// `tooltip` followed by `count` when a pill shows `count` capped (`Local Changes · 1234`),
/// for an element that holds a [`CountPill`] with its own tooltip turned off.
pub fn with_count(tooltip: SharedString, count: usize, cap: usize) -> SharedString {
    if count > cap {
        format!("{tooltip} · {count}").into()
    } else {
        tooltip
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
/// caller positions it (absolutely, over an icon, or in a row). A count above the cap shows the
/// real number in a tooltip.
#[derive(Debug, IntoElement)]
pub struct CountPill {
    count: usize,
    cap: usize,
    kind: CountKind,
    show_zero: bool,
    tooltip: bool,
}

impl CountPill {
    /// A pill for `count`, in the [`CountKind::Rail`] look.
    pub fn new(count: usize) -> Self {
        Self {
            count,
            cap: DEFAULT_CAP,
            kind: CountKind::default(),
            show_zero: false,
            tooltip: true,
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

    /// Whether a capped count shows the real one in a tooltip (on by default). Off where the
    /// element around it has a tooltip of its own, which should then say the count
    /// ([`with_count`]): two tooltips at one spot take turns.
    pub fn tooltip(mut self, tooltip: bool) -> Self {
        self.tooltip = tooltip;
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
        let count = self.count;
        // The id tooltips need; the look keeps the rail's pill apart from a list's.
        let id = SharedString::from(format!("count-pill-{:?}", self.kind));
        let capped = count > self.cap && self.tooltip;
        let pill = div()
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .font_semibold()
            .child(text);
        let pill = match self.kind {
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
        };
        if !capped {
            return pill.into_any_element();
        }
        // A capped count tells the real one on hover.
        pill.id((id, count))
            .tooltip(move |window, cx| Tooltip::new(count.to_string()).build(window, cx))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{count_text, with_count};

    #[test]
    fn caps() {
        assert_eq!(count_text(0, 999), "0");
        assert_eq!(count_text(999, 999), "999");
        assert_eq!(count_text(1000, 999), "999+");
        assert_eq!(count_text(100, 99), "99+");
    }

    #[test]
    fn tooltip_says_capped_counts() {
        assert_eq!(with_count("Changes".into(), 999, 999).as_ref(), "Changes");
        assert_eq!(
            with_count("Changes".into(), 1234, 999).as_ref(),
            "Changes · 1234"
        );
    }
}
