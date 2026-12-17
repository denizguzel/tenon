//! Repository > Measure performance: runs [`crate::perf::measure`] in the background and
//! shows the timings, the repository's sizes and what could make it faster, with a click
//! to apply a suggestion and a button that copies everything as text.

use crate::ui::toast::ToastExt as _;
use std::collections::HashSet;

use gpui_kit::component::{ActiveTheme as _, WindowExt as _, h_flex, v_flex};
use gpui_kit::{
    AnyElement, App, AppContext as _, ClickEvent, Context, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Task, Window, div, prelude::FluentBuilder as _,
};
use tenon_kit::controls::ActionButton;
use tenon_kit::dialog::DialogFooter;
use tenon_kit::feedback::{
    Callout, InlineLoading, Kind, Notice, Step as StepRow, StepList, StepState,
};
use tenon_kit::form::CheckRow;
use tenon_kit::foundations::{Badge, Tone};
use tenon_kit::layout::{ScrollArea, Section, SectionHeader};
use tenon_kit::table::{Fact, FactTable, TimingRow, TimingTable, timing_share};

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
            .footer(
                DialogFooter::close(fl!("dialog-close")).when(done, |footer| {
                    footer.start(
                        ActionButton::outline("perf-copy", fl!("perf-copy"))
                            .icon(Ph::Copy)
                            .on_click(move |_, window, cx| {
                                let text = copy_view.read(cx).summary();
                                if let Some(text) = text {
                                    super::copy_to_clipboard(text, window, cx);
                                }
                            }),
                    )
                }),
            )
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
                    window.push_toast(
                        super::toast::success(fl!("perf-applied", title = tip.title())),
                        cx,
                    );
                    cx.notify();
                }
                Err(error) => window.push_toast(
                    super::toast::error(text::error(&error)).title(fl!("perf-apply-failed")),
                    cx,
                ),
            });
        })
        .detach();
    }

    fn render_idle(&self, cx: &mut Context<Self>) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        let entity = cx.entity();
        v_flex()
            .gap_4()
            .child(div().text_sm().text_color(muted).child(fl!("perf-intro")))
            .child(
                CheckRow::new("perf-live", fl!("perf-live-option"))
                    .checked(self.live)
                    .on_change(move |checked, _, cx| {
                        entity.update(cx, |this, cx| {
                            this.live = checked;
                            cx.notify();
                        });
                    }),
            )
            .child(
                h_flex().child(
                    ActionButton::primary("perf-start", fl!("perf-start"))
                        .icon(Ph::Gauge)
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.start(cx))),
                ),
            )
            .into_any_element()
    }

    fn render_running(&self, step: Step) -> AnyElement {
        let at = Step::ALL.iter().position(|s| *s == step).unwrap_or(0);
        let steps = Step::ALL.iter().enumerate().map(|(ix, s)| {
            let state = match ix.cmp(&at) {
                std::cmp::Ordering::Less => StepState::Ok,
                std::cmp::Ordering::Equal => StepState::Running,
                std::cmp::Ordering::Greater => StepState::Pending,
            };
            StepRow::new(s.label(), state)
        });
        v_flex()
            .gap_3()
            .py_4()
            .child(InlineLoading::new(
                "perf-running",
                fl!("perf-running", step = step.label()),
            ))
            .child(StepList::new("perf-steps", steps))
            .into_any_element()
    }

    fn render_report(&self, report: &Report, cx: &mut Context<Self>) -> AnyElement {
        let timings = render_timings(report);
        let tips = self.render_tips(report, cx);
        let facts = render_facts(report);
        let section = |title: String, content: AnyElement| {
            Section::new()
                .header(SectionHeader::new(title))
                .child(content)
        };
        v_flex()
            .gap_4()
            .child(section(fl!("perf-timings"), timings))
            .child(section(fl!("perf-tips"), tips))
            .child(section(fl!("perf-repository"), facts))
            .child(
                h_flex().child(
                    ActionButton::ghost("perf-again", fl!("perf-again"))
                        .small()
                        .icon(Ph::ArrowClockwise)
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.start(cx))),
                ),
            )
            .into_any_element()
    }

    /// Suggestions, each with a way to act on it.
    fn render_tips(&self, report: &Report, cx: &mut Context<Self>) -> AnyElement {
        let tips = perf::suggestions(report);
        if tips.is_empty() {
            return Callout::new("perf-no-tips", Kind::Success, fl!("perf-no-tips"))
                .into_any_element();
        }
        v_flex()
            .gap_2()
            .children(tips.into_iter().enumerate().map(|(ix, tip)| {
                let card = tip_card(ix, &tip, cx);
                match self.tip_action(ix, &tip, cx) {
                    Some(action) => card.action(action),
                    None => card,
                }
            }))
            .into_any_element()
    }

    /// What a suggestion offers: its applied mark, a button that runs it, or one that
    /// copies the command to run by hand.
    fn tip_action(
        &self,
        ix: usize,
        tip: &Suggestion,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if self.applied.contains(&ix) {
            Some(
                Badge::new(fl!("perf-tip-applied"))
                    .tone(Tone::Success)
                    .icon(Ph::CheckCircle)
                    .into_any_element(),
            )
        } else if tip.git_args().is_some() {
            let tip = tip.clone();
            Some(
                ActionButton::outline(("perf-apply", ix), fl!("perf-apply"))
                    .small()
                    .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        this.apply(ix, tip.clone(), window, cx)
                    }))
                    .into_any_element(),
            )
        } else {
            tip.manual_command().map(|command| {
                ActionButton::outline(("perf-copy-command", ix), fl!("perf-copy-command"))
                    .small()
                    .icon(Ph::Copy)
                    .on_click(move |_, window, cx| {
                        super::copy_to_clipboard(command.clone(), window, cx)
                    })
                    .into_any_element()
            })
        }
    }
}

/// Timings: what was measured, its median and slowest run, and a verdict.
fn render_timings(report: &Report) -> AnyElement {
    let slowest_median = report
        .steps
        .iter()
        .filter_map(|(_, measured)| match measured {
            Measured::Done(samples) => Some(samples.median().as_secs_f64()),
            _ => None,
        })
        .fold(0., f64::max);
    let rows = report.steps.iter().map(|(step, measured)| match measured {
        Measured::Done(samples) => {
            let rating = perf::rating(*step, samples.median());
            let (tone, verdict) = match rating {
                Rating::Fast => (Tone::Success, fl!("perf-rating-fast")),
                Rating::Fine => (Tone::Warning, fl!("perf-rating-fine")),
                Rating::Slow => (Tone::Danger, fl!("perf-rating-slow")),
            };
            TimingRow::done(
                step.label(),
                perf::duration(samples.median()),
                perf::duration(samples.slowest()),
                timing_share(samples.median().as_secs_f64(), slowest_median),
            )
            .warn(rating == Rating::Slow)
            .verdict(tone, verdict)
        }
        Measured::Skipped => TimingRow::skipped(step.label(), fl!("perf-skipped")),
        Measured::Failed(reason) => TimingRow::failed(step.label(), reason.clone()),
    });
    TimingTable::new("perf-timings", fl!("perf-median"), fl!("perf-slowest"))
        .rows(rows)
        .into_any_element()
}

/// The repository: sizes and watching.
fn render_facts(report: &Report) -> AnyElement {
    match &report.metrics {
        Ok(metrics) => FactTable::new("perf-facts")
            .facts(
                perf::facts(report, metrics)
                    .into_iter()
                    .map(|(label, value)| Fact::new(label, value)),
            )
            .into_any_element(),
        Err(reason) => {
            Callout::new("perf-facts-failed", Kind::Danger, reason.clone()).into_any_element()
        }
    }
}

/// The box of one suggestion: title, explanation and the git command it would run.
/// The caller adds the action.
fn tip_card(ix: usize, tip: &Suggestion, cx: &App) -> Notice {
    let mono = cx.theme().mono_font_family.clone();
    let body = v_flex()
        .gap_1()
        .child(tip.body())
        .when_some(tip.git_args(), |this, args| {
            this.child(
                div()
                    .text_xs()
                    .font_family(mono)
                    .child(SharedString::from(format!("git {}", args.join(" ")))),
            )
        });
    Notice::new(("perf-tip", ix), Kind::Warning, tip.title())
        .icon(Ph::Lightbulb)
        .body(body)
}

impl Render for Performance {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body = match &self.state {
            State::Idle => self.render_idle(cx),
            &State::Running(step) => self.render_running(step),
            State::Done(report) => {
                let report = report.clone();
                self.render_report(&report, cx)
            }
        };
        v_flex()
            .max_h(gpui_kit::rems(34.))
            .child(ScrollArea::new("perf-body").child(body))
    }
}
