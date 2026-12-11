//! The three-way merge behind the conflict editor: a conflicted worktree file read into
//! the version of each side (from its conflict markers), the picks made per conflict, the
//! rows that line the three columns up, and the merged text. GPUI-free and tested.

/// Which version a line comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Version {
    /// The current branch (`HEAD`), left.
    Ours,
    /// The common ancestor; only known when git wrote it (`merge.conflictStyle` diff3 or
    /// zdiff3).
    Base,
    /// The incoming change, right.
    Theirs,
}

/// One side of a conflict, as the user applies or ignores it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Side {
    Ours,
    Theirs,
}

/// One conflict region.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Conflict {
    pub ours: Vec<String>,
    pub base: Option<Vec<String>>,
    pub theirs: Vec<String>,
}

impl Conflict {
    fn lines(&self, side: Side) -> &[String] {
        match side {
            Side::Ours => &self.ours,
            Side::Theirs => &self.theirs,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Segment {
    /// Lines both sides agree on.
    Common(Vec<String>),
    Conflict(Conflict),
}

/// What the user did with one conflict.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Pick {
    /// The sides taken into the result, in the order they were taken.
    pub applied: Vec<Side>,
    pub ignored: Vec<Side>,
    /// The result typed in by hand; wins over the sides.
    pub custom: Option<Vec<String>>,
}

impl Pick {
    pub(crate) fn resolved(&self) -> bool {
        self.custom.is_some() || !self.applied.is_empty() || self.ignored.len() == 2
    }

    /// Whether `side` still waits to be applied or ignored.
    pub(crate) fn open(&self, side: Side) -> bool {
        self.custom.is_none() && !self.applied.contains(&side) && !self.ignored.contains(&side)
    }

    /// Applies `side`: after the side applied already, if any.
    pub(crate) fn apply(&mut self, side: Side) {
        if self.open(side) {
            self.applied.push(side);
        }
    }

    pub(crate) fn ignore(&mut self, side: Side) {
        if self.open(side) {
            self.ignored.push(side);
        }
    }
}

/// A line in the result column.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ResultLine {
    /// Line `line` (0-based) of `version`'s text.
    Version(Version, usize),
    /// Line `line` of conflict `conflict`'s hand-written result.
    Custom { conflict: usize, line: usize },
}

/// One row of the three aligned columns. A column without a line there is filler, so
/// the three versions of a conflict start and end on the same rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Row {
    /// Line of the ours text (0-based).
    pub ours: Option<usize>,
    /// The result's line, and its line number in the result (0-based).
    pub result: Option<(ResultLine, usize)>,
    pub theirs: Option<usize>,
    /// The conflict this row belongs to, with whether it is the conflict's first row.
    pub conflict: Option<(usize, bool)>,
}

/// A conflicted file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Merge {
    pub segments: Vec<Segment>,
    /// The marker labels, e.g. `HEAD` and the merged branch.
    pub ours_label: String,
    pub base_label: Option<String>,
    pub theirs_label: String,
    /// `"\r\n"` when the file uses it.
    eol: &'static str,
    trailing_newline: bool,
}

const MARKER: usize = 7;

fn marker(line: &str, ch: char) -> Option<&str> {
    let rest = line.strip_prefix(&*ch.to_string().repeat(MARKER))?;
    if rest.starts_with(ch) {
        return None;
    }
    match rest.strip_prefix(' ') {
        Some(label) => Some(label),
        None if rest.is_empty() => Some(""),
        None => None,
    }
}

/// Whether `text` still has a conflict marker: a line opening (`<<<<<<<`) or closing
/// (`>>>>>>>`) a conflict. A file without one counts as resolved.
pub(crate) fn has_markers(text: &str) -> bool {
    text.lines()
        .map(|line| line.strip_suffix('\r').unwrap_or(line))
        .any(|line| marker(line, '<').is_some() || marker(line, '>').is_some())
}

impl Merge {
    /// Reads the conflict markers of `text`. `None` if there are none or they do not nest
    /// the way git writes them.
    pub(crate) fn parse(text: &str) -> Option<Self> {
        let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
        let trailing_newline = text.ends_with('\n');
        let body = text.strip_suffix('\n').unwrap_or(text);
        let mut segments = Vec::new();
        let mut common: Vec<String> = Vec::new();
        let (mut ours_label, mut base_label, mut theirs_label) = (None, None, None);

        enum State {
            Common,
            Ours(Conflict),
            Base(Conflict),
            Theirs(Conflict),
        }
        let mut state = State::Common;
        for line in body.split('\n') {
            let line = line.strip_suffix('\r').unwrap_or(line);
            state = match state {
                State::Common => match marker(line, '<') {
                    Some(label) => {
                        ours_label.get_or_insert_with(|| label.to_owned());
                        if !common.is_empty() {
                            segments.push(Segment::Common(std::mem::take(&mut common)));
                        }
                        State::Ours(Conflict {
                            ours: Vec::new(),
                            base: None,
                            theirs: Vec::new(),
                        })
                    }
                    None => {
                        common.push(line.to_owned());
                        State::Common
                    }
                },
                State::Ours(mut conflict) => {
                    if let Some(label) = marker(line, '|') {
                        base_label.get_or_insert_with(|| label.to_owned());
                        conflict.base = Some(Vec::new());
                        State::Base(conflict)
                    } else if marker(line, '=').is_some() {
                        State::Theirs(conflict)
                    } else if marker(line, '<').is_some() || marker(line, '>').is_some() {
                        return None;
                    } else {
                        conflict.ours.push(line.to_owned());
                        State::Ours(conflict)
                    }
                }
                State::Base(mut conflict) => {
                    if marker(line, '=').is_some() {
                        State::Theirs(conflict)
                    } else if marker(line, '<').is_some() || marker(line, '>').is_some() {
                        return None;
                    } else {
                        if let Some(base) = &mut conflict.base {
                            base.push(line.to_owned());
                        }
                        State::Base(conflict)
                    }
                }
                State::Theirs(mut conflict) => {
                    if let Some(label) = marker(line, '>') {
                        theirs_label.get_or_insert_with(|| label.to_owned());
                        segments.push(Segment::Conflict(conflict));
                        State::Common
                    } else if marker(line, '<').is_some() || marker(line, '|').is_some() {
                        return None;
                    } else {
                        conflict.theirs.push(line.to_owned());
                        State::Theirs(conflict)
                    }
                }
            };
        }
        if !matches!(state, State::Common) {
            return None;
        }
        if !common.is_empty() {
            segments.push(Segment::Common(common));
        }
        if !segments.iter().any(|s| matches!(s, Segment::Conflict(_))) {
            return None;
        }
        Some(Self {
            segments,
            ours_label: ours_label.unwrap_or_default(),
            base_label,
            theirs_label: theirs_label.unwrap_or_default(),
            eol,
            trailing_newline,
        })
    }

    pub(crate) fn conflicts(&self) -> impl Iterator<Item = &Conflict> {
        self.segments.iter().filter_map(|segment| match segment {
            Segment::Conflict(conflict) => Some(conflict),
            Segment::Common(_) => None,
        })
    }

    pub(crate) fn conflict_count(&self) -> usize {
        self.conflicts().count()
    }

    /// The whole text of `version`, as lines. Without a base, the base of a conflict is
    /// empty.
    pub(crate) fn lines(&self, version: Version) -> Vec<&str> {
        let mut lines = Vec::new();
        for segment in &self.segments {
            match segment {
                Segment::Common(common) => lines.extend(common.iter().map(String::as_str)),
                Segment::Conflict(conflict) => {
                    let part: &[String] = match version {
                        Version::Ours => &conflict.ours,
                        Version::Theirs => &conflict.theirs,
                        Version::Base => conflict.base.as_deref().unwrap_or_default(),
                    };
                    lines.extend(part.iter().map(String::as_str));
                }
            }
        }
        lines
    }

    /// The rows of the three columns, with `picks` (one per conflict) in the result.
    pub(crate) fn rows(&self, picks: &[Pick]) -> Vec<Row> {
        let mut rows = Vec::new();
        let (mut ours, mut base, mut theirs, mut result) = (0, 0, 0, 0);
        let mut conflict_ix = 0;
        for segment in &self.segments {
            match segment {
                Segment::Common(common) => {
                    for _ in common {
                        rows.push(Row {
                            ours: Some(ours),
                            result: Some((ResultLine::Version(Version::Ours, ours), result)),
                            theirs: Some(theirs),
                            conflict: None,
                        });
                        ours += 1;
                        base += 1;
                        theirs += 1;
                        result += 1;
                    }
                }
                Segment::Conflict(conflict) => {
                    let pick = picks.get(conflict_ix).cloned().unwrap_or_default();
                    let lines = self.result_of(conflict, &pick, conflict_ix, ours, base, theirs);
                    let height = conflict
                        .ours
                        .len()
                        .max(conflict.theirs.len())
                        .max(lines.len())
                        .max(1);
                    for row in 0..height {
                        rows.push(Row {
                            ours: (row < conflict.ours.len()).then_some(ours + row),
                            result: lines.get(row).map(|line| (*line, result + row)),
                            theirs: (row < conflict.theirs.len()).then_some(theirs + row),
                            conflict: Some((conflict_ix, row == 0)),
                        });
                    }
                    ours += conflict.ours.len();
                    base += conflict.base.as_ref().map_or(0, Vec::len);
                    theirs += conflict.theirs.len();
                    result += lines.len();
                    conflict_ix += 1;
                }
            }
        }
        rows
    }

    /// The result lines of one conflict; an unresolved one shows its base.
    fn result_of(
        &self,
        conflict: &Conflict,
        pick: &Pick,
        ix: usize,
        ours: usize,
        base: usize,
        theirs: usize,
    ) -> Vec<ResultLine> {
        if let Some(custom) = &pick.custom {
            return (0..custom.len())
                .map(|line| ResultLine::Custom { conflict: ix, line })
                .collect();
        }
        if pick.applied.is_empty() {
            if pick.resolved() {
                return Vec::new(); // Both sides ignored.
            }
            let len = conflict.base.as_ref().map_or(0, Vec::len);
            return (0..len)
                .map(|line| ResultLine::Version(Version::Base, base + line))
                .collect();
        }
        pick.applied
            .iter()
            .flat_map(|side| {
                let (version, start) = match side {
                    Side::Ours => (Version::Ours, ours),
                    Side::Theirs => (Version::Theirs, theirs),
                };
                (0..conflict.lines(*side).len())
                    .map(move |line| ResultLine::Version(version, start + line))
            })
            .collect()
    }

    /// The text of conflict `ix` in the result as it stands, for editing it by hand.
    pub(crate) fn result_text(&self, ix: usize, pick: &Pick) -> String {
        let Some(conflict) = self.conflicts().nth(ix) else {
            return String::new();
        };
        if let Some(custom) = &pick.custom {
            return custom.join("\n");
        }
        let lines: Vec<&str> = if pick.applied.is_empty() {
            if pick.resolved() {
                Vec::new()
            } else {
                conflict.base.iter().flatten().map(String::as_str).collect()
            }
        } else {
            pick.applied
                .iter()
                .flat_map(|side| conflict.lines(*side).iter().map(String::as_str))
                .collect()
        };
        lines.join("\n")
    }

    /// The merged file, once every conflict is resolved.
    pub(crate) fn merged(&self, picks: &[Pick]) -> Option<String> {
        let mut lines: Vec<&str> = Vec::new();
        let mut ix = 0;
        for segment in &self.segments {
            match segment {
                Segment::Common(common) => lines.extend(common.iter().map(String::as_str)),
                Segment::Conflict(conflict) => {
                    let pick = picks.get(ix).filter(|pick| pick.resolved())?;
                    match &pick.custom {
                        Some(custom) => lines.extend(custom.iter().map(String::as_str)),
                        None => {
                            for side in &pick.applied {
                                lines.extend(conflict.lines(*side).iter().map(String::as_str));
                            }
                        }
                    }
                    ix += 1;
                }
            }
        }
        let mut text = lines.join(self.eol);
        if self.trailing_newline && !lines.is_empty() {
            text.push_str(self.eol);
        }
        Some(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ZDIFF3: &str = "a\n<<<<<<< HEAD\nours 1\nours 2\n||||||| base\nbase\n=======\ntheirs\n>>>>>>> feature\nz\n";

    #[test]
    fn markers_split_into_three_versions() {
        let merge = Merge::parse(ZDIFF3).expect("conflict");
        assert_eq!(merge.ours_label, "HEAD");
        assert_eq!(merge.base_label.as_deref(), Some("base"));
        assert_eq!(merge.theirs_label, "feature");
        assert_eq!(merge.lines(Version::Ours), ["a", "ours 1", "ours 2", "z"]);
        assert_eq!(merge.lines(Version::Base), ["a", "base", "z"]);
        assert_eq!(merge.lines(Version::Theirs), ["a", "theirs", "z"]);
    }

    #[test]
    fn markers_are_found_until_every_conflict_is_gone() {
        assert!(has_markers(ZDIFF3));
        assert!(has_markers("a\r\n>>>>>>> feature\r\n"));
        assert!(!has_markers("a\nb\n"));
        // Longer runs and markers inside a line are text, not markers.
        assert!(!has_markers("<<<<<<<< x\n a <<<<<<< b\n========\n"));
    }

    #[test]
    fn text_without_conflicts_or_with_broken_markers_is_not_a_merge() {
        assert!(Merge::parse("a\nb\n").is_none());
        assert!(Merge::parse("<<<<<<< HEAD\na\n").is_none());
        assert!(Merge::parse("<<<<<<< HEAD\na\n<<<<<<< x\n").is_none());
    }

    #[test]
    fn rows_line_the_conflict_up_and_show_the_base_until_resolved() {
        let merge = Merge::parse(ZDIFF3).expect("conflict");
        let rows = merge.rows(&[Pick::default()]);
        // a, two conflict rows (ours is the tallest), z.
        assert_eq!(rows.len(), 4);
        assert_eq!(rows[1].conflict, Some((0, true)));
        assert_eq!(rows[2].conflict, Some((0, false)));
        assert_eq!(rows[2].theirs, None);
        assert_eq!(
            rows[1].result,
            Some((ResultLine::Version(Version::Base, 1), 1))
        );
        assert_eq!(rows[2].result, None);
        assert_eq!(rows[3].ours, Some(3));
        assert_eq!(rows[3].theirs, Some(2));
        assert_eq!(rows[3].result.map(|(_, n)| n), Some(2));
        assert_eq!(merge.merged(&[Pick::default()]), None);
    }

    #[test]
    fn picks_build_the_merged_text() {
        let merge = Merge::parse(ZDIFF3).expect("conflict");
        let mut pick = Pick::default();
        pick.apply(Side::Theirs);
        assert!(pick.resolved());
        assert!(pick.open(Side::Ours));
        assert_eq!(
            merge.merged(&[pick.clone()]).as_deref(),
            Some("a\ntheirs\nz\n")
        );
        pick.apply(Side::Ours);
        assert_eq!(
            merge.merged(&[pick.clone()]).as_deref(),
            Some("a\ntheirs\nours 1\nours 2\nz\n")
        );
        let rows = merge.rows(&[pick]);
        assert_eq!(rows.len(), 5);
        assert_eq!(rows[4].result.map(|(_, n)| n), Some(4));

        let mut ignored = Pick::default();
        ignored.ignore(Side::Ours);
        assert!(!ignored.resolved());
        ignored.ignore(Side::Theirs);
        assert_eq!(merge.merged(&[ignored]).as_deref(), Some("a\nz\n"));

        let custom = Pick {
            custom: Some(vec!["mine".into()]),
            ..Pick::default()
        };
        assert_eq!(merge.result_text(0, &custom), "mine");
        assert_eq!(merge.merged(&[custom]).as_deref(), Some("a\nmine\nz\n"));
    }

    #[test]
    fn line_endings_and_the_last_newline_are_kept() {
        let text = "<<<<<<< HEAD\r\nx\r\n=======\r\ny\r\n>>>>>>> b\r\nend";
        let merge = Merge::parse(text).expect("conflict");
        assert_eq!(merge.base_label, None);
        let mut pick = Pick::default();
        pick.apply(Side::Ours);
        assert_eq!(merge.merged(&[pick]).as_deref(), Some("x\r\nend"));
    }
}
