//! One line of code or diff: the gutter (line numbers, the staging checkbox, the sign),
//! the text with its syntax colors and changed words, the no-newline marker, and the
//! fold between hunks.

use std::ops::Range;
use std::rc::Rc;

use gpui_kit::component::{ActiveTheme as _, Icon, checkbox::Checkbox, h_flex};
use gpui_kit::{
    AnyElement, App, ClickEvent, ElementId, HighlightStyle, Hsla, InteractiveElement as _,
    IntoElement, ParentElement as _, Pixels, RenderOnce, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, StyledText, TestSupportExt as _, Window, div,
    prelude::FluentBuilder as _,
};

use super::colors::{DiffColors, LineTint};
use super::highlight::line_highlights;
use super::tokens::{CHECKBOX_SLOT, CodeMetrics, SIGN_COLUMN};
use crate::controls::IconButton;
use crate::foundations::tokens::{height, icon, stroke};
use crate::icons::Ph;
use crate::theme::TenonColors;

type ChangeHandler = Rc<dyn Fn(bool, &mut Window, &mut App)>;
type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// Which line numbers a gutter shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GutterNumbers {
    /// Old and new side by side: a unified diff.
    #[default]
    Both,
    /// One number: a side of a side-by-side diff, a file, blame.
    One,
}

/// The column left of a line: a bar in the change's color along its left edge, the staging
/// checkbox slot, the old and new line numbers (right-aligned, mono `text_xs`, sized for
/// `digits` digits so the column never jumps), the `+`/`-` sign, and a hairline to the
/// code.
#[derive(IntoElement)]
pub struct LineGutter {
    id: ElementId,
    old: Option<usize>,
    new: Option<usize>,
    numbers: GutterNumbers,
    digits: usize,
    tint: LineTint,
    sign: bool,
    selection: Option<(bool, bool, Option<ChangeHandler>)>,
    label: Option<SharedString>,
    metrics: Option<CodeMetrics>,
}

impl LineGutter {
    /// A unified diff's gutter with both numbers; `None` leaves a side blank (an added line
    /// has no old number).
    pub fn new(id: impl Into<ElementId>, old: Option<usize>, new: Option<usize>) -> Self {
        Self {
            id: id.into(),
            old,
            new,
            numbers: GutterNumbers::Both,
            digits: 1,
            tint: LineTint::Context,
            sign: true,
            selection: None,
            label: None,
            metrics: None,
        }
    }

    /// A gutter with one number (a file, one side of a side-by-side diff), without a sign.
    pub fn single(id: impl Into<ElementId>, number: Option<usize>) -> Self {
        Self {
            numbers: GutterNumbers::One,
            sign: false,
            ..Self::new(id, None, number)
        }
    }

    /// The most digits a number of the file has (see [`super::digits`]).
    pub fn digits(mut self, digits: usize) -> Self {
        self.digits = digits.max(1);
        self
    }

    /// The line's kind: picks the change bar and the sign.
    pub fn tint(mut self, tint: LineTint) -> Self {
        self.tint = tint;
        self
    }

    /// Shows or hides the `+`/`-` column (on by default for two numbers).
    pub fn sign(mut self, sign: bool) -> Self {
        self.sign = sign;
        self
    }

    /// A checkbox slot for line staging. `selectable` false keeps the slot empty (context
    /// lines) so the numbers line up. `label` is the checkbox's accessible name.
    pub fn selection(
        mut self,
        selectable: bool,
        checked: bool,
        label: impl Into<SharedString>,
    ) -> Self {
        self.selection = Some((selectable, checked, None));
        self.label = Some(label.into());
        self
    }

    /// Called with the new value when the checkbox is clicked.
    pub fn on_change(mut self, handler: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        if let Some((_, _, slot)) = &mut self.selection {
            *slot = Some(Rc::new(handler));
        }
        self
    }

    /// Sizes measured once for the whole view; measured on each render otherwise.
    pub fn metrics(mut self, metrics: CodeMetrics) -> Self {
        self.metrics = Some(metrics);
        self
    }

    /// The gutter's whole width for these settings, to size a header or a column above it.
    pub fn width(
        numbers: GutterNumbers,
        digits: usize,
        sign: bool,
        selectable: bool,
        metrics: &CodeMetrics,
    ) -> Pixels {
        let count = match numbers {
            GutterNumbers::Both => 2_f32,
            GutterNumbers::One => 1_f32,
        };
        metrics.number_width(digits) * count
            + if sign {
                SIGN_COLUMN.to_pixels(metrics.rem)
            } else {
                Pixels::ZERO
            }
            + if selectable {
                CHECKBOX_SLOT.to_pixels(metrics.rem)
            } else {
                Pixels::ZERO
            }
    }
}

impl RenderOnce for LineGutter {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let metrics = self.metrics.unwrap_or_else(|| CodeMetrics::new(window, cx));
        let theme = cx.theme();
        let colors = DiffColors::get(cx);
        let width = metrics.number_width(self.digits);
        let pad = metrics.rem * 0.375;
        let number = |value: Option<usize>| {
            div()
                .flex_none()
                .w(width)
                .pr(pad)
                .text_right()
                .children(value.map(|value| value.to_string()))
        };
        let bar = self.tint.bar(&colors);
        let selection = self.selection.map(|(selectable, checked, handler)| {
            let slot = div()
                .flex_none()
                .w(CHECKBOX_SLOT)
                .flex()
                .items_center()
                .justify_center();
            if !selectable {
                return slot;
            }
            let mut checkbox = Checkbox::new((self.id.clone(), "select"))
                .checked(checked)
                .tab_stop(false);
            if let Some(label) = self.label.clone() {
                checkbox = checkbox.accessibility_label(label);
            }
            if let Some(handler) = handler {
                checkbox = checkbox.on_change(move |value, window, cx| handler(*value, window, cx));
            }
            slot.child(checkbox)
        });
        h_flex()
            .id(self.id)
            .relative()
            .flex_none()
            .h(metrics.line_height)
            .font_family(theme.mono_font_family.clone())
            .text_xs()
            .text_color(colors.line_number)
            .border_r_1()
            .border_color(theme.border)
            .when_some(bar, |this, bar| {
                this.child(
                    div()
                        .absolute()
                        .left_0()
                        .top_0()
                        .h_full()
                        .w(stroke::MARKER)
                        .bg(bar),
                )
            })
            .children(selection)
            .when(self.numbers == GutterNumbers::Both, |this| {
                this.child(number(self.old))
            })
            .child(number(self.new))
            .when(self.sign, |this| {
                this.child(
                    div()
                        .flex_none()
                        .w(SIGN_COLUMN)
                        .text_center()
                        .when_some(bar, |this, color| this.text_color(color))
                        .children(self.tint.sign().map(String::from)),
                )
            })
    }
}

/// A line of code: an optional margin (a [`super::BlameCell`]), the gutter, and the text
/// in the code font with its syntax colors and changed words, on the line's tint.
/// Lines are `CodeMetrics::line_height` tall and never wrap; put them in a virtual list.
#[derive(IntoElement)]
pub struct CodeLine {
    id: ElementId,
    text: SharedString,
    tint: LineTint,
    syntax: Vec<(Range<usize>, HighlightStyle)>,
    words: Vec<Range<usize>>,
    gutter: Option<AnyElement>,
    margin: Option<(Pixels, AnyElement)>,
    trailing: Option<AnyElement>,
    background: Option<Hsla>,
    selected: bool,
    dimmed: bool,
    metrics: Option<CodeMetrics>,
}

impl CodeLine {
    /// `text` with tabs already expanded.
    pub fn new(id: impl Into<ElementId>, text: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            text: text.into(),
            tint: LineTint::Context,
            syntax: Vec::new(),
            words: Vec::new(),
            gutter: None,
            margin: None,
            trailing: None,
            background: None,
            selected: false,
            dimmed: false,
            metrics: None,
        }
    }

    pub fn tint(mut self, tint: LineTint) -> Self {
        self.tint = tint;
        self
    }

    /// Syntax colors as byte ranges, sorted (the highlighter's output for this line).
    pub fn syntax(mut self, syntax: Vec<(Range<usize>, HighlightStyle)>) -> Self {
        self.syntax = syntax;
        self
    }

    /// The changed words, on the stronger word tint (see [`super::changed_span`]).
    pub fn words(mut self, words: Vec<Range<usize>>) -> Self {
        self.words = words;
        self
    }

    /// The gutter, usually a [`LineGutter`].
    pub fn gutter(mut self, gutter: impl IntoElement) -> Self {
        self.gutter = Some(gutter.into_any_element());
        self
    }

    /// A column `width` wide left of the gutter (blame).
    pub fn margin(mut self, width: Pixels, margin: impl IntoElement) -> Self {
        self.margin = Some((width, margin.into_any_element()));
        self
    }

    /// Something after the text, such as a [`NoNewlineMarker`].
    pub fn trailing(mut self, trailing: impl IntoElement) -> Self {
        self.trailing = Some(trailing.into_any_element());
        self
    }

    /// A background instead of the tint's (blame's shading of runs).
    pub fn background(mut self, background: Hsla) -> Self {
        self.background = Some(background);
        self
    }

    /// Picked for staging or under the line cursor.
    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    /// Set aside (a merge side that is ignored): muted, without syntax colors.
    pub fn dimmed(mut self, dimmed: bool) -> Self {
        self.dimmed = dimmed;
        self
    }

    pub fn metrics(mut self, metrics: CodeMetrics) -> Self {
        self.metrics = Some(metrics);
        self
    }
}

impl RenderOnce for CodeLine {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let metrics = self.metrics.unwrap_or_else(|| CodeMetrics::new(window, cx));
        let theme = cx.theme();
        let colors = DiffColors::get(cx);
        let background = if self.selected {
            Some(colors.selected_line)
        } else {
            self.background.or(self.tint.background(&colors))
        };
        let text = if self.dimmed {
            StyledText::new(self.text)
        } else {
            let word = self.tint.word(&colors).filter(|_| !self.words.is_empty());
            let highlights = match word {
                Some(word) => line_highlights(&self.syntax, &self.words, word),
                None => self.syntax,
            };
            if highlights.is_empty() {
                StyledText::new(self.text)
            } else {
                StyledText::new(self.text).with_highlights(highlights)
            }
        };
        h_flex()
            .id(self.id)
            .test_support()
            .role(Role::Row)
            .h(metrics.line_height)
            .min_w_full()
            .font_family(theme.mono_font_family.clone())
            .text_size(metrics.font_size)
            .when_some(background, |this, color| this.bg(color))
            .when_some(self.margin, |this, (width, margin)| {
                this.child(div().flex_none().w(width).h_full().child(margin))
            })
            .children(self.gutter)
            .child(
                h_flex()
                    .flex_none()
                    .gap_2()
                    .pl(metrics.rem * 0.5)
                    .pr(metrics.rem)
                    .whitespace_nowrap()
                    .when(self.dimmed, |this| this.text_color(theme.muted_foreground))
                    .child(text)
                    .children(self.trailing),
            )
    }
}

/// Git's "No newline at end of file", after a line's text: a return glyph and the
/// caller's words, muted `text_xs` in the UI font.
#[derive(IntoElement)]
pub struct NoNewlineMarker {
    label: SharedString,
}

impl NoNewlineMarker {
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
        }
    }
}

impl RenderOnce for NoNewlineMarker {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        h_flex()
            .flex_none()
            .gap_1()
            .px_1()
            .rounded(theme.radius)
            .bg(TenonColors::of(theme).well)
            .font_family(theme.font_family.clone())
            .text_xs()
            .text_color(theme.muted_foreground)
            .child(Icon::new(Ph::ArrowUDownLeft).size(icon::BADGE))
            .child(self.label)
    }
}

/// The unchanged lines folded away between two hunks: "Show 12 unchanged lines", with
/// buttons that unfold some of them upward or downward.
#[derive(IntoElement)]
pub struct FoldRow {
    id: ElementId,
    label: SharedString,
    on_expand: Option<ClickHandler>,
    up: Option<(SharedString, ClickHandler)>,
    down: Option<(SharedString, ClickHandler)>,
}

impl FoldRow {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            on_expand: None,
            up: None,
            down: None,
        }
    }

    /// Unfolds all of it.
    pub fn on_expand(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_expand = Some(Rc::new(handler));
        self
    }

    /// Unfolds some lines above (`label`: "Show 20 lines above").
    pub fn on_expand_up(
        mut self,
        label: impl Into<SharedString>,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.up = Some((label.into(), Rc::new(handler)));
        self
    }

    /// Unfolds some lines below.
    pub fn on_expand_down(
        mut self,
        label: impl Into<SharedString>,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.down = Some((label.into(), Rc::new(handler)));
        self
    }
}

impl RenderOnce for FoldRow {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let colors = DiffColors::get(cx);
        let hover = theme.list_hover;
        let (down_id, up_id, label_id) = (
            (self.id.clone(), "down"),
            (self.id.clone(), "up"),
            (self.id.clone(), "all"),
        );
        h_flex()
            .id(self.id)
            .test_support()
            .role(Role::Group)
            .aria_label(self.label.clone())
            .flex_none()
            .w_full()
            .h(height::ROW)
            .px_2()
            .gap_1()
            .bg(colors.filler)
            .text_xs()
            .text_color(theme.muted_foreground)
            .when_some(self.down, |this, (label, handler)| {
                this.child(
                    IconButton::new(down_id, Ph::ArrowDown, label)
                        .on_click(move |event, window, cx| handler(event, window, cx)),
                )
            })
            .when_some(self.up, |this, (label, handler)| {
                this.child(
                    IconButton::new(up_id, Ph::ArrowUp, label)
                        .on_click(move |event, window, cx| handler(event, window, cx)),
                )
            })
            .child(
                h_flex()
                    .id(label_id)
                    .role(Role::Button)
                    .aria_label(self.label.clone())
                    .test_support()
                    .h_full()
                    .px_1()
                    .gap_1()
                    .rounded(theme.radius)
                    .child(Icon::new(Ph::CaretUpDown).size(icon::SMALL))
                    .child(self.label)
                    .when_some(self.on_expand, |this, handler| {
                        this.cursor_pointer()
                            .hover(move |style| style.bg(hover))
                            .on_click(move |event, window, cx| handler(event, window, cx))
                    }),
            )
    }
}
