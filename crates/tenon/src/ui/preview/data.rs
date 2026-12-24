//! JSON, YAML and TOML files compared key by key: a list of the paths whose values were
//! added, removed or changed, with the values before and after.

use std::sync::Arc;

use gpui_kit::component::v_flex;
use gpui_kit::{
    AnyElement, App, IntoElement, ParentElement as _, SharedString, Styled as _,
    UniformListScrollHandle, div, uniform_list,
};
use tenon_kit::feedback::EmptyState;
use tenon_kit::foundations::{Badge, Tone};
use tenon_kit::layout::with_scrollbar;
use tenon_kit::preview::{ChangeKind, ChangeRow, SummaryBar};
use tenon_model::{DiffSides, FileDiff};

use crate::i18n::fl;
use crate::preview::data::{self, Change, Format, MAX_PARSED_BYTES, Value};
use crate::settings::PreviewMode;

/// The longest value shown, in characters.
const VALUE_CHARS: usize = 160;

/// A data file's changes, worked out on the background thread.
pub(crate) struct DataPreview {
    path: String,
    format: Format,
    outcome: Outcome,
}

enum Outcome {
    /// The changes as shown (shared with the list, built once), and how many were added,
    /// changed and removed.
    Changes {
        lines: Arc<Vec<Line>>,
        counts: (usize, usize, usize),
    },
    /// A version could not be read: whether it is the old one, and the parser's words.
    Unreadable { old: bool, detail: String },
}

/// A data preview on screen; a refresh of the same file keeps its scroll position.
pub(crate) struct DataView {
    preview: DataPreview,
    scroll: UniformListScrollHandle,
}

impl DataView {
    pub(super) fn new(preview: DataPreview, previous: Option<&DataView>) -> Self {
        let scroll = previous
            .filter(|previous| previous.preview.path == preview.path)
            .map_or_else(UniformListScrollHandle::new, |previous| {
                previous.scroll.clone()
            });
        Self { preview, scroll }
    }
}

/// The changes between the two versions of `diff`'s file. Runs on a background thread.
pub(super) fn load(diff: &FileDiff, format: Format, sides: DiffSides) -> Option<DataPreview> {
    if [&sides.old, &sides.new]
        .into_iter()
        .flatten()
        .any(|bytes| bytes.len() > MAX_PARSED_BYTES)
        || (sides.old.is_none() && sides.new.is_none())
    {
        return None;
    }
    let read = |bytes: &Option<Vec<u8>>| {
        bytes
            .as_ref()
            .map(|bytes| data::parse(format, &String::from_utf8_lossy(bytes)))
            .transpose()
    };
    let outcome = match (read(&sides.old), read(&sides.new)) {
        (Err(error), _) => Outcome::Unreadable {
            old: true,
            detail: error.0,
        },
        (_, Err(error)) => Outcome::Unreadable {
            old: false,
            detail: error.0,
        },
        (Ok(old), Ok(new)) => {
            // An added or deleted file: everything in it was added or removed.
            let empty = |other: &Option<Value>| match other {
                Some(Value::Array(_)) => Value::Array(Vec::new()),
                Some(Value::Object(_)) => Value::Object(Vec::new()),
                _ => Value::Null,
            };
            let old = old.unwrap_or_else(|| empty(&new));
            let new = new.unwrap_or_else(|| empty(&Some(old.clone())));
            let changes = data::changes(&old, &new);
            let count =
                |pick: fn(&Change) -> bool| changes.iter().filter(|each| pick(each)).count();
            Outcome::Changes {
                counts: (
                    count(|each| matches!(each, Change::Added { .. })),
                    count(|each| matches!(each, Change::Changed { .. })),
                    count(|each| matches!(each, Change::Removed { .. })),
                ),
                lines: Arc::new(changes.iter().map(Line::new).collect()),
            }
        }
    };
    Some(DataPreview {
        path: diff.path.clone(),
        format,
        outcome,
    })
}

/// The file's pane: its text diff, or its changes key by key.
pub(super) fn with_diff(view: &DataView, diff: AnyElement, cx: &App) -> AnyElement {
    let mode = super::mode(false, cx);
    let body = match mode {
        PreviewMode::Changes => diff,
        _ => changes(view),
    };
    super::pane(
        mode,
        &[
            (PreviewMode::Changes, fl!("preview-changes")),
            (PreviewMode::Preview, fl!("preview-keys")),
        ],
        body,
    )
}

fn changes(view: &DataView) -> AnyElement {
    let format = match view.preview.format {
        Format::Json => "JSON",
        Format::Yaml => "YAML",
        Format::Toml => "TOML",
    };
    let changes = match &view.preview.outcome {
        Outcome::Unreadable { old, detail } => {
            let message = if *old {
                fl!("preview-unreadable-old", format = format)
            } else {
                fl!("preview-unreadable-new", format = format)
            };
            return EmptyState::new("data-unreadable", message)
                .description(detail.clone())
                .into_any_element();
        }
        Outcome::Changes { lines, .. } if lines.is_empty() => {
            return EmptyState::line("data-same", fl!("preview-same-data")).into_any_element();
        }
        Outcome::Changes { lines, counts } => (lines, counts),
    };
    let (rows, &(added, changed, removed)) = changes;
    let summary = fl!(
        "preview-change-counts",
        added = added,
        changed = changed,
        removed = removed
    );
    let cut =
        (rows.len() >= data::MAX_CHANGES).then(|| fl!("preview-cut", count = data::MAX_CHANGES));
    change_list("data-changes", rows, &view.scroll, summary, cut)
}

/// A list of changes under a summary line (with an optional note after it).
pub(super) fn change_list(
    id: &'static str,
    rows: &Arc<Vec<Line>>,
    scroll: &UniformListScrollHandle,
    summary: String,
    note: Option<String>,
) -> AnyElement {
    let rows = Arc::clone(rows);
    let list = uniform_list(id, rows.len(), move |range, _, _| {
        range
            .filter_map(|index| {
                let line = rows.get(index)?;
                let kind = match line.kind {
                    Kind::Added => ChangeKind::Added,
                    Kind::Removed => ChangeKind::Removed,
                    Kind::Changed => ChangeKind::Changed,
                    Kind::Upgraded { .. } => ChangeKind::Upgraded,
                    Kind::Downgraded => ChangeKind::Downgraded,
                };
                let major = matches!(line.kind, Kind::Upgraded { major: true });
                let label = line
                    .label
                    .clone()
                    .unwrap_or_else(|| fl!("preview-data-root").into());
                let mut row = ChangeRow::new((id, index), kind).label(label);
                if let Some(old) = &line.old {
                    row = row.old(old.clone());
                }
                if let Some(new) = &line.new {
                    row = row.new_value(new.clone());
                }
                if line.direct {
                    row = row.badge(Badge::new(fl!("preview-direct")).tone(Tone::Accent).small());
                }
                if major {
                    row = row.badge(Badge::new(fl!("preview-major")).tone(Tone::Warning).small());
                }
                Some(row)
            })
            .collect()
    })
    .track_scroll(scroll)
    .size_full();

    let mut bar = SummaryBar::new(summary);
    if let Some(note) = note {
        bar = bar.note(note);
    }
    v_flex()
        .size_full()
        .min_h_0()
        .child(bar)
        .child(
            div()
                .flex_1()
                .min_h_0()
                .child(with_scrollbar("change-list-scroll", list, scroll)),
        )
        .into_any_element()
}

pub(super) enum Kind {
    Added,
    Removed,
    Changed,
    /// A newer version; `major` when it is a breaking one by semver.
    Upgraded {
        major: bool,
    },
    Downgraded,
}

/// One change, as shown.
pub(super) struct Line {
    pub(super) kind: Kind,
    /// The path or package; None for the whole document.
    pub(super) label: Option<SharedString>,
    pub(super) old: Option<SharedString>,
    pub(super) new: Option<SharedString>,
    /// A package the project depends on itself (in a lockfile), marked as such.
    pub(super) direct: bool,
}

impl Line {
    fn new(change: &Change) -> Self {
        let label = (!change.path().0.is_empty()).then(|| change.path().to_string().into());
        let shown = |value: &Value| Some(SharedString::from(value.summary(VALUE_CHARS)));
        match change {
            Change::Added { value, .. } => Line {
                kind: Kind::Added,
                label,
                old: None,
                new: shown(value),
                direct: false,
            },
            Change::Removed { value, .. } => Line {
                kind: Kind::Removed,
                label,
                old: shown(value),
                new: None,
                direct: false,
            },
            Change::Changed { old, new, .. } => {
                let (old, new) = data::changed_summaries(old, new, VALUE_CHARS);
                Line {
                    kind: Kind::Changed,
                    label,
                    old: Some(old.into()),
                    new: Some(new.into()),
                    direct: false,
                }
            }
        }
    }
}
