//! Jupyter notebooks compared cell by cell: which cells were added, removed or edited,
//! with a line diff of each edited cell's source and of its outputs.

use serde_json::Value;

use super::data::{Step, align};

/// The largest notebook read; past it the text diff is shown.
pub(crate) const MAX_READ_BYTES: usize = 16 * 1024 * 1024;

/// Whether `path` is a Jupyter notebook.
pub(crate) fn is_notebook(path: &str) -> bool {
    std::path::Path::new(path)
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("ipynb"))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum CellKind {
    Code,
    Markdown,
    Raw,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Cell {
    /// The cell id notebooks have had since nbformat 4.5.
    pub(crate) id: Option<String>,
    pub(crate) kind: CellKind,
    pub(crate) source: String,
    pub(crate) execution_count: Option<u64>,
    pub(crate) outputs: Vec<OutputLine>,
}

/// One line of a cell's outputs, as it is shown.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum OutputLine {
    /// A line of printed text or of a result's plain text.
    Text(String),
    /// An exception: its name and message.
    Error { name: String, value: String },
    /// A picture: its MIME type and size in bytes.
    Image { mime: String, size: usize },
    /// Rich output with no text form: its MIME type.
    Other { mime: String },
}

/// Reads a notebook's cells (nbformat 4; the older formats have no `cells`).
pub(crate) fn parse(text: &str) -> Result<Vec<Cell>, String> {
    let root: Value = serde_json::from_str(text).map_err(|error| error.to_string())?;
    let cells = root
        .get("cells")
        .and_then(Value::as_array)
        .ok_or_else(|| "no \"cells\" array".to_owned())?;
    Ok(cells.iter().map(cell).collect())
}

/// Text that notebooks store as a string or as a list of lines.
fn multiline(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Array(lines)) => lines.iter().filter_map(Value::as_str).collect(),
        _ => String::new(),
    }
}

fn cell(value: &Value) -> Cell {
    let kind = match value.get("cell_type").and_then(Value::as_str) {
        Some("markdown") => CellKind::Markdown,
        Some("raw") => CellKind::Raw,
        _ => CellKind::Code,
    };
    let outputs = value
        .get("outputs")
        .and_then(Value::as_array)
        .map(|outputs| outputs.iter().flat_map(output_lines).collect())
        .unwrap_or_default();
    Cell {
        id: value.get("id").and_then(Value::as_str).map(str::to_owned),
        kind,
        source: multiline(value.get("source")),
        execution_count: value.get("execution_count").and_then(Value::as_u64),
        outputs,
    }
}

fn text_lines(text: &str) -> impl Iterator<Item = OutputLine> + '_ {
    text.trim_end_matches('\n')
        .split('\n')
        .map(|line| OutputLine::Text(line.trim_end_matches('\r').to_owned()))
}

/// What one output shows: its text lines, or what kind of thing it is.
fn output_lines(output: &Value) -> Vec<OutputLine> {
    match output.get("output_type").and_then(Value::as_str) {
        Some("stream") => text_lines(&multiline(output.get("text"))).collect(),
        Some("error") => vec![OutputLine::Error {
            name: output
                .get("ename")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            value: output
                .get("evalue")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
        }],
        Some("execute_result" | "display_data") => {
            let Some(data) = output.get("data").and_then(Value::as_object) else {
                return Vec::new();
            };
            // A picture says more than its `<Figure size 640x480>` text.
            if let Some((mime, value)) = data.iter().find(|(mime, _)| mime.starts_with("image/")) {
                let size = match mime.as_str() {
                    // SVG is stored as text, the others as base64.
                    "image/svg+xml" => multiline(Some(value)).len(),
                    _ => {
                        let encoded = multiline(Some(value));
                        encoded.bytes().filter(|b| !b.is_ascii_whitespace()).count() / 4 * 3
                    }
                };
                return vec![OutputLine::Image {
                    mime: mime.clone(),
                    size,
                }];
            }
            if let Some(text) = data.get("text/plain") {
                return text_lines(&multiline(Some(text))).collect();
            }
            data.keys()
                .next()
                .map(|mime| vec![OutputLine::Other { mime: mime.clone() }])
                .unwrap_or_default()
        }
        _ => Vec::new(),
    }
}

/// How a line of a cell compares between the versions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tag {
    Same,
    Added,
    Removed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CellChange {
    Same,
    Added,
    Removed,
    /// The source or the kind changed.
    Edited,
    /// Only the outputs changed.
    OutputsChanged,
}

/// One cell of the comparison.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CellDiff {
    /// The cell's 1-based position in the old and the new notebook.
    pub(crate) old: Option<usize>,
    pub(crate) new: Option<usize>,
    pub(crate) kind: CellKind,
    pub(crate) change: CellChange,
    pub(crate) execution: (Option<u64>, Option<u64>),
    pub(crate) source: Vec<(Tag, String)>,
    pub(crate) outputs: Vec<(Tag, OutputLine)>,
}

/// Compares two notebooks' cells. Cells are matched by id when every cell has one,
/// otherwise by their kind and source, edited cells by where they sit.
pub(crate) fn compare(old: &[Cell], new: &[Cell]) -> Vec<CellDiff> {
    let with_ids = old.iter().chain(new).all(|cell| cell.id.is_some());
    let steps = if with_ids {
        let ids = |cells: &[Cell]| cells.iter().map(|cell| cell.id.clone()).collect::<Vec<_>>();
        // A different id is a different cell, even in the same place.
        align(&ids(old), &ids(new))
            .into_iter()
            .flat_map(|step| match step {
                Step::Paired(o, n) => vec![Step::Removed(o), Step::Added(n)],
                step => vec![step],
            })
            .collect()
    } else {
        let keys = |cells: &[Cell]| {
            cells
                .iter()
                .map(|cell| (cell.kind, cell.source.clone()))
                .collect::<Vec<_>>()
        };
        align(&keys(old), &keys(new))
    };
    steps
        .into_iter()
        .map(|step| match step {
            Step::Same(o, n) | Step::Paired(o, n) => {
                let (before, after) = (&old[o], &new[n]);
                let edited = before.kind != after.kind || before.source != after.source;
                let change = if edited {
                    CellChange::Edited
                } else if before.outputs != after.outputs {
                    CellChange::OutputsChanged
                } else {
                    CellChange::Same
                };
                CellDiff {
                    old: Some(o + 1),
                    new: Some(n + 1),
                    kind: after.kind,
                    change,
                    execution: (before.execution_count, after.execution_count),
                    source: lines(&source_lines(before), &source_lines(after)),
                    outputs: lines(&before.outputs, &after.outputs),
                }
            }
            Step::Removed(o) => one_side(
                &old[o],
                CellChange::Removed,
                Tag::Removed,
                (Some(o + 1), None),
            ),
            Step::Added(n) => one_side(&new[n], CellChange::Added, Tag::Added, (None, Some(n + 1))),
        })
        .collect()
}

fn source_lines(cell: &Cell) -> Vec<String> {
    if cell.source.is_empty() {
        return Vec::new();
    }
    cell.source
        .trim_end_matches('\n')
        .split('\n')
        .map(|line| line.trim_end_matches('\r').to_owned())
        .collect()
}

fn one_side(
    cell: &Cell,
    change: CellChange,
    tag: Tag,
    (old, new): (Option<usize>, Option<usize>),
) -> CellDiff {
    let count = cell.execution_count;
    CellDiff {
        old,
        new,
        kind: cell.kind,
        change,
        execution: if old.is_some() {
            (count, None)
        } else {
            (None, count)
        },
        source: source_lines(cell)
            .into_iter()
            .map(|line| (tag, line))
            .collect(),
        outputs: cell
            .outputs
            .iter()
            .map(|line| (tag, line.clone()))
            .collect(),
    }
}

/// A line diff: lines that stay, and the removed lines of each changed stretch before
/// its added ones.
fn lines<T: Clone + Eq + std::hash::Hash>(old: &[T], new: &[T]) -> Vec<(Tag, T)> {
    let mut out = Vec::with_capacity(old.len().max(new.len()));
    let mut added = Vec::new();
    for step in align(old, new) {
        match step {
            Step::Same(o, _) => {
                out.append(&mut added);
                out.push((Tag::Same, old[o].clone()));
            }
            Step::Paired(o, n) => {
                out.push((Tag::Removed, old[o].clone()));
                added.push((Tag::Added, new[n].clone()));
            }
            Step::Removed(o) => out.push((Tag::Removed, old[o].clone())),
            Step::Added(n) => added.push((Tag::Added, new[n].clone())),
        }
    }
    out.append(&mut added);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn notebook(cells: &[(&str, &str, &str)]) -> String {
        // (id, type, source); code cells print their source's first word.
        let cells: Vec<Value> = cells
            .iter()
            .map(|(id, kind, source)| {
                let mut cell = serde_json::json!({
                    "cell_type": kind,
                    "metadata": {},
                    "source": source.split_inclusive('\n').collect::<Vec<_>>(),
                });
                if !id.is_empty() {
                    cell["id"] = (*id).into();
                }
                if *kind == "code" {
                    cell["execution_count"] = 1.into();
                    cell["outputs"] = serde_json::json!([{
                        "output_type": "stream",
                        "name": "stdout",
                        "text": [format!("{}\n", source.split_whitespace().next().unwrap_or(""))],
                    }]);
                }
                cell
            })
            .collect();
        serde_json::json!({"cells": cells, "metadata": {}, "nbformat": 4, "nbformat_minor": 5})
            .to_string()
    }

    fn changes(diffs: &[CellDiff]) -> Vec<CellChange> {
        diffs.iter().map(|diff| diff.change).collect()
    }

    #[test]
    fn cells_without_ids_match_by_source() {
        let old = parse(&notebook(&[
            ("", "markdown", "# Title"),
            ("", "code", "import pandas\nx = 1"),
            ("", "code", "print(x)"),
        ]))
        .expect("old");
        let new = parse(&notebook(&[
            ("", "markdown", "# Title"),
            ("", "code", "import numpy"),
            ("", "code", "import pandas\nx = 2"),
            ("", "code", "print(x)"),
        ]))
        .expect("new");
        let diffs = compare(&old, &new);
        assert_eq!(
            changes(&diffs),
            [
                CellChange::Same,
                CellChange::Edited,
                CellChange::Added,
                CellChange::Same
            ]
        );
        assert_eq!(
            diffs[1].source,
            [
                (Tag::Removed, "import pandas".to_owned()),
                (Tag::Removed, "x = 1".to_owned()),
                (Tag::Added, "import numpy".to_owned()),
            ]
        );
        assert_eq!((diffs[2].old, diffs[2].new), (None, Some(3)));
    }

    #[test]
    fn cells_with_ids_match_by_id() {
        let old = parse(&notebook(&[
            ("a", "code", "load()\nclean()"),
            ("b", "code", "plot()"),
            ("c", "markdown", "Notes"),
        ]))
        .expect("old");
        let new = parse(&notebook(&[
            ("a", "code", "load()\nclean()\nfilter()"),
            ("d", "code", "summary()"),
            ("c", "markdown", "Notes"),
        ]))
        .expect("new");
        let diffs = compare(&old, &new);
        assert_eq!(
            changes(&diffs),
            [
                CellChange::Edited,
                CellChange::Removed,
                CellChange::Added,
                CellChange::Same
            ]
        );
        assert_eq!(
            diffs[0].source,
            [
                (Tag::Same, "load()".to_owned()),
                (Tag::Same, "clean()".to_owned()),
                (Tag::Added, "filter()".to_owned()),
            ]
        );
    }

    #[test]
    fn outputs_alone_are_told_apart() {
        let text = notebook(&[("a", "code", "run()")]);
        let old = parse(&text).expect("old");
        let mut new = old.clone();
        new[0].outputs = vec![
            OutputLine::Text("run()".to_owned()),
            OutputLine::Error {
                name: "ValueError".to_owned(),
                value: "bad".to_owned(),
            },
        ];
        new[0].execution_count = Some(7);
        let diffs = compare(&old, &new);
        assert_eq!(changes(&diffs), [CellChange::OutputsChanged]);
        assert_eq!(diffs[0].execution, (Some(1), Some(7)));
        assert_eq!(diffs[0].outputs[1].0, Tag::Added);
    }

    #[test]
    fn outputs_of_every_kind() {
        let text = r#"{"cells": [{"cell_type": "code", "source": "f()", "execution_count": 3,
            "outputs": [
                {"output_type": "stream", "name": "stdout", "text": "one\ntwo\n"},
                {"output_type": "execute_result", "data": {"text/plain": ["42"]}},
                {"output_type": "display_data", "data": {"image/png": "iVBORw0KGgo=\n", "text/plain": "<Figure>"}},
                {"output_type": "display_data", "data": {"application/vnd.custom+json": {}}},
                {"output_type": "error", "ename": "KeyError", "evalue": "'x'", "traceback": []}
            ]}]}"#;
        let cells = parse(text).expect("notebook");
        assert_eq!(cells[0].execution_count, Some(3));
        assert_eq!(
            cells[0].outputs,
            [
                OutputLine::Text("one".to_owned()),
                OutputLine::Text("two".to_owned()),
                OutputLine::Text("42".to_owned()),
                OutputLine::Image {
                    mime: "image/png".to_owned(),
                    size: 9,
                },
                OutputLine::Other {
                    mime: "application/vnd.custom+json".to_owned(),
                },
                OutputLine::Error {
                    name: "KeyError".to_owned(),
                    value: "'x'".to_owned(),
                },
            ]
        );
        assert!(parse("{\"nbformat\": 3}").is_err());
        assert!(parse("not json").is_err());
    }

    #[test]
    fn notebooks_by_name() {
        assert!(is_notebook("analysis/Report.ipynb"));
        assert!(is_notebook("a.IPYNB"));
        assert!(!is_notebook("ipynb.json"));
    }
}
