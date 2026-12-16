//! The keyboard's line cursor in a diff: the lines in the order a unified diff shows
//! them, moving over them, jumping between hunks and keeping the cursor in view.
//! GPUI-free.

#![cfg_attr(not(gui), allow(dead_code))]

use std::ops::Range;

use crate::patch::{Patch, Side};

/// A line the cursor can stand on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CursorLine {
    /// The file's index in the diff.
    pub(crate) file: usize,
    /// The hunk's index in its file.
    pub(crate) hunk: usize,
    /// Where the diff shows the line: a removed line on the old side, an added or context
    /// line on the new side; `number` counts on that side.
    pub(crate) side: Side,
    pub(crate) number: usize,
    /// A context line's number on the old side.
    old: Option<usize>,
    /// Added or removed, not context.
    pub(crate) changed: bool,
}

/// The lines of a diff of one or more files, in the order a unified diff shows them.
#[derive(Debug, Clone, Default)]
pub(crate) struct DiffLines {
    lines: Vec<CursorLine>,
    files: usize,
}

impl DiffLines {
    /// The lines of `text`, the output of `git diff` for one or more files. A file without
    /// hunks (binary, only a mode change) counts as a file with no lines.
    pub(crate) fn parse(text: &str) -> Self {
        let mut lines = Vec::new();
        let chunks = split_files(text);
        for (file, chunk) in chunks.iter().enumerate() {
            let Some(patch) = Patch::parse(chunk) else {
                continue;
            };
            for line in patch.lines() {
                let (side, number) = match (line.new, line.old) {
                    (Some(new), _) => (Side::New, new),
                    (None, Some(old)) => (Side::Old, old),
                    (None, None) => continue,
                };
                lines.push(CursorLine {
                    file,
                    hunk: line.hunk,
                    side,
                    number,
                    old: line.old.filter(|_| side == Side::New),
                    changed: line.changed,
                });
            }
        }
        Self {
            lines,
            files: chunks.len(),
        }
    }

    pub(crate) fn len(&self) -> usize {
        self.lines.len()
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    /// How many files the diff has, with or without lines.
    pub(crate) fn files(&self) -> usize {
        self.files
    }

    pub(crate) fn get(&self, ix: usize) -> Option<&CursorLine> {
        self.lines.get(ix)
    }

    /// The line numbered `number` on `side` of file `file`. On the old side a removed line
    /// wins over a context line with the same number.
    pub(crate) fn find(&self, file: usize, side: Side, number: usize) -> Option<usize> {
        let shown = |line: &CursorLine| line.side == side && line.number == number;
        let in_file = |line: &&CursorLine| line.file == file;
        let exact = self
            .lines
            .iter()
            .enumerate()
            .find(|(_, line)| in_file(line) && shown(line))
            .map(|(ix, _)| ix);
        match side {
            Side::New => exact,
            Side::Old => exact.or_else(|| {
                self.lines
                    .iter()
                    .position(|line| line.file == file && line.old == Some(number))
            }),
        }
    }

    /// The number of context line `ix` on the old side (it is shown on the new side).
    pub(crate) fn old_number(&self, ix: usize) -> Option<usize> {
        self.lines.get(ix)?.old
    }

    /// `from` moved by `delta` lines, stopping at the first and the last.
    pub(crate) fn step(&self, from: usize, delta: isize) -> usize {
        let last = self.lines.len().saturating_sub(1);
        from.saturating_add_signed(delta).min(last)
    }

    /// The lines of file `file`.
    pub(crate) fn file_range(&self, file: usize) -> Range<usize> {
        let start = self.lines.partition_point(|line| line.file < file);
        let end = self.lines.partition_point(|line| line.file <= file);
        start..end
    }

    /// Where each change starts: the first line of every run of added or removed lines, in
    /// order. A run does not continue over a file's end.
    fn change_starts(&self) -> Vec<usize> {
        let mut starts = Vec::new();
        let mut previous: Option<&CursorLine> = None;
        for (ix, line) in self.lines.iter().enumerate() {
            let continues =
                previous.is_some_and(|before| before.file == line.file && before.changed);
            if line.changed && !continues {
                starts.push(ix);
            }
            previous = Some(line);
        }
        starts
    }

    /// The first line of the next change after `from` (forward) or of the change before it,
    /// across files; past the last change it wraps to the first, and the other way round.
    /// Without a cursor, the first change (or the last, backward).
    pub(crate) fn next_change(&self, from: Option<usize>, forward: bool) -> Option<usize> {
        let starts = self.change_starts();
        let (first, last) = (starts.first().copied()?, starts.last().copied()?);
        let Some(from) = from else {
            return Some(if forward { first } else { last });
        };
        Some(if forward {
            starts
                .iter()
                .copied()
                .find(|start| *start > from)
                .unwrap_or(first)
        } else {
            starts
                .iter()
                .copied()
                .rev()
                .find(|start| *start < from)
                .unwrap_or(last)
        })
    }

    /// Which change line `at` is in or after, counted from 1, and how many there are, for a
    /// "2 / 5". A line before the first change counts as the first; `None` without changes.
    pub(crate) fn change_position(&self, at: usize) -> Option<(usize, usize)> {
        let starts = self.change_starts();
        if starts.is_empty() {
            return None;
        }
        let passed = starts.partition_point(|start| *start <= at);
        Some((passed.max(1), starts.len()))
    }
}

pub(crate) fn split_files(text: &str) -> Vec<&str> {
    let mut starts = Vec::new();
    let mut offset = 0;
    for line in text.split_inclusive('\n') {
        if line.starts_with("diff --git ") {
            starts.push(offset);
        }
        offset += line.len();
    }
    if starts.is_empty() {
        return if text.trim().is_empty() {
            Vec::new()
        } else {
            vec![text]
        };
    }
    starts
        .iter()
        .enumerate()
        .map(|(ix, start)| &text[*start..starts.get(ix + 1).copied().unwrap_or(text.len())])
        .collect()
}

/// A line selection made with the keyboard: it grows from `anchor` to `cursor`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct LineCursor {
    pub(crate) anchor: usize,
    pub(crate) cursor: usize,
}

impl LineCursor {
    pub(crate) fn at(ix: usize) -> Self {
        Self {
            anchor: ix,
            cursor: ix,
        }
    }

    /// The cursor moved to `target`. With `extend` the anchor stays and the cursor stops at
    /// the edges of the anchor's file (a selection is in one file); otherwise the anchor
    /// follows.
    pub(crate) fn moved(self, lines: &DiffLines, target: usize, extend: bool) -> Self {
        if lines.is_empty() {
            return self;
        }
        let target = target.min(lines.len() - 1);
        if !extend {
            return Self::at(target);
        }
        let Some(anchor) = lines.get(self.anchor) else {
            return Self::at(target);
        };
        let file = lines.file_range(anchor.file);
        Self {
            anchor: self.anchor,
            cursor: target.clamp(file.start, file.end.saturating_sub(1)),
        }
    }
}

/// The line to scroll to the top so that line `target` is in view, if it is not: with
/// `top` the first line in view and `visible` how many lines fit, the target ends up in
/// the middle.
pub(crate) fn scroll_for(target: usize, top: usize, visible: usize) -> Option<usize> {
    let visible = visible.max(1);
    (target < top || target >= top + visible).then(|| target.saturating_sub(visible / 2))
}

#[cfg(test)]
mod tests {
    use super::*;

    const TWO_FILES: &str = "\
diff --git a/a.txt b/a.txt
index 1111111..2222222 100644
--- a/a.txt
+++ b/a.txt
@@ -1,3 +1,3 @@
 one
-two
+TWO
 three
@@ -10,2 +10,3 @@
 ten
+ten and a half
 eleven
diff --git a/b.bin b/b.bin
Binary files a/b.bin and b/b.bin differ
diff --git a/c.txt b/c.txt
--- a/c.txt
+++ b/c.txt
@@ -5,2 +5,1 @@
-five
 six
";

    fn shown(lines: &DiffLines) -> Vec<String> {
        lines
            .lines
            .iter()
            .map(|line| {
                format!(
                    "{}:{}{}{}{}",
                    line.file,
                    line.hunk,
                    if line.side == Side::Old { "-" } else { "+" },
                    line.number,
                    if line.changed { "*" } else { "" }
                )
            })
            .collect()
    }

    #[test]
    fn lines_in_unified_order() {
        let lines = DiffLines::parse(TWO_FILES);
        assert_eq!(lines.files(), 3);
        assert_eq!(
            shown(&lines),
            [
                "0:0+1", "0:0-2*", "0:0+2*", "0:0+3", "0:1+10", "0:1+11*", "0:1+12", "2:0-5*",
                "2:0+5"
            ]
        );
        assert!(DiffLines::parse("").is_empty());
        assert_eq!(DiffLines::parse("").files(), 0);
    }

    #[test]
    fn a_patch_without_a_git_header_is_one_file() {
        let lines = DiffLines::parse("--- a/x\n+++ b/x\n@@ -1 +1 @@\n-a\n+b\n");
        assert_eq!(lines.files(), 1);
        assert_eq!(shown(&lines), ["0:0-1*", "0:0+1*"]);
    }

    #[test]
    fn finds_lines_by_side_and_number() {
        let lines = DiffLines::parse(TWO_FILES);
        assert_eq!(lines.find(0, Side::New, 2), Some(2));
        assert_eq!(lines.find(0, Side::Old, 2), Some(1));
        // A context line is shown on the new side but found by its old number too.
        assert_eq!(lines.find(0, Side::Old, 3), Some(3));
        assert_eq!(lines.find(0, Side::Old, 11), Some(6));
        assert_eq!(lines.find(2, Side::Old, 5), Some(7));
        assert_eq!(lines.find(2, Side::New, 5), Some(8));
        assert_eq!(lines.find(1, Side::New, 1), None);
        assert_eq!(lines.old_number(3), Some(3));
        assert_eq!(lines.old_number(2), None);
        assert_eq!(lines.find(0, Side::New, 99), None);
    }

    #[test]
    fn steps_stop_at_the_ends() {
        let lines = DiffLines::parse(TWO_FILES);
        assert_eq!(lines.step(0, -1), 0);
        assert_eq!(lines.step(0, 3), 3);
        assert_eq!(lines.step(7, 5), 8);
        assert_eq!(lines.step(4, -20), 0);
    }

    #[test]
    fn changes_forward_and_back_with_wrapping() {
        let lines = DiffLines::parse(TWO_FILES);
        // Each change's first line: 1 (a.txt), 5 (a.txt, second hunk), 7 (c.txt).
        assert_eq!(lines.next_change(None, true), Some(1));
        assert_eq!(lines.next_change(None, false), Some(7));
        assert_eq!(lines.next_change(Some(0), true), Some(1));
        assert_eq!(lines.next_change(Some(1), true), Some(5));
        assert_eq!(lines.next_change(Some(5), true), Some(7));
        assert_eq!(lines.next_change(Some(8), true), Some(1));
        assert_eq!(lines.next_change(Some(6), false), Some(5));
        assert_eq!(lines.next_change(Some(5), false), Some(1));
        assert_eq!(lines.next_change(Some(1), false), Some(7));
        assert_eq!(DiffLines::default().next_change(None, true), None);
    }

    #[test]
    fn a_run_of_changed_lines_is_one_change() {
        // Lines 1 and 2 (a removed and an added line) are one change.
        let lines = DiffLines::parse(TWO_FILES);
        assert_eq!(lines.next_change(Some(1), true), Some(5));
        assert_eq!(lines.next_change(Some(2), true), Some(5));
        assert_eq!(lines.next_change(Some(2), false), Some(1));
    }

    #[test]
    fn counts_the_change_a_line_is_in_or_after() {
        let lines = DiffLines::parse(TWO_FILES);
        // Changes start at 1, 5 and 7.
        assert_eq!(lines.change_position(0), Some((1, 3)));
        assert_eq!(lines.change_position(1), Some((1, 3)));
        assert_eq!(lines.change_position(3), Some((1, 3)));
        assert_eq!(lines.change_position(5), Some((2, 3)));
        assert_eq!(lines.change_position(6), Some((2, 3)));
        assert_eq!(lines.change_position(7), Some((3, 3)));
        assert_eq!(lines.change_position(8), Some((3, 3)));
        assert_eq!(DiffLines::default().change_position(0), None);
        // Only context lines: no changes to count.
        let same = DiffLines::parse("--- a/x\n+++ b/x\n@@ -1,2 +1,2 @@\n a\n b\n");
        assert_eq!(same.change_position(0), None);
    }

    #[test]
    fn a_selection_grows_within_its_file() {
        let lines = DiffLines::parse(TWO_FILES);
        let cursor = LineCursor::at(2);
        assert_eq!(cursor.moved(&lines, 3, false), LineCursor::at(3));
        let grown = cursor.moved(&lines, 4, true);
        assert_eq!(
            grown,
            LineCursor {
                anchor: 2,
                cursor: 4
            }
        );
        // Lines 0..=6 are a.txt: the cursor stops at its last line.
        assert_eq!(grown.moved(&lines, 8, true).cursor, 6);
        assert_eq!(cursor.moved(&lines, 99, false), LineCursor::at(8));
    }

    #[test]
    fn scrolls_only_when_the_target_is_out_of_view() {
        assert_eq!(scroll_for(12, 10, 20), None);
        assert_eq!(scroll_for(29, 10, 20), None);
        assert_eq!(scroll_for(30, 10, 20), Some(20));
        assert_eq!(scroll_for(9, 10, 20), Some(0));
        assert_eq!(scroll_for(3, 10, 0), Some(3));
    }
}
