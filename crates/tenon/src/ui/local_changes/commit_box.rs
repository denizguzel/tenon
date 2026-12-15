//! The commit box: message inputs, Amend, recent messages and committing.

use crate::ui::icons::Ph;
use gpui_kit::component::{
    ActiveTheme as _, Sizable as _,
    button::{Button, ButtonVariants as _},
    checkbox::Checkbox,
    h_flex,
    input::{Input, Textarea},
    menu::{DropdownMenu as _, PopupMenuItem},
    v_flex,
};
use gpui_kit::{
    AnyElement, App, ClickEvent, Context, IntoElement, ParentElement as _, Styled as _, Window,
    div, prelude::FluentBuilder as _,
};
use tenon_model::Operation;

use super::LocalChangesView;
use crate::i18n::fl;

impl LocalChangesView {
    pub(super) fn commit_message(&self, cx: &App) -> String {
        let subject = self.subject.read(cx).value();
        let description = self.description.read(cx).value();
        let (subject, description) = (subject.trim(), description.trim());
        if description.is_empty() {
            subject.to_owned()
        } else {
            format!("{subject}\n\n{description}")
        }
    }

    pub(super) fn can_commit(&self, cx: &App) -> Result<(), String> {
        if self.subject.read(cx).value().trim().is_empty() {
            return Err(fl!("commit-disabled-no-subject"));
        }
        if self.staged.rows.is_empty() && !self.amend {
            return Err(fl!("commit-disabled-nothing-staged"));
        }
        if self.ai_running() {
            return Err(fl!("commit-disabled-ai-running"));
        }
        Ok(())
    }

    pub(super) fn commit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.committing || self.can_commit(cx).is_err() {
            return;
        }
        self.committing = true;
        cx.notify();
        let operation = Operation::Commit {
            message: self.commit_message(cx),
            amend: self.amend,
        };
        let task = self.repo.run(operation, window, cx);
        cx.spawn_in(window, async move |this, cx| {
            let succeeded = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.committing = false;
                if succeeded {
                    this.clear_ai();
                    this.amend = false;
                    this.amend_prefill = None;
                    this.subject
                        .update(cx, |input, cx| input.set_value("", window, cx));
                    this.description
                        .update(cx, |input, cx| input.set_value("", window, cx));
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn load_recent_messages(&mut self, cx: &mut Context<Self>) {
        if self.head_commit.is_none() {
            self.recent_messages.clear();
            return;
        }
        let args = ["log", "-n", "20", "--format=%B%x1e", "HEAD"]
            .map(str::to_owned)
            .to_vec();
        let op = crate::ui::repo::next_op_id();
        let task = self
            .repo
            .call(cx, move |backend, repo| backend.run_git(repo, op, args));
        cx.spawn(async move |this, cx| {
            let Ok(log) = task.await else { return };
            let mut messages: Vec<String> = Vec::new();
            for message in log.split('\u{1e}').map(str::trim) {
                if !message.is_empty() && !messages.iter().any(|m| m == message) {
                    messages.push(message.to_owned());
                }
            }
            let _ = this.update(cx, |this, cx| {
                this.recent_messages = messages;
                cx.notify();
            });
        })
        .detach();
    }

    /// Puts a recent message into the subject and description.
    pub(super) fn use_message(
        &mut self,
        message: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (subject, body) = message.split_once('\n').unwrap_or((message, ""));
        self.subject
            .update(cx, |input, cx| input.set_value(subject.trim(), window, cx));
        self.description
            .update(cx, |input, cx| input.set_value(body.trim(), window, cx));
        cx.notify();
    }

    pub(super) fn set_amend(&mut self, amend: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.amend = amend;
        if amend {
            let inputs_empty = self.subject.read(cx).value().trim().is_empty()
                && self.description.read(cx).value().trim().is_empty();
            if let (true, Some(head)) = (inputs_empty, self.head_commit.clone()) {
                let task = self
                    .repo
                    .call(cx, move |backend, id| backend.commit_details(id, head));
                cx.spawn_in(window, async move |this, cx| {
                    let Ok(details) = task.await else { return };
                    let _ = this.update_in(cx, |this, window, cx| {
                        // The user may have toggled it off or typed in the meantime.
                        if !this.amend
                            || !this.subject.read(cx).value().trim().is_empty()
                            || !this.description.read(cx).value().trim().is_empty()
                        {
                            return;
                        }
                        let message = details.message.trim_end().to_owned();
                        let (subject, body) = match message.split_once('\n') {
                            Some((subject, body)) => {
                                (subject.trim().to_owned(), body.trim().to_owned())
                            }
                            None => (message, String::new()),
                        };
                        this.subject.update(cx, |input, cx| {
                            input.set_value(subject.as_str(), window, cx)
                        });
                        this.description
                            .update(cx, |input, cx| input.set_value(body.as_str(), window, cx));
                        this.amend_prefill = Some((subject, body));
                        cx.notify();
                    });
                })
                .detach();
            }
        } else if let Some((subject, body)) = self.amend_prefill.take() {
            // Take the prefilled message out again, unless the user edited it.
            let unchanged = self.subject.read(cx).value().as_ref() == subject
                && self.description.read(cx).value().as_ref() == body;
            if unchanged {
                self.subject
                    .update(cx, |input, cx| input.set_value("", window, cx));
                self.description
                    .update(cx, |input, cx| input.set_value("", window, cx));
            }
        }
        cx.notify();
    }

    pub(super) fn render_commit_box(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let staged = self.staged.rows.len();
        let verdict = self.can_commit(cx);
        // Why Commit is off is its tooltip; the line beside it only counts what goes in.
        let hint = (staged > 0).then(|| fl!("commit-staged-hint", count = staged));
        // Git's convention keeps a subject within 50 characters, 72 at most.
        let subject_length = self.subject.read(cx).value().chars().count();
        let length = (subject_length > 0).then(|| {
            div()
                .text_xs()
                .text_color(if subject_length > 72 {
                    theme.danger
                } else if subject_length > 50 {
                    theme.warning
                } else {
                    theme.muted_foreground
                })
                .child(subject_length.to_string())
        });
        let ai_button = self.render_ai_button(cx);
        let ai_footer = self.render_ai_footer(cx);
        let ai_candidates = self.render_ai_candidates(cx);
        let content = v_flex()
            .w_full()
            .gap_2()
            .child(Input::new(&self.subject).small().suffix(
                h_flex().gap_1().children(length).children(ai_button).when(
                    !self.recent_messages.is_empty(),
                    |input| {
                        let view = cx.entity();
                        let messages = self.recent_messages.clone();
                        input.child(
                            Button::new("recent-messages")
                                .ghost()
                                .xsmall()
                                .icon(Ph::ClockCounterClockwise)
                                .accessibility_label(fl!("commit-recent-messages"))
                                .tooltip(fl!("commit-recent-messages"))
                                .dropdown_menu(move |menu, _, _| {
                                    messages.iter().fold(menu, |menu, message| {
                                        let subject = message.lines().next().unwrap_or_default();
                                        let label: String = if subject.chars().count() > 72 {
                                            subject.chars().take(71).chain(['…']).collect()
                                        } else {
                                            subject.to_owned()
                                        };
                                        let (view, message) = (view.clone(), message.clone());
                                        menu.item(PopupMenuItem::new(label).on_click(
                                            move |_, window, cx| {
                                                view.update(cx, |this, cx| {
                                                    this.use_message(&message, window, cx)
                                                });
                                            },
                                        ))
                                    })
                                }),
                        )
                    },
                ),
            ))
            .child(Textarea::new(&self.description).small())
            .children(ai_candidates)
            .children(ai_footer)
            .child(
                h_flex()
                    .gap_3()
                    .child(
                        Checkbox::new("amend")
                            .label(fl!("commit-amend"))
                            .checked(self.amend)
                            .on_click(cx.listener(|this, checked: &bool, window, cx| {
                                this.set_amend(*checked, window, cx);
                            })),
                    )
                    .child(
                        div()
                            .flex_1()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .children(hint),
                    )
                    .child(
                        // Always the primary action; faded while it cannot commit, and
                        // `commit` refuses then. Not `disabled`, which would also drop the
                        // tooltip that says why.
                        Button::new("commit")
                            .primary()
                            .small()
                            .label(fl!("commit-button"))
                            .loading(self.committing)
                            .when(verdict.is_err(), |button| button.opacity(0.6))
                            .tooltip(match &verdict {
                                Ok(()) => {
                                    crate::i18n::fl_os!("commit-tooltip", "commit-tooltip-macos")
                                }
                                Err(reason) => reason.clone(),
                            })
                            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                                this.commit(window, cx);
                            })),
                    ),
            );
        div()
            .flex_none()
            .p_2()
            .border_t_1()
            .border_color(theme.border)
            .bg(theme.background)
            .child(content)
            .into_any_element()
    }
}
