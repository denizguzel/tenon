//! The command palette's layout: [`PaletteFrame`] (input on top, grouped results, a hint
//! band at the bottom), [`PaletteSection`] and [`PaletteRow`]. The app owns the query, the
//! matching and the selection; these draw them.

use std::ops::Range;
use std::rc::Rc;

use gpui_kit::component::{ActiveTheme as _, Icon, StyledExt as _, h_flex, v_flex};
use gpui_kit::{
    AnyElement, App, ClickEvent, Div, ElementId, FontWeight, HighlightStyle, Hsla,
    InteractiveElement as _, IntoElement, ParentElement, Rems, RenderOnce, Role, ScrollHandle,
    SharedString, StatefulInteractiveElement as _, Styled as _, StyledText, TestSupportExt as _,
    Window, div, prelude::FluentBuilder as _, rems,
};

use crate::foundations::Kbd;
use crate::foundations::tokens::{height, icon, space};
use crate::icons::Ph;
use crate::theme::TenonColors;

/// The byte ranges of `text` a fuzzy `query` matched: each query character in order, ignoring
/// case, taking the earliest matches; neighbors are merged into one range. Empty when the
/// query is empty or not every character is found. Feed it to [`PaletteRow::highlights`].
pub fn subsequence_ranges(text: &str, query: &str) -> Vec<Range<usize>> {
    let mut wanted = query
        .chars()
        .filter(|c| !c.is_whitespace())
        .flat_map(char::to_lowercase)
        .peekable();
    if wanted.peek().is_none() {
        return Vec::new();
    }
    let mut ranges: Vec<Range<usize>> = Vec::new();
    for (start, c) in text.char_indices() {
        let Some(&next) = wanted.peek() else { break };
        let mut lower = c.to_lowercase();
        if lower.next() == Some(next) && lower.next().is_none() {
            wanted.next();
            let range = start..start + c.len_utf8();
            match ranges.last_mut() {
                Some(last) if last.end == range.start => last.end = range.end,
                _ => ranges.push(range),
            }
        }
    }
    if wanted.peek().is_some() {
        Vec::new()
    } else {
        ranges
    }
}

type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// One result: an icon (or the environment's logo), the title with the matched letters
/// marked, muted secondary text (a path, a parent folder), and a shortcut at the end.
#[derive(IntoElement)]
pub struct PaletteRow {
    id: ElementId,
    title: SharedString,
    icon: Option<Ph>,
    logo: bool,
    detail: Option<SharedString>,
    shortcut: Option<SharedString>,
    highlights: Vec<Range<usize>>,
    long_title: bool,
    trailing: Vec<AnyElement>,
    selected: bool,
    on_click: Option<ClickHandler>,
}

impl PaletteRow {
    /// `id` must be unique among the rows.
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            icon: None,
            logo: false,
            detail: None,
            shortcut: None,
            highlights: Vec::new(),
            long_title: false,
            trailing: Vec::new(),
            selected: false,
            on_click: None,
        }
    }

    /// The icon before the title, muted.
    pub fn icon(mut self, icon: Ph) -> Self {
        self.icon = Some(icon);
        self.logo = false;
        self
    }

    /// A logo (the environment's) before the title, in the text color, not muted.
    pub fn logo(mut self, logo: Ph) -> Self {
        self.icon = Some(logo);
        self.logo = true;
        self
    }

    /// Muted text after the title: a repository's parent folder, a branch's last commit.
    pub fn detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    /// The shortcut at the right, written for the platform ("Ctrl+Shift+M").
    pub fn shortcut(mut self, shortcut: impl Into<SharedString>) -> Self {
        self.shortcut = Some(shortcut.into());
        self
    }

    /// Byte ranges of the title to mark as matched (see [`subsequence_ranges`]).
    pub fn highlights(mut self, ranges: Vec<Range<usize>>) -> Self {
        self.highlights = ranges;
        self
    }

    /// The title is long (a commit's subject): it shrinks with an ellipsis and the detail
    /// keeps its size, instead of the other way round.
    pub fn long_title(mut self, long: bool) -> Self {
        self.long_title = long;
        self
    }

    /// A mark at the right, before the shortcut (a branch's `SyncChip`); call again for each.
    pub fn trailing(mut self, element: impl IntoElement) -> Self {
        self.trailing.push(element.into_any_element());
        self
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for PaletteRow {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let (muted, hover, active, primary, radius) = (
            theme.muted_foreground,
            theme.list_hover,
            theme.list_active,
            theme.primary,
            theme.radius,
        );
        let title = {
            let style = HighlightStyle {
                color: Some(primary),
                font_weight: Some(FontWeight::SEMIBOLD),
                ..HighlightStyle::default()
            };
            let styled = StyledText::new(self.title.clone());
            if self.highlights.is_empty() {
                styled
            } else {
                styled.with_highlights(self.highlights.into_iter().map(|range| (range, style)))
            }
        };
        let (selected, long_title, logo) = (self.selected, self.long_title, self.logo);
        h_flex()
            .id(self.id)
            .test_support()
            .role(Role::ListBoxOption)
            .aria_label(self.title.clone())
            .w_full()
            .h(height::COMMIT_ROW)
            .px_2()
            .gap_2()
            .items_center()
            .rounded(radius)
            .text_sm()
            .cursor_pointer()
            .hover(move |this| this.bg(hover))
            .when(selected, move |this| this.bg(active))
            .when_some(self.icon, move |this, ph| {
                this.child(
                    Icon::new(ph)
                        .size(icon::DEFAULT)
                        .flex_none()
                        .when(!logo, move |icon| icon.text_color(muted)),
                )
            })
            .child(if long_title {
                div().min_w_0().truncate().child(title)
            } else {
                div().flex_none().child(title)
            })
            .when_some(self.detail, move |this, detail| {
                let detail = div()
                    .min_w_0()
                    .truncate()
                    .text_sm()
                    .text_color(muted)
                    .child(detail);
                this.child(if long_title {
                    detail.flex_none()
                } else {
                    detail
                })
            })
            .child(div().flex_1())
            .children(self.trailing)
            .when_some(self.shortcut, |this, shortcut| {
                this.child(Kbd::new(&shortcut))
            })
            .when_some(self.on_click, |this, handler| {
                this.on_click(move |event, window, cx| handler(event, window, cx))
            })
    }
}

/// A group of results under a small label ("Actions", "Go to").
#[derive(IntoElement)]
pub struct PaletteSection {
    label: SharedString,
    rows: Vec<AnyElement>,
}

impl PaletteSection {
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            rows: Vec::new(),
        }
    }

    pub fn row(mut self, row: PaletteRow) -> Self {
        self.rows.push(row.into_any_element());
        self
    }

    pub fn rows(mut self, rows: impl IntoIterator<Item = PaletteRow>) -> Self {
        self.rows
            .extend(rows.into_iter().map(IntoElement::into_any_element));
        self
    }

    /// How many rows the section has.
    pub fn len(&self) -> usize {
        self.rows.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }
}

/// A section's small label.
fn heading(label: SharedString, muted: Hsla) -> Div {
    div()
        .px_2()
        .pt_2()
        .pb_1()
        .text_xs()
        .font_medium()
        .text_color(muted)
        .child(label)
}

impl RenderOnce for PaletteSection {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        v_flex()
            .w_full()
            .child(heading(self.label, muted))
            .children(self.rows)
    }
}

/// The palette's panel: the input on top, the results (sections) in a scrolling list, and
/// a hint band at the bottom. It is only the layout: the app owns the query and selection.
#[derive(IntoElement)]
pub struct PaletteFrame {
    input: AnyElement,
    sections: Vec<PaletteSection>,
    scroll: Option<ScrollHandle>,
    reveal: Option<usize>,
    empty: Option<SharedString>,
    footer: Option<PaletteRow>,
    hint_lines: Vec<SharedString>,
    hints: Vec<SharedString>,
    width: Rems,
    max_results: Rems,
}

impl PaletteFrame {
    /// `input` is the query field (a gpui-kit `Input`, a `SearchField`).
    pub fn new(input: impl IntoElement) -> Self {
        Self {
            input: input.into_any_element(),
            sections: Vec::new(),
            scroll: None,
            reveal: None,
            empty: None,
            footer: None,
            hint_lines: Vec::new(),
            hints: Vec::new(),
            width: rems(40.),
            max_results: rems(24.),
        }
    }

    pub fn section(mut self, section: PaletteSection) -> Self {
        if !section.is_empty() {
            self.sections.push(section);
        }
        self
    }

    /// Tracks the results' scrolling in `handle`, which the app keeps (in its view's state)
    /// so [`Self::reveal`] can act on it.
    pub fn scroll(mut self, handle: &ScrollHandle) -> Self {
        self.scroll = Some(handle.clone());
        self
    }

    /// Scrolls the results, on this draw, by the least that shows row `row` (counted over
    /// all sections, from 0) in full. Pass it only when the selection moved, or the wheel
    /// would be undone at every draw. Needs [`Self::scroll`].
    pub fn reveal(mut self, row: usize) -> Self {
        self.reveal = Some(row);
        self
    }

    /// What shows when no section has a row ("No matches").
    pub fn empty(mut self, text: impl Into<SharedString>) -> Self {
        self.empty = Some(text.into());
        self
    }

    /// A row under the results that stays in place while they scroll ("New branch…"). It is
    /// not one of the rows [`Self::reveal`] counts.
    pub fn footer(mut self, row: PaletteRow) -> Self {
        self.footer = Some(row);
        self
    }

    /// A line of its own in the hint band (what the prefixes do), above the key hints.
    pub fn hint_line(mut self, text: impl Into<SharedString>) -> Self {
        self.hint_lines.push(text.into());
        self
    }

    /// One key hint in the band's last row ("Enter to run"); call it once per hint.
    pub fn hint(mut self, text: impl Into<SharedString>) -> Self {
        self.hints.push(text.into());
        self
    }

    /// The panel's width, 40rem by default.
    pub fn width(mut self, width: Rems) -> Self {
        self.width = width;
        self
    }
}

impl RenderOnce for PaletteFrame {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let (border, popover, foreground, muted, band) = (
            theme.border,
            theme.popover,
            theme.popover_foreground,
            theme.muted_foreground,
            TenonColors::of(theme).band,
        );
        let has_results = !self.sections.is_empty();
        // The results are one flat list (a heading, then its rows, section after section) so
        // that a scroll handle can address a row as a child.
        let mut reveal_child = None;
        let mut children: Vec<AnyElement> = Vec::new();
        let mut row_ix = 0;
        for section in self.sections {
            children.push(heading(section.label, muted).into_any_element());
            for row in section.rows {
                if self.reveal == Some(row_ix) {
                    reveal_child = Some(children.len());
                }
                children.push(row);
                row_ix += 1;
            }
        }
        if let (Some(handle), Some(child)) = (&self.scroll, reveal_child) {
            handle.scroll_to_item(child);
        }
        let has_hints = !self.hints.is_empty() || !self.hint_lines.is_empty();
        v_flex()
            .w(self.width)
            .max_w_full()
            .overflow_hidden()
            .rounded(theme.radius_lg)
            .border_1()
            .border_color(border)
            .bg(popover)
            .text_color(foreground)
            .shadow_lg()
            .child(
                div()
                    .px_3()
                    .h(height::CONTROL)
                    .flex()
                    .items_center()
                    .border_b_1()
                    .border_color(border)
                    .child(self.input),
            )
            .child(
                v_flex()
                    .id("palette-results")
                    .role(Role::ListBox)
                    .p(rems(space::XS))
                    .max_h(self.max_results)
                    .overflow_y_scroll()
                    .when_some(self.scroll, |this, handle| this.track_scroll(&handle))
                    .children(children)
                    .when(!has_results, |this| {
                        this.child(
                            div()
                                .py_6()
                                .text_center()
                                .text_sm()
                                .text_color(muted)
                                .child(self.empty.unwrap_or_default()),
                        )
                    }),
            )
            .when_some(self.footer, |this, row| {
                this.child(
                    div()
                        .p(rems(space::XS))
                        .border_t_1()
                        .border_color(border)
                        .child(row),
                )
            })
            .when(has_hints, |this| {
                this.child(
                    v_flex()
                        .border_t_1()
                        .border_color(border)
                        .bg(band)
                        .text_xs()
                        .text_color(muted)
                        .children(self.hint_lines.into_iter().map(|line| {
                            h_flex()
                                .h_8()
                                .px_3()
                                .border_b_1()
                                .border_color(border)
                                .child(line)
                        }))
                        .when(!self.hints.is_empty(), |this| {
                            this.child(h_flex().h_8().px_3().gap_4().children(self.hints))
                        }),
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use super::subsequence_ranges;

    #[test]
    #[allow(clippy::single_range_in_vec_init)]
    fn matches_in_order_and_merges_neighbors() {
        assert_eq!(
            subsequence_ranges("Open repository", "orp"),
            [0..1, 5..6, 7..8]
        );
        assert_eq!(subsequence_ranges("Fetch", "fet"), [0..3]);
        assert_eq!(subsequence_ranges("Fetch", "FET"), [0..3]);
    }

    #[test]
    fn nothing_when_a_letter_is_missing_or_the_query_is_empty() {
        assert!(subsequence_ranges("Fetch", "fz").is_empty());
        assert!(subsequence_ranges("Fetch", "").is_empty());
        assert!(subsequence_ranges("Fetch", "  ").is_empty());
        assert!(subsequence_ranges("ab", "ba").is_empty());
    }

    #[test]
    fn ranges_are_whole_chars() {
        let text = "Çekme ağı";
        for range in subsequence_ranges(text, "çağ") {
            assert!(text.is_char_boundary(range.start) && text.is_char_boundary(range.end));
        }
    }
}
