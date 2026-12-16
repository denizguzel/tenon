//! Form layout: rows, grids and sections.

use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::{
    AnyElement, App, ElementId, FontWeight, InteractiveElement as _, IntoElement, ParentElement,
    RenderOnce, Role, SharedString, StatefulInteractiveElement as _, Styled as _,
    TestSupportExt as _, Window, div, prelude::FluentBuilder as _,
};

use super::ValidationMessage;
use crate::dialog::Field;
use crate::foundations::tokens::width;

/// Where a [`FormRow`]'s label stands.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum LabelPlacement {
    /// Above the control, as a dialog's [`Field`].
    #[default]
    Above,
    /// At the left in a column of [`width::LABEL_COLUMN`], for short controls in a wide form.
    Beside,
}

/// A labeled control with an optional hint and error. Above the control it is a
/// [`Field`]; beside it, the label sits in a fixed column. [`Self::message`] adds any
/// [`ValidationMessage`] (a warning, a "valid") under the control.
#[derive(IntoElement)]
pub struct FormRow {
    label: SharedString,
    placement: LabelPlacement,
    hint: Option<SharedString>,
    error: Option<SharedString>,
    message: Option<ValidationMessage>,
    required: bool,
    children: Vec<AnyElement>,
}

impl FormRow {
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            placement: LabelPlacement::default(),
            hint: None,
            error: None,
            message: None,
            required: false,
            children: Vec::new(),
        }
    }

    pub fn placement(mut self, placement: LabelPlacement) -> Self {
        self.placement = placement;
        self
    }

    /// The label at the left of the control.
    pub fn beside(self) -> Self {
        self.placement(LabelPlacement::Beside)
    }

    pub fn hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    /// What is wrong, replacing the hint.
    pub fn error(mut self, error: impl Into<SharedString>) -> Self {
        self.error = Some(error.into());
        self
    }

    /// A message of any level under the control.
    pub fn message(mut self, message: ValidationMessage) -> Self {
        self.message = Some(message);
        self
    }

    /// Marks the label with an asterisk.
    pub fn required(mut self, required: bool) -> Self {
        self.required = required;
        self
    }
}

impl ParentElement for FormRow {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for FormRow {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let (muted, danger) = (theme.muted_foreground, theme.danger);
        let label = if self.required {
            SharedString::from(format!("{} *", self.label))
        } else {
            self.label.clone()
        };
        match self.placement {
            LabelPlacement::Above => {
                let mut field = Field::new(label);
                if let Some(hint) = self.hint {
                    field = field.hint(hint);
                }
                if let Some(error) = self.error {
                    field = field.error(error);
                }
                field
                    .children(self.children)
                    .children(self.message)
                    .into_any_element()
            }
            LabelPlacement::Beside => {
                let note = match (self.error, self.hint) {
                    (Some(error), _) => Some((error, danger)),
                    (None, Some(hint)) => Some((hint, muted)),
                    (None, None) => None,
                };
                h_flex()
                    .id(ElementId::from(SharedString::from(format!(
                        "form-row-{}",
                        self.label
                    ))))
                    .test_support()
                    .role(Role::Group)
                    .aria_label(self.label.clone())
                    .w_full()
                    .gap_3()
                    .items_start()
                    .child(
                        div()
                            .w(width::LABEL_COLUMN)
                            .flex_none()
                            .pt_1p5()
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(muted)
                            .child(label),
                    )
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap_1()
                            .children(self.children)
                            .children(self.message)
                            .when_some(note, |this, (text, color)| {
                                this.child(div().text_xs().text_color(color).child(text))
                            }),
                    )
                    .into_any_element()
            }
        }
    }
}

/// How many columns a grid cell takes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Span {
    /// One column.
    #[default]
    One,
    /// A row of its own, whatever the column count.
    Full,
}

/// Which cells share a row: `spans` in order, `columns` per row. A [`Span::Full`] cell
/// closes the row before it and stands alone; the result holds cell indices.
pub fn plan_rows(spans: &[Span], columns: usize) -> Vec<Vec<usize>> {
    let columns = columns.max(1);
    let mut rows: Vec<Vec<usize>> = Vec::new();
    let mut open: Vec<usize> = Vec::new();
    for (index, span) in spans.iter().enumerate() {
        match span {
            Span::Full => {
                if !open.is_empty() {
                    rows.push(std::mem::take(&mut open));
                }
                rows.push(vec![index]);
            }
            Span::One => {
                open.push(index);
                if open.len() == columns {
                    rows.push(std::mem::take(&mut open));
                }
            }
        }
    }
    if !open.is_empty() {
        rows.push(open);
    }
    rows
}

/// Form rows stacked with the dialogs' gap, optionally in several columns (Remote and
/// Branch side by side). Cells are usually [`FormRow`]s.
#[derive(IntoElement)]
pub struct FormGrid {
    columns: usize,
    cells: Vec<(Span, AnyElement)>,
}

impl FormGrid {
    pub fn new() -> Self {
        Self {
            columns: 1,
            cells: Vec::new(),
        }
    }

    pub fn columns(mut self, columns: usize) -> Self {
        self.columns = columns.max(1);
        self
    }

    /// A cell of one column.
    pub fn cell(mut self, cell: impl IntoElement) -> Self {
        self.cells.push((Span::One, cell.into_any_element()));
        self
    }

    /// A cell on a row of its own.
    pub fn full(mut self, cell: impl IntoElement) -> Self {
        self.cells.push((Span::Full, cell.into_any_element()));
        self
    }
}

impl Default for FormGrid {
    fn default() -> Self {
        Self::new()
    }
}

impl RenderOnce for FormGrid {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let spans: Vec<Span> = self.cells.iter().map(|(span, _)| *span).collect();
        let plan = plan_rows(&spans, self.columns);
        let mut cells: Vec<Option<AnyElement>> =
            self.cells.into_iter().map(|(_, cell)| Some(cell)).collect();
        let columns = self.columns;
        v_flex()
            .w_full()
            .gap_3()
            .children(plan.into_iter().map(|row| {
                let full = row.len() == 1 && (columns == 1 || spans[row[0]] == Span::Full);
                let items = row.into_iter().filter_map(|index| cells[index].take());
                if full {
                    v_flex().w_full().children(items).into_any_element()
                } else {
                    h_flex()
                        .w_full()
                        .gap_3()
                        .items_start()
                        .children(items.map(|cell| div().flex_1().min_w_0().child(cell)))
                        .into_any_element()
                }
            }))
    }
}

/// A group of rows under a title (`text_sm`, semibold) and an optional description, with a
/// hairline above it when it follows other content.
#[derive(IntoElement)]
pub struct FormSection {
    title: SharedString,
    description: Option<SharedString>,
    divided: bool,
    children: Vec<AnyElement>,
}

impl FormSection {
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            description: None,
            divided: false,
            children: Vec::new(),
        }
    }

    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// A hairline above the section, for one that follows another.
    pub fn divided(mut self, divided: bool) -> Self {
        self.divided = divided;
        self
    }
}

impl ParentElement for FormSection {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for FormSection {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let (border, muted) = (theme.border, theme.muted_foreground);
        v_flex()
            .w_full()
            .gap_3()
            .when(self.divided, |this| {
                this.pt_3().border_t_1().border_color(border)
            })
            .child(
                v_flex()
                    .gap_0p5()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(self.title),
                    )
                    .when_some(self.description, |this, description| {
                        this.child(div().text_xs().text_color(muted).child(description))
                    }),
            )
            .children(self.children)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Span::{Full, One};

    #[test]
    fn one_column_is_one_row_each() {
        assert_eq!(
            plan_rows(&[One, One, Full], 1),
            vec![vec![0], vec![1], vec![2]]
        );
    }

    #[test]
    fn two_columns_pair_up() {
        assert_eq!(plan_rows(&[One, One, One], 2), vec![vec![0, 1], vec![2]]);
    }

    #[test]
    fn full_cells_stand_alone() {
        assert_eq!(
            plan_rows(&[One, Full, One, One], 2),
            vec![vec![0], vec![1], vec![2, 3]]
        );
    }

    #[test]
    fn zero_columns_count_as_one() {
        assert_eq!(plan_rows(&[One, One], 0), vec![vec![0], vec![1]]);
    }
}
