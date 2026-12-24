//! The commit box (the kit's `CommitBox`): message inputs, Amend, recent messages and
//! committing.

use std::time::{Duration, Instant};

use crate::ui::icons::Ph;
use gpui_kit::component::h_flex;
use gpui_kit::{
    AnyElement, App, ClickEvent, Context, Focusable as _, InteractiveElement as _, IntoElement,
    KeyDownEvent, ParentElement as _, Pixels, SharedString, Styled as _, Window, canvas, div,
    prelude::FluentBuilder as _,
};
use tenon_kit::controls::ButtonKind;
use tenon_kit::form::CommitBox;
use tenon_kit::menu::{DropdownButton, Menu, MenuItem};
use tenon_model::Operation;

use super::{LocalChangesView, PushCommitted};
use crate::changes::Section;
use crate::i18n::fl;

/// How long a second click can follow the first, and how far from it.
const DOUBLE_CLICK: Duration = Duration::from_millis(500);
const DOUBLE_CLICK_DISTANCE: f64 = 4.;

impl LocalChangesView {
    /// The height notifications leave free above the status bar.
    pub(in crate::ui) fn commit_box_height(&self) -> Pixels {
        self.commit_box_height
    }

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
                    // The box closes; the next message starts at the subject.
                    this.message_open = None;
                    if this.description.focus_handle(cx).is_focused(window) {
                        this.subject.focus_handle(cx).focus(window, cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn has_message(&self, cx: &App) -> bool {
        !self.subject.read(cx).value().is_empty() || !self.description.read(cx).value().is_empty()
    }

    /// Opens the commit box, for a click or Enter on the subject. Focus alone does not: F6
    /// only passes by.
    pub(super) fn open_message(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.message_open
            .get_or_insert_with(|| (Instant::now(), window.mouse_position()));
        cx.notify();
    }

    /// Folds the commit box to its one row, unless there is a message in it.
    pub(super) fn close_message(&mut self, cx: &mut Context<Self>) {
        if self.message_open.take().is_some() {
            cx.notify();
        }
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
        // Open it takes height from the diff, so that comes with the message.
        let open =
            self.message_open.is_some() || self.amend || self.ai_running() || self.has_message(cx);
        let amend_view = cx.entity().downgrade();
        let press_view = amend_view.clone();
        // Always the primary action; faded while it cannot commit (the box refuses the click
        // then), keeping the tooltip that says why.
        let commit_box = CommitBox::new(
            "commit-box",
            &self.subject,
            &self.description,
            fl!("commit-subject-placeholder"),
            fl!("commit-description-placeholder"),
            commit_label,
        )
        .open(open)
        .on_subject_press(move |window, cx| {
            let _ = press_view.update(cx, |this, cx| this.open_message(window, cx));
        })
        .subject_suffix(h_flex().gap_1().children(recent))
        .when_some(ai_button, |this, button| this.before_commit(button))
        .when_some(ai_candidates, |this, candidates| this.assist(candidates))
        .when_some(ai_footer, |this, footer| this.assist(footer))
        .amend(
            fl!("commit-amend"),
            self.amend,
            move |checked, window, cx| {
                let _ = amend_view.update(cx, |this, cx| {
                    // A double click on the folded box: opening put Amend under the pointer.
                    let double_click = this.message_open.is_some_and(|(since, at)| {
                        since.elapsed() < DOUBLE_CLICK
                            && (window.mouse_position() - at).magnitude() < DOUBLE_CLICK_DISTANCE
                    });
                    if !double_click {
                        this.set_amend(checked, window, cx);
                    }
                    // A click takes the focus from the message, which comes next.
                    if !window.last_input_was_keyboard() {
                        this.subject.focus_handle(cx).focus(window, cx);
                    }
                });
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
        }));
        let measured = cx.entity().downgrade();
        // Esc leaves the box for the file list, which folds it while it is empty.
        div()
            .flex_none()
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" && !event.keystroke.modifiers.modified() {
                    this.close_message(cx);
                    this.focus_list(Section::Unstaged, window, cx);
                    cx.stop_propagation();
                }
            }))
            .relative()
            .child(commit_box)
            .child(
                canvas(
                    move |bounds, window, cx| {
                        let height = bounds.size.height;
                        let known = measured.read_with(cx, |this, _| this.commit_box_height);
                        if known.is_ok_and(|known| known != height) {
                            let measured = measured.clone();
                            window.on_next_frame(move |_, cx| {
                                let _ = measured.update(cx, |this, cx| {
                                    this.commit_box_height = height;
                                    cx.notify();
                                });
                            });
                        }
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .size_full(),
            )
            .into_any_element()
    }
}
