//! The commit box's AI: a message written by the provider set up in Preferences > AI,
//! streamed into the subject and then the description; the sparkle menu's variants;
//! candidates to pick from; Stop and Undo; and the footer line that opens "What was sent".
//! The model runs on a thread of its own (`Provider::complete` blocks), the context is
//! gathered by the backend next to the files.

use std::rc::Rc;

use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _, WindowExt as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    menu::{DropdownMenu as _, PopupMenuItem},
    spinner::Spinner,
    v_flex,
};
use gpui_kit::{
    AnyElement, ClickEvent, Context, InteractiveElement as _, IntoElement, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled as _, Task, Window, div,
    prelude::FluentBuilder as _,
};
use tenon_ai::{
    AssistantTurn, Cancel, CommitAsk, CommitMessage, CommitPrompt, CommitStyle, Completion, Effort,
    FollowUp, StreamEvent,
};
use tenon_model::{Error, ErrorKind, Result};

use super::LocalChangesView;
use crate::ai::{Blocked, ProviderChoice, RunSummary};
use crate::i18n::fl;
use crate::ui::ai::{self as ui_ai, SentReport};
use crate::ui::icons::Ph;

/// What the sparkle menu asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum AiAsk {
    Generate,
    /// Three different messages to pick from.
    Candidates,
    Shorter,
    MoreDetail,
    /// The user's own text in the repository's style.
    Rephrase,
}

/// The commit box's AI state.
#[derive(Default)]
pub(super) struct AiBox {
    running: Option<Running>,
    /// What the box held before the last generation changed it.
    undo: Option<(String, String)>,
    last: Option<Finished>,
    /// Messages to pick from, after "Three options".
    candidates: Vec<CommitMessage>,
    /// The `Assisted-by:` value to add to a picked candidate.
    candidate_trailer: Option<String>,
    /// The last generation was stopped before it finished.
    stopped: bool,
}

struct Running {
    cancel: Cancel,
    ask: AiAsk,
    provider: ProviderChoice,
    _task: Task<()>,
}

/// A finished generation.
struct Finished {
    summary: RunSummary,
    report: Rc<SentReport>,
    answer: AssistantTurn,
    /// The message put into the box (trailer included), to tell whether the user changed
    /// it since.
    shown: String,
}

/// What the model's thread reports.
enum Piece {
    Text(String),
    Done(Box<Result<Completion>>),
}

impl LocalChangesView {
    pub(super) fn ai_running(&self) -> bool {
        self.ai.running.is_some()
    }

    /// The shortcut: generates, or stops a generation that runs.
    pub(super) fn toggle_ai(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.ai_running() {
            self.stop_ai(cx);
        } else {
            self.generate(AiAsk::Generate, window, cx);
        }
    }

    pub(super) fn stop_ai(&mut self, cx: &mut Context<Self>) {
        if let Some(running) = &self.ai.running {
            running.cancel.cancel();
        }
        cx.notify();
    }

    /// Puts back what the box held before the last generation.
    pub(super) fn undo_ai(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.ai_running() {
            return;
        }
        if let Some((subject, description)) = self.ai.undo.take() {
            self.set_message(&subject, &description, window, cx);
        }
        self.ai.last = None;
        self.ai.stopped = false;
        self.ai.candidates.clear();
        cx.notify();
    }

    /// Forgets the last generation (after a commit).
    pub(super) fn clear_ai(&mut self) {
        if !self.ai_running() {
            self.ai = AiBox::default();
        }
    }

    fn set_message(
        &mut self,
        subject: &str,
        description: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.subject
            .update(cx, |input, cx| input.set_value(subject, window, cx));
        self.description
            .update(cx, |input, cx| input.set_value(description, window, cx));
    }

    /// Shows `text`, a message as streamed so far or finished, in the inputs.
    fn show_text(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        let (subject, description) = crate::ai::split_streamed(text);
        self.set_message(&subject, &description, window, cx);
        cx.notify();
    }

    pub(super) fn use_candidate(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(message) = self.ai.candidates.get(ix) else {
            return;
        };
        let mut text = message.to_text();
        if let Some(value) = &self.ai.candidate_trailer {
            text = tenon_ai::add_assisted_by(&text, value);
        }
        if self.ai.undo.is_none() {
            let subject = self.subject.read(cx).value().to_string();
            let description = self.description.read(cx).value().to_string();
            self.ai.undo = Some((subject, description));
        }
        self.show_text(&text, window, cx);
        // That conversation asked for JSON; Shorter or More detail on a picked message
        // starts a plain one with the message as the answer.
        if let Some(last) = &mut self.ai.last {
            last.shown.clear();
        }
        self.ai.candidates.clear();
        cx.notify();
    }

    /// Asks the provider set up in Preferences > AI for a message, after the checks: AI on,
    /// a provider, the repository not excluded, consent given.
    pub(super) fn generate(&mut self, ask: AiAsk, window: &mut Window, cx: &mut Context<Self>) {
        if self.ai_running() || self.committing {
            return;
        }
        let settings = ui_ai::settings(cx);
        let path = self.repo.path.to_string();
        let provider = match settings.check(&path, &self.remote_urls) {
            Ok(provider) => provider,
            Err(Blocked::NoConsent(provider)) => {
                let view = cx.entity().downgrade();
                ui_ai::ask_consent(provider, window, cx, move |window, cx| {
                    let _ = view.update(cx, |this, cx| this.generate(ask, window, cx));
                });
                return;
            }
            Err(blocked) => {
                ui_ai::explain_blocked(&blocked, window, cx);
                return;
            }
        };
        if self.staged.rows.is_empty() && !self.amend {
            window.push_notification(
                crate::ui::toast::warning(fl!("ai-nothing-staged"))
                    .title(fl!("ai-nothing-staged-title")),
                cx,
            );
            return;
        }
        let subject = self.subject.read(cx).value().to_string();
        let description = self.description.read(cx).value().to_string();
        let box_text = self.commit_message(cx);
        // The message Amend put in is the amended commit's own, which the context
        // carries; only what the user typed is their note.
        let prefilled = self.amend
            && self.amend_prefill.as_ref().is_some_and(|(s, d)| {
                s.as_str() == subject.trim() && d.as_str() == description.trim()
            });
        let note = if prefilled {
            String::new()
        } else {
            box_text.clone()
        };
        if ask == AiAsk::Rephrase && note.trim().is_empty() {
            return;
        }
        match settings.limit_status() {
            tenon_ai::LimitStatus::Under => {}
            tenon_ai::LimitStatus::Near {
                spent_usd,
                limit_usd,
            }
            | tenon_ai::LimitStatus::Reached {
                spent_usd,
                limit_usd,
            } => {
                window.push_notification(
                    crate::ui::toast::warning(fl!(
                        "ai-limit-warning",
                        spent = crate::ai::cost_text(spent_usd),
                        limit = crate::ai::cost_text(limit_usd)
                    ))
                    .title(fl!("ai-limit-title")),
                    cx,
                );
            }
        }

        let last = self.ai.last.take().map(|last| {
            (
                Rc::clone(&last.report),
                last.answer.clone(),
                last.shown.clone(),
            )
        });
        if ask != AiAsk::Candidates {
            self.ai.undo = Some((subject, description));
        }
        self.ai.candidates.clear();
        self.ai.stopped = false;
        let cancel = Cancel::new();
        let request = settings.context_request(provider, self.amend);
        let context = self
            .repo
            .call(cx, move |backend, id| backend.commit_context(id, request));
        let run_cancel = cancel.clone();
        let task = cx.spawn_in(window, async move |this, cx| {
            let context = match context.await {
                Ok(context) => context,
                Err(error) => {
                    let _ = this.update_in(cx, |this, window, cx| {
                        this.finish(Err(error), String::new(), None, window, cx);
                    });
                    return;
                }
            };
            let build_settings = settings.clone();
            let built = cx
                .background_executor()
                .spawn(async move { crate::ai::build_provider(&build_settings, provider) })
                .await;
            let model = match built {
                Ok(model) => model,
                Err(error) => {
                    let _ = this.update_in(cx, |this, window, cx| {
                        this.finish(Err(error), String::new(), None, window, cx);
                    });
                    return;
                }
            };

            let instructions = settings.instructions_for(&path);
            let style = CommitStyle::default();
            let prompt = CommitPrompt {
                context: &context,
                instructions: &instructions,
                note: &note,
                style: &style,
                effort: Some(Effort::Low),
            };
            // A follow-up continues the last conversation while the box still holds its
            // answer, and keeps showing that conversation's context.
            let reused = last
                .as_ref()
                .is_some_and(|(_, _, shown)| shown.trim() == box_text.trim());
            let request = match ask {
                AiAsk::Generate => tenon_ai::commit_request(&prompt, CommitAsk::Generate),
                AiAsk::Rephrase => tenon_ai::commit_request(&prompt, CommitAsk::RephraseMine),
                AiAsk::Candidates => {
                    tenon_ai::commit_request(&prompt, CommitAsk::Candidates { count: 3 })
                }
                AiAsk::Shorter | AiAsk::MoreDetail => {
                    let follow_up = if ask == AiAsk::Shorter {
                        FollowUp::Shorter
                    } else {
                        FollowUp::MoreDetail
                    };
                    let previous = last
                        .as_ref()
                        .map(|(report, answer, shown)| (&report.request, answer, shown.as_str()));
                    match crate::ai::follow_up_base(previous, &prompt, &box_text) {
                        Some((request, answer)) => {
                            tenon_ai::follow_up_request(&request, &answer, &follow_up)
                        }
                        None => tenon_ai::commit_request(&prompt, CommitAsk::Generate),
                    }
                }
            };
            let report_context = match (&last, reused) {
                (Some((report, _, _)), true) => report.context.clone(),
                _ => context.clone(),
            };
            let report = Rc::new(SentReport {
                provider,
                model: settings.model(provider),
                request: request.clone(),
                context: report_context,
            });

            let (sender, pieces) = flume::unbounded();
            let thread = std::thread::Builder::new()
                .name("tenon-ai".into())
                .spawn(move || {
                    let text_sender = sender.clone();
                    let result = model.complete(&request, &run_cancel, &mut |event| {
                        if let StreamEvent::Text(text) = event {
                            let _ = text_sender.send(Piece::Text(text.to_owned()));
                        }
                    });
                    let _ = sender.send(Piece::Done(Box::new(result)));
                });
            if let Err(error) = thread {
                let _ = this.update_in(cx, |this, window, cx| {
                    this.finish(Err(Error::internal(error)), String::new(), None, window, cx);
                });
                return;
            }
            let mut text = String::new();
            while let Ok(first) = pieces.recv_async().await {
                let mut done = None;
                for piece in std::iter::once(first).chain(pieces.try_iter()) {
                    match piece {
                        Piece::Text(piece) => text.push_str(&piece),
                        Piece::Done(result) => done = Some(*result),
                    }
                }
                let streamed = text.clone();
                let alive = this.update_in(cx, |this, window, cx| match done {
                    Some(result) => {
                        this.finish(result, streamed, Some(Rc::clone(&report)), window, cx);
                        false
                    }
                    None => {
                        if ask != AiAsk::Candidates {
                            this.show_text(&streamed, window, cx);
                        }
                        true
                    }
                });
                if !matches!(alive, Ok(true)) {
                    break;
                }
            }
        });
        self.ai.running = Some(Running {
            cancel,
            ask,
            provider,
            _task: task,
        });
        cx.notify();
    }

    /// Takes the answer (or the failure) of the running generation.
    fn finish(
        &mut self,
        result: Result<Completion>,
        streamed: String,
        report: Option<Rc<SentReport>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(running) = self.ai.running.take() else {
            return;
        };
        let completion = match (result, report) {
            (Ok(completion), Some(report)) => (completion, report),
            (Err(error), _) if error.kind == ErrorKind::Cancelled => {
                // What streamed in so far stays, with Undo; nothing at all is no change.
                if streamed.trim().is_empty() {
                    self.restore_undo(window, cx);
                } else {
                    self.ai.stopped = true;
                }
                cx.notify();
                return;
            }
            (Err(error), _) => {
                self.fail(&error, window, cx);
                return;
            }
            (Ok(_), None) => return,
        };
        let (completion, report) = completion;
        let settings = ui_ai::settings(cx);
        let provider = running.provider;
        let model = completion
            .model
            .clone()
            .or_else(|| settings.model(provider));
        let cost = tenon_ai::estimate_cost(
            provider.provider(),
            model.as_deref().unwrap_or_default(),
            &completion.usage,
        );
        ui_ai::update(cx, |settings| {
            settings.record_usage(&completion.usage, cost);
        });
        let trailer = settings
            .assisted_by
            .then(|| tenon_ai::assisted_by_value(&settings.tool_name(provider), model.as_deref()));
        let summary = RunSummary {
            provider: provider.provider(),
            model: model.clone(),
            elapsed: completion.elapsed,
            cost_usd: cost,
            left_out: report
                .context
                .files
                .iter()
                .filter(|file| file.left_out.is_some())
                .count(),
            masked: report.context.masked.len(),
        };

        if running.ask == AiAsk::Candidates {
            let candidates = match &completion.structured {
                Some(value) => tenon_ai::parse_candidates(&value.to_string()),
                None => tenon_ai::parse_candidates(&completion.text),
            };
            if candidates.is_empty() {
                let error = invalid_answer(provider);
                self.fail(&error, window, cx);
                return;
            }
            self.ai.candidates = candidates;
            self.ai.candidate_trailer = trailer;
            let current = self.commit_message(cx);
            self.ai.last = Some(Finished {
                summary,
                report,
                answer: completion.assistant,
                shown: current,
            });
            cx.notify();
            return;
        }

        let message = tenon_ai::parse_commit(&completion.text);
        if message.is_empty() {
            let error = Error::new(
                ErrorKind::Ai {
                    provider: provider.provider(),
                    failure: tenon_model::AiFailure::EmptyResponse,
                },
                "the answer held no commit message",
            );
            self.fail(&error, window, cx);
            return;
        }
        let mut text = message.to_text();
        if let Some(value) = &trailer {
            text = tenon_ai::add_assisted_by(&text, value);
        }
        self.show_text(&text, window, cx);
        self.ai.last = Some(Finished {
            summary,
            report,
            answer: completion.assistant,
            shown: text,
        });
        cx.notify();
    }

    fn restore_undo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((subject, description)) = self.ai.undo.take() {
            self.set_message(&subject, &description, window, cx);
        }
    }

    /// A failed generation: the box goes back to what it held, and the failure shows as
    /// other failures do.
    fn fail(&mut self, error: &Error, window: &mut Window, cx: &mut Context<Self>) {
        tracing::warn!("AI commit message failed: {error}");
        self.restore_undo(window, cx);
        self.ai.last = None;
        window.push_notification(
            crate::ui::toast::error(crate::text::error(error))
                .title(fl!("ai-failed-title"))
                .autohide(false),
            cx,
        );
        cx.notify();
    }

    /// The sparkle button in the subject's suffix (Stop while a message is written), or
    /// nothing when the user hid it.
    pub(super) fn render_ai_button(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let shortcut = crate::i18n::fl_os!("ai-shortcut", "ai-shortcut-macos");
        if self.ai_running() {
            let tooltip = fl!("ai-stop-tooltip", shortcut = shortcut);
            return Some(
                Button::new("ai-stop")
                    .ghost()
                    .xsmall()
                    .icon(Ph::Stop)
                    .accessibility_label(fl!("ai-stop"))
                    .tooltip(tooltip)
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.stop_ai(cx)))
                    .into_any_element(),
            );
        }
        if !ui_ai::with(cx, |settings| settings.show_button) {
            return None;
        }
        let view = cx.entity();
        let has_text = !self.commit_message(cx).trim().is_empty();
        let has_undo = self.ai.undo.is_some();
        let has_last = self.ai.last.is_some();
        let tooltip = fl!("ai-button-tooltip", shortcut = shortcut);
        Some(
            Button::new("ai-generate")
                .ghost()
                .xsmall()
                .icon(Ph::Sparkle)
                .accessibility_label(fl!("ai-button"))
                .tooltip(tooltip)
                .dropdown_menu(move |menu, _, _| {
                    let item = |label: String, icon: Ph, ask: AiAsk| {
                        let view = view.clone();
                        PopupMenuItem::new(label).icon(Icon::new(icon)).on_click(
                            move |_, window, cx| {
                                view.update(cx, |this, cx| this.generate(ask, window, cx));
                            },
                        )
                    };
                    let (undo_view, sent_view) = (view.clone(), view.clone());
                    menu.item(item(fl!("ai-menu-generate"), Ph::Sparkle, AiAsk::Generate))
                        .item(item(fl!("ai-menu-candidates"), Ph::List, AiAsk::Candidates))
                        .item(
                            item(fl!("ai-menu-shorter"), Ph::ArrowsIn, AiAsk::Shorter)
                                .disabled(!has_text),
                        )
                        .item(
                            item(fl!("ai-menu-more-detail"), Ph::ArrowsOut, AiAsk::MoreDetail)
                                .disabled(!has_text),
                        )
                        .item(
                            item(
                                fl!("ai-menu-rephrase"),
                                Ph::ArrowsClockwise,
                                AiAsk::Rephrase,
                            )
                            .disabled(!has_text),
                        )
                        .separator()
                        .item(
                            PopupMenuItem::new(fl!("ai-menu-undo"))
                                .icon(Icon::new(Ph::ArrowUUpLeft))
                                .disabled(!has_undo)
                                .on_click(move |_, window, cx| {
                                    undo_view.update(cx, |this, cx| this.undo_ai(window, cx));
                                }),
                        )
                        .item(
                            PopupMenuItem::new(fl!("ai-menu-sent"))
                                .icon(Icon::new(Ph::Eye))
                                .disabled(!has_last)
                                .on_click(move |_, window, cx| {
                                    let report = sent_view
                                        .read(cx)
                                        .ai
                                        .last
                                        .as_ref()
                                        .map(|last| Rc::clone(&last.report));
                                    if let Some(report) = report {
                                        ui_ai::show_sent(report, window, cx);
                                    }
                                }),
                        )
                        .separator()
                        .item(
                            PopupMenuItem::new(fl!("ai-menu-settings"))
                                .icon(Icon::new(Ph::SlidersHorizontal))
                                .on_click(|_, window, cx| {
                                    window.dispatch_action(
                                        Box::new(crate::ui::workspace::OpenAiPreferences),
                                        cx,
                                    );
                                }),
                        )
                })
                .into_any_element(),
        )
    }

    /// The line under the description: what is being written, or what the last generation
    /// did (opening "What was sent"), with Undo.
    pub(super) fn render_ai_footer(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let theme = cx.theme().clone();
        let line = h_flex()
            .w_full()
            .min_w_0()
            .gap_1p5()
            .text_xs()
            .text_color(theme.muted_foreground);
        if let Some(running) = &self.ai.running {
            let provider = ui_ai::provider_name(running.provider);
            let text = if running.ask == AiAsk::Candidates {
                fl!("ai-writing-candidates", provider = provider)
            } else {
                fl!("ai-writing", provider = provider)
            };
            return Some(
                line.child(Spinner::new().xsmall())
                    .child(div().flex_1().min_w_0().truncate().child(text))
                    .child(
                        Button::new("ai-footer-stop")
                            .ghost()
                            .xsmall()
                            .label(fl!("ai-stop"))
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.stop_ai(cx))),
                    )
                    .into_any_element(),
            );
        }
        let undo = self.ai.undo.is_some().then(|| {
            Button::new("ai-undo")
                .ghost()
                .xsmall()
                .icon(Ph::ArrowUUpLeft)
                .label(fl!("ai-undo"))
                .tooltip(fl!("ai-undo-tooltip"))
                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.undo_ai(window, cx)))
        });
        let summary: Option<SharedString> = if let Some(last) = &self.ai.last {
            Some(crate::ai::footer_text(&last.summary).into())
        } else if self.ai.stopped {
            Some(fl!("ai-stopped").into())
        } else {
            None
        };
        let summary = summary?;
        // A button rather than a clickable text: it can take the focus and tells what it does.
        let text: AnyElement = if self.ai.last.is_some() {
            Button::new("ai-footer")
                .ghost()
                .xsmall()
                .min_w_0()
                .text_color(theme.muted_foreground)
                .label(summary)
                .tooltip(fl!("ai-footer-tooltip"))
                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                    if let Some(last) = &this.ai.last {
                        ui_ai::show_sent(Rc::clone(&last.report), window, cx);
                    }
                }))
                .into_any_element()
        } else {
            div().min_w_0().truncate().child(summary).into_any_element()
        };
        let text = h_flex().flex_1().min_w_0().child(text);
        Some(
            line.child(Icon::new(Ph::Sparkle).size_3())
                .child(text)
                .children(undo)
                .into_any_element(),
        )
    }

    /// The messages "Three options" wrote, to pick one.
    pub(super) fn render_ai_candidates(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.ai.candidates.is_empty() {
            return None;
        }
        let theme = cx.theme().clone();
        let mut list = v_flex()
            .w_full()
            .p_1()
            .gap_0p5()
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.border)
            .bg(theme.popover)
            .child(
                h_flex()
                    .pl_2()
                    .justify_between()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(fl!("ai-candidates-title"))
                    .child(
                        Button::new("ai-candidates-close")
                            .ghost()
                            .xsmall()
                            .icon(Ph::X)
                            .accessibility_label(fl!("ai-candidates-close"))
                            .tooltip(fl!("ai-candidates-close"))
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.ai.candidates.clear();
                                cx.notify();
                            })),
                    ),
            );
        for (ix, message) in self.ai.candidates.iter().enumerate() {
            let body = message.body.lines().next().unwrap_or_default().to_owned();
            list = list.child(
                v_flex()
                    .id(("ai-candidate", ix))
                    .px_2()
                    .py_1()
                    .rounded(theme.radius)
                    .cursor_pointer()
                    .hover(|this| this.bg(theme.accent))
                    .child(div().text_sm().truncate().child(message.subject.clone()))
                    .when(!body.is_empty(), |this| {
                        this.child(
                            div()
                                .text_xs()
                                .text_color(theme.muted_foreground)
                                .truncate()
                                .child(body),
                        )
                    })
                    .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        this.use_candidate(ix, window, cx);
                    })),
            );
        }
        Some(list.into_any_element())
    }
}

fn invalid_answer(provider: ProviderChoice) -> Error {
    Error::new(
        ErrorKind::Ai {
            provider: provider.provider(),
            failure: tenon_model::AiFailure::InvalidResponse,
        },
        "no candidates could be read from the answer",
    )
}
