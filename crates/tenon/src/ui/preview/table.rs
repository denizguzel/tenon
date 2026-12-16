//! CSV and TSV files as a table: every row of the new version (and the removed rows of
//! the old one), with added, removed and changed rows tinted and changed cells showing
//! their old value.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::component::{ActiveTheme as _, v_flex};
use gpui_kit::{
    AnyElement, App, Hsla, IntoElement, ParentElement as _, Rems, SharedString, Styled as _,
    UniformListScrollHandle, div, prelude::FluentBuilder as _, rems,
};
use tenon_kit::controls::{Segment, Segmented};
use tenon_kit::foundations::tokens::height;
use tenon_kit::preview::SummaryBar;
use tenon_kit::table::{Align, Column, DataTable, RowTint, TableRow};
use tenon_model::{DiffSides, FileDiff};

use crate::i18n::fl;
use crate::preview::table::{self, MAX_READ_BYTES, Row, RowChange, Table};
use crate::settings::PreviewMode;

/// Both versions of a table, lined up on the background thread.
pub(crate) struct TablePreview {
    path: String,
    table: Table,
    /// The first row, the table's header.
    header: Option<Row>,
    /// The rows under the header, shared with the list (built once, not on every frame).
    rows: Arc<Vec<Row>>,
    /// Where in `rows` the added, removed and changed rows are.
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
    let header = table.header.take();
    let rows: Arc<Vec<Row>> = Arc::new(std::mem::take(&mut table.rows));
    let changed_rows = Arc::new(
        rows.iter()
            .enumerate()
            .filter(|(_, row)| row.change != RowChange::Same)
            .map(|(index, _)| index)
            .collect(),
    );
    Some(TablePreview {
        path: diff.path.clone(),
        table,
        header,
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
    )
}

/// The width of a column `chars` characters wide.
fn column_width(chars: usize) -> Rems {
    rems(chars as f32 * 0.47 + 1.25)
}

/// The width of the row number column.
const NUMBER_WIDTH: f32 = 3.5;

fn render(view: &TableView, cx: &App) -> AnyElement {
    let table = &view.preview.table;
    let summary = fl!(
        "preview-change-counts",
        added = table.added,
        changed = table.changed,
        removed = table.removed
    );
    let header = view.preview.header.as_ref();
    let columns = std::iter::once(Column::new("#").width(rems(NUMBER_WIDTH)).align(Align::End))
        .chain(table.widths.iter().enumerate().map(|(column, chars)| {
            // A changed header cell shows both its versions.
            let label = header.map_or_else(String::new, |row| {
                let text = row.cells.get(column).map_or("", String::as_str);
                match row.changed_cell(column) {
                    Some(old) => format!("{old} \u{2192} {text}"),
                    None => text.to_owned(),
                }
            });
            Column::new(one_line(&label)).width(column_width(*chars))
        }))
        .collect();
    let columns_count = table.widths.len();
    let muted = cx.theme().muted_foreground;
    let rows = Arc::clone(&view.preview.rows);
    let only_changed = view.only_changed();
    let shown = only_changed.then(|| Arc::clone(&view.preview.changed_rows));
    let count = shown.as_ref().map_or(rows.len(), |shown| shown.len());
    let list = DataTable::new("preview-table", columns)
        .rows(count, move |range, _, _| {
            range
                .filter_map(|index| {
                    let index = shown
                        .as_ref()
                        .map_or(Some(index), |shown| shown.get(index).copied())?;
                    Some(table_row(rows.get(index)?, columns_count, muted))
                })
                .collect()
        })
        .row_height(height::COMMIT_ROW)
        .mono(true)
        .horizontal_scroll(true)
        .focused(false)
        .scroll(&view.scroll)
        .aria_label(fl!("preview-table"));

    let mut bar = SummaryBar::new(summary);
    if table.cut {
        bar = bar.note(fl!("preview-rows-cut", rows = table::MAX_ROWS));
    }
    v_flex()
        .size_full()
        .min_h_0()
        .child(bar.trailing(row_switch(view, only_changed)))
        .child(div().flex_1().min_h_0().child(list))
        .into_any_element()
}

/// One row of the table: its number in the new version (a removed row has none), then a
/// cell per column, changed cells with their old value.
fn table_row(row: &Row, columns: usize, muted: Hsla) -> TableRow {
    let removed = row.change == RowChange::Removed;
    let number = row.new_number.map(|number| number.to_string());
    let mut line = TableRow::new()
        .tint(match row.change {
            RowChange::Same => None,
            RowChange::Added => Some(RowTint::Added),
            RowChange::Removed => Some(RowTint::Removed),
            RowChange::Changed(_) => Some(RowTint::Changed),
        })
        .cell(div().truncate().text_color(muted).children(number));
    for column in 0..columns {
        let text = div()
            .min_w_0()
            .truncate()
            .when(removed, |text| text.line_through().text_color(muted))
            .child(one_line(row.cells.get(column).map_or("", String::as_str)));
        line = match row.changed_cell(column) {
            Some(old) => line.changed_cell(text, one_line(old)),
            None => line.cell(text),
        };
    }
    line
}

/// The switch between all rows and only the changed ones.
fn row_switch(view: &TableView, only_changed: bool) -> Segmented {
    let choice = Rc::clone(&view.only_changed);
    Segmented::new(
        "table-rows-switch",
        [
            Segment::new(fl!("preview-all-rows")),
            Segment::new(fl!("preview-changed-rows")),
        ],
    )
    .small()
    .selected(usize::from(only_changed))
    .on_change(move |index, window, _| {
        choice.set(Some(index == 1));
        window.refresh();
    })
}

/// A cell's text on one line: line breaks shown as `⏎`.
fn one_line(text: &str) -> SharedString {
    if text.contains(['\n', '\r']) {
        text.replace("\r\n", "⏎").replace(['\n', '\r'], "⏎").into()
    } else {
        SharedString::from(text.to_owned())
    }
}
