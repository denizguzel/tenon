//! Word-level highlights: which part of a changed line changed, and laying those ranges
//! over a line's syntax colors for `StyledText::with_highlights`.

use std::ops::Range;

use gpui_kit::{HighlightStyle, Hsla};

/// The changed part of a pair of lines (a removed line and the added line that replaced
/// it): everything between their common start and common end, widened to whole words.
/// Returns byte ranges into `old` and `new`; both are empty when the lines are equal.
pub fn changed_span(old: &str, new: &str) -> (Range<usize>, Range<usize>) {
    let prefix = old
        .char_indices()
        .zip(new.chars())
        .find(|((_, a), b)| a != b)
        .map_or(old.len().min(new.len()), |((ix, _), _)| ix);
    // Common end, not reaching into the common start of either line.
    let max_suffix = (old.len() - prefix).min(new.len() - prefix);
    let suffix = old[prefix..]
        .chars()
        .rev()
        .zip(new[prefix..].chars().rev())
        .take_while(|(a, b)| a == b)
        .map(|(a, _)| a.len_utf8())
        .scan(0, |sum, len| {
            *sum += len;
            Some(*sum)
        })
        .take_while(|sum| *sum <= max_suffix)
        .last()
        .unwrap_or(0);
    if prefix == old.len() && prefix == new.len() {
        return (prefix..prefix, prefix..prefix);
    }
    let start = word_start(old, prefix).min(word_start(new, prefix));
    let old_end = word_end(old, old.len() - suffix);
    let new_end = word_end(new, new.len() - suffix);
    // The common end widened to whole words may differ in length between the lines; keep
    // the same common end on both so the unchanged tail lines up.
    let tail = (old.len() - old_end).min(new.len() - new_end);
    (start..old.len() - tail, start..new.len() - tail)
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Moves `ix` back to the start of the word it is inside.
fn word_start(text: &str, ix: usize) -> usize {
    let ix = ix.min(text.len());
    if !text[ix..].chars().next().is_some_and(is_word) {
        return ix;
    }
    text[..ix]
        .char_indices()
        .rev()
        .take_while(|(_, c)| is_word(*c))
        .last()
        .map_or(ix, |(start, _)| start)
}

/// Moves `ix` forward to the end of the word it is inside.
fn word_end(text: &str, ix: usize) -> usize {
    let ix = ix.min(text.len());
    if !text[..ix].chars().next_back().is_some_and(is_word) {
        return ix;
    }
    text[ix..]
        .char_indices()
        .find(|(_, c)| !is_word(*c))
        .map_or(text.len(), |(offset, _)| ix + offset)
}

/// A line's `syntax` colors (sorted, not overlapping, as the highlighter gives them) with
/// a `background` laid over the `words` ranges: one sorted list of ranges for
/// `StyledText::with_highlights`. Ranges are byte offsets on character boundaries.
pub fn line_highlights(
    syntax: &[(Range<usize>, HighlightStyle)],
    words: &[Range<usize>],
    background: Hsla,
) -> Vec<(Range<usize>, HighlightStyle)> {
    let mut cuts: Vec<usize> = syntax
        .iter()
        .map(|(range, _)| range)
        .chain(words.iter())
        .filter(|range| !range.is_empty())
        .flat_map(|range| [range.start, range.end])
        .collect();
    cuts.sort_unstable();
    cuts.dedup();
    let mut out: Vec<(Range<usize>, HighlightStyle)> = Vec::new();
    for pair in cuts.windows(2) {
        let (start, end) = (pair[0], pair[1]);
        let mut style = syntax
            .iter()
            .find(|(range, _)| range.start <= start && end <= range.end)
            .map(|(_, style)| *style)
            .unwrap_or_default();
        if words
            .iter()
            .any(|range| range.start <= start && end <= range.end)
        {
            style.background_color = Some(background);
        }
        if style == HighlightStyle::default() {
            continue;
        }
        match out.last_mut() {
            Some((last, last_style)) if last.end == start && *last_style == style => {
                last.end = end;
            }
            _ => out.push((start..end, style)),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::hsla;

    #[test]
    fn finds_the_changed_word() {
        let (old, new) = changed_span("let count = 1;", "let total = 1;");
        assert_eq!(&"let count = 1;"[old], "count");
        assert_eq!(&"let total = 1;"[new], "total");
    }

    #[test]
    fn widens_to_whole_words() {
        let (old, new) = changed_span("value_old + 2", "value_new + 2");
        assert_eq!(&"value_old + 2"[old], "value_old");
        assert_eq!(&"value_new + 2"[new], "value_new");
    }

    #[test]
    fn insertions_and_equal_lines() {
        let (old, new) = changed_span("f(a)", "f(a, b)");
        assert!(old.is_empty() || &"f(a)"[old.clone()] == "a");
        assert!("f(a, b)"[new].contains(", b"));
        let (old, new) = changed_span("same", "same");
        assert!(old.is_empty() && new.is_empty());
        let (old, new) = changed_span("", "added");
        assert_eq!((old, new), (0..0, 0..5));
    }

    #[test]
    fn handles_multibyte_text() {
        let (old, new) = changed_span("naïve café", "naïve thé");
        assert_eq!(&"naïve café"[old], "café");
        assert_eq!(&"naïve thé"[new], "thé");
    }

    #[test]
    fn lays_words_over_syntax() {
        let keyword = HighlightStyle {
            color: Some(hsla(0.5, 0.5, 0.5, 1.)),
            ..Default::default()
        };
        let background = hsla(0.3, 0.5, 0.5, 0.24);
        let out = line_highlights(
            &[(0..3, keyword)],
            std::slice::from_ref(&(2..6)),
            background,
        );
        assert_eq!(out.len(), 3);
        assert_eq!(out[0], (0..2, keyword));
        assert_eq!(out[1].0, 2..3);
        assert_eq!(out[1].1.color, keyword.color);
        assert_eq!(out[1].1.background_color, Some(background));
        assert_eq!(out[2].0, 3..6);
        assert_eq!(out[2].1.color, None);
        assert!(line_highlights(&[], &[], background).is_empty());
    }

    #[test]
    fn joins_neighbors_with_the_same_style() {
        let background = hsla(0.3, 0.5, 0.5, 0.24);
        let out = line_highlights(&[], &[0..2, 2..4], background);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].0, 0..4);
    }
}
