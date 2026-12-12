//! Repository > Measure performance: runs [`crate::perf::measure`] in the background and
//! shows the timings, the repository's sizes and what could make it faster, with a click
//! to apply a suggestion and a button that copies everything as text.

use std::collections::HashSet;

use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _, StyledExt as _, Theme, WindowExt as _,
    button::{Button, ButtonVariants as _},
    checkbox::Checkbox,
    dialog::{DialogClose, DialogFooter},
    h_flex,
    spinner::Spinner,
    tag::Tag,
    v_flex,
};
use gpui_kit::{
    AnyElement, App, AppContext as _, ClickEvent, Context, Div, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, SharedString, StatefulInteractiveElement as _,
    Styled as _, Task, Window, div, prelude::FluentBuilder as _,
};

use super::icons::Ph;
use super::repo::{RepoHandle, next_op_id};
use crate::i18n::fl;
use crate::perf::{self, Measured, Rating, Report, Step, Suggestion};
use crate::text;

enum State {
    Idle,
    Running(Step),
    Done(Box<Report>),
}

struct Performance {
    handle: RepoHandle,
    /// Whether the live update may be timed, which writes a file into the worktree.
    live: bool,
    state: State,
    /// Suggestions applied since the last measurement, by their place in the list.
    applied: HashSet<usize>,
    _task: Task<()>,
}

pub(super) fn open(handle: RepoHandle, window: &mut Window, cx: &mut App) {
    let view = cx.new(|_| Performance {
        handle,
        live: true,
        state: State::Idle,
        applied: HashSet::new(),
        _task: Task::ready(()),
    });
    window.open_dialog(cx, move |dialog, _, cx| {
        let done = matches!(view.read(cx).state, State::Done(_));
        let copy_view = view.clone();
        dialog
            .title(super::dialogs::heading_with(
                Ph::Gauge,
                fl!("perf-title"),
                Some(fl!("perf-hint").into()),
                cx,
            ))
            .w(super::theme::zoomed(640., cx))
            .child(view.clone())
            .footer(super::dialogs::bar(
                DialogFooter::new()
                    .when(done, |footer| {
                        footer.child(super::dialogs::slot(
                            Button::new("perf-copy")
                                .outline()
                                .icon(Ph::Copy)
                                .label(fl!("perf-copy"))
                                .on_click(move |_, window, cx| {
                                    let text = copy_view.read(cx).summary();
                                    if let Some(text) = text {
                                        super::copy_to_clipboard(text, window, cx);
                                    }
                                }),
                        ))
                    })
                    .child(super::dialogs::slot(DialogClose::new().child(
                        Button::new("perf-close").label(fl!("dialog-close")).ghost(),
                    ))),
            ))
    });
}

impl Performance {
    fn start(&mut self, cx: &mut Context<Self>) {
        if matches!(self.state, State::Running(_)) {
            return;
        }
        self.state = State::Running(Step::Status);
        self.applied.clear();
        let (backend, repo, live) = (self.handle.backend.clone(), self.handle.id, self.live);
        let (steps_tx, steps_rx) = flume::unbounded();
        let measuring = cx.background_spawn(async move {
            perf::measure(backend.as_ref(), repo, live, |step| {
                let _ = steps_tx.send(step);
            })
        });
        self._task = cx.spawn(async move |this, cx| {
            while let Ok(step) = steps_rx.recv_async().await {
                let _ = this.update(cx, |this, cx| {
                    this.state = State::Running(step);
                    cx.notify();
                });
            }
            let report = measuring.await;
            let _ = this.update(cx, |this, cx| {
                this.state = State::Done(Box::new(report));
                cx.notify();
            });
        });
        cx.notify();
    }

    fn summary(&self) -> Option<String> {
        match &self.state {
            State::Done(report) => Some(perf::summary(
                report,
                &self.handle.path,
                &crate::update::current_version(),
            )),
            _ => None,
        }
    }

    /// Runs the git command of suggestion `ix`, then marks it applied.
    fn apply(&mut self, ix: usize, tip: Suggestion, window: &mut Window, cx: &mut Context<Self>) {
        let Some(args) = tip.git_args() else {
            return;
        };
        let op = next_op_id();
        let call = self
            .handle
            .call(cx, move |backend, repo| backend.run_git(repo, op, args));
        cx.spawn_in(window, async move |this, cx| {
            let result = call.await;
            let _ = this.update_in(cx, |this, window, cx| match result {
                Ok(_) => {
                    this.applied.insert(ix);
                    window.push_notification(
                        super::toast::success(fl!("perf-applied", title = tip.title())),
                        cx,
                    );
                    cx.notify();
                }
                Err(error) => window.push_notification(
                    super::toast::error(text::error(&error)).title(fl!("perf-apply-failed")),
                    cx,
                ),
            });
        })
        .detach();
    }

    fn render_idle(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        v_flex()
            .gap_4()
            .child(
                div()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child(fl!("perf-intro")),
            )
            .child(
                Checkbox::new("perf-live")
                    .label(fl!("perf-live-option"))
                    .checked(self.live)
                    .on_click(cx.listener(|this, checked: &bool, _, cx| {
                        this.live = *checked;
                        cx.notify();
                    })),
            )
            .child(
                h_flex().child(
                    Button::new("perf-start")
                        .primary()
                        .icon(Ph::Gauge)
                        .label(fl!("perf-start"))
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.start(cx))),
                ),
            )
            .into_any_element()
    }

    fn render_running(&self, step: Step, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let at = Step::ALL.iter().position(|s| *s == step).unwrap_or(0);
        v_flex()
            .gap_3()
            .py_4()
            .child(
                h_flex()
                    .gap_2()
                    .text_sm()
                    .child(Spinner::new().small())
                    .child(fl!("perf-running", step = step.label())),
            )
            .child(
                h_flex()
                    .gap_1()
                    .children(Step::ALL.iter().enumerate().map(|(ix, _)| {
                        div().h_1().flex_1().rounded_full().bg(if ix < at {
                            theme.primary
                        } else if ix == at {
                            theme.primary.opacity(0.5)
                        } else {
                            theme.muted
                        })
                    })),
            )
            .into_any_element()
    }

    fn render_report(&self, report: &Report, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let timings = render_timings(report, &theme);
        let tips = self.render_tips(report, &theme, cx);
        let facts = render_facts(report, &theme);
        v_flex()
            .gap_4()
            .child(
                v_flex()
                    .gap_2()
                    .child(section_title(&theme, fl!("perf-timings")))
                    .child(timings),
            )
            .child(
                v_flex()
                    .gap_2()
                    .child(section_title(&theme, fl!("perf-tips")))
                    .child(tips),
            )
            .child(
                v_flex()
                    .gap_2()
                    .child(section_title(&theme, fl!("perf-repository")))
                    .child(facts),
            )
            .child(
                h_flex().child(
                    Button::new("perf-again")
                        .ghost()
                        .small()
                        .icon(Ph::ArrowClockwise)
                        .label(fl!("perf-again"))
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.start(cx))),
                ),
            )
            .into_any_element()
    }

    /// Suggestions, each with a way to act on it.
    fn render_tips(&self, report: &Report, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let tips = perf::suggestions(report);
        if tips.is_empty() {
            return h_flex()
                .gap_2()
                .px_3()
                .py_2p5()
                .rounded(theme.radius_lg)
                .bg(theme.success.opacity(0.1))
                .text_sm()
                .child(
                    Icon::new(Ph::CheckCircle)
                        .size_4()
                        .text_color(theme.success),
                )
                .child(fl!("perf-no-tips"))
                .into_any_element();
        }
        v_flex()
            .gap_2()
            .children(tips.into_iter().enumerate().map(|(ix, tip)| {
                let action = self.tip_action(ix, &tip, theme, cx);
                tip_card(&tip, theme).children(action)
            }))
            .into_any_element()
    }

    /// What a suggestion offers: its applied mark, a button that runs it, or one that
    /// copies the command to run by hand.
    fn tip_action(
        &self,
        ix: usize,
        tip: &Suggestion,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if self.applied.contains(&ix) {
            Some(
                h_flex()
                    .gap_1()
                    .text_xs()
                    .text_color(theme.success)
                    .child(Icon::new(Ph::CheckCircle).size_3p5())
                    .child(fl!("perf-tip-applied"))
                    .into_any_element(),
            )
        } else if tip.git_args().is_some() {
            let tip = tip.clone();
            Some(
                Button::new(("perf-apply", ix))
                    .small()
                    .outline()
                    .label(fl!("perf-apply"))
                    .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        this.apply(ix, tip.clone(), window, cx)
                    }))
                    .into_any_element(),
            )
        } else {
            tip.manual_command().map(|command| {
                Button::new(("perf-copy-command", ix))
                    .small()
                    .outline()
                    .icon(Ph::Copy)
                    .label(fl!("perf-copy-command"))
                    .on_click(move |_, window, cx| {
                        super::copy_to_clipboard(command.clone(), window, cx)
                    })
                    .into_any_element()
            })
        }
    }
}

/// The small heading above a block of the report.
fn section_title(theme: &Theme, title: String) -> Div {
    div()
        .text_xs()
        .font_semibold()
        .text_color(theme.muted_foreground)
        .child(title)
}

/// The bordered box around a table of the report.
fn card(theme: &Theme) -> Div {
    v_flex()
        .rounded(theme.radius_lg)
        .border_1()
        .border_color(theme.border)
}

/// Row `ix` of a table in a [`card`]; every row but the first has a line above it.
fn table_row(theme: &Theme, ix: usize) -> Div {
    h_flex()
        .px_3()
        .py_2()
        .gap_3()
        .text_sm()
        .when(ix > 0, |this| this.border_t_1().border_color(theme.border))
}

/// Timings: what was measured, its median and slowest run, and a verdict.
fn render_timings(report: &Report, theme: &Theme) -> Div {
    card(theme)
        .child(
            h_flex()
                .px_3()
                .py_1p5()
                .gap_3()
                .text_xs()
                .text_color(theme.muted_foreground)
                .border_b_1()
                .border_color(theme.border)
                .child(div().flex_1())
                .child(div().w_20().text_right().child(fl!("perf-median")))
                .child(div().w_20().text_right().child(fl!("perf-slowest")))
                .child(div().w_16()),
        )
        .children(
            report
                .steps
                .iter()
                .enumerate()
                .map(|(ix, (step, measured))| timing_row(theme, ix, *step, measured)),
        )
}

/// One measured step of the timings table.
fn timing_row(theme: &Theme, ix: usize, step: Step, measured: &Measured) -> Div {
    let label = div().flex_1().min_w_0().child(step.label());
    match measured {
        Measured::Done(samples) => {
            let tag = match perf::rating(step, samples.median()) {
                Rating::Fast => Tag::success().child(fl!("perf-rating-fast")),
                Rating::Fine => Tag::warning().child(fl!("perf-rating-fine")),
                Rating::Slow => Tag::danger().child(fl!("perf-rating-slow")),
            };
            table_row(theme, ix)
                .child(label)
                .child(
                    div()
                        .w_20()
                        .text_right()
                        .font_medium()
                        .child(perf::duration(samples.median())),
                )
                .child(
                    div()
                        .w_20()
                        .text_right()
                        .text_color(theme.muted_foreground)
                        .child(perf::duration(samples.slowest())),
                )
                .child(h_flex().w_16().justify_end().child(tag.xsmall()))
        }
        Measured::Skipped => table_row(theme, ix).child(label).child(
            div()
                .text_color(theme.muted_foreground)
                .child(fl!("perf-skipped")),
        ),
        Measured::Failed(reason) => table_row(theme, ix).items_start().child(label).child(
            div()
                .flex_1()
                .text_xs()
                .text_color(theme.danger)
                .child(reason.clone()),
        ),
    }
}

/// The repository: sizes and watching.
fn render_facts(report: &Report, theme: &Theme) -> AnyElement {
    match &report.metrics {
        Ok(metrics) => card(theme)
            .children(perf::facts(report, metrics).into_iter().enumerate().map(
                |(ix, (label, value))| {
                    table_row(theme, ix)
                        .py_1p5()
                        .child(
                            div()
                                .flex_1()
                                .text_color(theme.muted_foreground)
                                .child(label),
                        )
                        .child(div().font_medium().child(value))
                },
            ))
            .into_any_element(),
        Err(reason) => div()
            .text_sm()
            .text_color(theme.danger)
            .child(reason.clone())
            .into_any_element(),
    }
}

/// The box of one suggestion: title, explanation and the git command it would run.
/// The caller adds the action.
fn tip_card(tip: &Suggestion, theme: &Theme) -> Div {
    h_flex()
        .items_start()
        .gap_3()
        .p_3()
        .rounded(theme.radius_lg)
        .border_1()
        .border_color(theme.border)
        .child(
            Icon::new(Ph::Lightbulb)
                .size_4()
                .mt_0p5()
                .text_color(theme.warning),
        )
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .gap_0p5()
                .child(div().text_sm().font_medium().child(tip.title()))
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(tip.body()),
                )
                .when_some(tip.git_args(), |this, args| {
                    this.child(
                        div()
                            .mt_1()
                            .text_xs()
                            .font_family(theme.mono_font_family.clone())
                            .text_color(theme.muted_foreground)
                            .child(SharedString::from(format!("git {}", args.join(" ")))),
                    )
                }),
        )
}

impl Render for Performance {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body = match &self.state {
            State::Idle => self.render_idle(cx),
            &State::Running(step) => self.render_running(step, cx),
            State::Done(report) => {
                let report = report.clone();
                self.render_report(&report, cx)
            }
        };
        div()
            .id("perf-body")
            .max_h(gpui_kit::rems(34.))
            .overflow_y_scroll()
            .child(body)
    }
}
