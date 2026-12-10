//! The interactive rebase dialog: the commits after the chosen one, each with an action
//! (pick, reword, edit, squash, fixup, drop), reorderable, then run in one go.

use crate::ui::icons::Ph;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Sizable as _, WindowExt as _,
    button::{Button, ButtonVariants as _},
    dialog::{DialogAction, DialogClose, DialogFooter},
    h_flex,
    input::{Textarea, TextareaState},
    menu::{DropdownMenu as _, PopupMenuItem},
    scroll::ScrollableElement as _,
    v_flex,
};
use gpui_kit::{
    App, AppContext as _, Context, ElementId, Entity, InteractiveElement as _, IntoElement,
    MouseButton, ParentElement as _, Render, SharedString, Styled as _, Window, div,
    prelude::FluentBuilder as _,
};
use tenon_model::{CommitId, CommitSummary, Operation, RebaseAction, RebaseStep};

use super::repo::RepoHandle;
use crate::i18n::fl;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Action {
    Pick,
    Reword,
    Edit,
    Squash,
    Fixup,
    Drop,
}

const ACTIONS: [Action; 6] = [
    Action::Pick,
    Action::Reword,
    Action::Edit,
    Action::Squash,
    Action::Fixup,
    Action::Drop,
];

impl Action {
    fn label(self) -> String {
        match self {
            Action::Pick => fl!("rebase-pick"),
            Action::Reword => fl!("rebase-reword"),
            Action::Edit => fl!("rebase-edit"),
            Action::Squash => fl!("rebase-squash"),
            Action::Fixup => fl!("rebase-fixup"),
            Action::Drop => fl!("rebase-drop"),
        }
    }

    /// Squash and fixup meld into the commit before, so the first kept commit cannot use
    /// them.
    fn melds(self) -> bool {
        matches!(self, Action::Squash | Action::Fixup)
    }
}

struct Row {
    commit: CommitSummary,
    action: Action,
    /// The new message, once the row is set to reword.
    message: Option<Entity<TextareaState>>,
}

/// The editable plan, rendered inside the dialog.
pub(super) struct RebasePlan {
    repo: RepoHandle,
    onto: CommitId,
    rows: Vec<Row>,
}

/// Loads the commits after `onto` and opens the dialog.
pub(super) fn open(repo: RepoHandle, onto: CommitId, window: &mut Window, cx: &mut App) {
    let task = {
        let onto = onto.clone();
        repo.call(cx, move |backend, id| backend.rebase_commits(id, onto))
    };
    window
        .spawn(cx, async move |cx| {
            let result = task.await;
            let _ = cx.update(|window, cx| match result {
                Ok(commits) if commits.is_empty() => {
                    window.push_notification(fl!("rebase-nothing"), cx);
                }
                Ok(commits) => show(repo, onto, commits, window, cx),
                Err(error) => window.push_notification(
                    gpui_kit::component::notification::Notification::error(crate::text::error(
                        &error,
                    )),
                    cx,
                ),
            });
        })
        .detach();
}

fn show(
    repo: RepoHandle,
    onto: CommitId,
    commits: Vec<CommitSummary>,
    window: &mut Window,
    cx: &mut App,
) {
    let plan = cx.new(|_| RebasePlan {
        repo,
        onto,
        rows: commits
            .into_iter()
            .map(|commit| Row {
                commit,
                action: Action::Pick,
                message: None,
            })
            .collect(),
    });
    window.open_dialog(cx, move |dialog, _, cx| {
        let ok_plan = plan.clone();
        dialog
            .title(fl!("rebase-title"))
            .w(super::theme::zoomed(760., cx))
            .child(plan.clone())
            .footer(
                DialogFooter::new()
                    .child(super::dialogs::slot(DialogClose::new().child(
                        Button::new("cancel").label(fl!("dialog-cancel")).outline(),
                    )))
                    .child(super::dialogs::slot(
                        DialogAction::new()
                            .child(Button::new("ok").label(fl!("rebase-start")).primary()),
                    )),
            )
            .on_ok(move |_, window, cx| {
                let plan = ok_plan.read(cx);
                if plan.problem().is_some() {
                    return false;
                }
                let operation = plan.operation(cx);
                plan.repo.run(operation, window, cx).detach();
                true
            })
    });
}

impl RebasePlan {
    /// Why the plan cannot run, if it cannot.
    fn problem(&self) -> Option<String> {
        let first_kept = self.rows.iter().find(|row| row.action != Action::Drop);
        match first_kept {
            None => Some(fl!("rebase-problem-all-dropped")),
            Some(row) if row.action.melds() => Some(fl!("rebase-problem-first-melds")),
            _ => None,
        }
    }

    fn operation(&self, cx: &App) -> Operation {
        let steps = self
            .rows
            .iter()
            .map(|row| RebaseStep {
                id: row.commit.id.clone(),
                action: match row.action {
                    Action::Pick => RebaseAction::Pick,
                    Action::Reword => RebaseAction::Reword {
                        message: row
                            .message
                            .as_ref()
                            .map(|input| input.read(cx).value().to_string())
                            .filter(|message| !message.trim().is_empty())
                            .unwrap_or_else(|| row.commit.summary.clone()),
                    },
                    Action::Edit => RebaseAction::Edit,
                    Action::Squash => RebaseAction::Squash,
                    Action::Fixup => RebaseAction::Fixup,
                    Action::Drop => RebaseAction::Drop,
                },
            })
            .collect();
        Operation::InteractiveRebase {
            onto: self.onto.clone(),
            steps,
        }
    }

    fn set_action(
        &mut self,
        ix: usize,
        action: Action,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(row) = self.rows.get_mut(ix) else {
            return;
        };
        row.action = action;
        if action == Action::Reword && row.message.is_none() {
            let input = cx.new(|cx| {
                TextareaState::new(window, cx)
                    .auto_grow(1, 6)
                    .default_value(row.commit.summary.clone())
            });
            row.message = Some(input.clone());
            // Start from the full message, body included, once it is loaded.
            let id = row.commit.id.clone();
            let task = self
                .repo
                .call(cx, move |backend, repo| backend.commit_details(repo, id));
            cx.spawn_in(window, async move |_, cx| {
                if let Ok(details) = task.await {
                    let _ = cx.update(|window, cx| {
                        input.update(cx, |input, cx| {
                            input.set_value(details.message.trim_end().to_owned(), window, cx);
                        });
                    });
                }
            })
            .detach();
        }
        cx.notify();
    }

    fn move_row(&mut self, ix: usize, up: bool, cx: &mut Context<Self>) {
        let other = if up { ix.checked_sub(1) } else { Some(ix + 1) };
        if let Some(other) = other.filter(|other| *other < self.rows.len()) {
            self.rows.swap(ix, other);
            cx.notify();
        }
    }
}

impl Render for RebasePlan {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let count = self.rows.len();
        let commit_count = u64::try_from(count).unwrap_or(u64::MAX);
        let problem = self.problem();
        let entity = cx.entity();
        let rows = self.rows.iter().enumerate().map(|(ix, row)| {
            let action = row.action;
            let dropped = action == Action::Drop;
            let menu_entity = entity.clone();
            let action_button = Button::new(ElementId::NamedInteger("action".into(), ix as u64))
                .outline()
                .xsmall()
                .w(gpui_kit::rems(6.))
                .label(action.label())
                .dropdown_menu(move |menu, _, _| {
                    ACTIONS.iter().fold(menu, |menu, &choice| {
                        let entity = menu_entity.clone();
                        menu.item(
                            PopupMenuItem::new(choice.label())
                                .checked(choice == action)
                                .on_click(move |_, window, cx| {
                                    entity.update(cx, |plan, cx| {
                                        plan.set_action(ix, choice, window, cx)
                                    });
                                }),
                        )
                    })
                });
            let up = {
                let entity = entity.clone();
                Button::new(ElementId::NamedInteger("up".into(), ix as u64))
                    .ghost()
                    .xsmall()
                    .icon(Ph::ArrowUp)
                    .tooltip(fl!("rebase-move-up"))
                    .disabled(ix == 0)
                    .on_click(move |_, _, cx| {
                        entity.update(cx, |plan, cx| plan.move_row(ix, true, cx));
                    })
            };
            let down = {
                let entity = entity.clone();
                Button::new(ElementId::NamedInteger("down".into(), ix as u64))
                    .ghost()
                    .xsmall()
                    .icon(Ph::ArrowDown)
                    .tooltip(fl!("rebase-move-down"))
                    .disabled(ix + 1 == count)
                    .on_click(move |_, _, cx| {
                        entity.update(cx, |plan, cx| plan.move_row(ix, false, cx));
                    })
            };
            v_flex()
                .id(ElementId::NamedInteger("rebase-row".into(), ix as u64))
                .py_1()
                .gap_1()
                .border_b_1()
                .border_color(theme.border)
                .child(
                    h_flex()
                        .h_7()
                        .gap_2()
                        .child(
                            div()
                                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                .child(action_button),
                        )
                        .child(
                            div()
                                .flex_none()
                                .text_xs()
                                .font_family(theme.mono_font_family.clone())
                                .text_color(theme.muted_foreground)
                                .child(SharedString::from(row.commit.id.short(7).to_owned())),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_sm()
                                .when(dropped, |this| {
                                    this.line_through().text_color(theme.muted_foreground)
                                })
                                .child(SharedString::from(row.commit.summary.clone())),
                        )
                        .child(
                            div()
                                .flex_none()
                                .text_xs()
                                .text_color(theme.muted_foreground)
                                .child(SharedString::from(row.commit.author.name.clone())),
                        )
                        .child(up)
                        .child(down),
                )
                .when_some(
                    row.message.clone().filter(|_| action == Action::Reword),
                    |this, input| {
                        this.child(
                            div()
                                .pl(gpui_kit::rems(6.5))
                                .child(Textarea::new(&input).small()),
                        )
                    },
                )
        });
        let _ = window;
        v_flex()
            .gap_2()
            .child(
                div()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child(fl!("rebase-description", count = commit_count)),
            )
            .child(
                v_flex()
                    .id("rebase-rows")
                    .max_h(gpui_kit::rems(28.))
                    .overflow_y_scrollbar()
                    .children(rows),
            )
            .when_some(problem, |this, problem| {
                this.child(div().text_sm().text_color(theme.danger).child(problem))
            })
    }
}
