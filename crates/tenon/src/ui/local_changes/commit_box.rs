//! The commit box (the kit's `CommitBox`): message inputs, Amend, recent messages and
//! committing.

use crate::ui::icons::Ph;
use gpui_kit::component::h_flex;
use gpui_kit::{
    AnyElement, App, ClickEvent, Context, IntoElement, ParentElement as _, SharedString,
    Styled as _, Window, prelude::FluentBuilder as _,
};
use tenon_kit::controls::ButtonKind;
use tenon_kit::form::CommitBox;
use tenon_kit::menu::{DropdownButton, Menu, MenuItem};
use tenon_model::Operation;

use super::{LocalChangesView, PushCommitted};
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

    /// With nothing staged (and no amend), Commit takes every change: the unstaged paths
    /// it stages first. Empty when something is staged, or a conflict is still open.
    pub(super) fn commit_all_paths(&self) -> Vec<String> {
        if !self.staged.rows.is_empty() || self.amend {
            return Vec::new();
        }
        if self.unstaged.rows.iter().any(|row| row.code == "U") {
            return Vec::new();
        }
        self.unstaged
            .rows
            .iter()
            .map(|row| row.path.clone())
            .collect()
    }

    pub(super) fn can_commit(&self, cx: &App) -> Result<(), String> {
        if self.subject.read(cx).value().trim().is_empty() {
            return Err(fl!("commit-disabled-no-subject"));
        }
        if self.staged.rows.is_empty() && !self.amend && self.commit_all_paths().is_empty() {
            return Err(fl!("commit-disabled-nothing-staged"));
        }
        if self.ai_running() {
            return Err(fl!("commit-disabled-ai-running"));
        }
        Ok(())
    }

    /// Commits; with `push` the repository view pushes the branch once that worked.
    pub(super) fn commit(&mut self, push: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.committing || self.can_commit(cx).is_err() {
            return;
        }
        self.committing = true;
        cx.notify();
        let stage = self.commit_all_paths();
        let operation = Operation::Commit {
            message: self.commit_message(cx),
            amend: self.amend,
        };
        let repo = self.repo.clone();
        cx.spawn_in(window, async move |this, cx| {
            // Commit all: stage everything first, then commit what is staged.
            let staged = stage.is_empty()
                || match cx
                    .update(|window, cx| repo.run(Operation::Stage { paths: stage }, window, cx))
                {
                    Ok(task) => task.await,
                    Err(_) => false,
                };
            let succeeded = staged
                && match cx.update(|window, cx| repo.run(operation, window, cx)) {
                    Ok(task) => task.await,
                    Err(_) => false,
                };
            let _ = this.update_in(cx, |this, window, cx| {
                this.committing = false;
                if succeeded {
                    this.clear_ai();
                    this.amend = false;
                    this.amend_prefill = None;
                    if push {
                        cx.emit(PushCommitted);
                    }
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
        let staged = self.staged.rows.len();
        let commit_all = self.commit_all_paths().len();
        let verdict = self.can_commit(cx);
        // The button says what a click commits; why it is off is its tooltip.
        let commit_label = if self.amend {
            fl!("commit-amend-button")
        } else if commit_all > 0 {
            fl!("commit-all-button", count = commit_all)
        } else if staged > 0 {
            fl!("commit-staged-button", count = staged)
        } else {
            fl!("commit-button")
        };
        let push_view = cx.entity().downgrade();
        let more = Menu::new().item(
            MenuItem::new(fl!("commit-and-push"))
                .icon(Ph::ArrowLineUp)
                // Without a remote there is nowhere to push; the first commit of a branch
                // that does not exist yet is published from the toolbar.
                .disabled(self.remote_urls.is_empty() || self.head_commit.is_none())
                .on_click(move |_, window, cx| {
                    let _ = push_view.update(cx, |this, cx| this.commit(true, window, cx));
                }),
        );
        let ai_button = self.render_ai_button(cx);
        let ai_footer = self.render_ai_footer(cx);
        let ai_candidates = self.render_ai_candidates(cx);
        let recent = (!self.recent_messages.is_empty()).then(|| {
            let view = cx.entity();
            let menu = self
                .recent_messages
                .iter()
                .fold(Menu::new(), |menu, message| {
                    let subject = message.lines().next().unwrap_or_default();
                    let label: String = if subject.chars().count() > 72 {
                        subject.chars().take(71).chain(['…']).collect()
                    } else {
                        subject.to_owned()
                    };
                    let (view, message) = (view.clone(), message.clone());
                    menu.item(MenuItem::new(label).on_click(move |_, window, cx| {
                        view.update(cx, |this, cx| this.use_message(&message, window, cx));
                    }))
                });
            DropdownButton::new("recent-messages", menu)
                .kind(ButtonKind::Ghost)
                .xsmall()
                .icon(Ph::ClockCounterClockwise)
                .tooltip(fl!("commit-recent-messages"))
        });
        let amend_view = cx.entity().downgrade();
        // Always the primary action; faded while it cannot commit (the box refuses the click
        // then), keeping the tooltip that says why.
        CommitBox::new(
            "commit-box",
            &self.subject,
            &self.description,
            fl!("commit-subject-placeholder"),
            fl!("commit-description-placeholder"),
            commit_label,
        )
        .subject_suffix(h_flex().gap_1().children(recent))
        .when_some(ai_button, |this, button| this.before_commit(button))
        .when_some(ai_candidates, |this, candidates| this.assist(candidates))
        .when_some(ai_footer, |this, footer| this.assist(footer))
        .amend(
            fl!("commit-amend"),
            self.amend,
            move |checked, window, cx| {
                let _ = amend_view.update(cx, |this, cx| this.set_amend(checked, window, cx));
            },
        )
        .split(fl!("commit-more"), more)
        .commit_tooltip(crate::i18n::fl_os!(
            "commit-tooltip",
            "commit-tooltip-macos"
        ))
        .blocked(verdict.err().map(SharedString::from))
        .loading(self.committing)
        .on_commit(cx.listener(|this, _: &ClickEvent, window, cx| {
            this.commit(false, window, cx);
        }))
        .into_any_element()
    }
}
