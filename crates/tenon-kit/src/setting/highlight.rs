//! Marking a search query in a setting's title.

use std::ops::Range;

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::{App, HighlightStyle, SharedString, StyledText};

/// The byte ranges of `text` that match `query`, ignoring case and the query's surrounding
/// whitespace; sorted and not overlapping. An empty query matches nothing.
pub fn match_ranges(text: &str, query: &str) -> Vec<Range<usize>> {
    let query: Vec<char> = query.trim().chars().flat_map(char::to_lowercase).collect();
    if query.is_empty() {
        return Vec::new();
    }
    // Each lowercased char with the byte range of the char it came from, so a match maps
    // back to whole chars of `text` even where lowercasing changes the length.
    let folded: Vec<(char, Range<usize>)> = text
        .char_indices()
        .flat_map(|(start, c)| {
            let end = start + c.len_utf8();
            c.to_lowercase().map(move |lower| (lower, start..end))
        })
        .collect();
    let mut ranges: Vec<Range<usize>> = Vec::new();
    let mut at = 0;
    while at + query.len() <= folded.len() {
        let window = &folded[at..at + query.len()];
        if window.iter().map(|(c, _)| *c).eq(query.iter().copied()) {
            let range = window[0].1.start..window[window.len() - 1].1.end;
            match ranges.last_mut() {
                Some(last) if last.end >= range.start => last.end = last.end.max(range.end),
                _ => ranges.push(range),
            }
            at += query.len();
        } else {
            at += 1;
        }
    }
    ranges
}

/// `text` with every match of `query` on the selection tint, or plain when nothing matches.
pub(super) fn marked(text: SharedString, query: Option<&SharedString>, cx: &App) -> StyledText {
    let ranges = query.map_or_else(Vec::new, |query| match_ranges(&text, query));
    let style = HighlightStyle {
        background_color: Some(cx.theme().list_active),
        ..HighlightStyle::default()
    };
    let styled = StyledText::new(text);
    if ranges.is_empty() {
        styled
    } else {
        styled.with_highlights(ranges.into_iter().map(|range| (range, style)))
    }
}

#[cfg(test)]
mod tests {
    use super::match_ranges;

    /// The matches as `(start, end)` pairs.
    fn spans(text: &str, query: &str) -> Vec<(usize, usize)> {
        match_ranges(text, query)
            .into_iter()
            .map(|range| (range.start, range.end))
            .collect()
    }

    #[test]
    fn matches_ignore_case_and_whitespace() {
        assert_eq!(spans("Fetch automatically", "AUTO"), [(6, 10)]);
        assert_eq!(spans("Fetch automatically", "  fetch "), [(0, 5)]);
        assert_eq!(spans("Code font size", "o"), [(1, 2), (6, 7)]);
    }

    #[test]
    fn nothing_matches_an_empty_query_or_absent_text() {
        assert!(match_ranges("Theme", "").is_empty());
        assert!(match_ranges("Theme", "   ").is_empty());
        assert!(match_ranges("Theme", "font").is_empty());
        assert!(match_ranges("", "a").is_empty());
        assert!(match_ranges("ab", "abc").is_empty());
    }

    #[test]
    fn matches_do_not_overlap() {
        assert_eq!(spans("aaaa", "aa"), [(0, 4)]);
        assert_eq!(spans("aaa", "aa"), [(0, 2)]);
    }

    #[test]
    fn ranges_cover_whole_chars_outside_ascii() {
        // "Ç" and "ğ" are two bytes each.
        let text = "Çekme ağı";
        assert_eq!(spans(text, "çek"), [(0, 4)]);
        assert_eq!(spans(text, "Ğ"), [(8, 10)]);
        assert_eq!(&text[8..10], "ğ");
        // "İ" lowercases to two chars ("i" and a combining dot); a match of its "i" still
        // covers the whole char.
        assert_eq!(spans("İstanbul", "i"), [(0, 2)]);
    }
}
