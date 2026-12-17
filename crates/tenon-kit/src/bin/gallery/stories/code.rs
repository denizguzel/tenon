//! Stories of `tenon_kit::code`.

use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::{
    AnyElement, App, ElementId, Hsla, IntoElement, ParentElement as _, SharedString, Styled as _,
    Window, div, prelude::FluentBuilder as _, px, rems,
};
use tenon_kit::code::{
    BeforeAfter, BinaryFilePlaceholder, BlameAge, BlameCell, CodeFrame, CodeLine, CodeMetrics,
    ConflictBar, ConflictHeader, ConflictPart, ConflictProgress, DiffColors, FileHeader, FoldRow,
    HunkActions, HunkHeader, HunkRange, LargeFileNotice, LineGutter, LineTint, MergeColors,
    MergeColumns, MergeRow, MergeSide, MergeTint, NoNewlineMarker, blame_line_background,
    blame_runs, changed_span, digits, tokens,
};
use tenon_kit::code::{ChangeNav, StageGroup};
use tenon_kit::controls::{ActionButton, IconButton, Segment, Segmented, Stepper};
use tenon_kit::form::{OptionRow, OptionsPanel, SwitchRow};
use tenon_kit::foundations::FileStatus;
use tenon_kit::icons::Ph;

use super::{Story, specimen, stateless, variants};

pub(crate) fn stories() -> Vec<Story> {
    vec![
        Story {
            id: "code.file-header",
            section: "Code",
            title: "File header",
            build: |_, cx| stateless(file_headers, cx),
        },
        Story {
            id: "code.change-nav",
            section: "Code",
            title: "Change navigation",
            build: |_, cx| stateless(change_nav, cx),
        },
        Story {
            id: "code.stage-group",
            section: "Code",
            title: "Stage buttons",
            build: |_, cx| stateless(stage_groups, cx),
        },
        Story {
            id: "code.diff-options",
            section: "Code",
            title: "Diff options panel",
            build: |_, cx| stateless(diff_options, cx),
        },
        Story {
            id: "code.hunk-header",
            section: "Code",
            title: "Hunk header",
            build: |_, cx| stateless(hunk_headers, cx),
        },
        Story {
            id: "code.line",
            section: "Code",
            title: "Gutter and lines",
            build: |_, cx| stateless(lines, cx),
        },
        Story {
            id: "code.colors",
            section: "Code",
            title: "Diff colors",
            build: |_, cx| stateless(colors, cx),
        },
        Story {
            id: "code.conflict",
            section: "Code",
            title: "Conflict bars",
            build: |_, cx| stateless(conflicts, cx),
        },
        Story {
            id: "code.merge",
            section: "Code",
            title: "Merge editor",
            build: |_, cx| stateless(merge, cx),
        },
        Story {
            id: "code.blame",
            section: "Code",
            title: "Blame",
            build: |_, cx| stateless(blame, cx),
        },
        Story {
            id: "code.notices",
            section: "Code",
            title: "Binary and large files",
            build: |_, cx| stateless(notices, cx),
        },
        Story {
            id: "code.frame",
            section: "Code",
            title: "Code frame",
            build: |_, cx| stateless(frames, cx),
        },
        Story {
            id: "code.diff",
            section: "Code",
            title: "Unified diff",
            build: |_, cx| stateless(diff, cx),
        },
    ]
}

/// A hairline frame around a piece, `width` pixels wide or the full width.
fn framed(width: Option<f32>, content: impl IntoElement, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let frame = div()
        .border_1()
        .border_color(theme.border)
        .rounded(theme.radius)
        .overflow_hidden()
        .bg(theme.background)
        .child(content);
    match width {
        Some(width) => frame.w(px(width)).into_any_element(),
        None => frame.w_full().into_any_element(),
    }
}

fn file_headers(_: &mut Window, cx: &mut App) -> AnyElement {
    let header = |id: &'static str| FileHeader::new(id, "crates/tenon/src/ui/diff_view.rs");
    let actions = |id: &'static str| {
        h_flex()
            .child(IconButton::new(
                (id, 0_usize),
                Ph::ArrowUp,
                "Previous change",
            ))
            .child(IconButton::new((id, 1_usize), Ph::ArrowDown, "Next change"))
    };
    let states = variants()
        .columns(1)
        .variant(
            "Modified, with counts",
            framed(
                None,
                header("fh-modified")
                    .status(FileStatus::Modified)
                    .stats(24, 7),
                cx,
            ),
        )
        .variant(
            "With a copy button",
            framed(
                None,
                header("fh-copy")
                    .status(FileStatus::Modified)
                    .stats(24, 7)
                    .on_copy("Copy path", |_, _, _| {}),
                cx,
            ),
        )
        .variant(
            "Added",
            framed(
                None,
                FileHeader::new("fh-added", "docs/DESIGN.md")
                    .status(FileStatus::Added)
                    .stats(406, 0)
                    .note("New file"),
                cx,
            ),
        )
        .variant(
            "Deleted",
            framed(
                None,
                FileHeader::new("fh-deleted", "scripts/old-build.sh")
                    .status(FileStatus::Deleted)
                    .stats(0, 58),
                cx,
            ),
        )
        .variant(
            "Renamed: old → new",
            framed(
                None,
                FileHeader::new("fh-renamed", "crates/tenon-kit/src/code/line.rs")
                    .old_path("crates/tenon/src/ui/code_view.rs")
                    .status(FileStatus::Renamed)
                    .stats(12, 3),
                cx,
            ),
        )
        .variant(
            "Binary, no counts",
            framed(
                None,
                FileHeader::new("fh-binary", "assets/tenon.icns")
                    .status(FileStatus::Modified)
                    .note("Binary"),
                cx,
            ),
        )
        .variant(
            "Foldable, open (hover: the whole row toggles)",
            framed(
                None,
                header("fh-open")
                    .status(FileStatus::Modified)
                    .stats(3, 1)
                    .on_toggle(|_, _, _| {}),
                cx,
            ),
        )
        .variant(
            "Folded",
            framed(
                None,
                header("fh-folded")
                    .status(FileStatus::Modified)
                    .stats(3, 1)
                    .collapsed(true)
                    .on_toggle(|_, _, _| {}),
                cx,
            ),
        )
        .variant(
            "Action groups, split by hairlines",
            framed(
                None,
                header("fh-actions")
                    .status(FileStatus::Modified)
                    .stats(24, 7)
                    .action_group(
                        h_flex()
                            .child(IconButton::new(
                                "fh-stage",
                                Ph::Plus,
                                "Stage selected lines",
                            ))
                            .child(IconButton::new(
                                "fh-discard",
                                Ph::ArrowCounterClockwise,
                                "Discard selected lines",
                            )),
                    )
                    .action_group(actions("fh-steps")),
                cx,
            ),
        )
        .variant(
            "Pinned over a scrolled diff",
            framed(
                None,
                header("fh-pinned")
                    .status(FileStatus::Modified)
                    .stats(24, 7)
                    .pinned(true),
                cx,
            ),
        )
        .variant(
            "Bare: content only, for a host that draws the frame (gpui-kit's diff header)",
            framed(
                None,
                header("fh-bare")
                    .stats(24, 7)
                    .note("Added")
                    .bare(true)
                    .on_toggle(|_, _, _| {}),
                cx,
            ),
        )
        .variant(
            "Long path in a narrow pane: the folder shrinks, the name stays",
            framed(
                Some(340.),
                FileHeader::new(
                    "fh-long",
                    "crates/tenon/src/ui/local_changes/very/deep/folder/structure/conflicts.rs",
                )
                .status(FileStatus::Conflicted)
                .stats(1200, 980)
                .action_group(actions("fh-long-steps")),
                cx,
            ),
        );
    specimen(
        "File header",
        "Above a file's diff: status letter, folder muted and name strong, counts, a note, \
         action groups. h_7, so its hairline meets the pane headers'.",
        states,
    )
    .into_any_element()
}

fn hunk_headers(_: &mut Window, cx: &mut App) -> AnyElement {
    let line = "@@ -118,7 +118,9 @@ fn file_header(file: &DiffFile, cx: &App) -> AnyElement";
    let states = variants()
        .columns(1)
        .variant("Range and function context", framed(None, HunkHeader::new("hh-plain", line), cx))
        .variant(
            "Without context",
            framed(None, HunkHeader::new("hh-bare", "@@ -1,4 +1,5 @@"), cx),
        )
        .variant(
            "Unstaged: Stage and Discard",
            framed(
                None,
                HunkHeader::new("hh-unstaged", line)
                    .on_stage("Stage hunk", |_, _, _| {})
                    .on_discard("Discard hunk", |_, _, _| {}),
                cx,
            ),
        )
        .variant(
            "Staged: Unstage",
            framed(
                None,
                HunkHeader::new("hh-staged", line).on_unstage("Unstage hunk", |_, _, _| {}),
                cx,
            ),
        )
        .variant(
            "Actions on hover (hover to see them)",
            framed(
                None,
                HunkHeader::new("hh-hover", line)
                    .actions_on_hover(true)
                    .on_stage("Stage hunk", |_, _, _| {})
                    .on_discard("Discard hunk", |_, _, _| {}),
                cx,
            ),
        )
        .variant(
            "Selected: the line cursor is in it",
            framed(
                None,
                HunkHeader::new("hh-selected", line)
                    .selected(true)
                    .actions_on_hover(true)
                    .on_stage("Stage hunk", |_, _, _| {})
                    .on_discard("Discard hunk", |_, _, _| {}),
                cx,
            ),
        )
        .variant(
            "Disabled while a patch applies",
            framed(
                None,
                HunkHeader::new("hh-disabled", line)
                    .disabled(true)
                    .on_stage("Stage hunk", |_, _, _| {})
                    .on_discard("Discard hunk", |_, _, _| {}),
                cx,
            ),
        )
        .variant(
            "Long context in a narrow pane",
            framed(
                Some(360.),
                HunkHeader::new(
                    "hh-long",
                    "@@ -2048,12 +2051,14 @@ impl<V: 'static> CodeView<V> where V: Render + Focusable",
                )
                .on_stage("Stage hunk", |_, _, _| {}),
                cx,
            ),
        );
    specimen(
        "Hunk header",
        "The @@ range in mono, the function git named, and the hunk's actions; h_6 on the \
         hunk header tint.",
        states,
    )
    .into_any_element()
}

fn lines(window: &mut Window, cx: &mut App) -> AnyElement {
    let metrics = CodeMetrics::new(window, cx);
    let tints = LineTint::ALL
        .iter()
        .enumerate()
        .fold(v_flex().w_full(), |column, (ix, tint)| {
            let (old, new) = match tint {
                LineTint::Added => (None, Some(41 + ix)),
                LineTint::Removed => (Some(40 + ix), None),
                LineTint::Filler => (None, None),
                _ => (Some(40 + ix), Some(41 + ix)),
            };
            let text = match tint {
                LineTint::Filler => String::new(),
                tint => format!("    let state = {tint:?}; // {tint:?} line"),
            };
            column.child(
                CodeLine::new(("tint-line", ix), text)
                    .tint(*tint)
                    .gutter(
                        LineGutter::new(("tint-gutter", ix), old, new)
                            .digits(2)
                            .tint(*tint)
                            .metrics(metrics),
                    )
                    .metrics(metrics),
            )
        });
    let (old_words, new_words) =
        changed_span("let count = items.len();", "let total = items.len();");
    let words = v_flex()
        .w_full()
        .child(
            CodeLine::new("words-old", "let count = items.len();")
                .tint(LineTint::Removed)
                .words(vec![old_words])
                .gutter(
                    LineGutter::new("words-old-gutter", Some(7), None)
                        .tint(LineTint::Removed)
                        .metrics(metrics),
                )
                .metrics(metrics),
        )
        .child(
            CodeLine::new("words-new", "let total = items.len();")
                .tint(LineTint::Added)
                .words(vec![new_words])
                .gutter(
                    LineGutter::new("words-new-gutter", None, Some(7))
                        .tint(LineTint::Added)
                        .metrics(metrics),
                )
                .metrics(metrics),
        );
    let selection = v_flex()
        .w_full()
        .child(
            CodeLine::new("sel-context", "fn main() {")
                .gutter(
                    LineGutter::new("sel-context-gutter", Some(1), Some(1))
                        .selection(false, false, "Line 1")
                        .metrics(metrics),
                )
                .metrics(metrics),
        )
        .child(
            CodeLine::new("sel-picked", "    println!(\"picked\");")
                .tint(LineTint::Added)
                .selected(true)
                .gutter(
                    LineGutter::new("sel-picked-gutter", None, Some(2))
                        .tint(LineTint::Added)
                        .selection(true, true, "Line 2")
                        .on_change(|_, _, _| {})
                        .metrics(metrics),
                )
                .metrics(metrics),
        )
        .child(
            CodeLine::new("sel-open", "    println!(\"not picked\");")
                .tint(LineTint::Added)
                .gutter(
                    LineGutter::new("sel-open-gutter", None, Some(3))
                        .tint(LineTint::Added)
                        .selection(true, false, "Line 3")
                        .on_change(|_, _, _| {})
                        .metrics(metrics),
                )
                .metrics(metrics),
        );
    let widths = v_flex()
        .w_full()
        .child(
            CodeLine::new("digits-1", "one digit")
                .gutter(
                    LineGutter::single("digits-1-gutter", Some(7))
                        .digits(digits(9))
                        .metrics(metrics),
                )
                .metrics(metrics),
        )
        .child(
            CodeLine::new(
                "digits-5",
                "five digits: the column is sized once for the file",
            )
            .gutter(
                LineGutter::single("digits-5-gutter", Some(12_345))
                    .digits(digits(99_999))
                    .metrics(metrics),
            )
            .metrics(metrics),
        );
    let others = v_flex()
        .w_full()
        .child(
            CodeLine::new("no-newline", "}")
                .tint(LineTint::Added)
                .trailing(NoNewlineMarker::new("No newline at end of file"))
                .gutter(
                    LineGutter::new("no-newline-gutter", None, Some(88))
                        .digits(2)
                        .tint(LineTint::Added)
                        .metrics(metrics),
                )
                .metrics(metrics),
        )
        .child(
            CodeLine::new("dimmed", "    // a side that is set aside")
                .dimmed(true)
                .gutter(
                    LineGutter::single("dimmed-gutter", Some(89))
                        .digits(2)
                        .metrics(metrics),
                )
                .metrics(metrics),
        )
        .child(
            FoldRow::new("fold", "Show 24 unchanged lines")
                .on_expand(|_, _, _| {})
                .on_expand_up("Show 20 lines above", |_, _, _| {})
                .on_expand_down("Show 20 lines below", |_, _, _| {}),
        )
        .child(FoldRow::new("fold-small", "Show 3 unchanged lines").on_expand(|_, _, _| {}));
    v_flex()
        .w_full()
        .child(specimen(
            "Tints",
            "Context, added, removed, modified, conflict and filler: the line's tint, the bar \
             along the gutter's left edge and the sign.",
            framed(None, tints, cx),
        ))
        .child(specimen(
            "Changed words",
            "changed_span finds the changed part of a pair of lines; it sits on the stronger \
             word tint over the syntax colors.",
            framed(None, words, cx),
        ))
        .child(specimen(
            "Line staging",
            "A checkbox slot before the numbers: empty on context lines so they line up; a \
             picked line is on the selection tint.",
            framed(None, selection, cx),
        ))
        .child(specimen(
            "Gutter widths",
            "One number for a file or a side; the width comes from the most digits a line \
             number of the file has.",
            framed(None, widths, cx),
        ))
        .child(specimen(
            "No newline, dimmed, folds",
            "Git's missing final newline after the text; a dimmed line drops its colors; a fold \
             unfolds all, or 20 lines up or down.",
            framed(None, others, cx),
        ))
        .into_any_element()
}

fn colors(_: &mut Window, cx: &mut App) -> AnyElement {
    let diff = DiffColors::get(cx);
    let merge = MergeColors::get(cx);
    let (border, radius) = (cx.theme().border, cx.theme().radius);
    let swatch = |color: Hsla| {
        div()
            .w(rems(8.))
            .h(rems(1.5))
            .rounded(radius)
            .border_1()
            .border_color(border)
            .bg(color)
    };
    let diff_swatches = [
        ("added_line", diff.added_line),
        ("added_word", diff.added_word),
        ("added_gutter", diff.added_gutter),
        ("removed_line", diff.removed_line),
        ("removed_word", diff.removed_word),
        ("removed_gutter", diff.removed_gutter),
        ("modified_line", diff.modified_line),
        ("modified_word", diff.modified_word),
        ("modified_gutter", diff.modified_gutter),
        ("conflict_line", diff.conflict_line),
        ("conflict_gutter", diff.conflict_gutter),
        ("hunk_header_background", diff.hunk_header_background),
        ("filler", diff.filler),
        ("line_number", diff.line_number),
        ("selected_line", diff.selected_line),
    ]
    .into_iter()
    .fold(variants().columns(3), |grid, (name, color)| {
        grid.variant(name, swatch(color))
    });
    let merge_swatches = [
        ("ours", merge.ours),
        ("theirs", merge.theirs),
        ("open", merge.open),
        ("ours_taken", merge.ours_taken),
        ("theirs_taken", merge.theirs_taken),
        ("result", merge.result),
        ("filler", merge.filler),
        ("current", merge.current),
    ]
    .into_iter()
    .fold(variants().columns(4), |grid, (name, color)| {
        grid.variant(name, swatch(color))
    });
    v_flex()
        .w_full()
        .child(specimen(
            "DiffColors",
            "Line tints are Subtle, word tints Strong levels of the file status colors; bars \
             are the full color.",
            diff_swatches,
        ))
        .child(specimen(
            "MergeColors",
            "Ours and theirs, an open conflict, the taken sides and the result.",
            merge_swatches,
        ))
        .into_any_element()
}

fn conflicts(_: &mut Window, cx: &mut App) -> AnyElement {
    let bars = variants()
        .columns(1)
        .variant(
            "Current part with the choices",
            framed(
                None,
                ConflictBar::new("cb-current", ConflictPart::Current, "Current change")
                    .label("HEAD")
                    .on_accept_current("Accept current", |_, _, _| {})
                    .on_accept_incoming("Accept incoming", |_, _, _| {})
                    .on_accept_both("Accept both", |_, _, _| {}),
                cx,
            ),
        )
        .variant(
            "Base (diff3)",
            framed(
                None,
                ConflictBar::new("cb-base", ConflictPart::Base, "Common ancestor")
                    .label("merged common ancestors"),
                cx,
            ),
        )
        .variant(
            "Incoming part",
            framed(
                None,
                ConflictBar::new("cb-incoming", ConflictPart::Incoming, "Incoming change")
                    .label("feature/login"),
                cx,
            ),
        )
        .variant(
            "Resolved, with Undo",
            framed(
                None,
                ConflictBar::new("cb-resolved", ConflictPart::Current, "Current change")
                    .resolved("Accepted both")
                    .on_undo("Undo", |_, _, _| {}),
                cx,
            ),
        )
        .variant(
            "Long label in a narrow pane",
            framed(
                Some(380.),
                ConflictBar::new("cb-long", ConflictPart::Incoming, "Incoming change")
                    .label("refs/remotes/origin/feature/a-very-long-branch-name-from-a-ticket")
                    .on_accept_current("Accept current", |_, _, _| {}),
                cx,
            ),
        );
    let headers = variants()
        .columns(1)
        .variant(
            "Conflicts left",
            framed(
                None,
                ConflictHeader::new("ch-open", "crates/tenon/src/ui/merge_view.rs")
                    .progress("1 of 3 conflicts resolved", ConflictProgress::Open)
                    .on_previous("Previous conflict", |_, _, _| {})
                    .on_next("Next conflict", |_, _, _| {})
                    .on_take_ours("Take ours", "Use the current branch's file", |_, _, _| {})
                    .on_take_theirs("Take theirs", "Use the incoming file", |_, _, _| {})
                    .on_mark_resolved(
                        "Mark as resolved",
                        false,
                        "Resolve every conflict first",
                        |_, _, _| {},
                    ),
                cx,
            ),
        )
        .variant(
            "All resolved",
            framed(
                None,
                ConflictHeader::new("ch-done", "crates/tenon/src/ui/merge_view.rs")
                    .progress("All 3 conflicts resolved", ConflictProgress::Done)
                    .on_take_ours("Take ours", "Use the current branch's file", |_, _, _| {})
                    .on_take_theirs("Take theirs", "Use the incoming file", |_, _, _| {})
                    .on_mark_resolved(
                        "Mark as resolved",
                        true,
                        "Stage the merged file",
                        |_, _, _| {},
                    ),
                cx,
            ),
        )
        .variant(
            "A binary file: whole-file choices only",
            framed(
                None,
                ConflictHeader::new("ch-binary", "assets/logo.png")
                    .on_take_ours("Take ours", "Use the current branch's file", |_, _, _| {})
                    .on_take_theirs("Take theirs", "Use the incoming file", |_, _, _| {}),
                cx,
            ),
        );
    v_flex()
        .w_full()
        .child(specimen(
            "ConflictBar",
            "Over each part of a conflict with markers: the part on a tint of its color, git's \
             label, the choices on the current part.",
            bars,
        ))
        .child(specimen(
            "ConflictHeader",
            "Over a conflicted file: progress (conflict color until done), previous and next, \
             whole-file choices and Mark as resolved.",
            headers,
        ))
        .into_any_element()
}

/// One merge cell: a one-number gutter and the text on `tint`.
fn merge_cell(
    id: (&'static str, usize),
    number: Option<usize>,
    text: &'static str,
    tint: MergeTint,
    dimmed: bool,
    metrics: CodeMetrics,
    colors: &MergeColors,
) -> AnyElement {
    let gutter_id = ElementId::from((SharedString::from(format!("{}-gutter", id.0)), id.1));
    let line = CodeLine::new(id, text)
        .dimmed(dimmed)
        .gutter(
            LineGutter::single(gutter_id, number)
                .digits(2)
                .metrics(metrics),
        )
        .metrics(metrics);
    match tint.background(colors) {
        Some(color) => line.background(color).into_any_element(),
        None => line.into_any_element(),
    }
}

fn merge(window: &mut Window, cx: &mut App) -> AnyElement {
    let metrics = CodeMetrics::new(window, cx);
    let colors = MergeColors::get(cx);
    struct Line {
        ours: Option<(usize, &'static str)>,
        result: Option<(usize, &'static str)>,
        theirs: Option<(usize, &'static str)>,
        tints: [MergeTint; 3],
        conflict: Option<usize>,
        first: bool,
    }
    let context = |n: usize, text: &'static str| Line {
        ours: Some((n, text)),
        result: Some((n, text)),
        theirs: Some((n, text)),
        tints: [MergeTint::None; 3],
        conflict: None,
        first: false,
    };
    let open = [MergeTint::Open, MergeTint::Open, MergeTint::Open];
    let lines = [
        context(1, "fn greet(name: &str) -> String {"),
        Line {
            ours: Some((2, "    format!(\"Hello, {name}!\")")),
            result: Some((2, "    format!(\"Hi, {name}\")")),
            theirs: Some((2, "    format!(\"Hello there, {name}.\")")),
            tints: open,
            conflict: Some(0),
            first: true,
        },
        Line {
            ours: None,
            result: None,
            theirs: Some((3, "        .trim().to_owned()")),
            tints: [MergeTint::Filler, MergeTint::Open, MergeTint::Open],
            conflict: Some(0),
            first: false,
        },
        context(3, "}"),
        context(4, ""),
        Line {
            ours: Some((5, "const LIMIT: usize = 40;")),
            result: Some((5, "const LIMIT: usize = 40;")),
            theirs: Some((6, "const LIMIT: usize = 64;")),
            tints: [MergeTint::OursTaken, MergeTint::Result, MergeTint::None],
            conflict: Some(1),
            first: true,
        },
    ];
    let rows = lines
        .iter()
        .enumerate()
        .fold(v_flex().w_full(), |rows, (ix, line)| {
            let [ours_tint, result_tint, theirs_tint] = line.tints;
            let resolved = result_tint == MergeTint::Result;
            let mut row = MergeRow::new(("merge-row", ix))
                .height(metrics.line_height)
                .current(line.conflict == Some(0) && line.first)
                .cell(
                    MergeSide::Ours,
                    merge_cell(
                        ("merge-ours", ix),
                        line.ours.map(|(n, _)| n),
                        line.ours.map_or("", |(_, text)| text),
                        ours_tint,
                        false,
                        metrics,
                        &colors,
                    ),
                )
                .cell(
                    MergeSide::Result,
                    merge_cell(
                        ("merge-result", ix),
                        line.result.map(|(n, _)| n),
                        line.result.map_or("", |(_, text)| text),
                        result_tint,
                        line.conflict.is_some() && !resolved,
                        metrics,
                        &colors,
                    ),
                )
                .cell(
                    MergeSide::Theirs,
                    merge_cell(
                        ("merge-theirs", ix),
                        line.theirs.map(|(n, _)| n),
                        line.theirs.map_or("", |(_, text)| text),
                        theirs_tint,
                        resolved,
                        metrics,
                        &colors,
                    ),
                );
            let open_first = line.first && !resolved;
            row = row
                .gutter(
                    MergeSide::Ours,
                    ours_tint,
                    open_first.then(|| {
                        HunkActions::new(("merge-ours-actions", ix), MergeSide::Ours)
                            .on_ignore("Leave ours out", |_, _, _| {})
                            .on_take("Take ours", |_, _, _| {})
                    }),
                )
                .gutter(
                    MergeSide::Theirs,
                    theirs_tint,
                    open_first.then(|| {
                        HunkActions::new(("merge-theirs-actions", ix), MergeSide::Theirs)
                            .on_take("Take theirs", |_, _, _| {})
                            .on_ignore("Leave theirs out", |_, _, _| {})
                    }),
                );
            if line.first {
                let actions = HunkActions::new(("merge-result-actions", ix), MergeSide::Result)
                    .on_edit("Edit the result", |_, _, _| {});
                let actions = if resolved {
                    actions.on_reset("Reset this conflict", |_, _, _| {})
                } else {
                    actions.on_both("Take both", |_, _, _| {})
                };
                row = row.result_actions(actions);
            }
            rows.child(row)
        });
    let editor = MergeColumns::new("merge-columns", "Current branch", "Result", "Incoming")
        .detail(MergeSide::Ours, "main")
        .detail(MergeSide::Theirs, "feature/greeting")
        .body(rows);
    let tints = MergeTint::ALL
        .iter()
        .fold(variants().columns(3), |grid, tint| {
            grid.variant(
                format!("{tint:?}"),
                div()
                    .w(rems(8.))
                    .h(rems(1.5))
                    .border_1()
                    .border_color(cx.theme().border)
                    .when_some(tint.background(&colors), |this, color| this.bg(color)),
            )
        });
    let actions = variants()
        .variant(
            "Beside ours",
            HunkActions::new("ha-ours", MergeSide::Ours)
                .on_ignore("Leave ours out", |_, _, _| {})
                .on_take("Take ours", |_, _, _| {}),
        )
        .variant(
            "Beside theirs",
            HunkActions::new("ha-theirs", MergeSide::Theirs)
                .on_take("Take theirs", |_, _, _| {})
                .on_ignore("Leave theirs out", |_, _, _| {}),
        )
        .variant(
            "On the result",
            HunkActions::new("ha-result", MergeSide::Result)
                .on_both("Take both", |_, _, _| {})
                .on_edit("Edit the result", |_, _, _| {})
                .on_reset("Reset this conflict", |_, _, _| {}),
        )
        .variant(
            "Ours taken: append theirs",
            HunkActions::new("ha-append", MergeSide::Theirs)
                .on_take("Append theirs", |_, _, _| {})
                .on_ignore("Leave theirs out", |_, _, _| {}),
        );
    v_flex()
        .w_full()
        .child(specimen(
            "MergeColumns and MergeRow",
            "Ours | result | theirs with their titles; an open conflict (the current one has a \
             line above), a resolved one with ours taken. The app keeps the virtual list and \
             the scrolling.",
            framed(None, div().h(rems(12.)).child(editor), cx),
        ))
        .child(specimen(
            "HunkActions",
            "Icon buttons with tooltips: take points at the result; ignore, both, edit, reset.",
            actions,
        ))
        .child(specimen("MergeTint", "The cell backgrounds.", tints))
        .into_any_element()
}

fn blame(window: &mut Window, cx: &mut App) -> AnyElement {
    let metrics = CodeMetrics::new(window, cx);
    let column = tokens::BLAME_COLUMN.to_pixels(window.rem_size());
    // (commit index, text); commit 3 is not committed yet.
    let file: [(usize, &'static str); 9] = [
        (0, "//! The one view for read-only source text."),
        (0, ""),
        (1, "use std::rc::Rc;"),
        (1, "use std::ops::Range;"),
        (2, ""),
        (2, "pub struct CodeView {"),
        (3, "    lines: Rc<[String]>,"),
        (2, "    widest: usize,"),
        (2, "}"),
    ];
    let commits: [(&'static str, &'static str, &'static str, i64); 4] = [
        ("4f2a9c1", "Ada Example", "2026-01-04", 1_000),
        ("b81e0d7", "Grace Sample", "2026-06-20", 5_000),
        (
            "e5c3d22",
            "A. Very Long Author Name From Somewhere",
            "2026-12-14",
            10_000,
        ),
        ("0000000", "", "", 10_000),
    ];
    let ids: Vec<usize> = file.iter().map(|(commit, _)| *commit).collect();
    let runs = blame_runs(&ids);
    let rows = file.iter().zip(runs).enumerate().fold(
        v_flex().w_full(),
        |rows, (ix, ((commit, text), run))| {
            let (hash, author, date, time) = commits[*commit];
            let cell = BlameCell::new(("blame-cell", ix)).first(run.first);
            let cell = if *commit == 3 {
                cell.uncommitted("Not committed yet")
            } else {
                cell.commit(hash, author, date)
                    .age(BlameAge::of(time, 1_000, 10_000))
                    .selected(*commit == 1)
                    .tooltip(format!("Commit subject\n{author}, {date}"))
                    .on_click(|_, _, _| {})
            };
            let line = CodeLine::new(("blame-line", ix), *text)
                .margin(column, cell)
                .gutter(LineGutter::single(("blame-gutter", ix), Some(ix + 1)).metrics(metrics))
                .metrics(metrics);
            let line = match blame_line_background(run, cx) {
                Some(color) => line.background(color),
                None => line,
            };
            rows.child(line)
        },
    );
    let ages = BlameAge::ALL
        .iter()
        .enumerate()
        .fold(variants(), |grid, (ix, age)| {
            grid.variant(
                format!("{age:?}"),
                div().w(rems(16.)).h(metrics.line_height).child(
                    BlameCell::new(("age", ix))
                        .commit("4f2a9c1", "Ada Example", "2026-01-04")
                        .age(*age),
                ),
            )
        });
    v_flex()
        .w_full()
        .child(specimen(
            "Blame",
            "The commit on a run's first line; runs shaded in turns; the age bar fades with \
             age; the selected commit's cells on the selection tint; an uncommitted run is not \
             clickable.",
            framed(None, rows, cx),
        ))
        .child(specimen(
            "Ages",
            "Four steps from the file's newest commit to its oldest.",
            ages,
        ))
        .into_any_element()
}

fn notices(_: &mut Window, cx: &mut App) -> AnyElement {
    let full = variants()
        .columns(2)
        .variant(
            "Binary file",
            framed(
                None,
                div().h(rems(14.)).child(
                    BinaryFilePlaceholder::new("binary-full", "Binary file")
                        .description("Its contents cannot be shown as text.")
                        .sizes("12 KB \u{2192} 14 KB"),
                ),
                cx,
            ),
        )
        .variant(
            "Too large, with Show anyway",
            framed(
                None,
                div().h(rems(14.)).child(
                    LargeFileNotice::new("large-full", "This diff is too large to show")
                        .description("Showing it may slow the window down.")
                        .size("24 MB")
                        .action(ActionButton::new("large-show", "Show anyway").small()),
                ),
                cx,
            ),
        );
    let inline = v_flex()
        .w_full()
        .child(
            FileHeader::new("inline-binary-header", "assets/tenon.icns")
                .status(FileStatus::Modified),
        )
        .child(
            BinaryFilePlaceholder::new("binary-inline", "Binary file")
                .description("Not shown as text.")
                .sizes("12 KB \u{2192} 14 KB")
                .inline(true),
        )
        .child(
            FileHeader::new("inline-large-header", "data/fixtures.json").status(FileStatus::Added),
        )
        .child(
            LargeFileNotice::new("large-inline", "Too large to show")
                .size("24 MB")
                .action(ActionButton::ghost("large-inline-show", "Show anyway").xsmall())
                .inline(true),
        );
    v_flex()
        .w_full()
        .child(specimen(
            "In place of the diff",
            "A pane's whole diff: an empty state with the file icon or a warning.",
            full,
        ))
        .child(specimen(
            "Inline",
            "One row under the file's header in a diff of several files.",
            framed(None, inline, cx),
        ))
        .into_any_element()
}

fn frames(window: &mut Window, cx: &mut App) -> AnyElement {
    let metrics = CodeMetrics::new(window, cx);
    let body = |prefix: &'static str| {
        ["# Tenon", "", "A desktop git client.", "Live everywhere."]
            .into_iter()
            .enumerate()
            .fold(v_flex().w_full(), |column, (ix, text)| {
                column.child(
                    CodeLine::new((prefix, ix), text)
                        .gutter(
                            LineGutter::single(
                                ElementId::from((SharedString::from(format!("{prefix}-g")), ix)),
                                Some(ix + 1),
                            )
                            .metrics(metrics),
                        )
                        .metrics(metrics),
                )
            })
    };
    let switch = Segmented::new(
        "frame-switch",
        [
            Segment::new("Changes"),
            Segment::new("Preview"),
            Segment::new("Before and after"),
        ],
    )
    .small()
    .selected(0)
    .on_change(|_, _, _| {});
    let muted = cx.theme().muted_foreground;
    let band_line = |label: &'static str, value: &'static str| {
        h_flex()
            .gap_2()
            .child(div().text_color(muted).child(label))
            .child(value)
    };
    let switched = CodeFrame::new("frame-switched")
        .bar(switch)
        .body(body("frame-a"));
    let banded = CodeFrame::new("frame-banded")
        .band(band_line("Mode", "100644 \u{2192} 100755"))
        .band(band_line("Stored in", "Git LFS"))
        .body(body("frame-b"));
    let pictures = CodeFrame::new("frame-pictures")
        .pictures(
            div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .text_color(muted)
                .child("The pictures go here"),
        )
        .body(body("frame-c"));
    let before_after = CodeFrame::new("frame-before-after").body(
        BeforeAfter::new("before-after")
            .column("Before", div().px_6().py_2().child("A desktop git client."))
            .column(
                "After",
                div()
                    .px_6()
                    .py_2()
                    .child("A desktop git client that live-refreshes."),
            ),
    );
    v_flex()
        .w_full()
        .child(specimen(
            "CodeFrame",
            "The frame of a diff with a preview: the switch bar, facts bands, a pictures band, \
             the body. Bordered as a dialog's content.",
            variants()
                .columns(2)
                .variant(
                    "Switch bar",
                    div().h(rems(10.)).w_full().child(switched.bordered(true)),
                )
                .variant(
                    "Facts bands",
                    div().h(rems(12.)).w_full().child(banded.bordered(true)),
                ),
        ))
        .child(specimen(
            "Pictures and before/after",
            "A fixed band of pictures over the text; two versions side by side, each with its \
             label.",
            variants()
                .columns(2)
                .variant(
                    "Pictures band",
                    div().h(rems(26.)).w_full().child(pictures.bordered(true)),
                )
                .variant(
                    "Before and after",
                    div()
                        .h(rems(10.))
                        .w_full()
                        .child(before_after.bordered(true)),
                ),
        ))
        .into_any_element()
}

/// One hunk of the composed diff: git's header and its lines as git writes them.
struct Hunk {
    header: &'static str,
    lines: &'static [&'static str],
    /// The changed lines picked for staging, by index into `lines`.
    picked: &'static [usize],
    /// The last line has no newline at the end of the file.
    no_newline: bool,
}

const VIEW_HUNKS: [Hunk; 2] = [
    Hunk {
        header: "@@ -12,7 +12,8 @@ pub(super) fn diff(state: &Entity<DiffState>, cx: &App) -> Diff {",
        lines: &[
            "     let preferences = diff_settings::get(cx);",
            "-    let toggle_state = state.clone();",
            "+    let toggle = state.clone();",
            "+    let wrap = preferences.wrap_lines;",
            "     Diff::new(state)",
            "         .change_indicator(diff_settings::change_indicator(cx))",
            "-        .soft_wrap(preferences.wrap_lines)",
            "+        .soft_wrap(wrap)",
            "         .header_visible(false)",
        ],
        picked: &[2, 3],
        no_newline: false,
    },
    Hunk {
        header: "@@ -230,6 +231,6 @@ fn divider(color: Hsla) -> impl IntoElement {",
        lines: &[
            " /// The thin line between groups of toolbar buttons.",
            " fn divider(color: Hsla) -> impl IntoElement {",
            "-    div().flex_none().w_px().h_4().mx_1().bg(color)",
            "+    div().flex_none().w_px().h_4().mx_2().bg(color)",
            " }",
        ],
        picked: &[],
        no_newline: false,
    },
];

const README_HUNKS: [Hunk; 1] = [Hunk {
    header: "@@ -1,3 +1,4 @@",
    lines: &[
        " # tenon-kit",
        " ",
        "-Tenon's UI kit.",
        "+Tenon's UI kit on top of gpui-kit:",
        "+the icons, the theme and the components.",
    ],
    picked: &[],
    no_newline: true,
}];

/// The rows of one file's hunks: hunk headers, then each line with its gutter, tint and
/// changed words; a removed line followed by as many added lines pairs up for words.
fn hunk_rows(
    file: &'static str,
    hunks: &[Hunk],
    staged: bool,
    cursor: bool,
    width: usize,
    metrics: CodeMetrics,
) -> Vec<AnyElement> {
    let mut rows = Vec::new();
    for (hunk_ix, hunk) in hunks.iter().enumerate() {
        let Some(range) = HunkRange::parse(hunk.header) else {
            continue;
        };
        let id = |part: &str, ix: usize| {
            ElementId::from((SharedString::from(format!("{file}-{part}-{hunk_ix}")), ix))
        };
        let header = HunkHeader::new(id("hunk", 0), hunk.header)
            .selected(hunk_ix == 0 && cursor)
            .actions_on_hover(hunk_ix > 0);
        rows.push(
            if staged {
                header.on_unstage("Unstage hunk", |_, _, _| {})
            } else {
                header
                    .on_stage("Stage hunk", |_, _, _| {})
                    .on_discard("Discard hunk", |_, _, _| {})
            }
            .into_any_element(),
        );
        // Word ranges for removed/added pairs.
        let mut words: Vec<Option<std::ops::Range<usize>>> = vec![None; hunk.lines.len()];
        let mut ix = 0;
        while ix < hunk.lines.len() {
            let removed = hunk.lines[ix..]
                .iter()
                .take_while(|line| line.starts_with('-'))
                .count();
            let added = hunk.lines[ix + removed..]
                .iter()
                .take_while(|line| line.starts_with('+'))
                .count();
            if removed > 0 && removed == added {
                for pair in 0..removed {
                    let (old, new) = changed_span(
                        &hunk.lines[ix + pair][1..],
                        &hunk.lines[ix + removed + pair][1..],
                    );
                    words[ix + pair] = Some(old);
                    words[ix + removed + pair] = Some(new);
                }
            }
            ix += (removed + added).max(1);
        }
        let (mut old, mut new) = (range.old_start, range.new_start);
        for (line_ix, line) in hunk.lines.iter().enumerate() {
            let tint = LineTint::from_patch(line);
            let (old_number, new_number) = match tint {
                LineTint::Added => {
                    new += 1;
                    (None, Some(new - 1))
                }
                LineTint::Removed => {
                    old += 1;
                    (Some(old - 1), None)
                }
                _ => {
                    old += 1;
                    new += 1;
                    (Some(old - 1), Some(new - 1))
                }
            };
            let changed = tint != LineTint::Context;
            let picked = hunk.picked.contains(&line_ix);
            let mut gutter = LineGutter::new(id("gutter", line_ix), old_number, new_number)
                .digits(width)
                .tint(tint)
                .metrics(metrics);
            if !staged {
                gutter = gutter
                    .selection(changed, picked, format!("Line {}", line_ix + 1))
                    .on_change(|_, _, _| {});
            }
            let mut code = CodeLine::new(id("line", line_ix), line[1..].to_owned())
                .tint(tint)
                .selected(picked)
                .gutter(gutter)
                .metrics(metrics);
            if let Some(range) = words[line_ix].clone().filter(|range| !range.is_empty()) {
                code = code.words(vec![range]);
            }
            if hunk.no_newline && line_ix + 1 == hunk.lines.len() {
                code = code.trailing(NoNewlineMarker::new("No newline at end of file"));
            }
            rows.push(code.into_any_element());
        }
        if hunk_ix + 1 < hunks.len() {
            rows.push(
                FoldRow::new(id("fold", 0), "Show 211 unchanged lines")
                    .on_expand(|_, _, _| {})
                    .on_expand_up("Show 20 lines above", |_, _, _| {})
                    .on_expand_down("Show 20 lines below", |_, _, _| {})
                    .into_any_element(),
            );
        }
    }
    rows
}

/// The digits of the largest line number in `hunks`, so one diff's files share a gutter.
fn hunks_digits(hunks: &[Hunk]) -> usize {
    let largest = hunks
        .iter()
        .filter_map(|hunk| HunkRange::parse(hunk.header))
        .map(|range| (range.old_start + range.old_len).max(range.new_start + range.new_len))
        .max()
        .unwrap_or(1);
    digits(largest)
}

fn diff(window: &mut Window, cx: &mut App) -> AnyElement {
    let metrics = CodeMetrics::new(window, cx);
    let width = hunks_digits(&VIEW_HUNKS).max(hunks_digits(&README_HUNKS));
    let unstaged = v_flex()
        .w_full()
        .child(
            FileHeader::new("diff-file-view", "crates/tenon/src/ui/diff_view.rs")
                .status(FileStatus::Modified)
                .stats(4, 3)
                .on_toggle(|_, _, _| {})
                .action_group(
                    h_flex()
                        .child(IconButton::new(
                            "diff-stage-lines",
                            Ph::Plus,
                            "Stage selected lines",
                        ))
                        .child(IconButton::new(
                            "diff-discard-lines",
                            Ph::ArrowCounterClockwise,
                            "Discard selected lines",
                        )),
                )
                .action_group(
                    h_flex()
                        .child(IconButton::new(
                            "diff-previous",
                            Ph::ArrowUp,
                            "Previous change",
                        ))
                        .child(IconButton::new("diff-next", Ph::ArrowDown, "Next change")),
                ),
        )
        .children(hunk_rows("view", &VIEW_HUNKS, false, true, width, metrics))
        .child(
            FileHeader::new("diff-file-readme", "crates/tenon-kit/README.md")
                .old_path("crates/tenon-kit/NOTES.md")
                .status(FileStatus::Renamed)
                .stats(2, 1)
                .on_toggle(|_, _, _| {}),
        )
        .children(hunk_rows(
            "readme",
            &README_HUNKS,
            false,
            false,
            width,
            metrics,
        ))
        .child(
            FileHeader::new("diff-file-icon", "crates/tenon/assets/tenon.ico")
                .status(FileStatus::Modified)
                .note("Binary")
                .collapsed(false)
                .on_toggle(|_, _, _| {}),
        )
        .child(
            BinaryFilePlaceholder::new("diff-icon-binary", "Binary file")
                .sizes("42 KB \u{2192} 44 KB")
                .inline(true),
        );
    let staged = v_flex()
        .w_full()
        .child(
            FileHeader::new("staged-file-view", "crates/tenon/src/ui/diff_view.rs")
                .status(FileStatus::Modified)
                .stats(1, 1)
                .note("Staged")
                .on_toggle(|_, _, _| {}),
        )
        .children(hunk_rows(
            "staged",
            &VIEW_HUNKS[1..],
            true,
            false,
            width,
            metrics,
        ));
    v_flex()
        .w_full()
        .child(specimen(
            "Unstaged changes",
            "Built from the kit alone with plain rows: file headers (one renamed, one binary), \
             hunk headers with Stage and Discard (the first holds the cursor, the second shows \
             them on hover), lines with checkboxes (two picked for staging), changed words, a \
             fold and a missing final newline.",
            framed(None, unstaged, cx),
        ))
        .child(specimen(
            "Staged changes",
            "The same pieces for the index: Unstage instead of Stage and Discard, no line \
             checkboxes.",
            framed(None, staged, cx),
        ))
        .into_any_element()
}

fn nav_buttons() -> (IconButton, IconButton) {
    (
        IconButton::new("previous", Ph::ArrowUp, "Previous change").small(),
        IconButton::new("next", Ph::ArrowDown, "Next change").small(),
    )
}

fn change_nav(_: &mut Window, _: &mut App) -> AnyElement {
    let nav = |id: &'static str, position: Option<(&'static str, &'static str)>| {
        let (previous, next) = nav_buttons();
        let nav = ChangeNav::new(id, previous, next);
        match position {
            Some((text, label)) => nav.position(text, label),
            None => nav,
        }
    };
    specimen(
        "Change navigation",
        "Arrows with the position between them; a diff without changes disables the arrows. The position keeps its width so the arrows stay put.",
        variants()
            .variant("First of five", nav("nav-first", Some(("1 / 5", "Change 1 of 5"))))
            .variant("Twelve of twelve", nav("nav-last", Some(("12 / 12", "Change 12 of 12"))))
            .variant("No changes", nav("nav-none", None)),
    )
    .into_any_element()
}

fn stage_groups(_: &mut Window, _: &mut App) -> AnyElement {
    let group = |id: &'static str, label: &'static str| StageGroup::new(id, label);
    specimen(
        "Stage buttons",
        "Named for what they act on: the file, or the selected lines (the group is then framed). Compact keeps the icons and a count; Discard is for unstaged changes only.",
        variants()
            .variant(
                "Unstaged, no selection",
                group("g1", "Stage file").discard("Discard…", |_, _, _| {}),
            )
            .variant(
                "Unstaged, 3 lines selected",
                group("g2", "Stage 3 lines")
                    .selection(3)
                    .discard("Discard…", |_, _, _| {}),
            )
            .variant(
                "Staged",
                group("g3", "Unstage file").icon(Ph::Minus),
            )
            .variant(
                "Staged, 1 line selected",
                group("g4", "Unstage 1 line").icon(Ph::Minus).selection(1),
            )
            .variant(
                "Compact",
                group("g5", "Stage file")
                    .compact(true)
                    .discard("Discard…", |_, _, _| {}),
            )
            .variant(
                "Compact, 12 lines selected",
                group("g6", "Stage 12 lines")
                    .compact(true)
                    .selection(12)
                    .discard("Discard…", |_, _, _| {}),
            ),
    )
    .into_any_element()
}

fn diff_options(_: &mut Window, _: &mut App) -> AnyElement {
    let panel = |entire: bool, layout: bool| {
        let mut panel = OptionsPanel::new("Diff options")
            .note("Applies to every diff")
            .child(
                SwitchRow::new("opt-ws", "Ignore whitespace")
                    .icon(Ph::Paragraph)
                    .description("Hide changes that only touch spaces and tabs")
                    .small(),
            )
            .child(
                SwitchRow::new("opt-entire", "Show entire file")
                    .icon(Ph::FileText)
                    .description("Not only the changes and their context")
                    .checked(entire)
                    .small(),
            )
            .child(
                SwitchRow::new("opt-wrap", "Wrap lines")
                    .icon(Ph::ArrowUDownLeft)
                    .description("Long lines continue on the next row")
                    .checked(true)
                    .small(),
            )
            .child(
                OptionRow::new("Context lines")
                    .icon(Ph::ArrowsOutLineVertical)
                    .description(if entire {
                        "Not used while the entire file is shown"
                    } else {
                        "Unchanged lines around each change"
                    })
                    .disabled(entire)
                    .control(
                        Stepper::new("opt-ctx", 3, "Fewer context lines", "More context lines")
                            .range(0, 50)
                            .disabled(entire),
                    ),
            );
        if layout {
            panel = panel.child(
                OptionRow::new("Layout").control(
                    Segmented::new(
                        format!("opt-layout-{entire}"),
                        [
                            Segment::new("Unified").icon(Ph::Rows).icon_only(),
                            Segment::new("Side by side").icon(Ph::Columns).icon_only(),
                        ],
                    )
                    .small()
                    .selected(0),
                ),
            );
        }
        panel.footer(
            "Saved with your preferences",
            tenon_kit::controls::Link::new(format!("opt-reset-{entire}-{layout}"), "Reset"),
        )
    };
    let layout = |id: &'static str, labels: bool| {
        Segmented::new(
            id,
            [
                Segment::new("Unified").icon(Ph::Rows),
                Segment::new("Side by side").icon(Ph::Columns),
            ],
        )
        .small()
        .labels(labels)
        .selected(1)
    };
    specimen(
        "Diff options panel",
        "The body of the Options popover: switches with hints, a context stepper that is disabled while the entire file shows, and the layout switch when the pane is too narrow for it in the toolbar. Below: the layout switch with and without labels.",
        v_flex()
            .gap_4()
            .child(
                variants()
                    .variant("Context lines", panel(false, false))
                    .variant("Entire file", panel(true, false))
                    .variant("Narrow pane (with layout)", panel(false, true)),
            )
            .child(
                variants()
                    .variant("Labelled", layout("layout-labels", true))
                    .variant("Icons only", layout("layout-icons", false)),
            ),
    )
    .into_any_element()
}
