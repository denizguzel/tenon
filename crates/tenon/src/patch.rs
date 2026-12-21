//! Partial staging: trims a single-file unified patch to a hunk or to some of its lines.
//!
//! GPUI-free. The result is meant for `git apply` (the backend adds `--recount`, but the
//! counts are computed correctly anyway).
//!
//! There are two directions, because what must stay in the patch depends on which version
//! of the file the patch is applied to:
//!
//! - **Forward** (stage: patch from the unstaged diff, applied to the index): the target
//!   still has the old side. An unselected `+` line is dropped; an unselected `-` line
//!   becomes context.
//! - **Reverse** (unstage: patch from the staged diff, reverse-applied to the index;
//!   discard: patch from the unstaged diff, reverse-applied to the worktree): the target has
//!   the new side. An unselected `+` line becomes context; an unselected `-` line is dropped.

// Only the Windows window uses most of this for now.
#![cfg_attr(not(gui), allow(dead_code))]

use std::collections::BTreeSet;

/// Which version of the file a line number counts in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Side {
    Old,
    New,
}

/// A line of the patch: hunk index and line index within the hunk.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct LineId {
    pub(crate) hunk: usize,
    pub(crate) line: usize,
}

/// Where a line of the patch is: its hunk and its numbers in the old and new file (a
/// context line has both).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PatchLine {
    pub(crate) hunk: usize,
    pub(crate) old: Option<usize>,
    pub(crate) new: Option<usize>,
    /// Added or removed, not context.
    pub(crate) changed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Context,
    Add,
    Del,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Line {
    kind: Kind,
    /// Without the leading marker and the line break (a carriage return stays).
    text: String,
    /// Followed by `\ No newline at end of file`.
    no_newline: bool,
    old_no: Option<usize>,
    new_no: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Hunk {
    old_start: usize,
    old_len: usize,
    new_start: usize,
    new_len: usize,
    /// Everything after the closing `@@` of the header, e.g. ` fn main() {`.
    section: String,
    lines: Vec<Line>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Patch {
    /// Lines before the first hunk (`diff --git`, `index`, `---`, `+++`, ...).
    header: Vec<String>,
    hunks: Vec<Hunk>,
}

impl Patch {
    /// Parses a patch of one file. `None` if it has no hunks or is malformed.
    pub(crate) fn parse(text: &str) -> Option<Self> {
        let mut input = text.split('\n').peekable();
        let mut header = Vec::new();
        while let Some(line) = input.peek() {
            if line.starts_with("@@ ") {
                break;
            }
            header.push((*line).to_owned());
            input.next();
        }
        let mut hunks = Vec::new();
        while let Some(line) = input.next() {
            if line.is_empty() && input.peek().is_none() {
                break;
            }
            let (old_start, old_len, new_start, new_len, section) = parse_hunk_header(line)?;
            let mut lines: Vec<Line> = Vec::new();
            let (mut old_no, mut new_no) = (old_start.max(1), new_start.max(1));
            let (mut old_seen, mut new_seen) = (0, 0);
            while old_seen < old_len || new_seen < new_len {
                let body = input.next()?;
                if body.starts_with('\\') {
                    lines.last_mut()?.no_newline = true;
                    continue;
                }
                let (kind, text) = match body.as_bytes().first() {
                    Some(b' ') => (Kind::Context, &body[1..]),
                    Some(b'+') => (Kind::Add, &body[1..]),
                    Some(b'-') => (Kind::Del, &body[1..]),
                    // A context line whose single space was stripped.
                    None if input.peek().is_some() => (Kind::Context, ""),
                    _ => return None,
                };
                let mut line = Line {
                    kind,
                    text: text.to_owned(),
                    no_newline: false,
                    old_no: None,
                    new_no: None,
                };
                if kind != Kind::Add {
                    line.old_no = Some(old_no);
                    old_no += 1;
                    old_seen += 1;
                }
                if kind != Kind::Del {
                    line.new_no = Some(new_no);
                    new_no += 1;
                    new_seen += 1;
                }
                lines.push(line);
            }
            while input.peek().is_some_and(|next| next.starts_with('\\')) {
                input.next();
                lines.last_mut()?.no_newline = true;
            }
            hunks.push(Hunk {
                old_start,
                old_len,
                new_start,
                new_len,
                section,
                lines,
            });
        }
        if hunks.is_empty() {
            return None;
        }
        Some(Self { header, hunks })
    }

    /// The patch cut down to `context` unchanged lines around each change, the way git
    /// would have produced it with `-U<context>`: changes closer than twice the context
    /// stay in one hunk. Only a patch of a single hunk (a diff with the whole file as
    /// context) is regrouped; any other comes back as it is, so the result is stable under
    /// a second call.
    pub(crate) fn with_context(&self, context: usize) -> Patch {
        let [hunk] = self.hunks.as_slice() else {
            return self.clone();
        };
        let lines = &hunk.lines;
        let changed = |line: &Line| line.kind != Kind::Context;
        if !lines.iter().any(changed) {
            return self.clone();
        }
        // Distance of each line from the nearest change.
        let mut distance = vec![usize::MAX; lines.len()];
        let mut since = usize::MAX;
        for (ix, line) in lines.iter().enumerate() {
            since = if changed(line) {
                0
            } else {
                since.saturating_add(1)
            };
            distance[ix] = since;
        }
        let mut since = usize::MAX;
        for (ix, line) in lines.iter().enumerate().rev() {
            since = if changed(line) {
                0
            } else {
                since.saturating_add(1)
            };
            distance[ix] = distance[ix].min(since);
        }
        // Lines before the hunk's first one, per side. A side without lines is placed
        // after the line `start` names, otherwise `start` is its first line.
        let before = |start: usize, len: usize| if len == 0 { start } else { start - 1 };
        let mut old_before = before(hunk.old_start, hunk.old_len);
        let mut new_before = before(hunk.new_start, hunk.new_len);
        let mut hunks: Vec<Hunk> = Vec::new();
        let mut run: Option<(usize, usize, usize)> = None; // first index, old_before, new_before
        let close =
            |hunks: &mut Vec<Hunk>, (first, old_at, new_at): (usize, usize, usize), end: usize| {
                let kept = &lines[first..end];
                let old_len = kept.iter().filter(|l| l.kind != Kind::Add).count();
                let new_len = kept.iter().filter(|l| l.kind != Kind::Del).count();
                hunks.push(Hunk {
                    old_start: if old_len == 0 { old_at } else { old_at + 1 },
                    old_len,
                    new_start: if new_len == 0 { new_at } else { new_at + 1 },
                    new_len,
                    section: if first == 0 {
                        hunk.section.clone()
                    } else {
                        String::new()
                    },
                    lines: kept.to_vec(),
                });
            };
        for (ix, line) in lines.iter().enumerate() {
            let kept = distance[ix] <= context;
            match (kept, run) {
                (true, None) => run = Some((ix, old_before, new_before)),
                (false, Some(open)) => {
                    close(&mut hunks, open, ix);
                    run = None;
                }
                _ => {}
            }
            old_before += usize::from(line.kind != Kind::Add);
            new_before += usize::from(line.kind != Kind::Del);
        }
        if let Some(open) = run {
            close(&mut hunks, open, lines.len());
        }
        Patch {
            header: self.header.clone(),
            hunks,
        }
    }

    /// The patch as text again, for `git apply` or for [`Patch::parse`].
    pub(crate) fn to_text(&self) -> String {
        self.render(&self.hunks)
    }

    pub(crate) fn hunk_count(&self) -> usize {
        self.hunks.len()
    }

    /// Where a hunk starts, for placing its buttons: the side to count in and the line
    /// number of its first line (context included).
    pub(crate) fn hunk_start(&self, hunk: usize) -> Option<(Side, usize)> {
        let line = self.hunks.get(hunk)?.lines.first()?;
        match (line.new_no, line.old_no) {
            (Some(number), _) => Some((Side::New, number)),
            (None, Some(number)) => Some((Side::Old, number)),
            (None, None) => None,
        }
    }

    /// Whether `line` of `side` is on the row a hunk starts at. That row has a line on both
    /// sides when it is a context line, and a diff may name it by either.
    pub(crate) fn starts_at(&self, hunk: usize, side: Side, line: usize) -> bool {
        self.hunks
            .get(hunk)
            .and_then(|hunk| hunk.lines.first())
            .is_some_and(|first| {
                let number = match side {
                    Side::Old => first.old_no,
                    Side::New => first.new_no,
                };
                number == Some(line)
            })
    }

    /// Where the lines of a hunk are found in a diff, in order: the new side's line number
    /// for context and added lines, the old side's for context and removed ones (a context
    /// line on both sides, new first).
    pub(crate) fn hunk_rows(&self, hunk: usize) -> Vec<(Side, usize)> {
        self.hunks
            .get(hunk)
            .map(|hunk| {
                hunk.lines
                    .iter()
                    .flat_map(|line| {
                        let new = line.new_no.map(|number| (Side::New, number));
                        let old = line.old_no.map(|number| (Side::Old, number));
                        new.into_iter().chain(old)
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Every line of the patch in the order a unified diff shows it.
    pub(crate) fn lines(&self) -> Vec<PatchLine> {
        self.hunks
            .iter()
            .enumerate()
            .flat_map(|(hunk, data)| {
                data.lines.iter().map(move |line| PatchLine {
                    hunk,
                    old: line.old_no,
                    new: line.new_no,
                    changed: line.kind != Kind::Context,
                })
            })
            .collect()
    }

    /// The line at number `number` on `side`.
    pub(crate) fn locate(&self, side: Side, number: usize) -> Option<LineId> {
        let mut found = None;
        for (hunk_ix, hunk) in self.hunks.iter().enumerate() {
            for (line_ix, line) in hunk.lines.iter().enumerate() {
                let line_number = match side {
                    Side::Old => line.old_no,
                    Side::New => line.new_no,
                };
                if line_number == Some(number) {
                    let id = LineId {
                        hunk: hunk_ix,
                        line: line_ix,
                    };
                    // Prefer a changed line over a context line with the same number.
                    if line.kind != Kind::Context {
                        return Some(id);
                    }
                    found.get_or_insert(id);
                }
            }
        }
        found
    }

    /// The hunk containing the line at `number` on `side`.
    pub(crate) fn hunk_of(&self, side: Side, number: usize) -> Option<usize> {
        self.locate(side, number).map(|id| id.hunk)
    }

    /// The changed lines of one hunk.
    pub(crate) fn hunk_lines(&self, hunk: usize) -> Vec<LineId> {
        self.hunks
            .get(hunk)
            .map(|hunk_data| {
                hunk_data
                    .lines
                    .iter()
                    .enumerate()
                    .filter(|(_, line)| line.kind != Kind::Context)
                    .map(|(line, _)| LineId { hunk, line })
                    .collect()
            })
            .unwrap_or_default()
    }

    /// The changed lines between two positions, both included, in patch order (like a unified
    /// view shows them). The positions may come in either order.
    pub(crate) fn changed_lines_between(
        &self,
        start: (Side, usize),
        end: (Side, usize),
    ) -> Vec<LineId> {
        let (Some(start), Some(end)) = (self.locate(start.0, start.1), self.locate(end.0, end.1))
        else {
            return Vec::new();
        };
        let (first, last) = if start <= end {
            (start, end)
        } else {
            (end, start)
        };
        let mut result = Vec::new();
        for (hunk, data) in self.hunks.iter().enumerate() {
            if hunk < first.hunk || hunk > last.hunk {
                continue;
            }
            for (line_ix, line) in data.lines.iter().enumerate() {
                let id = LineId {
                    hunk,
                    line: line_ix,
                };
                if line.kind != Kind::Context && id >= first && id <= last {
                    result.push(id);
                }
            }
        }
        result
    }

    /// A patch with only the changed lines in `selected` (see the module documentation for
    /// what happens to the others). `None` if the selection contains no changed line.
    pub(crate) fn select(&self, selected: &[LineId], reverse: bool) -> Option<String> {
        let selected: BTreeSet<LineId> = selected.iter().copied().collect();
        let mut out_hunks = Vec::new();
        let mut delta: isize = 0;
        for (hunk_ix, hunk) in self.hunks.iter().enumerate() {
            let mut lines = Vec::new();
            let mut changed = false;
            for (line_ix, line) in hunk.lines.iter().enumerate() {
                let is_selected = selected.contains(&LineId {
                    hunk: hunk_ix,
                    line: line_ix,
                });
                let kind = match (line.kind, is_selected, reverse) {
                    (Kind::Context, _, _) => Kind::Context,
                    (kind, true, _) => {
                        changed = true;
                        kind
                    }
                    (Kind::Add, false, false) | (Kind::Del, false, true) => continue,
                    (Kind::Del, false, false) | (Kind::Add, false, true) => Kind::Context,
                };
                lines.push(Line {
                    kind,
                    ..line.clone()
                });
            }
            if !changed {
                continue;
            }
            let old_len = lines.iter().filter(|l| l.kind != Kind::Add).count();
            let new_len = lines.iter().filter(|l| l.kind != Kind::Del).count();
            // The target side is the one the patch is applied to; its start stays as it
            // was. The other side shifts by what the earlier emitted hunks changed.
            let (target_start, target_len, result_len) = if reverse {
                (hunk.new_start, new_len, old_len)
            } else {
                (hunk.old_start, old_len, new_len)
            };
            // An empty range is numbered by the line before it.
            let target_first = if target_len == 0 {
                target_start + 1
            } else {
                target_start
            };
            let result_first = target_first.saturating_add_signed(delta);
            let result_start = if result_len == 0 {
                result_first.saturating_sub(1)
            } else {
                result_first
            };
            delta += result_len as isize - target_len as isize;
            let (old_start, new_start) = if reverse {
                (result_start, target_start)
            } else {
                (target_start, result_start)
            };
            out_hunks.push(Hunk {
                old_start,
                old_len,
                new_start,
                new_len,
                section: hunk.section.clone(),
                lines,
            });
        }
        if out_hunks.is_empty() {
            return None;
        }
        Some(self.render(&out_hunks))
    }

    /// A patch with the whole hunk `hunk`.
    pub(crate) fn select_hunk(&self, hunk: usize, reverse: bool) -> Option<String> {
        self.select(&self.hunk_lines(hunk), reverse)
    }

    fn render(&self, hunks: &[Hunk]) -> String {
        let has_context = hunks
            .iter()
            .any(|hunk| hunk.lines.iter().any(|l| l.kind == Kind::Context));
        let mut out = String::new();
        let mut header = self.header.clone();
        if has_context {
            demote_whole_file_header(&mut header);
        }
        for line in header {
            if !line.is_empty() {
                out.push_str(&line);
                out.push('\n');
            }
        }
        for hunk in hunks {
            out.push_str(&format!(
                "@@ -{},{} +{},{} @@{}\n",
                hunk.old_start, hunk.old_len, hunk.new_start, hunk.new_len, hunk.section
            ));
            for line in &hunk.lines {
                out.push(match line.kind {
                    Kind::Context => ' ',
                    Kind::Add => '+',
                    Kind::Del => '-',
                });
                out.push_str(&line.text);
                out.push('\n');
                if line.no_newline {
                    out.push_str("\\ No newline at end of file\n");
                }
            }
        }
        out
    }
}

/// `text` (the output of `git diff` for one or more files) with each file's hunks cut to
/// `context` unchanged lines around the changes. A file without hunks is left alone.
pub(crate) fn trim_context(text: &str, context: usize) -> String {
    let mut out = String::with_capacity(text.len());
    for chunk in crate::diff_cursor::split_files(text) {
        match Patch::parse(chunk) {
            Some(patch) => out.push_str(&patch.with_context(context).to_text()),
            None => out.push_str(chunk),
        }
    }
    out
}

/// A trimmed patch of an added or deleted file that keeps context lines no longer creates or
/// removes the whole file, so it must say it modifies one.
fn demote_whole_file_header(header: &mut Vec<String>) {
    let path_of = |prefix: &str| {
        header
            .iter()
            .find_map(|line| line.strip_prefix(prefix))
            .filter(|path| *path != "/dev/null")
            .map(str::to_owned)
    };
    let new_path = path_of("+++ ");
    let old_path = path_of("--- ");
    for line in header.iter_mut() {
        if line == "--- /dev/null"
            && let Some(path) = &new_path
        {
            *line = format!("--- {}", path.replacen("b/", "a/", 1));
        } else if line == "+++ /dev/null"
            && let Some(path) = &old_path
        {
            *line = format!("+++ {}", path.replacen("a/", "b/", 1));
        }
    }
    header.retain(|line| {
        !line.starts_with("new file mode") && !line.starts_with("deleted file mode")
    });
}

type HunkHeader = (usize, usize, usize, usize, String);

fn parse_hunk_header(line: &str) -> Option<HunkHeader> {
    let rest = line.strip_prefix("@@ -")?;
    let (ranges, section) = rest.split_once(" @@")?;
    let (old, new) = ranges.split_once(" +")?;
    let range = |text: &str| -> Option<(usize, usize)> {
        match text.split_once(',') {
            Some((start, len)) => Some((start.parse().ok()?, len.parse().ok()?)),
            None => Some((text.parse().ok()?, 1)),
        }
    };
    let (old_start, old_len) = range(old)?;
    let (new_start, new_len) = range(new)?;
    Some((old_start, old_len, new_start, new_len, section.to_owned()))
}

#[cfg(test)]
mod tests {
    use std::io::Write as _;
    use std::path::Path;
    use std::process::{Command, Stdio};

    use super::*;

    const SAMPLE: &str = "\
diff --git a/f.txt b/f.txt
index 1111111..2222222 100644
--- a/f.txt
+++ b/f.txt
@@ -1,6 +1,7 @@ top
 a
-b
+B
+B2
 c
 d
 e
 f
@@ -20,4 +21,2 @@ later
 t
-u
 v
-w
";

    fn parse(text: &str) -> Patch {
        Patch::parse(text).expect("parses")
    }

    #[test]
    fn parses_hunks_and_numbers() {
        let patch = parse(SAMPLE);
        assert_eq!(patch.hunk_count(), 2);
        assert_eq!(patch.header.len(), 4);
        assert_eq!(patch.hunks[0].lines.len(), 8);
        assert_eq!(patch.hunks[1].section, " later");
        assert_eq!(patch.hunk_of(Side::New, 3), Some(0));
        assert_eq!(patch.hunk_of(Side::Old, 22), Some(1));
        assert_eq!(patch.hunk_of(Side::Old, 99), None);
    }

    #[test]
    fn hunk_counts_without_explicit_length() {
        let (a, b, c, d, section) = parse_hunk_header("@@ -3 +3,2 @@ x").expect("header");
        assert_eq!((a, b, c, d, section.as_str()), (3, 1, 3, 2, " x"));
    }

    #[test]
    fn hunk_start_and_rows() {
        let patch = parse(SAMPLE);
        assert_eq!(patch.hunk_start(0), Some((Side::New, 1)));
        // The first row is a context line: found from both sides.
        assert!(patch.starts_at(0, Side::New, 1));
        assert!(patch.starts_at(0, Side::Old, 1));
        assert!(!patch.starts_at(0, Side::New, 2));
        assert_eq!(
            patch.hunk_rows(0),
            vec![
                (Side::New, 1),
                (Side::Old, 1),
                (Side::Old, 2),
                (Side::New, 2),
                (Side::New, 3),
                (Side::New, 4),
                (Side::Old, 3),
                (Side::New, 5),
                (Side::Old, 4),
                (Side::New, 6),
                (Side::Old, 5),
                (Side::New, 7),
                (Side::Old, 6),
            ]
        );
        assert_eq!(
            patch.hunk_rows(1),
            vec![
                (Side::New, 21),
                (Side::Old, 20),
                (Side::Old, 21),
                (Side::New, 22),
                (Side::Old, 22),
                (Side::Old, 23)
            ]
        );
        assert_eq!(patch.hunk_rows(1).first(), patch.hunk_start(1).as_ref());
        assert!(patch.hunk_rows(2).is_empty());
    }

    #[test]
    fn whole_hunk_forward() {
        let patch = parse(SAMPLE);
        let out = patch.select_hunk(0, false).expect("patch");
        assert!(out.contains("@@ -1,6 +1,7 @@ top\n"));
        assert!(!out.contains("later"));
    }

    #[test]
    fn second_hunk_alone_forward_keeps_old_start() {
        let patch = parse(SAMPLE);
        let out = patch.select_hunk(1, false).expect("patch");
        // The index does not have the first hunk's change, so the new side starts at 20.
        assert!(out.contains("@@ -20,4 +20,2 @@ later\n"), "{out}");
    }

    #[test]
    fn second_hunk_alone_reverse_keeps_new_start() {
        let patch = parse(SAMPLE);
        let out = patch.select_hunk(1, true).expect("patch");
        assert!(
            out.contains("@@ -20,4 +21,2 @@") || out.contains("@@ -21,4 +21,2 @@"),
            "{out}"
        );
    }

    #[test]
    fn both_hunks_shift_the_second() {
        let patch = parse(SAMPLE);
        let all: Vec<LineId> = (0..2).flat_map(|h| patch.hunk_lines(h)).collect();
        let out = patch.select(&all, false).expect("patch");
        assert!(out.contains("@@ -20,4 +21,2 @@"), "{out}");
    }

    #[test]
    fn unselected_lines_forward() {
        let patch = parse(SAMPLE);
        // Select only "+B"; the "-b" becomes context, "+B2" is dropped.
        let plus_b = patch.locate(Side::New, 2).expect("line");
        let out = patch.select(&[plus_b], false).expect("patch");
        assert!(
            out.contains("@@ -1,6 +1,7 @@ top\n a\n-b\n+B\n c\n")
                || out.contains(" a\n b\n+B\n c\n"),
            "{out}"
        );
        assert!(!out.contains("B2"));
    }

    #[test]
    fn unselected_lines_reverse() {
        let patch = parse(SAMPLE);
        // Reverse with only "-b" selected: "+B" and "+B2" stay as context.
        let minus_b = patch.locate(Side::Old, 2).expect("line");
        let out = patch.select(&[minus_b], true).expect("patch");
        assert!(out.contains(" a\n-b\n B\n B2\n c\n"), "{out}");
        assert!(out.contains("@@ -1,8 +1,7 @@"), "{out}");
    }

    #[test]
    fn empty_selection_gives_nothing() {
        let patch = parse(SAMPLE);
        assert_eq!(patch.select(&[], false), None);
        assert_eq!(patch.select_hunk(7, false), None);
    }

    #[test]
    fn range_between_positions_in_patch_order() {
        let patch = parse(SAMPLE);
        let ids = patch.changed_lines_between((Side::Old, 2), (Side::New, 3));
        assert_eq!(ids.len(), 3);
        let reversed = patch.changed_lines_between((Side::New, 3), (Side::Old, 2));
        assert_eq!(ids, reversed);
        let across = patch.changed_lines_between((Side::New, 3), (Side::Old, 22));
        // +B2, then -u in the second hunk.
        assert_eq!(across.len(), 2);
    }

    #[test]
    fn no_newline_marker_travels_with_its_line() {
        let text = "\
diff --git a/f b/f
--- a/f
+++ b/f
@@ -1,2 +1,2 @@
 a
-b
\\ No newline at end of file
+c
\\ No newline at end of file
";
        let patch = parse(text);
        assert_eq!(patch.select_hunk(0, false).as_deref(), Some(text));
    }

    #[test]
    fn new_file_with_lines_unselected_when_reversed_becomes_a_modification() {
        let text = "\
diff --git a/n b/n
new file mode 100644
index 0000000..1111111
--- /dev/null
+++ b/n
@@ -0,0 +1,3 @@
+one
+two
+three
";
        let patch = parse(text);
        let two = patch.locate(Side::New, 2).expect("line");
        let reversed = patch.select(&[two], true).expect("patch");
        assert!(!reversed.contains("new file mode"), "{reversed}");
        assert!(reversed.contains("--- a/n\n+++ b/n\n"), "{reversed}");
        let forward = patch.select(&[two], false).expect("patch");
        assert!(forward.contains("new file mode"), "{forward}");
        assert!(forward.contains("@@ -0,0 +1,1 @@"), "{forward}");
        // Everything selected keeps the patch as it was.
        let all = patch.select_hunk(0, true).expect("patch");
        assert!(all.contains("new file mode"));
    }

    #[test]
    fn malformed_patches_do_not_parse() {
        assert!(Patch::parse("").is_none());
        assert!(Patch::parse("diff --git a/x b/x\nBinary files differ\n").is_none());
        assert!(Patch::parse("@@ -1,2 +1,2 @@\n a\n").is_none());
    }

    // The integration tests apply real patches with the git CLI.

    fn git(dir: &Path, args: &[&str]) -> String {
        let output = Command::new("git")
            .args(args)
            .current_dir(dir)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_SYSTEM", "/dev/null")
            .output()
            .expect("git runs");
        assert!(
            output.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8_lossy(&output.stdout).into_owned()
    }

    fn apply(dir: &Path, patch: &str, args: &[&str]) {
        let mut child = Command::new("git")
            .arg("apply")
            .args(args)
            .arg("--recount")
            .arg("-")
            .current_dir(dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("git runs");
        child
            .stdin
            .take()
            .expect("stdin")
            .write_all(patch.as_bytes())
            .expect("write");
        let output = child.wait_with_output().expect("wait");
        assert!(
            output.status.success(),
            "git apply {args:?} failed: {}\npatch:\n{patch}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    fn numbered(lines: usize) -> String {
        (1..=lines).map(|n| format!("line {n}\n")).collect()
    }

    fn repo_with(original: &str) -> tempfile::TempDir {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path();
        git(path, &["init", "-q", "-b", "main"]);
        git(path, &["config", "user.email", "t@example.com"]);
        git(path, &["config", "user.name", "T"]);
        // Git for Windows may set `core.autocrlf` in a system file that
        // `GIT_CONFIG_SYSTEM` does not cover; these tests compare exact bytes.
        git(path, &["config", "core.autocrlf", "false"]);
        std::fs::write(path.join("f.txt"), original).expect("write");
        git(path, &["add", "."]);
        git(path, &["commit", "-q", "-m", "init"]);
        dir
    }

    fn modified_file() -> (String, String) {
        let original = numbered(40);
        let mut modified = String::new();
        for n in 1..=40 {
            match n {
                3 => modified.push_str("changed 3\nextra after 3\n"),
                4 => {}
                20 => modified.push_str("changed 20\n"),
                30 => modified.push_str("line 30\ninserted\n"),
                _ => modified.push_str(&format!("line {n}\n")),
            }
        }
        (original, modified)
    }

    fn unstaged_patch(dir: &Path) -> String {
        git(dir, &["diff", "--no-color", "--", "f.txt"])
    }

    fn staged_content(dir: &Path) -> String {
        git(dir, &["show", ":f.txt"])
    }

    #[test]
    fn staging_each_hunk_alone_applies() {
        let (original, modified) = modified_file();
        for hunk in 0..3 {
            let dir = repo_with(&original);
            std::fs::write(dir.path().join("f.txt"), &modified).expect("write");
            let patch = parse(&unstaged_patch(dir.path()));
            assert_eq!(patch.hunk_count(), 3);
            let out = patch.select_hunk(hunk, false).expect("patch");
            apply(dir.path(), &out, &["--cached"]);
            let staged = staged_content(dir.path());
            assert_ne!(staged, original);
            assert_ne!(staged, modified);
        }
    }

    #[test]
    fn staging_every_hunk_equals_the_worktree() {
        let (original, modified) = modified_file();
        let dir = repo_with(&original);
        std::fs::write(dir.path().join("f.txt"), &modified).expect("write");
        let patch = parse(&unstaged_patch(dir.path()));
        let all: Vec<LineId> = (0..patch.hunk_count())
            .flat_map(|h| patch.hunk_lines(h))
            .collect();
        let out = patch.select(&all, false).expect("patch");
        apply(dir.path(), &out, &["--cached"]);
        assert_eq!(staged_content(dir.path()), modified);
    }

    #[test]
    fn staging_a_single_line_gives_the_expected_content() {
        let (original, modified) = modified_file();
        let dir = repo_with(&original);
        std::fs::write(dir.path().join("f.txt"), &modified).expect("write");
        let patch = parse(&unstaged_patch(dir.path()));
        // Stage only the added "changed 3"; the removal of "line 3" stays unstaged.
        let line = patch.locate(Side::New, 3).expect("changed 3");
        let out = patch.select(&[line], false).expect("patch");
        apply(dir.path(), &out, &["--cached"]);
        let expected = original.replacen("line 4\n", "line 4\nchanged 3\n", 1);
        assert_eq!(staged_content(dir.path()), expected);
    }

    #[test]
    fn unstaging_lines_and_hunks_applies_in_reverse() {
        let (original, modified) = modified_file();
        let dir = repo_with(&original);
        std::fs::write(dir.path().join("f.txt"), &modified).expect("write");
        git(dir.path(), &["add", "f.txt"]);
        let patch = parse(&git(dir.path(), &["diff", "--cached", "--no-color"]));
        // Unstage the middle hunk.
        let hunk = patch.hunk_of(Side::New, 20).expect("hunk");
        let out = patch.select_hunk(hunk, true).expect("patch");
        apply(dir.path(), &out, &["--cached", "--reverse"]);
        let now = staged_content(dir.path());
        assert!(
            now.contains("line 20\n") && !now.contains("changed 20"),
            "{now}"
        );
        assert!(now.contains("changed 3"));
        // Now unstage only the "inserted" line.
        let patch = parse(&git(dir.path(), &["diff", "--cached", "--no-color"]));
        let inserted = patch.locate(Side::New, 31).expect("inserted");
        let out = patch.select(&[inserted], true).expect("patch");
        apply(dir.path(), &out, &["--cached", "--reverse"]);
        let now = staged_content(dir.path());
        assert!(!now.contains("inserted"), "{now}");
        assert!(now.contains("changed 3"));
    }

    #[test]
    fn discarding_a_hunk_and_lines_in_the_worktree() {
        let (original, modified) = modified_file();
        let dir = repo_with(&original);
        std::fs::write(dir.path().join("f.txt"), &modified).expect("write");
        let patch = parse(&unstaged_patch(dir.path()));
        let hunk = patch.hunk_of(Side::New, 20).expect("hunk");
        let out = patch.select_hunk(hunk, true).expect("patch");
        apply(dir.path(), &out, &["--reverse"]);
        let text = std::fs::read_to_string(dir.path().join("f.txt")).expect("read");
        assert!(
            text.contains("line 20\n") && !text.contains("changed 20"),
            "{text:?}"
        );
        assert!(text.contains("inserted"));
        // Discard only the "extra after 3" line.
        let patch = parse(&unstaged_patch(dir.path()));
        let extra = patch.locate(Side::New, 4).expect("extra");
        let out = patch.select(&[extra], true).expect("patch");
        apply(dir.path(), &out, &["--reverse"]);
        let text = std::fs::read_to_string(dir.path().join("f.txt")).expect("read");
        assert!(!text.contains("extra after 3"), "{text}");
        assert!(text.contains("changed 3"));
    }

    #[test]
    fn staging_lines_of_a_new_file() {
        let dir = repo_with("x\n");
        std::fs::write(dir.path().join("n.txt"), "one\ntwo\nthree\n").expect("write");
        git(dir.path(), &["add", "--intent-to-add", "n.txt"]);
        let patch = parse(&git(dir.path(), &["diff", "--no-color", "--", "n.txt"]));
        let two = patch.locate(Side::New, 2).expect("two");
        let out = patch.select(&[two], false).expect("patch");
        apply(dir.path(), &out, &["--cached"]);
        assert_eq!(git(dir.path(), &["show", ":n.txt"]), "two\n");
    }

    #[test]
    fn crlf_files_apply() {
        let dir = repo_with("a\r\nb\r\nc\r\n");
        std::fs::write(dir.path().join("f.txt"), "a\r\nB\r\nc\r\n").expect("write");
        let patch = parse(&unstaged_patch(dir.path()));
        let out = patch.select_hunk(0, false).expect("patch");
        apply(dir.path(), &out, &["--cached"]);
        assert_eq!(staged_content(dir.path()), "a\r\nB\r\nc\r\n");
    }

    /// Hunk headers without the function heading git adds after them, which a regrouped
    /// patch cannot know, and with git's short form of a one-line range.
    fn without_sections(patch: &str) -> String {
        patch
            .lines()
            .map(
                |line| match line.strip_prefix("@@ ").and_then(|r| r.split_once(" @@")) {
                    // Git leaves out a length of one; the regrouped patch always writes it.
                    Some((ranges, _)) => {
                        let ranges: Vec<&str> = ranges
                            .split(' ')
                            .map(|range| range.strip_suffix(",1").unwrap_or(range))
                            .collect();
                        format!("@@ {} @@", ranges.join(" "))
                    }
                    None => line.to_owned(),
                },
            )
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn trimming_the_context_matches_what_git_cuts() {
        let (original, modified) = modified_file();
        // Changes on the first and last line, and a deletion of the last lines.
        let mut edges = modified.replace("line 1\n", "first\n");
        edges.truncate(edges.len() - "line 40\n".len());
        edges.push_str("last\n");
        for changed in [modified, edges] {
            let dir = repo_with(&original);
            std::fs::write(dir.path().join("f.txt"), &changed).expect("write");
            let full = git(
                dir.path(),
                &["diff", "--no-color", "-U1000000", "--", "f.txt"],
            );
            for context in [0, 1, 3, 5, 12] {
                let expected = git(
                    dir.path(),
                    &["diff", "--no-color", &format!("-U{context}"), "--", "f.txt"],
                );
                let trimmed = trim_context(&full, context);
                assert_eq!(
                    without_sections(&trimmed),
                    without_sections(&expected),
                    "context {context}"
                );
                // Trimming twice changes nothing.
                assert_eq!(trim_context(&trimmed, context), trimmed);
            }
        }
    }

    #[test]
    fn trimming_keeps_a_patch_that_applies() {
        let (original, modified) = modified_file();
        let dir = repo_with(&original);
        std::fs::write(dir.path().join("f.txt"), &modified).expect("write");
        let full = git(
            dir.path(),
            &["diff", "--no-color", "-U1000000", "--", "f.txt"],
        );
        let patch = Patch::parse(&trim_context(&full, 3)).expect("parses");
        assert_eq!(patch.hunk_count(), 3);
        for hunk in 0..patch.hunk_count() {
            let text = patch.select_hunk(hunk, false).expect("selects");
            apply(dir.path(), &text, &["--cached", "--check"]);
        }
    }

    #[test]
    fn trimming_a_new_file_and_a_patch_without_hunks_changes_nothing() {
        let new_file = "diff --git a/n b/n\nnew file mode 100644\nindex 0000000..1111111\n--- /dev/null\n+++ b/n\n@@ -0,0 +1,2 @@\n+a\n+b\n";
        assert_eq!(trim_context(new_file, 3), new_file);
        let binary = "diff --git a/x b/x\nBinary files a/x and b/x differ\n";
        assert_eq!(trim_context(binary, 3), binary);
    }
}
