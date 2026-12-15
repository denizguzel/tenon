//! Correctness: comparing two graphs row by row, and an engine's order with git's own.

use std::collections::HashMap;
use std::io::{BufRead as _, BufReader};
use std::path::Path;
use std::process::{Command, Stdio};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use tenon_model::{CommitId, LogOrder};

use crate::{GraphEngine, Row};

/// Rows compared at a time, so neither graph is held in full.
const CHUNK: usize = 20_000;
/// Examples kept per kind of difference.
const EXAMPLES: usize = 3;

/// How two graphs differ, kind by kind.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Comparison {
    pub rows_expected: usize,
    pub rows_actual: usize,
    /// Rows whose commit differs (another commit at that place).
    pub order: usize,
    /// Rows with the same commit but other parents.
    pub parents: usize,
    /// Rows with the same commit but another summary or author.
    pub text: usize,
    /// Rows whose layout differs in shape: dot column, merge dot or lines (colors aside).
    pub shape: usize,
    /// Rows whose layout has the same shape but other colors.
    pub colors: usize,
    /// The first differences, for a person to read.
    pub examples: Vec<String>,
}

impl Comparison {
    /// Whether the graphs are the same in everything.
    pub fn identical(&self) -> bool {
        self.rows_expected == self.rows_actual
            && self.order + self.parents + self.text + self.shape + self.colors == 0
    }

    /// Whether only the colors differ (or nothing).
    pub fn same_shape(&self) -> bool {
        self.rows_expected == self.rows_actual
            && self.order + self.parents + self.text + self.shape == 0
    }

    pub fn summary(&self) -> String {
        if self.identical() {
            return format!("identical ({} rows)", self.rows_expected);
        }
        let mut text = format!(
            "rows {} vs {}; differing rows: order {}, parents {}, text {}, layout {}, colors {}",
            self.rows_expected,
            self.rows_actual,
            self.order,
            self.parents,
            self.text,
            self.shape,
            self.colors
        );
        for example in &self.examples {
            text.push_str("\n    ");
            text.push_str(example);
        }
        text
    }

    fn example(&mut self, text: impl FnOnce() -> String) {
        if self.examples.len() < EXAMPLES * 4 {
            self.examples.push(text());
        }
    }
}

/// Compares `actual` with `expected` (the truth), row by row.
pub fn compare(
    expected: &mut dyn GraphEngine,
    actual: &mut dyn GraphEngine,
) -> tenon_model::Result<Comparison> {
    let mut result = Comparison {
        rows_expected: expected.len(),
        rows_actual: actual.len(),
        ..Comparison::default()
    };
    let rows = result.rows_expected.min(result.rows_actual);
    let mut start = 0;
    while start < rows {
        let end = (start + CHUNK).min(rows);
        let want = expected.rows(start..end)?;
        let got = actual.rows(start..end)?;
        for (offset, (want, got)) in want.into_iter().zip(got).enumerate() {
            compare_row(
                start + offset,
                want.normalized(),
                got.normalized(),
                &mut result,
            );
        }
        start = end;
    }
    Ok(result)
}

fn compare_row(ix: usize, want: Row, got: Row, result: &mut Comparison) {
    if want.id != got.id {
        if result.order < EXAMPLES {
            result.example(|| format!("row {ix}: expected {}, got {}", want.id, got.id));
        }
        result.order += 1;
        return;
    }
    if want.parents != got.parents {
        if result.parents < EXAMPLES {
            result.example(|| {
                format!(
                    "row {ix} ({}): parents {:?} vs {:?}",
                    want.id.short(10),
                    ids(&want.parents),
                    ids(&got.parents)
                )
            });
        }
        result.parents += 1;
    }
    if (
        &want.summary,
        &want.author_name,
        &want.author_email,
        want.author_time,
    ) != (
        &got.summary,
        &got.author_name,
        &got.author_email,
        got.author_time,
    ) {
        if result.text < EXAMPLES {
            result.example(|| {
                format!(
                    "row {ix} ({}): text {:?} <{}> {} vs {:?} <{}> {}",
                    want.id.short(10),
                    want.summary,
                    want.author_email,
                    want.author_time,
                    got.summary,
                    got.author_email,
                    got.author_time
                )
            });
        }
        result.text += 1;
    }
    let (w, g) = (&want.layout, &got.layout);
    let shape = |layout: &crate::Layout| {
        let mut lines: Vec<_> = layout.segments.iter().map(|s| (s.from, s.to)).collect();
        lines.sort_unstable();
        (layout.column, layout.is_merge, lines)
    };
    if shape(w) != shape(g) {
        if result.shape < EXAMPLES {
            result.example(|| {
                format!(
                    "row {ix} ({}): layout column {} with {} lines vs column {} with {} lines",
                    want.id.short(10),
                    w.column,
                    w.segments.len(),
                    g.column,
                    g.segments.len()
                )
            });
        }
        result.shape += 1;
    } else if w != g {
        if result.colors < EXAMPLES {
            result.example(|| {
                format!(
                    "row {ix} ({}): colors differ (dot {} vs {})",
                    want.id.short(10),
                    w.color,
                    g.color
                )
            });
        }
        result.colors += 1;
    }
}

fn ids(ids: &[CommitId]) -> Vec<String> {
    ids.iter().map(|id| id.short(10).to_owned()).collect()
}

/// How an engine's order compares with `git log`'s for the same starting points.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrderCheck {
    /// `date` or `topo`.
    pub order: String,
    pub git_rows: usize,
    pub engine_rows: usize,
    /// Commits git lists that the engine does not, and the other way round.
    pub missing: usize,
    pub extra: usize,
    /// Rows where the two lists have different commits.
    pub positions_differing: usize,
    /// The first such row.
    pub first_difference: Option<usize>,
    /// Commits whose parents differ between the two.
    pub parents_differing: usize,
    /// Rows where the engine lists a commit after one of its parents.
    pub parent_before_child: usize,
    pub examples: Vec<String>,
}

impl OrderCheck {
    /// Whether the engine lists exactly git's commits, with git's parents, children first.
    pub fn valid(&self) -> bool {
        self.missing + self.extra + self.parents_differing + self.parent_before_child == 0
    }

    /// Whether the engine's order is git's, row for row.
    pub fn same_order(&self) -> bool {
        self.valid() && self.positions_differing == 0 && self.git_rows == self.engine_rows
    }

    pub fn summary(&self) -> String {
        let mut text = if self.same_order() {
            format!(
                "same as git log --{}-order ({} rows)",
                self.order, self.git_rows
            )
        } else {
            format!(
                "vs git log --{}-order: rows {} vs {}, missing {}, extra {}, parents differ {}, \
                 parent before child {}, positions differing {} (first at row {})",
                self.order,
                self.engine_rows,
                self.git_rows,
                self.missing,
                self.extra,
                self.parents_differing,
                self.parent_before_child,
                self.positions_differing,
                self.first_difference
                    .map_or_else(|| "-".to_owned(), |row| row.to_string()),
            )
        };
        for example in &self.examples {
            text.push_str("\n    ");
            text.push_str(example);
        }
        text
    }
}

type Key = [u8; 20];

fn key(hex: &str) -> Key {
    let mut out = [0u8; 20];
    let digit = |c: u8| match c {
        b'0'..=b'9' => c - b'0',
        b'a'..=b'f' => c - b'a' + 10,
        b'A'..=b'F' => c - b'A' + 10,
        _ => 0,
    };
    let bytes = hex.as_bytes();
    for (ix, byte) in out.iter_mut().enumerate() {
        let high = bytes.get(ix * 2).copied().map_or(0, digit);
        let low = bytes.get(ix * 2 + 1).copied().map_or(0, digit);
        *byte = high << 4 | low;
    }
    out
}

fn hex(key: &Key) -> String {
    key.iter().map(|b| format!("{b:02x}")).collect()
}

/// Compares the engine's rows with `git log --date-order` or `--topo-order` of every
/// branch, remote branch and tag plus `HEAD` (the default query's starting points).
pub fn check_against_git(
    repo: &Path,
    order: LogOrder,
    engine: &mut dyn GraphEngine,
) -> Result<OrderCheck> {
    let flag = match order {
        LogOrder::Date => "date",
        LogOrder::Topological => "topo",
    };
    let mut child = Command::new("git")
        .current_dir(repo)
        .args(["log", &format!("--{flag}-order"), "--format=%H %P"])
        .args(["--branches", "--tags", "--remotes", "HEAD", "--"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .context("starting git log")?;
    let stdout = child.stdout.take().context("git log's output")?;
    let mut git_order: Vec<Key> = Vec::new();
    let mut git_parents: HashMap<Key, Vec<Key>> = HashMap::new();
    for line in BufReader::new(stdout).lines() {
        let line = line?;
        let mut fields = line.split_whitespace();
        let Some(id) = fields.next() else { continue };
        let id = key(id);
        git_order.push(id);
        git_parents.insert(id, fields.map(key).collect());
    }
    if !child.wait()?.success() {
        bail!("git log --{flag}-order failed in {}", repo.display());
    }

    let mut check = OrderCheck {
        order: flag.to_owned(),
        git_rows: git_order.len(),
        engine_rows: engine.len(),
        ..OrderCheck::default()
    };
    let mut index: HashMap<Key, usize> = HashMap::with_capacity(engine.len());
    let mut engine_parents: Vec<(Key, Vec<Key>)> = Vec::new();
    let mut start = 0;
    while start < check.engine_rows {
        let end = (start + CHUNK).min(check.engine_rows);
        for (offset, row) in engine.rows(start..end)?.into_iter().enumerate() {
            let ix = start + offset;
            let id = key(&row.id.0);
            let parents: Vec<Key> = row.parents.iter().map(|p| key(&p.0)).collect();
            if git_order.get(ix) != Some(&id) {
                if check.first_difference.is_none() {
                    check.first_difference = Some(ix);
                    let git_id = git_order.get(ix).map(hex).unwrap_or_default();
                    check
                        .examples
                        .push(describe_divergence(repo, ix, &row.id.0, &git_id));
                }
                check.positions_differing += 1;
            }
            match git_parents.get(&id) {
                None => {
                    if check.extra < EXAMPLES {
                        check.examples.push(format!(
                            "engine row {ix} ({}) is not in git's log",
                            row.id.0
                        ));
                    }
                    check.extra += 1;
                }
                Some(want) if *want != parents => {
                    if check.parents_differing < EXAMPLES {
                        check
                            .examples
                            .push(format!("{}: parents differ from git's", row.id.0));
                    }
                    check.parents_differing += 1;
                }
                Some(_) => {}
            }
            index.insert(id, ix);
            engine_parents.push((id, parents));
        }
        start = end;
    }
    check.missing = git_order
        .iter()
        .filter(|id| !index.contains_key(*id))
        .count();
    if check.missing > 0
        && let Some(first) = git_order.iter().find(|id| !index.contains_key(*id))
    {
        check.examples.push(format!(
            "git lists {} which the engine does not",
            hex(first)
        ));
    }
    for (ix, (id, parents)) in engine_parents.iter().enumerate() {
        for parent in parents {
            if index.get(parent).is_some_and(|&at| at < ix) {
                if check.parent_before_child < EXAMPLES {
                    check.examples.push(format!(
                        "{} at row {ix} comes after its parent {}",
                        hex(id),
                        hex(parent)
                    ));
                }
                check.parent_before_child += 1;
            }
        }
    }
    Ok(check)
}

/// A line on where the engine's list leaves git's: both commits with their dates.
fn describe_divergence(repo: &Path, row: usize, engine_id: &str, git_id: &str) -> String {
    let show = |id: &str| -> String {
        if id.is_empty() {
            return "nothing".to_owned();
        }
        Command::new("git")
            .current_dir(repo)
            .args([
                "show",
                "-s",
                "--format=%h (committer %cI, author %aI) %s",
                id,
            ])
            .output()
            .ok()
            .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_owned())
            .unwrap_or_else(|| id.to_owned())
    };
    format!(
        "first difference at row {row}: engine has {}, git has {}",
        show(engine_id),
        show(git_id)
    )
}
