//! CSV and TSV files as a table: every row of the new version (and the removed rows of
//! the old one), with added, removed and changed rows tinted and changed cells showing
//! their old value.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::component::{ActiveTheme as _, h_flex, scroll::Scrollbar, v_flex};
use gpui_kit::{
    AnyElement, App, InteractiveElement as _, IntoElement, ListHorizontalSizingBehavior,
    ParentElement as _, Rems, SharedString, StatefulInteractiveElement as _, Styled as _,
    UniformListScrollHandle, div, prelude::FluentBuilder as _, rems, uniform_list,
};
use tenon_model::{DiffSides, FileDiff};

use crate::i18n::fl;
use crate::preview::table::{self, MAX_READ_BYTES, Row, RowChange, Table};
use crate::settings::PreviewMode;
use crate::ui::theme::TenonColors;

/// Both versions of a table, lined up on the background thread.
pub(crate) struct TablePreview {
    path: String,
    table: Table,
    /// The header and the rows, shared with the list (built once, not on every frame).
    rows: Arc<Vec<Row>>,
    /// Where in `rows` the header and the added, removed and changed rows are.
    changed_rows: Arc<Vec<usize>>,
}

/// A table on screen; a refresh of the same file keeps its scroll position and whether
/// only the changed rows are shown.
pub(crate) struct TableView {
    preview: TablePreview,
    scroll: UniformListScrollHandle,
    /// Only the changed rows: the user's choice, or None for the default.
    only_changed: Rc<Cell<Option<bool>>>,
}

/// Tables with more rows than this show only their changed rows at first.
const LONG_TABLE_ROWS: usize = 200;

impl TableView {
    pub(super) fn new(preview: TablePreview, previous: Option<&TableView>) -> Self {
        match previous.filter(|previous| previous.preview.path == preview.path) {
            Some(previous) => Self {
                preview,
                scroll: previous.scroll.clone(),
                only_changed: Rc::clone(&previous.only_changed),
            },
            None => Self {
                preview,
                scroll: UniformListScrollHandle::new(),
                only_changed: Rc::default(),
            },
        }
    }

    /// Whether only the changed rows are shown.
    fn only_changed(&self) -> bool {
        let table = &self.preview.table;
        let changes = table.added + table.removed + table.changed;
        self.only_changed
            .get()
            .unwrap_or(self.preview.rows.len() > LONG_TABLE_ROWS && changes > 0)
    }
}

/// The rows of both versions of `diff`'s file. Runs on a background thread.
pub(super) fn load(diff: &FileDiff, delimiter: char, sides: DiffSides) -> Option<TablePreview> {
    if [&sides.old, &sides.new]
        .into_iter()
        .flatten()
        .any(|bytes| bytes.len() > MAX_READ_BYTES)
        || (sides.old.is_none() && sides.new.is_none())
    {
        return None;
    }
    let mut cut = false;
    let mut read = |bytes: &Option<Vec<u8>>| {
        bytes.as_ref().map(|bytes| {
            let (rows, more) = table::parse(&String::from_utf8_lossy(bytes), delimiter);
            cut |= more;
            rows
        })
    };
    let (old, new) = (read(&sides.old), read(&sides.new));
    let mut table = table::compare(old.as_deref(), new.as_deref());
    table.cut = cut;
    let rows: Arc<Vec<Row>> = Arc::new(
        table
            .header
            .take()
            .into_iter()
            .chain(std::mem::take(&mut table.rows))
            .collect(),
    );
    let changed_rows = Arc::new(
        rows.iter()
            .enumerate()
            .filter(|(index, row)| *index == 0 || row.change != RowChange::Same)
            .map(|(index, _)| index)
            .collect(),
    );
    Some(TablePreview {
        path: diff.path.clone(),
        table,
        rows,
        changed_rows,
    })
}

/// The file's pane: its text diff, or the table.
pub(super) fn with_diff(view: &TableView, diff: AnyElement, cx: &App) -> AnyElement {
    let mode = super::mode(false, cx);
    let body = match mode {
        PreviewMode::Changes => diff,
        _ => render(view, cx),
    };
    super::pane(
        mode,
        &[
            (PreviewMode::Changes, fl!("preview-changes")),
            (PreviewMode::Preview, fl!("preview-table")),
        ],
        body,
        cx,
    )
}

/// The width of a column `chars` characters wide.
fn column_width(chars: usize) -> Rems {
    rems(chars as f32 * 0.47 + 1.25)
}

/// The width of the row number column.
const NUMBER_WIDTH: f32 = 3.5;

fn render(view: &TableView, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let table = &view.preview.table;
    let summary = fl!(
        "preview-change-counts",
        added = table.added,
        changed = table.changed,
        removed = table.removed
    );
    let colors = TenonColors::get(cx);
    let widths: Rc<Vec<Rems>> = Rc::new(table.widths.iter().copied().map(column_width).collect());
    let rows = Arc::clone(&view.preview.rows);
    let only_changed = view.only_changed();
    let shown = only_changed.then(|| Arc::clone(&view.preview.changed_rows));
    let count = shown.as_ref().map_or(rows.len(), |shown| shown.len());
    let mono = theme.mono_font_family.clone();
    let (foreground, muted, border, header_background) = (
        theme.foreground,
        theme.muted_foreground,
        theme.border,
        theme.muted,
    );
    let list = uniform_list(
        if only_changed {
            "table-changed-rows"
        } else {
            "table-rows"
        },
        count,
        move |range, _, _| {
            range
                .filter_map(|index| {
                    let index = shown
                        .as_ref()
                        .map_or(Some(index), |shown| shown.get(index).copied())?;
                    let row = rows.get(index)?;
                    let header = index == 0;
                    let tint = match row.change {
                        RowChange::Same if header => Some(header_background),
                        RowChange::Same => None,
                        RowChange::Added => Some(colors.added.opacity(0.12)),
                        RowChange::Removed => Some(colors.deleted.opacity(0.12)),
                        RowChange::Changed(_) => Some(colors.modified.opacity(0.06)),
                    };
                    let removed = row.change == RowChange::Removed;
                    // The row's number in the new version; a removed row has none.
                    let number = row.new_number.map(|number| number.to_string());
                    let cell = |column: usize, width: Rems| {
                        let text = row.cells.get(column).map_or("", String::as_str);
                        let old = row.changed_cell(column);
                        div()
                            .flex_none()
                            .w(width)
                            .h_full()
                            .px_2()
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .overflow_hidden()
                            .border_r_1()
                            .border_color(border.opacity(0.6))
                            .when(old.is_some(), |cell| cell.bg(colors.modified.opacity(0.22)))
                            .when_some(old, |cell, old| {
                                cell.child(
                                    div()
                                        .flex_none()
                                        .line_through()
                                        .text_color(colors.deleted)
                                        .child(one_line(old)),
                                )
                            })
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .when(header, |text| {
                                        text.font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                    })
                                    .when(removed, |text| text.line_through().text_color(muted))
                                    .child(one_line(text)),
                            )
                    };
                    Some(
                        h_flex()
                            .h(rems(1.75))
                            .border_b_1()
                            .border_color(border.opacity(0.6))
                            .font_family(mono.clone())
                            .text_xs()
                            .text_color(foreground)
                            .when_some(tint, |row, tint| row.bg(tint))
                            .child(
                                div()
                                    .flex_none()
                                    .w(rems(NUMBER_WIDTH))
                                    .h_full()
                                    .px_2()
                                    .flex()
                                    .items_center()
                                    .justify_end()
                                    .border_r_1()
                                    .border_color(border)
                                    .text_color(muted)
                                    .children(number),
                            )
                            .children(
                                widths
                                    .iter()
                                    .enumerate()
                                    .map(|(column, width)| cell(column, *width)),
                            ),
                    )
                })
                .collect()
        },
    )
    .with_horizontal_sizing_behavior(ListHorizontalSizingBehavior::Unconstrained)
    .track_scroll(&view.scroll)
    .size_full();

    v_flex()
        .size_full()
        .min_h_0()
        .child(
            h_flex()
                .flex_none()
                .px_4()
                .py_1p5()
                .gap_2()
                .text_xs()
                .text_color(theme.muted_foreground)
                .border_b_1()
                .border_color(theme.border)
                .child(summary)
                .when(table.cut, |bar| {
                    bar.child("·")
                        .child(fl!("preview-rows-cut", rows = table::MAX_ROWS))
                })
                .child(div().flex_1())
                .child(row_switch(view, only_changed, cx)),
        )
        .child(
            div()
                .relative()
                .flex_1()
                .min_h_0()
                .child(list)
                .child(Scrollbar::new(&view.scroll)),
        )
        .into_any_element()
}

/// The switch between all rows and only the changed ones.
fn row_switch(view: &TableView, only_changed: bool, cx: &App) -> AnyElement {
    let options = [
        (false, "table-all-rows", fl!("preview-all-rows")),
        (true, "table-changed-rows", fl!("preview-changed-rows")),
    ];
    crate::ui::style::segmented(cx)
        .h(rems(1.5))
        .children(options.into_iter().map(|(value, id, label)| {
            let choice = Rc::clone(&view.only_changed);
            crate::ui::style::segment(
                div()
                    .id(id)
                    .flex()
                    .items_center()
                    .on_click(move |_, window, _| {
                        choice.set(Some(value));
                        window.refresh();
                    }),
                value == only_changed,
                cx,
            )
            .text_xs()
            .px_2()
            .child(label)
        }))
        .into_any_element()
}

/// A cell's text on one line: line breaks shown as `⏎`.
fn one_line(text: &str) -> SharedString {
    if text.contains(['\n', '\r']) {
        text.replace("\r\n", "⏎").replace(['\n', '\r'], "⏎").into()
    } else {
        SharedString::from(text.to_owned())
    }
}
