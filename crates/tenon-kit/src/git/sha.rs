//! `ShortSha`: a commit id cut short, in the code font, optionally copyable or a link.

use std::ops::Range;
use std::rc::Rc;

use gpui_kit::component::{ActiveTheme as _, h_flex};
use gpui_kit::{
    App, ClickEvent, ClipboardItem, ElementId, HighlightStyle, IntoElement, ParentElement as _,
    RenderOnce, SharedString, Styled as _, StyledText, Window, div, prelude::FluentBuilder as _,
};

use crate::controls::{IconButton, Link};
use crate::foundations::Tint;
use crate::icons::Ph;

/// The length of ids in lists.
pub const SHORT_SHA: usize = 7;
/// The length of the id in the commit details.
pub const LONG_SHA: usize = 12;

/// The first `len` characters of `sha`.
pub fn short_sha(sha: &str, len: usize) -> &str {
    match sha.char_indices().nth(len) {
        Some((end, _)) => &sha[..end],
        None => sha,
    }
}

/// `text` with the byte `ranges` marked as search matches (a `warning` tint behind them).
pub fn marked(text: impl Into<SharedString>, ranges: &[Range<usize>], cx: &App) -> StyledText {
    let text = text.into();
    let len = text.len();
    let styled = StyledText::new(text.clone());
    let ranges: Vec<Range<usize>> = ranges
        .iter()
        .filter(|range| {
            range.start < range.end
                && range.end <= len
                && text.is_char_boundary(range.start)
                && text.is_char_boundary(range.end)
        })
        .cloned()
        .collect();
    if ranges.is_empty() {
        return styled;
    }
    let style = HighlightStyle {
        background_color: Some(Tint::Border.of(cx.theme().warning)),
        ..HighlightStyle::default()
    };
    styled.with_highlights(ranges.into_iter().map(|range| (range, style)))
}

type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// A commit id cut to [`SHORT_SHA`] characters (or [`ShortSha::length`]) in the code font,
/// `text_xs` and muted. [`ShortSha::copyable`] adds a copy button that puts the whole id
/// on the clipboard; [`ShortSha::on_click`] makes it a link (a parent in the details).
#[derive(IntoElement)]
pub struct ShortSha {
    id: ElementId,
    sha: SharedString,
    len: usize,
    copy_label: Option<SharedString>,
    on_click: Option<ClickHandler>,
    matched: usize,
    foreground: bool,
}

impl ShortSha {
    /// `sha` is the whole id.
    pub fn new(id: impl Into<ElementId>, sha: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            sha: sha.into(),
            len: SHORT_SHA,
            copy_label: None,
            on_click: None,
            matched: 0,
            foreground: false,
        }
    }

    /// How many characters show.
    pub fn length(mut self, len: usize) -> Self {
        self.len = len;
        self
    }

    /// Adds a copy button; `label` is its tooltip and accessible name ("Copy SHA").
    pub fn copyable(mut self, label: impl Into<SharedString>) -> Self {
        self.copy_label = Some(label.into());
        self
    }

    /// Makes the id a link.
    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }

    /// Marks the first `count` characters as a search match (ids match by their start).
    pub fn matched(mut self, count: usize) -> Self {
        self.matched = count;
        self
    }

    /// In the text color instead of the muted one (the details' id).
    pub fn foreground(mut self, foreground: bool) -> Self {
        self.foreground = foreground;
        self
    }
}

impl RenderOnce for ShortSha {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let mono = theme.mono_font_family.clone();
        let color = if self.foreground {
            theme.foreground
        } else {
            theme.muted_foreground
        };
        let short: SharedString = short_sha(&self.sha, self.len).to_owned().into();
        let matched = short_sha(&short, self.matched).len();
        let text = match self.on_click {
            Some(handler) => Link::new(self.id.clone(), short)
                .on_click(move |event, window, cx| handler(event, window, cx))
                .into_any_element(),
            None => marked(short, std::slice::from_ref(&(0..matched)), cx).into_any_element(),
        };
        let sha = self.sha;
        h_flex()
            .flex_none()
            .items_center()
            .gap_1()
            .text_xs()
            .child(div().font_family(mono).text_color(color).child(text))
            .when_some(self.copy_label, |this, label| {
                this.child(
                    IconButton::new(ElementId::from((self.id, "copy")), Ph::Copy, label)
                        .stop_propagation()
                        .on_click(move |_, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(sha.to_string()))
                        }),
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use super::short_sha;

    #[test]
    fn ids_are_cut_on_characters() {
        assert_eq!(short_sha("0123456789abcdef", 7), "0123456");
        assert_eq!(short_sha("abc", 7), "abc");
        assert_eq!(short_sha("abc", 0), "");
        assert_eq!(short_sha("çğışöü", 2), "çğ");
    }
}
