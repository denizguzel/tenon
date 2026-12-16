//! Notebook parts: a cell's frame and the flat rows a virtualized notebook is made of.

use gpui_kit::component::{ActiveTheme as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::{
    AnyElement, App, ElementId, InteractiveElement as _, IntoElement, ParentElement as _,
    RenderOnce, SharedString, Styled as _, Window, div, prelude::FluentBuilder as _,
};

use super::metrics;
use crate::foundations::Badge;
use crate::foundations::tokens::{Tint, height};
use crate::theme::TenonColors;

/// How a line of a cell's source or output changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineTag {
    Same,
    Added,
    Removed,
}

/// A line of source or output with a sign column (`+`, `−`), tinted when it was added or
/// removed. `height::ROW` high, in the code font.
#[derive(IntoElement)]
pub struct DiffLine {
    tag: LineTag,
    text: SharedString,
    error: bool,
    muted: bool,
}

impl DiffLine {
    pub fn new(tag: LineTag, text: impl Into<SharedString>) -> Self {
        Self {
            tag,
            text: text.into(),
            error: false,
            muted: false,
        }
    }

    /// An error's text, in the danger color.
    pub fn error(mut self, error: bool) -> Self {
        self.error = error;
        self
    }

    /// A line that stands for something not shown (an image, a MIME type).
    pub fn muted(mut self, muted: bool) -> Self {
        self.muted = muted;
        self
    }
}

impl RenderOnce for DiffLine {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let colors = TenonColors::get(cx);
        let (sign, tint) = match self.tag {
            LineTag::Same => (" ", None),
            LineTag::Added => ("+", Some(colors.added)),
            LineTag::Removed => ("−", Some(colors.deleted)),
        };
        let text_color = if self.error {
            theme.danger
        } else if self.muted {
            theme.muted_foreground
        } else {
            theme.foreground
        };
        h_flex()
            .h(height::ROW)
            .w_full()
            .px_4()
            .gap_2()
            .font_family(theme.mono_font_family.clone())
            .text_xs()
            .whitespace_nowrap()
            .when_some(tint, |this, color| this.bg(Tint::Subtle.of(color)))
            .child(
                div()
                    .flex_none()
                    .w(metrics::SIGN)
                    .text_color(tint.unwrap_or(theme.muted_foreground))
                    .child(sign),
            )
            .child(div().text_color(text_color).child(self.text))
    }
}

/// A cell's title row: its kind and number ("Code cell 3"), what changed as a badge, where
/// it was before, and its execution counts. A hairline above separates it from the cell
/// before.
#[derive(IntoElement)]
pub struct NotebookCellHeader {
    title: SharedString,
    badge: Option<Badge>,
    was: Option<SharedString>,
    execution: Option<SharedString>,
}

impl NotebookCellHeader {
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            badge: None,
            was: None,
            execution: None,
        }
    }

    /// What changed in the cell ("Added", "Edited").
    pub fn badge(mut self, badge: Badge) -> Self {
        self.badge = Some(badge);
        self
    }

    /// Where the cell was before it moved ("was 2").
    pub fn was(mut self, was: impl Into<SharedString>) -> Self {
        self.was = Some(was.into());
        self
    }

    /// The execution counts (`[3] → [4]`).
    pub fn execution(mut self, execution: impl Into<SharedString>) -> Self {
        self.execution = Some(execution.into());
        self
    }
}

impl RenderOnce for NotebookCellHeader {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let quiet = |text: SharedString| {
            div()
                .font_normal()
                .text_color(theme.muted_foreground)
                .child(text)
        };
        h_flex()
            .h(height::ROW)
            .w_full()
            .px_4()
            .gap_2()
            .font_family(theme.mono_font_family.clone())
            .text_xs()
            .whitespace_nowrap()
            .font_semibold()
            .border_t_1()
            .border_color(theme.border)
            .text_color(theme.foreground)
            .child(self.title)
            .children(self.badge)
            .children(self.was.map(quiet))
            .children(self.execution.map(quiet))
    }
}

/// The word over a cell's outputs ("Output"), indented past the sign column.
#[derive(IntoElement)]
pub struct OutputLabel {
    text: SharedString,
}

impl OutputLabel {
    pub fn new(text: impl Into<SharedString>) -> Self {
        Self { text: text.into() }
    }
}

impl RenderOnce for OutputLabel {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        h_flex()
            .h(height::ROW)
            .w_full()
            .px_4()
            .gap_2()
            .font_family(theme.mono_font_family.clone())
            .text_xs()
            .text_color(theme.muted_foreground)
            .italic()
            .child(div().flex_none().w(metrics::SIGN))
            .child(self.text)
    }
}

/// A row standing for cells that are not shown ("12 unchanged cells").
#[derive(IntoElement)]
pub struct CollapsedRow {
    text: SharedString,
}

impl CollapsedRow {
    pub fn new(text: impl Into<SharedString>) -> Self {
        Self { text: text.into() }
    }
}

impl RenderOnce for CollapsedRow {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        h_flex()
            .h(height::ROW)
            .w_full()
            .px_4()
            .font_family(theme.mono_font_family.clone())
            .text_xs()
            .text_color(theme.muted_foreground)
            .italic()
            .border_t_1()
            .border_color(theme.border)
            .child(self.text)
    }
}

/// A whole cell as one element: header, source lines and outputs under their label. For
/// notebooks that are not virtualized; a long one flattens the same parts into list rows.
#[derive(IntoElement)]
pub struct NotebookCell {
    id: ElementId,
    header: NotebookCellHeader,
    source: Vec<AnyElement>,
    output_label: Option<SharedString>,
    output: Vec<AnyElement>,
}

impl NotebookCell {
    pub fn new(id: impl Into<ElementId>, header: NotebookCellHeader) -> Self {
        Self {
            id: id.into(),
            header,
            source: Vec::new(),
            output_label: None,
            output: Vec::new(),
        }
    }

    /// The source's lines, usually [`DiffLine`]s.
    pub fn source(mut self, lines: impl IntoIterator<Item = impl IntoElement>) -> Self {
        self.source
            .extend(lines.into_iter().map(IntoElement::into_any_element));
        self
    }

    /// The outputs' lines under `label` ("Output").
    pub fn output(
        mut self,
        label: impl Into<SharedString>,
        lines: impl IntoIterator<Item = impl IntoElement>,
    ) -> Self {
        self.output_label = Some(label.into());
        self.output
            .extend(lines.into_iter().map(IntoElement::into_any_element));
        self
    }
}

impl RenderOnce for NotebookCell {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        v_flex()
            .id(self.id)
            .w_full()
            .child(self.header)
            .children(self.source)
            .when_some(
                self.output_label.filter(|_| !self.output.is_empty()),
                |this, label| this.child(OutputLabel::new(label)),
            )
            .children(self.output)
    }
}
