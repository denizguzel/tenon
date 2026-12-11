//! The conflict editor: the current branch's version on the left, the result in the
//! middle and the incoming version on the right, lined up row by row and scrolled
//! together, like JetBrains' merge tool. Each conflict has `»` / `«` beside it to take a
//! side into the result (the second one taken goes after the first) and `×` to leave a
//! side out; the result can be reset or edited by hand. The rows are virtualized, so long
//! files stay fast.

use std::rc::Rc;

use gpui_kit::component::{
    ActiveTheme as _, Sizable as _, StyledExt as _, WindowExt as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    input::{Textarea, TextareaState},
    scroll::Scrollbar,
    v_flex,
};
use gpui_kit::{
    App, AppContext as _, Context, ElementId, Entity, Hsla, InteractiveElement as _, IntoElement,
    ParentElement as _, Pixels, Render, ScrollStrategy, SharedString, Styled as _, StyledText,
    UniformListScrollHandle, Window, div, prelude::FluentBuilder as _, uniform_list,
};

use super::code_view::{LineStyles, syntax_styles};
use super::icons::Ph;
use super::theme::TenonColors;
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

/// Sizes shared by every row.
#[derive(Clone, Copy)]
struct Metrics {
    row: Pixels,
    font: Pixels,
    number: Pixels,
    gutter: Pixels,
}

/// The colors of a row's cells.
#[derive(Clone, Copy)]
struct Tints {
    open: Hsla,
    taken: Hsla,
    result: Hsla,
    filler: Hsla,
    current: Hsla,
}

impl Render for MergeView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let colors = TenonColors::get(cx);
        let rem = window.rem_size();
        let font = rem * (f32::from(theme.mono_font_size) / 16.);
        let lines = self.texts.ours.len().max(self.texts.theirs.len()).max(1);
        let metrics = Metrics {
            row: font * 1.6,
            font,
            number: font * 0.7 * lines.to_string().len() as f32 + rem * 0.75,
            gutter: rem * 3.25,
        };
        let tints = Tints {
            open: colors.conflict.opacity(0.16),
            taken: colors.added.opacity(0.10),
            result: colors.added.opacity(0.16),
            filler: theme.muted.opacity(0.35),
            current: colors.conflict.opacity(0.6),
        };
        let mono = theme.mono_font_family.clone();
        let border = theme.border;
        let muted = theme.muted_foreground;

        let title = |label: SharedString, detail: Option<String>| {
            h_flex()
                .flex_1()
                .min_w_0()
                .gap_1p5()
                .px_2()
                .text_xs()
                .child(div().font_semibold().child(label))
                .children(
                    detail
                        .filter(|detail| !detail.is_empty())
                        .map(|detail| div().truncate().text_color(muted).child(detail)),
                )
        };
        let header = h_flex()
            .flex_none()
            .h_7()
            .border_b_1()
            .border_color(border)
            .child(title(
                fl!("merge-ours").into(),
                Some(self.merge.ours_label.clone()),
            ))
            .child(
                div()
                    .w(metrics.gutter)
                    .h_full()
                    .flex_none()
                    .border_x_1()
                    .border_color(border),
            )
            .child(title(fl!("merge-result").into(), None))
            .child(
                div()
                    .w(metrics.gutter)
                    .h_full()
                    .flex_none()
                    .border_x_1()
                    .border_color(border),
            )
            .child(title(
                fl!("merge-theirs").into(),
                Some(self.merge.theirs_label.clone()),
            ));

        let rows = Rc::clone(&self.rows);
        let list = uniform_list(
            "merge-rows",
            rows.len(),
            cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                range
                    .filter_map(|ix| {
                        let row = *rows.get(ix)?;
                        Some(this.render_row(ix, row, metrics, tints, mono.clone(), cx))
                    })
                    .collect()
            }),
        )
        .track_scroll(&self.scroll)
        .size_full();

        v_flex()
            .size_full()
            .min_h_0()
            .bg(theme.background)
            .child(header)
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(list)
                    .child(Scrollbar::new(&self.scroll)),
            )
    }
}

impl MergeView {
    fn render_row(
        &self,
        ix: usize,
        row: Row,
        metrics: Metrics,
        tints: Tints,
        mono: SharedString,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let muted = cx.theme().muted_foreground;
        let border = cx.theme().border;
        let pick = row
            .conflict
            .and_then(|(conflict, _)| self.picks.get(conflict).cloned());
        let first = row.conflict.is_some_and(|(_, first)| first);
        let conflict = row.conflict.map(|(conflict, _)| conflict);
        let side_tint = |side: Side, present: bool| -> Option<Hsla> {
            let pick = pick.as_ref()?;
            if !present {
                return Some(tints.filler);
            }
            if pick.applied.contains(&side) {
                Some(tints.taken)
            } else if pick.open(side) {
                Some(tints.open)
            } else {
                None
            }
        };
        let result_tint = pick.as_ref().map(|pick| {
            if pick.resolved() {
                if row.result.is_some() {
                    tints.result
                } else {
                    tints.filler
                }
            } else {
                tints.open
            }
        });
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

        let cell = |line: Option<(usize, (SharedString, Option<&LineStyles>))>,
                    tint: Option<Hsla>,
                    dimmed: bool| {
            let (number, text) = match line {
                Some((number, (text, styles))) => {
                    let text = match styles.filter(|styles| !styles.is_empty() && !dimmed) {
                        Some(styles) => StyledText::new(text).with_highlights(styles.clone()),
                        None => StyledText::new(text),
                    };
                    (Some((number + 1).to_string()), Some(text))
                }
                None => (None, None),
            };
            h_flex()
                .flex_1()
                .min_w_0()
                .h_full()
                .overflow_hidden()
                .when_some(tint, |this, tint| this.bg(tint))
                .child(
                    div()
                        .flex_none()
                        .w(metrics.number)
                        .pr(metrics.font * 0.6)
                        .text_right()
                        .text_color(muted)
                        .children(number),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .when(dimmed, |this| this.text_color(muted))
                        .children(text),
                )
        };

        let left_tint = side_tint(Side::Ours, row.ours.is_some());
        let right_tint = side_tint(Side::Theirs, row.theirs.is_some());
        let current = conflict == Some(self.current) && first;

        let gutter = |side: Side, cx: &mut Context<Self>| {
            let tint = match side {
                Side::Ours => left_tint,
                Side::Theirs => right_tint,
            };
            let mut gutter = h_flex()
                .flex_none()
                .w(metrics.gutter)
                .h_full()
                .justify_center()
                .gap_0p5()
                .border_x_1()
                .border_color(border)
                .when_some(tint.filter(|_| pick.is_some()), |this, tint| this.bg(tint));
            if let (Some(ix), Some(pick), true) = (conflict, &pick, first)
                && pick.open(side)
            {
                let other = match side {
                    Side::Ours => Side::Theirs,
                    Side::Theirs => Side::Ours,
                };
                let append = pick.applied.contains(&other);
                let (icon, tooltip) = match (side, append) {
                    (Side::Ours, false) => (Ph::CaretDoubleRight, fl!("merge-take-ours")),
                    (Side::Ours, true) => (Ph::CaretDoubleRight, fl!("merge-append-ours")),
                    (Side::Theirs, false) => (Ph::CaretDoubleLeft, fl!("merge-take-theirs")),
                    (Side::Theirs, true) => (Ph::CaretDoubleLeft, fl!("merge-append-theirs")),
                };
                let id = match side {
                    Side::Ours => "merge-ours",
                    Side::Theirs => "merge-theirs",
                };
                let take = Button::new((id, ix))
                    .icon(icon)
                    .ghost()
                    .xsmall()
                    .accessibility_label(tooltip.clone())
                    .tooltip(tooltip)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.change(ix, cx, |pick| pick.apply(side));
                    }));
                let ignore = Button::new(ElementId::Name(format!("{id}-ignore-{ix}").into()))
                    .icon(Ph::X)
                    .ghost()
                    .xsmall()
                    .accessibility_label(fl!("merge-ignore"))
                    .tooltip(fl!("merge-ignore"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.change(ix, cx, |pick| pick.ignore(side));
                    }));
                gutter = match side {
                    Side::Ours => gutter.child(ignore).child(take),
                    Side::Theirs => gutter.child(take).child(ignore),
                };
            }
            gutter
        };

        let center_actions = (conflict.zip(pick.as_ref()))
            .filter(|_| first)
            .map(|(ix, pick)| {
                h_flex()
                    .absolute()
                    .top_0()
                    .right_1()
                    .h_full()
                    .gap_0p5()
                    .child(
                        Button::new(("merge-edit", ix))
                            .icon(Ph::PencilSimple)
                            .ghost()
                            .xsmall()
                            .accessibility_label(fl!("merge-edit"))
                            .tooltip(fl!("merge-edit"))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.edit(ix, window, cx);
                            })),
                    )
                    .when(*pick != Pick::default(), |this| {
                        this.child(
                            Button::new(("merge-reset", ix))
                                .icon(Ph::ArrowCounterClockwise)
                                .ghost()
                                .xsmall()
                                .accessibility_label(fl!("merge-reset"))
                                .tooltip(fl!("merge-reset"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.change(ix, cx, |pick| *pick = Pick::default());
                                })),
                        )
                    })
            });

        let left_dim = dim(Some(Side::Ours));
        let right_dim = dim(Some(Side::Theirs));
        let middle_dim = dim(None);
        h_flex()
            .id(("merge-row", ix))
            .h(metrics.row)
            .w_full()
            .font_family(mono)
            .text_size(metrics.font)
            // The first row of the conflict the header arrows are on gets a line above.
            .when(current, |this| {
                this.border_t_1().border_color(tints.current)
            })
            .child(cell(left, left_tint, left_dim))
            .child(gutter(Side::Ours, cx))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .child(cell(middle, result_tint, middle_dim))
                    .children(center_actions),
            )
            .child(gutter(Side::Theirs, cx))
            .child(cell(right, right_tint, right_dim))
            .into_any_element()
    }
}

/// Whether every conflict of `view` is resolved, so the result can be saved.
pub(super) fn ready(view: &Entity<MergeView>, cx: &App) -> bool {
    let view = view.read(cx);
    view.count() == 0 || view.merged().is_some()
}
