//! The conflict editor: the current branch's version on the left, the result in the
//! middle and the incoming version on the right, lined up row by row and scrolled
//! together, like JetBrains' merge tool. Each conflict has `»` / `«` beside it to take a
//! side into the result (the second one taken goes after the first) and `×` to leave a
//! side out; the result can be reset or edited by hand. The rows are virtualized, so long
//! files stay fast.

use std::rc::Rc;

use gpui_kit::component::{
    ActiveTheme as _, WindowExt as _,
    input::{Textarea, TextareaState},
};
use gpui_kit::{
    AnyElement, App, AppContext as _, Context, ElementId, Entity, IntoElement, ParentElement as _,
    Render, ScrollStrategy, SharedString, Styled as _, UniformListScrollHandle, Window, div,
};
use tenon_kit::code::{
    CodeLine, CodeMetrics, HunkActions, LineGutter, MergeColors, MergeColumns, MergeRow, MergeSide,
    MergeTint, digits,
};
use tenon_kit::table::VirtualList;

use super::code_view::{LineStyles, syntax_styles};
use super::icons::Ph;
use crate::i18n::fl;
use crate::merge::{Merge, Pick, ResultLine, Row, Side, Version};

/// The three versions' lines, tabs expanded, with their syntax colors once computed.
#[derive(Default)]
struct Texts {
    ours: Vec<SharedString>,
    base: Vec<SharedString>,
    theirs: Vec<SharedString>,
    styles: Option<[Vec<LineStyles>; 3]>,
}

impl Texts {
    fn new(merge: &Merge) -> Self {
        let lines = |version| {
            merge
                .lines(version)
                .into_iter()
                .map(|line| SharedString::from(line.replace('\t', "    ")))
                .collect()
        };
        Self {
            ours: lines(Version::Ours),
            base: lines(Version::Base),
            theirs: lines(Version::Theirs),
            styles: None,
        }
    }

    fn line(&self, version: Version, ix: usize) -> Option<(SharedString, Option<&LineStyles>)> {
        let (lines, slot) = match version {
            Version::Ours => (&self.ours, 0),
            Version::Base => (&self.base, 1),
            Version::Theirs => (&self.theirs, 2),
        };
        let styles = self.styles.as_ref().and_then(|styles| styles[slot].get(ix));
        Some((lines.get(ix)?.clone(), styles))
    }
}

pub(super) struct MergeView {
    path: String,
    merge: Rc<Merge>,
    picks: Vec<Pick>,
    rows: Rc<[Row]>,
    texts: Rc<Texts>,
    scroll: UniformListScrollHandle,
    /// The conflict the arrows in the header move from.
    current: usize,
}

impl MergeView {
    pub(super) fn new(path: String, merge: Merge, cx: &mut Context<Self>) -> Self {
        let picks = vec![Pick::default(); merge.conflict_count()];
        let mut view = Self {
            path,
            rows: merge.rows(&picks).into(),
            texts: Rc::new(Texts::new(&merge)),
            merge: Rc::new(merge),
            picks,
            scroll: UniformListScrollHandle::new(),
            current: 0,
        };
        view.color(cx);
        view
    }

    /// The file changed on disk: shows the new text, keeping the picks when the conflicts
    /// are the same.
    pub(super) fn replace(&mut self, merge: Merge, cx: &mut Context<Self>) {
        let same = merge.conflicts().eq(self.merge.conflicts());
        if !same {
            self.picks = vec![Pick::default(); merge.conflict_count()];
            self.current = 0;
        }
        self.texts = Rc::new(Texts::new(&merge));
        self.merge = Rc::new(merge);
        self.relayout(cx);
        self.color(cx);
    }

    /// Syntax colors for the three versions, computed in the background.
    fn color(&mut self, cx: &mut Context<Self>) {
        let theme = cx.theme().highlight_theme.clone();
        let merge = Rc::clone(&self.merge);
        let path = self.path.clone();
        let versions = [Version::Ours, Version::Base, Version::Theirs].map(|version| {
            merge
                .lines(version)
                .into_iter()
                .map(str::to_owned)
                .collect::<Vec<_>>()
        });
        let task = cx.background_spawn(async move {
            versions.map(|lines| syntax_styles(&path, &lines, &theme))
        });
        cx.spawn(async move |this, cx| {
            let styles = task.await;
            let _ = this.update(cx, |this, cx| {
                // Only for the text it was computed for.
                if Rc::ptr_eq(&this.merge, &merge) {
                    let mut texts = Texts::new(&merge);
                    texts.styles = Some(styles);
                    this.texts = Rc::new(texts);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(super) fn count(&self) -> usize {
        self.picks.len()
    }

    pub(super) fn resolved(&self) -> usize {
        self.picks.iter().filter(|pick| pick.resolved()).count()
    }

    /// The merged file, once every conflict is resolved.
    pub(super) fn merged(&self) -> Option<String> {
        self.merge.merged(&self.picks)
    }

    fn relayout(&mut self, cx: &mut Context<Self>) {
        self.rows = self.merge.rows(&self.picks).into();
        cx.notify();
    }

    fn change(&mut self, ix: usize, cx: &mut Context<Self>, change: impl FnOnce(&mut Pick)) {
        if let Some(pick) = self.picks.get_mut(ix) {
            change(pick);
            self.current = ix;
            self.relayout(cx);
        }
    }

    /// Moves to the next (`forward`) or previous unresolved conflict, or any conflict once
    /// all are resolved.
    pub(super) fn go(&mut self, forward: bool, cx: &mut Context<Self>) {
        let count = self.picks.len();
        if count == 0 {
            return;
        }
        let any_open = self.picks.iter().any(|pick| !pick.resolved());
        let mut ix = self.current;
        for _ in 0..count {
            ix = if forward {
                (ix + 1) % count
            } else {
                (ix + count - 1) % count
            };
            if !any_open || !self.picks[ix].resolved() {
                break;
            }
        }
        self.current = ix;
        if let Some(row) = self
            .rows
            .iter()
            .position(|row| row.conflict == Some((ix, true)))
        {
            self.scroll.scroll_to_item(row, ScrollStrategy::Center);
        }
        cx.notify();
    }

    /// Opens the result of conflict `ix` for editing by hand.
    fn edit(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pick) = self.picks.get(ix) else {
            return;
        };
        let initial = self.merge.result_text(ix, pick);
        let input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(6, 20)
                .default_value(initial)
        });
        let view = cx.entity().downgrade();
        let focus = std::cell::Cell::new(true);
        window.open_dialog(cx, move |dialog, window, cx| {
            if focus.replace(false) {
                gpui_kit::Focusable::focus_handle(&input, cx).focus(window, cx);
            }
            let save = input.clone();
            let view = view.clone();
            let mono = cx.theme().mono_font_family.clone();
            dialog
                .title(super::dialogs::heading_with(
                    Ph::PencilSimple,
                    fl!("merge-edit-title"),
                    Some(fl!("merge-edit-hint").into()),
                    cx,
                ))
                .w(super::theme::zoomed(720., cx))
                .child(div().font_family(mono).child(Textarea::new(&input)))
                .footer(super::dialogs::footer(fl!("merge-edit-ok"), true, false))
                .on_ok(move |_, _, cx| {
                    let text = save.read(cx).value().to_string();
                    let lines: Vec<String> = if text.is_empty() {
                        Vec::new()
                    } else {
                        text.split('\n')
                            .map(|line| line.trim_end_matches('\r').to_owned())
                            .collect()
                    };
                    let _ = view.update(cx, |view, cx| {
                        view.change(ix, cx, |pick| pick.custom = Some(lines));
                    });
                    true
                })
        });
    }
}

impl Render for MergeView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.entity();
        let rows = Rc::clone(&self.rows);
        let lines = self.texts.ours.len().max(self.texts.theirs.len()).max(1);
        let digits = digits(lines);
        // The code's line height as the kit's diff has it, in pixels: it follows the code font
        // size and the zoom.
        let row_height = CodeMetrics::new(window, cx).line_height;
        let list = VirtualList::new("merge-rows", rows.len(), move |range, window, cx| {
            let metrics = CodeMetrics::new(window, cx);
            let colors = MergeColors::get(cx);
            view.update(cx, |this, cx| {
                range
                    .filter_map(|ix| {
                        let row = *rows.get(ix)?;
                        Some(this.render_row(ix, row, digits, metrics, &colors, cx))
                    })
                    .collect()
            })
        })
        .row_height(row_height)
        .scroll(&self.scroll);
        MergeColumns::new(
            "merge-columns",
            fl!("merge-ours"),
            fl!("merge-result"),
            fl!("merge-theirs"),
        )
        .detail(MergeSide::Ours, self.merge.ours_label.clone())
        .detail(MergeSide::Theirs, self.merge.theirs_label.clone())
        .body(list)
    }
}

impl MergeView {
    fn render_row(
        &self,
        ix: usize,
        row: Row,
        digits: usize,
        metrics: CodeMetrics,
        colors: &MergeColors,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let pick = row
            .conflict
            .and_then(|(conflict, _)| self.picks.get(conflict).cloned());
        let first = row.conflict.is_some_and(|(_, first)| first);
        let conflict = row.conflict.map(|(conflict, _)| conflict);
        let side_tint = |side: Side, present: bool| -> MergeTint {
            let Some(pick) = pick.as_ref() else {
                return MergeTint::None;
            };
            if !present {
                return MergeTint::Filler;
            }
            if pick.applied.contains(&side) {
                match side {
                    Side::Ours => MergeTint::OursTaken,
                    Side::Theirs => MergeTint::TheirsTaken,
                }
            } else if pick.open(side) {
                MergeTint::Open
            } else {
                MergeTint::None
            }
        };
        let result_tint = match pick.as_ref() {
            None => MergeTint::None,
            Some(pick) if pick.resolved() => {
                if row.result.is_some() {
                    MergeTint::Result
                } else {
                    MergeTint::Filler
                }
            }
            Some(_) => MergeTint::Open,
        };
        // An ignored side or an unresolved result (the base) reads as set aside.
        let dim = |side: Option<Side>| -> bool {
            match (&pick, side) {
                (Some(pick), Some(side)) => {
                    !pick.applied.contains(&side) && !pick.open(side) && pick.custom.is_none()
                }
                (Some(pick), None) => !pick.resolved(),
                _ => false,
            }
        };

        let left = row.ours.and_then(|line| {
            self.texts
                .line(Version::Ours, line)
                .map(|text| (line, text))
        });
        let right = row.theirs.and_then(|line| {
            self.texts
                .line(Version::Theirs, line)
                .map(|text| (line, text))
        });
        let middle = row.result.and_then(|(source, number)| {
            let text = match source {
                ResultLine::Version(version, line) => self.texts.line(version, line),
                ResultLine::Custom { conflict, line } => self
                    .picks
                    .get(conflict)
                    .and_then(|pick| pick.custom.as_ref())
                    .and_then(|custom| custom.get(line))
                    .map(|text| (SharedString::from(text.replace('\t', "    ")), None)),
            }?;
            Some((number, text))
        });

        // A column's cell: the line with its number, or just the tint where it has none.
        let cell = |column: &'static str,
                    line: Option<(usize, (SharedString, Option<&LineStyles>))>,
                    tint: MergeTint,
                    dimmed: bool| {
            let id: ElementId = (SharedString::from(column), ix).into();
            let background = tint.background(colors);
            let mut cell = match line {
                Some((number, (text, styles))) => CodeLine::new(id.clone(), text)
                    .syntax(styles.cloned().unwrap_or_default())
                    .dimmed(dimmed)
                    .gutter(
                        LineGutter::single((id, "number"), Some(number + 1))
                            .digits(digits)
                            .metrics(metrics),
                    ),
                None => CodeLine::new(id, ""),
            };
            if let Some(background) = background {
                cell = cell.background(background);
            }
            cell.metrics(metrics)
        };

        let left_tint = side_tint(Side::Ours, row.ours.is_some());
        let right_tint = side_tint(Side::Theirs, row.theirs.is_some());
        let current = conflict == Some(self.current) && first;
        let view = cx.entity();

        // The buttons beside the conflict's first row: take this side or leave it out.
        let side_actions = |side: Side| -> Option<HunkActions> {
            let (ix, pick) = conflict.zip(pick.as_ref())?;
            if !first || !pick.open(side) {
                return None;
            }
            let other = match side {
                Side::Ours => Side::Theirs,
                Side::Theirs => Side::Ours,
            };
            let append = pick.applied.contains(&other);
            let (name, merge_side, take) = match (side, append) {
                (Side::Ours, false) => ("merge-ours", MergeSide::Ours, fl!("merge-take-ours")),
                (Side::Ours, true) => ("merge-ours", MergeSide::Ours, fl!("merge-append-ours")),
                (Side::Theirs, false) => {
                    ("merge-theirs", MergeSide::Theirs, fl!("merge-take-theirs"))
                }
                (Side::Theirs, true) => (
                    "merge-theirs",
                    MergeSide::Theirs,
                    fl!("merge-append-theirs"),
                ),
            };
            let (take_view, ignore_view) = (view.clone(), view.clone());
            Some(
                HunkActions::new((name, ix), merge_side)
                    .on_take(take, move |_, _, cx| {
                        take_view.update(cx, |this, cx| {
                            this.change(ix, cx, |pick| pick.apply(side));
                        });
                    })
                    .on_ignore(fl!("merge-ignore"), move |_, _, cx| {
                        ignore_view.update(cx, |this, cx| {
                            this.change(ix, cx, |pick| pick.ignore(side));
                        });
                    }),
            )
        };

        // Edit by hand and reset, at the result's right end.
        let result_actions =
            conflict
                .zip(pick.as_ref())
                .filter(|_| first)
                .map(|(ix, pick)| {
                    let (edit_view, reset_view) = (view.clone(), view.clone());
                    let actions = HunkActions::new(("merge-result", ix), MergeSide::Result)
                        .on_edit(fl!("merge-edit"), move |_, window, cx| {
                            edit_view.update(cx, |this, cx| this.edit(ix, window, cx));
                        });
                    if *pick == Pick::default() {
                        actions
                    } else {
                        actions.on_reset(fl!("merge-reset"), move |_, _, cx| {
                            reset_view.update(cx, |this, cx| {
                                this.change(ix, cx, |pick| *pick = Pick::default());
                            });
                        })
                    }
                });

        let mut merge_row = MergeRow::new(("merge-row", ix))
            .height(metrics.line_height)
            .current(current)
            .cell(
                MergeSide::Ours,
                cell("merge-ours-line", left, left_tint, dim(Some(Side::Ours))),
            )
            .cell(
                MergeSide::Result,
                cell("merge-result-line", middle, result_tint, dim(None)),
            )
            .cell(
                MergeSide::Theirs,
                cell(
                    "merge-theirs-line",
                    right,
                    right_tint,
                    dim(Some(Side::Theirs)),
                ),
            )
            .gutter(MergeSide::Ours, left_tint, side_actions(Side::Ours))
            .gutter(MergeSide::Theirs, right_tint, side_actions(Side::Theirs));
        if let Some(actions) = result_actions {
            merge_row = merge_row.result_actions(actions);
        }
        merge_row.into_any_element()
    }
}

/// Whether every conflict of `view` is resolved, so the result can be saved.
pub(super) fn ready(view: &Entity<MergeView>, cx: &App) -> bool {
    let view = view.read(cx);
    view.count() == 0 || view.merged().is_some()
}
