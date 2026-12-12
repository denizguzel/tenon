//! CSV and TSV files as tables: both versions are read into rows and lined up, so the
//! preview can show which rows were added, removed or changed, and in which cells.

use super::data::{Step, align};

/// The largest version that is read.
pub(crate) const MAX_READ_BYTES: usize = 8 * 1024 * 1024;

/// The most rows read from a version.
pub(crate) const MAX_ROWS: usize = 200_000;

/// The widest a column gets, in characters; longer cells are cut on screen.
const MAX_COLUMN_CHARS: usize = 48;

/// The separator of `path`'s cells, by its extension.
pub(crate) fn delimiter(path: &str) -> Option<char> {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    let (_, extension) = name.rsplit_once('.')?;
    match extension.to_ascii_lowercase().as_str() {
        "csv" => Some(','),
        "tsv" | "tab" => Some('\t'),
        _ => None,
    }
}

/// The rows of `text`: cells split at `delimiter`, with double quotes around cells that
/// hold the delimiter, quotes (doubled) or line breaks. At most [`MAX_ROWS`] rows; the
/// flag says whether there were more.
pub(crate) fn parse(text: &str, delimiter: char) -> (Vec<Vec<String>>, bool) {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut cell = String::new();
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if quoted {
            match c {
                '"' if chars.peek() == Some(&'"') => {
                    chars.next();
                    cell.push('"');
                }
                '"' => quoted = false,
                c => cell.push(c),
            }
            continue;
        }
        match c {
            '"' if cell.is_empty() => quoted = true,
            '\r' if chars.peek() == Some(&'\n') => {}
            '\n' | '\r' => {
                row.push(std::mem::take(&mut cell));
                rows.push(std::mem::take(&mut row));
                if rows.len() > MAX_ROWS {
                    rows.truncate(MAX_ROWS);
                    return (rows, true);
                }
            }
            c if c == delimiter => row.push(std::mem::take(&mut cell)),
            c => cell.push(c),
        }
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        rows.push(row);
    }
    (rows, false)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RowChange {
    Same,
    Added,
    Removed,
    /// The row's cells before; the cells that differ are the changed ones.
    Changed(Vec<String>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Row {
    /// The row's cells (the old ones for a removed row).
    pub(crate) cells: Vec<String>,
    pub(crate) change: RowChange,
    /// The row's number in the old and the new version, counting from 1 (the header too).
    pub(crate) old_number: Option<usize>,
    pub(crate) new_number: Option<usize>,
}

impl Row {
    /// Whether cell `column` differs from the old version (in a changed row).
    pub(crate) fn changed_cell(&self, column: usize) -> Option<&str> {
        match &self.change {
            RowChange::Changed(old) => {
                let before = old.get(column).map_or("", String::as_str);
                let after = self.cells.get(column).map_or("", String::as_str);
                (before != after).then_some(before)
            }
            _ => None,
        }
    }
}

/// Both versions of a table, lined up.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Table {
    /// The first row, shown as the header.
    pub(crate) header: Option<Row>,
    pub(crate) rows: Vec<Row>,
    /// The width of each column, in characters.
    pub(crate) widths: Vec<usize>,
    pub(crate) added: usize,
    pub(crate) removed: usize,
    pub(crate) changed: usize,
    /// A version had more rows than were read.
    pub(crate) cut: bool,
}

/// `old` and `new` (either missing when the file was added or deleted) lined up row by
/// row. The first row is the header.
pub(crate) fn compare(old: Option<&[Vec<String>]>, new: Option<&[Vec<String>]>) -> Table {
    let (old, new) = (old.unwrap_or_default(), new.unwrap_or_default());
    let mut table = Table::default();
    let steps = align(old, new);
    let row = |step: Step| match step {
        Step::Same(o, n) => Row {
            cells: new[n].clone(),
            change: RowChange::Same,
            old_number: Some(o + 1),
            new_number: Some(n + 1),
        },
        Step::Paired(o, n) => Row {
            cells: new[n].clone(),
            change: RowChange::Changed(old[o].clone()),
            old_number: Some(o + 1),
            new_number: Some(n + 1),
        },
        Step::Removed(o) => Row {
            cells: old[o].clone(),
            change: RowChange::Removed,
            old_number: Some(o + 1),
            new_number: None,
        },
        Step::Added(n) => Row {
            cells: new[n].clone(),
            change: RowChange::Added,
            old_number: None,
            new_number: Some(n + 1),
        },
    };
    let mut rows = steps.into_iter().map(row);
    table.header = rows.next();
    table.rows = rows.collect();
    for row in &table.rows {
        match row.change {
            RowChange::Same => {}
            RowChange::Added => table.added += 1,
            RowChange::Removed => table.removed += 1,
            RowChange::Changed(_) => table.changed += 1,
        }
    }
    let mut widths = Vec::new();
    for row in table.header.iter().chain(table.rows.iter().take(5_000)) {
        for (column, cell) in row.cells.iter().enumerate() {
            let length = |text: &str| {
                text.lines()
                    .map(|line| line.chars().count())
                    .max()
                    .unwrap_or(0)
            };
            // A changed cell shows its old value too.
            let chars = length(cell) + row.changed_cell(column).map_or(0, |old| length(old) + 3);
            if widths.len() <= column {
                widths.resize(column + 1, 1);
            }
            widths[column] = widths[column].max(chars.min(MAX_COLUMN_CHARS));
        }
    }
    table.widths = widths;
    table
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(text: &str) -> Vec<Vec<String>> {
        parse(text, ',').0
    }

    #[test]
    fn delimiters_by_extension() {
        assert_eq!(delimiter("data/users.CSV"), Some(','));
        assert_eq!(delimiter("x.tsv"), Some('\t'));
        assert_eq!(delimiter("x.txt"), None);
    }

    #[test]
    fn quoted_cells() {
        let text = "\u{feff}name,note\r\n\"Doe, Jane\",\"said \"\"hi\"\"\nthen left\"\r\nBob,\n";
        assert_eq!(
            rows(text),
            [
                vec!["name", "note"],
                vec!["Doe, Jane", "said \"hi\"\nthen left"],
                vec!["Bob", ""],
            ]
        );
        assert_eq!(rows("a,b"), [vec!["a", "b"]]);
        assert_eq!(parse("a\tb\n", '\t').0, [vec!["a", "b"]]);
    }

    #[test]
    fn rows_are_lined_up() {
        let old = rows("id,name,role\n1,Ada,admin\n2,Linus,user\n3,Grace,user\n");
        let new = rows(
            "id,name,role\n1,Ada,admin\n2,Linus,owner\n4,Ken,user\n3,Grace,user\n5,Rob,user\n",
        );
        let table = compare(Some(&old), Some(&new));
        assert_eq!(table.header.as_ref().unwrap().change, RowChange::Same);
        let changes: Vec<_> = table
            .rows
            .iter()
            .map(|row| (row.cells[0].as_str(), row.change.clone()))
            .collect();
        assert_eq!(
            changes,
            [
                ("1", RowChange::Same),
                (
                    "2",
                    RowChange::Changed(vec!["2".into(), "Linus".into(), "user".into()])
                ),
                ("4", RowChange::Added),
                ("3", RowChange::Same),
                ("5", RowChange::Added),
            ]
        );
        assert_eq!((table.added, table.removed, table.changed), (2, 0, 1));
        assert_eq!(table.rows[1].changed_cell(2), Some("user"));
        assert_eq!(table.rows[1].changed_cell(1), None);
        assert_eq!(table.widths, [2, 5, 12]);
    }

    #[test]
    fn a_new_file_is_all_added() {
        let new = rows("a,b\n1,2\n");
        let table = compare(None, Some(&new));
        assert_eq!(table.header.unwrap().change, RowChange::Added);
        assert_eq!(table.added, 1);
    }
}
