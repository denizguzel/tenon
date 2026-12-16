//! The one view for read-only source text (a file at a commit, blame): line numbers, an
//! optional margin per line on the left, the code font and size from the preferences, and
//! scrolling both ways. Only the visible lines are laid out (`uniform_list`), so files of
//! any length stay fast. Diffs use the kit's `Diff`, which is virtualized as well.

use std::ops::Range;
use std::rc::Rc;

use gpui_kit::component::Rope;
use gpui_kit::component::highlighter::{HighlightTheme, SyntaxHighlighter};
use gpui_kit::component::scroll::Scrollbar;
use gpui_kit::{
    AnyElement, Context, ElementId, HighlightStyle, Hsla, IntoElement,
    ListHorizontalSizingBehavior, ParentElement as _, Pixels, SharedString, Styled as _,
    UniformListScrollHandle, Window, div, uniform_list,
};
use tenon_kit::code::{CodeLine, CodeMetrics, LineGutter, digits};

/// Lines past this are not shown; the view says so in its last line.
const MAX_LINES: usize = 200_000;

/// Text prepared for a [`CodeView`]: split into lines once, tabs expanded. Cheap to clone.
#[derive(Clone, Default)]
pub(super) struct CodeText {
    lines: Rc<[SharedString]>,
    /// The longest line, measured to size the horizontal scrolling.
    widest: usize,
    /// Syntax colors per line, once [`syntax_styles`] computed them.
    styles: Option<Rc<[LineStyles]>>,
}

/// The colored byte ranges of one line.
pub(super) type LineStyles = Vec<(Range<usize>, HighlightStyle)>;

fn expand_tabs(line: &str) -> String {
    line.replace('\t', "    ")
}

/// Syntax colors for `lines` of the file at `path` (as [`CodeText::from_lines`] shows
/// them), one entry per line; empty when the language has no grammar. Parses the whole
/// text, so call it off the UI thread.
pub(super) fn syntax_styles<S: AsRef<str>>(
    path: &str,
    lines: &[S],
    theme: &HighlightTheme,
) -> Vec<LineStyles> {
    let language = crate::paths::syntax_language(path);
    if language == "text" {
        return Vec::new();
    }
    let mut text = String::new();
    let mut starts = Vec::new();
    for line in lines.iter().take(MAX_LINES) {
        starts.push(text.len());
        text.push_str(&expand_tabs(line.as_ref()));
        text.push('\n');
    }
    let mut highlighter = SyntaxHighlighter::new(language);
    highlighter.update(None, &Rope::from(text.as_str()), None);
    let mut per_line: Vec<LineStyles> = vec![Vec::new(); starts.len()];
    for (range, style) in highlighter.styles(&(0..text.len()), theme) {
        if style == HighlightStyle::default() || range.is_empty() {
            continue;
        }
        // A range can span lines (block comments, strings): split it at line ends.
        let mut line = starts.partition_point(|start| *start <= range.start) - 1;
        while line < starts.len() && starts[line] < range.end {
            let start = starts[line];
            let end = starts.get(line + 1).map_or(text.len(), |next| next - 1);
            let (from, to) = (range.start.max(start), range.end.min(end));
            if from < to {
                per_line[line].push((from - start..to - start, style));
            }
            line += 1;
        }
    }
    per_line
}

impl CodeText {
    pub(super) fn new(text: &str) -> Self {
        Self::from_lines(text.lines())
    }

    pub(super) fn from_lines<S: AsRef<str>>(lines: impl IntoIterator<Item = S>) -> Self {
        let mut widest = (0, 0);
        let lines: Rc<[SharedString]> = lines
            .into_iter()
            .take(MAX_LINES)
            .enumerate()
            .map(|(ix, line)| {
                let line = expand_tabs(line.as_ref());
                let width = line.chars().count();
                if width > widest.1 {
                    widest = (ix, width);
                }
                SharedString::from(line)
            })
            .collect();
        Self {
            lines,
            widest: widest.0,
            styles: None,
        }
    }

    /// The same text with syntax colors from [`syntax_styles`].
    pub(super) fn with_styles(mut self, styles: Vec<LineStyles>) -> Self {
        if styles.len() == self.lines.len() {
            self.styles = Some(styles.into());
        }
        self
    }

    pub(super) fn len(&self) -> usize {
        self.lines.len()
    }

    pub(super) fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }
}

/// What a [`CodeView`] margin draws next to one line.
#[derive(Default)]
pub(super) struct Margin {
    pub element: Option<AnyElement>,
    /// The whole line's background, e.g. blame's alternating shading.
    pub background: Option<Hsla>,
}

type MarginFn<V> = Rc<dyn Fn(&mut V, usize, &mut Window, &mut Context<V>) -> Margin>;

/// A virtualized, read-only code view owned by a view `V`, which keeps the scroll handle.
pub(super) struct CodeView<V> {
    id: ElementId,
    text: CodeText,
    handle: UniformListScrollHandle,
    margin: Option<(Pixels, MarginFn<V>)>,
}

impl<V: 'static> CodeView<V> {
    pub(super) fn new(
        id: impl Into<ElementId>,
        text: &CodeText,
        handle: &UniformListScrollHandle,
    ) -> Self {
        Self {
            id: id.into(),
            text: text.clone(),
            handle: handle.clone(),
            margin: None,
        }
    }

    /// A column `width` wide left of the line numbers, drawn per line by `margin`.
    pub(super) fn margin(
        mut self,
        width: Pixels,
        margin: impl Fn(&mut V, usize, &mut Window, &mut Context<V>) -> Margin + 'static,
    ) -> Self {
        self.margin = Some((width, Rc::new(margin)));
        self
    }

    pub(super) fn render(self, window: &mut Window, cx: &mut Context<V>) -> AnyElement {
        // The same metrics as the diff and the merge editor, so code reads alike everywhere.
        let metrics = CodeMetrics::new(window, cx);
        let digits = digits(self.text.len());
        let text = self.text.clone();
        let margin = self.margin;
        let id = self.id.clone();
        let list = uniform_list(
            self.id,
            text.len(),
            cx.processor(move |view, range: std::ops::Range<usize>, window, cx| {
                range
                    .filter_map(|ix| {
                        let line = text.lines.get(ix)?.clone();
                        let styles = text
                            .styles
                            .as_ref()
                            .and_then(|styles| styles.get(ix))
                            .filter(|styles| !styles.is_empty())
                            .cloned();
                        let mut row = CodeLine::new((id.clone(), format!("line-{ix}")), line)
                            .metrics(metrics)
                            .syntax(styles.unwrap_or_default())
                            .gutter(
                                LineGutter::single(
                                    (id.clone(), format!("gutter-{ix}")),
                                    Some(ix + 1),
                                )
                                .digits(digits)
                                .metrics(metrics),
                            );
                        if let Some((width, draw)) = margin.as_ref() {
                            let drawn = draw(view, ix, window, cx);
                            row = row.margin(*width, div().size_full().children(drawn.element));
                            if let Some(background) = drawn.background {
                                row = row.background(background);
                            }
                        }
                        Some(row.into_any_element())
                    })
                    .collect()
            }),
        )
        .with_width_from_item(Some(self.text.widest))
        .with_horizontal_sizing_behavior(ListHorizontalSizingBehavior::Unconstrained)
        .track_scroll(&self.handle)
        .size_full();
        div()
            .relative()
            .size_full()
            .child(list)
            .child(Scrollbar::new(&self.handle))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prepares_lines() {
        let text = CodeText::new("a\n\tbb\nccc\n");
        assert_eq!(text.len(), 3);
        assert_eq!(text.lines[1].as_ref(), "    bb");
        assert_eq!(text.widest, 1);
        assert!(CodeText::new("").is_empty());
    }
}
