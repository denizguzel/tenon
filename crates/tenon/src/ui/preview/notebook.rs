//! Jupyter notebooks as their cells: each added, removed or edited cell with a line diff
//! of its source and its outputs; unchanged cells folded away.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::component::v_flex;
use gpui_kit::{
    AnyElement, App, IntoElement, ParentElement as _, SharedString, Styled as _,
    UniformListScrollHandle, div, uniform_list,
};
use tenon_kit::controls::{Segment, Segmented};
use tenon_kit::feedback::EmptyState;
use tenon_kit::foundations::{Badge, Tone};
use tenon_kit::layout::with_scrollbar;
use tenon_kit::preview::{
    CollapsedRow, DiffLine, LineTag, NotebookCellHeader, OutputLabel, SummaryBar,
};
use tenon_model::{DiffSides, FileDiff};

use crate::i18n::fl;
use crate::preview::notebook::{
    self, CellChange, CellDiff, CellKind, MAX_READ_BYTES, OutputLine, Tag,
};
use crate::settings::PreviewMode;

/// A notebook's cell changes, worked out on the background thread.
pub(crate) struct NotebookPreview {
    path: String,
    outcome: Outcome,
}

enum Outcome {
    Cells {
        cells: Arc<Vec<CellDiff>>,
        /// The rows for each choice: `[outputs][only changed]`.
        rows: [[Arc<Vec<Row>>; 2]; 2],
        /// Added, edited, removed cells, with outputs counted and without.
        counts: [(usize, usize, usize); 2],
    },
    Unreadable {
        old: bool,
        detail: String,
    },
}

/// One line of the cell list.
enum Row {
    /// A cell's title: an index into the cells.
    Header(usize),
    Source(Tag, SharedString),
    OutputLabel,
    Output(Tag, OutputLine),
    /// Unchanged cells folded away.
    Hidden(usize),
}

/// A notebook preview on screen; a refresh of the same file keeps its choices and
/// scrolling.
pub(crate) struct NotebookView {
    preview: NotebookPreview,
    scroll: UniformListScrollHandle,
    only_changed: Rc<Cell<Option<bool>>>,
    outputs: Rc<Cell<Option<bool>>>,
}

impl NotebookView {
    pub(super) fn new(preview: NotebookPreview, previous: Option<&NotebookView>) -> Self {
        match previous.filter(|previous| previous.preview.path == preview.path) {
            Some(previous) => Self {
                preview,
                scroll: previous.scroll.clone(),
                only_changed: Rc::clone(&previous.only_changed),
                outputs: Rc::clone(&previous.outputs),
            },
            None => Self {
                preview,
                scroll: UniformListScrollHandle::new(),
                only_changed: Rc::default(),
                outputs: Rc::default(),
            },
        }
    }
}

/// The cell changes between the two versions of `diff`'s notebook. Runs on a background
/// thread.
pub(super) fn load(diff: &FileDiff, sides: DiffSides) -> Option<NotebookPreview> {
    if [&sides.old, &sides.new]
        .into_iter()
        .flatten()
        .any(|bytes| bytes.len() > MAX_READ_BYTES)
        || (sides.old.is_none() && sides.new.is_none())
    {
        return None;
    }
    let read = |bytes: &Option<Vec<u8>>| {
        bytes.as_ref().map_or(Ok(Vec::new()), |bytes| {
            notebook::parse(&String::from_utf8_lossy(bytes))
        })
    };
    let outcome = match (read(&sides.old), read(&sides.new)) {
        (Err(detail), _) => Outcome::Unreadable { old: true, detail },
        (_, Err(detail)) => Outcome::Unreadable { old: false, detail },
        (Ok(old), Ok(new)) => {
            let cells = notebook::compare(&old, &new);
            let rows = [false, true].map(|outputs| {
                [false, true].map(|only_changed| Arc::new(rows(&cells, outputs, only_changed)))
            });
            let counts = [false, true].map(|outputs| {
                cells
                    .iter()
                    .fold((0, 0, 0), |(added, edited, removed), cell| {
                        match cell.change {
                            CellChange::Added => (added + 1, edited, removed),
                            CellChange::Removed => (added, edited, removed + 1),
                            CellChange::Edited => (added, edited + 1, removed),
                            CellChange::OutputsChanged if outputs => (added, edited + 1, removed),
                            CellChange::OutputsChanged | CellChange::Same => {
                                (added, edited, removed)
                            }
                        }
                    })
            });
            Outcome::Cells {
                cells: Arc::new(cells),
                rows,
                counts,
            }
        }
    };
    Some(NotebookPreview {
        path: diff.path.clone(),
        outcome,
    })
}

/// Whether `cell` counts as changed when outputs do (`outputs`) or do not.
fn is_changed(cell: &CellDiff, outputs: bool) -> bool {
    match cell.change {
        CellChange::Same => false,
        CellChange::OutputsChanged => outputs,
        CellChange::Added | CellChange::Removed | CellChange::Edited => true,
    }
}

fn rows(cells: &[CellDiff], outputs: bool, only_changed: bool) -> Vec<Row> {
    let mut rows = Vec::new();
    let mut hidden = 0;
    for (index, cell) in cells.iter().enumerate() {
        if only_changed && !is_changed(cell, outputs) {
            hidden += 1;
            continue;
        }
        if hidden > 0 {
            rows.push(Row::Hidden(hidden));
            hidden = 0;
        }
        rows.push(Row::Header(index));
        rows.extend(
            cell.source
                .iter()
                .map(|(tag, line)| Row::Source(*tag, SharedString::from(line.clone()))),
        );
        if outputs && !cell.outputs.is_empty() {
            rows.push(Row::OutputLabel);
            rows.extend(
                cell.outputs
                    .iter()
                    .map(|(tag, line)| Row::Output(*tag, line.clone())),
            );
        }
    }
    if hidden > 0 {
        rows.push(Row::Hidden(hidden));
    }
    rows
}

/// The notebook's pane: its text diff, or its cells.
pub(super) fn with_diff(view: &NotebookView, diff: AnyElement, cx: &App) -> AnyElement {
    let mode = super::mode(false, cx);
    let body = match mode {
        PreviewMode::Changes => diff,
        _ => cells(view),
    };
    super::pane(
        mode,
        &[
            (PreviewMode::Changes, fl!("preview-changes")),
            (PreviewMode::Preview, fl!("preview-cells")),
        ],
        body,
    )
}

fn cells(view: &NotebookView) -> AnyElement {
    let (cells, rows, counts) = match &view.preview.outcome {
        Outcome::Unreadable { old, detail } => {
            let message = if *old {
                fl!("notebook-unreadable-old")
            } else {
                fl!("notebook-unreadable-new")
            };
            return EmptyState::new("notebook-unreadable", message)
                .description(detail.clone())
                .into_any_element();
        }
        Outcome::Cells {
            cells,
            rows,
            counts,
        } => (cells, rows, counts),
    };
    let outputs = view.outputs.get().unwrap_or(true);
    let (added, edited, removed) = counts[usize::from(outputs)];
    let any_change = added + edited + removed > 0;
    // Unchanged notebooks show all their cells.
    let only_changed = view.only_changed.get().unwrap_or(true) && any_change;
    let rows = Arc::clone(&rows[usize::from(outputs)][usize::from(only_changed)]);

    let summary = if any_change {
        fl!(
            "preview-change-counts",
            added = added,
            changed = edited,
            removed = removed
        )
    } else if !outputs && counts[1] != (0, 0, 0) {
        fl!("notebook-only-outputs")
    } else {
        fl!("notebook-same")
    };
    let mut bar = SummaryBar::new(summary).trailing(switch(
        "notebook-outputs-switch",
        &view.outputs,
        outputs,
        [
            (true, fl!("notebook-with-outputs")),
            (false, fl!("notebook-without-outputs")),
        ],
    ));
    if any_change {
        bar = bar.trailing(switch(
            "notebook-cells-switch",
            &view.only_changed,
            only_changed,
            [
                (false, fl!("notebook-all-cells")),
                (true, fl!("notebook-changed-cells")),
            ],
        ));
    }

    let cells = Arc::clone(cells);
    let list = uniform_list("notebook-cells", rows.len(), move |range, _, _| {
        range
            .filter_map(|index| {
                Some(match rows.get(index)? {
                    Row::Header(cell) => header(cells.get(*cell)?, outputs).into_any_element(),
                    Row::Source(tag, text) => {
                        DiffLine::new(line_tag(*tag), text.clone()).into_any_element()
                    }
                    Row::OutputLabel => OutputLabel::new(fl!("notebook-output")).into_any_element(),
                    Row::Output(tag, output) => {
                        let (text, shown) = output_text(output);
                        DiffLine::new(line_tag(*tag), text)
                            .error(shown == Shown::Error)
                            .muted(shown == Shown::Muted)
                            .into_any_element()
                    }
                    Row::Hidden(count) => {
                        CollapsedRow::new(fl!("notebook-unchanged-cells", count = count))
                            .into_any_element()
                    }
                })
            })
            .collect()
    })
    .with_horizontal_sizing_behavior(gpui_kit::ListHorizontalSizingBehavior::Unconstrained)
    .track_scroll(&view.scroll)
    .size_full();

    v_flex()
        .size_full()
        .min_h_0()
        .child(bar)
        .child(div().flex_1().min_h_0().child(with_scrollbar(
            "notebook-scroll",
            list,
            &view.scroll,
        )))
        .into_any_element()
}

fn line_tag(tag: Tag) -> LineTag {
    match tag {
        Tag::Same => LineTag::Same,
        Tag::Added => LineTag::Added,
        Tag::Removed => LineTag::Removed,
    }
}

/// A cell's title row: what changed, its kind and number, and its execution counts.
fn header(cell: &CellDiff, outputs: bool) -> NotebookCellHeader {
    // A removed cell has no place in the new notebook: it is named by its old one. A
    // cell that moved says where it was.
    let title = match (cell.new, cell.kind) {
        (Some(number), CellKind::Code) => fl!("notebook-code-cell", number = number),
        (Some(number), CellKind::Markdown) => fl!("notebook-markdown-cell", number = number),
        (Some(number), CellKind::Raw) => fl!("notebook-raw-cell", number = number),
        (None, CellKind::Code) => fl!("notebook-code"),
        (None, CellKind::Markdown) => fl!("notebook-markdown"),
        (None, CellKind::Raw) => fl!("notebook-raw"),
    };
    let was = cell
        .old
        .filter(|old| cell.new != Some(*old))
        .map(|old| fl!("notebook-was", number = old));
    let badge = match cell.change {
        CellChange::Added => Some((Tone::Success, fl!("notebook-added"))),
        CellChange::Removed => Some((Tone::Danger, fl!("notebook-removed"))),
        CellChange::Edited => Some((Tone::Warning, fl!("notebook-edited"))),
        CellChange::OutputsChanged if outputs => {
            Some((Tone::Warning, fl!("notebook-outputs-changed")))
        }
        CellChange::OutputsChanged | CellChange::Same => None,
    };
    let count = |count: Option<u64>| count.map(|count| format!("[{count}]"));
    let execution = match cell.execution {
        (Some(old), Some(new)) if old != new => Some(format!("[{old}] → [{new}]")),
        (old, new) => count(new).or(count(old)),
    };
    let mut header = NotebookCellHeader::new(title);
    if let Some((tone, text)) = badge {
        header = header.badge(Badge::new(text).tone(tone).small());
    }
    if let Some(was) = was {
        header = header.was(was);
    }
    if let Some(execution) = execution {
        header = header.execution(execution);
    }
    header
}

/// How an output line is drawn.
#[derive(PartialEq, Eq)]
enum Shown {
    Plain,
    Error,
    /// Stands for something not shown (an image, a MIME type).
    Muted,
}

/// How an output line reads, and how it is drawn.
fn output_text(output: &OutputLine) -> (SharedString, Shown) {
    match output {
        OutputLine::Text(text) => (SharedString::from(text.clone()), Shown::Plain),
        OutputLine::Error { name, value } => (
            SharedString::from(match value.is_empty() {
                true => name.clone(),
                false => format!("{name}: {value}"),
            }),
            Shown::Error,
        ),
        OutputLine::Image { mime, size } => (
            fl!(
                "notebook-image",
                format = mime
                    .trim_start_matches("image/")
                    .trim_end_matches("+xml")
                    .to_uppercase(),
                size = crate::text::file_size(*size as u64)
            )
            .into(),
            Shown::Muted,
        ),
        OutputLine::Other { mime } => (
            fl!("notebook-other-output", mime = mime.clone()).into(),
            Shown::Muted,
        ),
    }
}

/// A two-way switch over the choice in `cell`.
fn switch(
    id: &'static str,
    cell: &Rc<Cell<Option<bool>>>,
    current: bool,
    options: [(bool, String); 2],
) -> Segmented {
    let values = options.each_ref().map(|(value, _)| *value);
    let choice = Rc::clone(cell);
    Segmented::new(
        id,
        options.into_iter().map(|(_, label)| Segment::new(label)),
    )
    .small()
    .selected(values.iter().position(|value| *value == current))
    .on_change(move |index, window, _| {
        if let Some(value) = values.get(index) {
            choice.set(Some(*value));
            window.refresh();
        }
    })
}
