//! `git bisect run` from the bisect band: ask for the command that decides each step, run
//! it as a write operation (cancellable, through the WSL agent too) and say what it found.

use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _, WindowExt as _, button::Button, h_flex, spinner::Spinner,
};
use gpui_kit::{ClickEvent, Context, IntoElement, ParentElement as _, Styled as _, Window, div};
use tenon_model::{ErrorKind, Operation};

use super::RepoView;
use crate::i18n::fl;
use crate::ui::dialogs;
use crate::ui::icons::Ph;
use crate::ui::repo::next_op_id;
use crate::ui::tasks;
use crate::ui::toast;

impl RepoView {
    /// Asks for the command line that decides each step, then runs it.
    pub(super) fn ask_bisect_run(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.bisect_run.is_some() {
            return;
        }
        let view = cx.entity();
        dialogs::prompt(
            window,
            cx,
            fl!("bisect-run-title"),
            Some(fl!("bisect-run-hint")),
            self.bisect_command.clone(),
            fl!("bisect-run-ok"),
            move |command, window, cx| {
                view.update(cx, |this, cx| this.start_bisect_run(command, window, cx));
            },
        );
    }

    /// Runs `git bisect run` with `command`. When git names the first bad commit, History
    /// selects it, as when it is found by hand.
    fn start_bisect_run(&mut self, command: String, window: &mut Window, cx: &mut Context<Self>) {
        if self.bisect_run.is_some() {
            return;
        }
        self.bisect_command = command.clone();
        let op = next_op_id();
        self.bisect_run = Some(op);
        let operation = Operation::BisectRun { command };
        let run = self
            .handle
            .call(cx, move |backend, id| backend.run(id, op, operation));
        let handle = self.handle.clone();
        let history = self.history.downgrade();
        let view = cx.weak_entity();
        // Listed while the command runs; the task ends with this future.
        let task = tasks::NewTask::new(fl!("tasks-bisect"))
            .icon(Ph::BugBeetle)
            .repo(tasks::TaskRepo::of(&self.handle))
            .cancel(move |_, cx| {
                let _ = view.update(cx, |this, cx| this.cancel_bisect_run(cx));
            })
            .start(cx);
        cx.spawn_in(window, async move |this, cx| {
            let result = run.await;
            let _ = this.update_in(cx, |this, _, cx| {
                task.finish(cx);
                if this.bisect_run == Some(op) {
                    this.bisect_run = None;
                    cx.notify();
                }
            });
            match result {
                Ok(()) => {
                    // git printed the commit while it ran; its log keeps it.
                    let args = vec!["bisect".to_owned(), "log".to_owned()];
                    let Ok(log) = cx.update(|_, cx| {
                        handle.call(cx, move |backend, id| {
                            backend.run_git(id, next_op_id(), args)
                        })
                    }) else {
                        return;
                    };
                    let log = log.await;
                    let _ =
                        cx.update(
                            |window, cx| match log.map(|log| crate::bisect::outcome(&log)) {
                                Ok(crate::bisect::Outcome::Found { commit, subject }) => {
                                    let toast = super::bisect_found(&history, commit, subject, cx);
                                    window.push_notification(toast, cx);
                                }
                                Ok(_) => {
                                    tracing::warn!("bisect run ended without a first bad commit")
                                }
                                Err(error) => window.push_notification(toast::failure(&error), cx),
                            },
                        );
                }
                Err(error) if error.kind == ErrorKind::Cancelled => {
                    let _ = cx.update(|window, cx| {
                        window.push_notification(toast::warning(fl!("bisect-run-cancelled")), cx);
                    });
                }
                Err(error) => {
                    tracing::warn!("bisect run failed: {error}");
                    let _ = cx.update(|window, cx| {
                        window.push_notification(toast::failure(&error), cx);
                    });
                }
            }
        })
        .detach();
        cx.notify();
    }

    /// Stops the command and the `git bisect run` around it; the bisect stays on.
    fn cancel_bisect_run(&self, cx: &mut Context<Self>) {
        if let Some(op) = self.bisect_run {
            self.handle.cancel(op, cx);
        }
    }

    /// The bisect band while a command decides the steps: a spinner and Cancel.
    pub(super) fn render_bisect_run_band(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        h_flex()
            .flex_none()
            .h_9()
            .px_3()
            .gap_2()
            .border_b_1()
            .border_color(theme.border)
            .bg(theme.warning.opacity(0.08))
            .text_sm()
            .child(Icon::new(Ph::BugBeetle).size_4().text_color(theme.warning))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(fl!("bisect-running")),
            )
            .child(Spinner::new().small())
            .child(
                Button::new("bisect-run-cancel")
                    .small()
                    .outline()
                    .label(fl!("bisect-run-cancel"))
                    .on_click(
                        cx.listener(|this, _: &ClickEvent, _, cx| this.cancel_bisect_run(cx)),
                    ),
            )
    }
}
