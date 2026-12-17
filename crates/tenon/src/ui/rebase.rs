//! The interactive rebase dialog: the commits after the chosen one, each with an action
//! (pick, reword, edit, squash, fixup, drop), reorderable, then run in one go.

use crate::ui::icons::Ph;
use crate::ui::toast::ToastExt as _;
use gpui_kit::component::{ActiveTheme as _, WindowExt as _, input::TextareaState, v_flex};
use gpui_kit::{
    App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, MouseButton,
    ParentElement as _, Render, SharedString, Styled as _, Window, div,
    prelude::FluentBuilder as _,
};
use tenon_backend::git_commands::command_lines;
use tenon_kit::feedback::{Callout, Kind};
use tenon_kit::form::{ActionSelect, TextArea};
use tenon_kit::foundations::text;
use tenon_kit::git::ShortSha;
use tenon_kit::layout::ScrollArea;
use tenon_kit::tree::ReorderRow;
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

    /// The word git's todo list uses for it.
    fn keyword(self) -> &'static str {
        match self {
            Action::Pick => "pick",
            Action::Reword => "reword",
            Action::Edit => "edit",
            Action::Squash => "squash",
            Action::Fixup => "fixup",
            Action::Drop => "drop",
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
        repo.call(cx, move |backend, id| {
            backend.rebase_commits(id, Some(onto))
        })
    };
    window
        .spawn(cx, async move |cx| {
            let result = task.await;
            let _ = cx.update(|window, cx| match result {
                Ok(commits) if commits.is_empty() => {
                    window.push_toast(fl!("rebase-nothing"), cx);
                }
                Ok(commits) => show(repo, onto, commits, window, cx),
                Err(error) => window.push_toast(super::toast::failure(&error), cx),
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
            .title(super::dialogs::heading_with(
                Ph::GitMerge,
                fl!("rebase-title"),
                Some(fl!("rebase-hint").into()),
                cx,
            ))
            .w(super::dialogs::wide_width(cx))
            .child(plan.clone())
            .footer(super::dialogs::footer(fl!("rebase-start"), true, false))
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
            onto: Some(self.onto.clone()),
            steps,
        }
    }

    /// The todo list as git shows it in its editor. (A reword is written as a pick plus an
    /// `exec` that sets the new message, which does the same.)
    fn todo(&self) -> Vec<String> {
        self.rows
            .iter()
            .map(|row| {
                format!(
                    "{} {} {}",
                    row.action.keyword(),
                    row.commit.id.short(7),
                    row.commit.summary
                )
            })
            .collect()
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

    /// Moves the row at `from` to position `to` (a neighbour for the buttons, any row for a
    /// drag).
    fn move_row(&mut self, from: usize, to: usize, cx: &mut Context<Self>) {
        if from != to && from < self.rows.len() && to < self.rows.len() {
            let row = self.rows.remove(from);
            self.rows.insert(to, row);
            cx.notify();
        }
    }
}

impl Render for RebasePlan {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let count = self.rows.len();
        let commit_count = u64::try_from(count).unwrap_or(u64::MAX);
        let problem = self.problem();
        let entity = cx.entity();
        let rows = self.rows.iter().enumerate().map(|(ix, row)| {
            let action = row.action;
            let dropped = action == Action::Drop;
            let select_entity = entity.clone();
            let move_entity = entity.clone();
            let selected = ACTIONS.iter().position(|a| *a == action).unwrap_or(0);
            let action_select = ActionSelect::new(
                ("action", ix),
                action.label(),
                ACTIONS.iter().map(|choice| choice.label()),
                selected,
            )
            .on_change(move |choice, window, cx| {
                if let Some(&choice) = ACTIONS.get(choice) {
                    select_entity.update(cx, |plan, cx| plan.set_action(ix, choice, window, cx));
                }
            });
            let summary = SharedString::from(row.commit.summary.clone());
            let reorder = ReorderRow::new(("rebase-row", ix), ix, count)
                .group("rebase-rows")
                .numbered(false)
                .labels(
                    fl!("rebase-move-up"),
                    fl!("rebase-move-down"),
                    fl!("rebase-drag"),
                )
                .ghost_label(summary.clone())
                .button_ids(("up", ix), ("down", ix))
                .on_move(move |from, to, _, cx| {
                    move_entity.update(cx, |plan, cx| plan.move_row(from, to, cx));
                })
                .child(
                    div()
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(action_select),
                )
                .child(ShortSha::new(("rebase-sha", ix), row.commit.id.0.clone()).length(7))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_sm()
                        .when(dropped, |this| {
                            this.line_through().text_color(cx.theme().muted_foreground)
                        })
                        .child(summary),
                )
                .child(text::caption(row.commit.author.name.clone(), cx).flex_none());
            v_flex().child(reorder).when_some(
                row.message.clone().filter(|_| action == Action::Reword),
                |this, input| {
                    this.child(
                        div().pl(gpui_kit::rems(6.5)).py_1().child(
                            TextArea::new(
                                ("rebase-message", ix),
                                &input,
                                row.commit.summary.clone(),
                            )
                            .small(),
                        ),
                    )
                },
            )
        });
        v_flex()
            .gap_2()
            .child(text::muted(
                fl!("rebase-description", count = commit_count),
                cx,
            ))
            .child(
                ScrollArea::new("rebase-rows")
                    .fit()
                    .max_h(gpui_kit::rems(28.))
                    .children(rows),
            )
            .map(|this| match problem {
                Some(problem) => this.child(Callout::new("rebase-problem", Kind::Danger, problem)),
                None => {
                    let command = command_lines(&self.operation(cx)).unwrap_or_default();
                    this.child(super::dialogs::will_run(command, cx)).child(
                        super::dialogs::code_block(fl!("rebase-todo"), self.todo(), None, cx),
                    )
                }
            })
    }
}

/// A one-commit change from the commit menu, done as an interactive rebase that picks
/// every other commit as it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Quick {
    Reword,
    Edit,
    SquashIntoParent,
    FixupIntoParent,
    Drop,
}

impl Quick {
    /// Squash and fixup meld the commit into its parent.
    fn melds(self) -> bool {
        matches!(self, Quick::SquashIntoParent | Quick::FixupIntoParent)
    }
}

/// The commit a [`Quick`] action is for.
pub(super) struct QuickTarget {
    pub commit: CommitId,
    /// `None` for the root commit.
    pub parent: Option<CommitId>,
    /// The parent's parent, `None` when the parent is the root commit. Squash and fixup
    /// rebase from it, the rest from `parent`; `None` rebases from the root.
    pub grandparent: Option<CommitId>,
    /// The current message, offered for rewording.
    pub message: String,
}

/// Runs `quick` on `target.commit`.
pub(super) fn quick(
    repo: RepoHandle,
    target: QuickTarget,
    quick: Quick,
    window: &mut Window,
    cx: &mut App,
) {
    let QuickTarget {
        commit,
        parent,
        grandparent,
        message,
    } = target;
    let onto = if quick.melds() {
        if parent.is_none() {
            return;
        }
        grandparent
    } else {
        parent.clone()
    };
    let commits = {
        let onto = onto.clone();
        repo.call(cx, move |backend, id| backend.rebase_commits(id, onto))
    };
    // A squash offers both messages to edit, the parent's in full.
    let parent_message = match (quick, parent) {
        (Quick::SquashIntoParent, Some(parent)) => Some(repo.call(cx, move |backend, id| {
            backend
                .commit_details(id, parent)
                .map(|details| details.message)
        })),
        _ => None,
    };
    window
        .spawn(cx, async move |cx| {
            let commits = commits.await;
            let parent_message = match parent_message {
                Some(task) => Some(task.await),
                None => None,
            };
            let _ = cx.update(|window, cx| {
                let failed = |error: &tenon_model::Error, window: &mut Window, cx: &mut App| {
                    window.push_toast(super::toast::failure(error), cx);
                };
                let commits = match commits {
                    Ok(commits) => commits,
                    Err(error) => return failed(&error, window, cx),
                };
                let parent_message = match parent_message.transpose() {
                    Ok(message) => message,
                    Err(error) => return failed(&error, window, cx),
                };
                // The commit (and for melding, its parent right before it) has to be on
                // the current branch.
                let position = commits.iter().position(|summary| summary.id == commit);
                let Some(ix) = position.filter(|&ix| !quick.melds() || ix > 0) else {
                    window.push_toast(fl!("rebase-quick-not-on-branch"), cx);
                    return;
                };
                let subject = commits[ix].summary.clone();
                // Every commit picked as it is, except the ones `change` sets.
                let plan = move |change: &dyn Fn(usize) -> Option<RebaseAction>| -> Operation {
                    Operation::InteractiveRebase {
                        onto: onto.clone(),
                        steps: commits
                            .iter()
                            .enumerate()
                            .map(|(i, summary)| RebaseStep {
                                id: summary.id.clone(),
                                action: change(i).unwrap_or(RebaseAction::Pick),
                            })
                            .collect(),
                    }
                };
                let only =
                    move |action: RebaseAction| move |i: usize| (i == ix).then(|| action.clone());
                match quick {
                    Quick::Reword => super::dialogs::prompt_message(
                        window,
                        cx,
                        fl!("commit-reword-title"),
                        message.clone(),
                        fl!("commit-reword-ok"),
                        move |message, window, cx| {
                            if message.trim().is_empty() {
                                return;
                            }
                            let operation = plan(&only(RebaseAction::Reword { message }));
                            repo.run(operation, window, cx).detach();
                        },
                    ),
                    Quick::SquashIntoParent => {
                        let parent_message = parent_message.unwrap_or_default();
                        let combined =
                            format!("{}\n\n{}", parent_message.trim_end(), message.trim());
                        super::dialogs::prompt_message(
                            window,
                            cx,
                            fl!("rebase-squash-title"),
                            combined,
                            fl!("rebase-squash-ok"),
                            move |message, window, cx| {
                                if message.trim().is_empty() {
                                    return;
                                }
                                // The parent takes the new message, then the commit melds
                                // into it keeping that message.
                                let operation = plan(&|i: usize| {
                                    if i + 1 == ix {
                                        Some(RebaseAction::Reword {
                                            message: message.clone(),
                                        })
                                    } else {
                                        (i == ix).then_some(RebaseAction::Fixup)
                                    }
                                });
                                repo.run(operation, window, cx).detach();
                            },
                        );
                    }
                    Quick::Drop => {
                        let short = commit.short(7).to_owned();
                        super::dialogs::confirm(
                            window,
                            cx,
                            fl!("rebase-drop-title"),
                            fl!(
                                "rebase-drop-description",
                                commit = short.as_str(),
                                subject = subject.as_str()
                            ),
                            fl!("rebase-drop-ok"),
                            true,
                            move |window, cx| {
                                let operation = plan(&only(RebaseAction::Drop));
                                repo.run(operation, window, cx).detach();
                            },
                        );
                    }
                    Quick::Edit => {
                        repo.run(plan(&only(RebaseAction::Edit)), window, cx)
                            .detach();
                    }
                    Quick::FixupIntoParent => {
                        repo.run(plan(&only(RebaseAction::Fixup)), window, cx)
                            .detach();
                    }
                }
            });
        })
        .detach();
}
