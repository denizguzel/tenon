//! The Pull and Push dialogs: pick the remote branch and the options, then run
//! with progress (and cancel) on the toolbar button.

use gpui_kit::component::{
    ActiveTheme as _, Sizable as _, WindowExt as _,
    button::Button,
    checkbox::Checkbox,
    form::{Field, Form},
    h_flex,
    input::{Input, InputState},
    menu::{DropdownMenu as _, PopupMenuItem},
    scroll::ScrollableElement as _,
    v_flex,
};
use gpui_kit::{
    App, AppContext as _, Axis, Context, Entity, Global, InteractiveElement as _, IntoElement,
    MouseButton, ParentElement as _, Render, Styled as _, Window, div, prelude::FluentBuilder as _,
};
use tenon_backend::git_commands::command_lines;
use tenon_model::{Operation, PushBranch, RefsSnapshot};

use super::icons::Ph;
use super::repo_view::{RepoView, RunningKind};
use crate::i18n::fl;
use crate::settings::PullPreferences;
use crate::sync::{self, Pending, RemoteRef};

/// The remembered Pull options; the workspace saves them when they change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PullSettings(pub(crate) PullPreferences);

impl Global for PullSettings {}

pub(crate) fn init(preferences: PullPreferences, cx: &mut App) {
    cx.set_global(PullSettings(preferences));
}

pub(crate) fn pull_preferences(cx: &App) -> PullPreferences {
    cx.try_global::<PullSettings>()
        .map(|settings| settings.0)
        .unwrap_or_default()
}

struct PullForm {
    choices: Vec<RemoteRef>,
    target: Option<RemoteRef>,
    rebase: bool,
    autostash: bool,
}

impl PullForm {
    /// The pull the choices make, `None` until a remote branch is picked.
    fn operation(&self) -> Option<Operation> {
        let target = self.target.clone()?;
        Some(Operation::Pull {
            remote: Some(target.remote),
            branch: Some(target.branch),
            rebase: self.rebase,
            autostash: self.autostash,
        })
    }
}

/// The pull that Pull runs at once: from the current branch's upstream (or the remote
/// branch of its name), the way Preferences > Git says. `None` when there is neither, and
/// the Pull dialog has to ask.
pub(super) fn direct_pull(refs: &RefsSnapshot, cx: &App) -> Option<Operation> {
    let target = sync::pull_default(refs)?;
    let preferences = pull_preferences(cx);
    Some(Operation::Pull {
        remote: Some(target.remote),
        branch: Some(target.branch),
        rebase: preferences.rebase,
        autostash: preferences.autostash,
    })
}

/// Opens the Pull dialog for the repository shown by `view`. Its choices apply to this
/// pull only; the defaults are in Preferences > Git.
pub(super) fn open_pull(
    view: Entity<RepoView>,
    refs: &RefsSnapshot,
    window: &mut Window,
    cx: &mut App,
) {
    let preferences = pull_preferences(cx);
    let choices: Vec<RemoteRef> = refs
        .remote_branches
        .iter()
        .map(|branch| RemoteRef {
            remote: branch.remote.clone(),
            branch: branch.name.clone(),
        })
        .collect();
    if choices.is_empty() {
        window.push_notification(fl!("pull-no-remote-branches"), cx);
        return;
    }
    let form = cx.new(|_| PullForm {
        choices,
        target: sync::pull_default(refs),
        rebase: preferences.rebase,
        autostash: preferences.autostash,
    });
    window.open_dialog(cx, move |dialog, _, cx| {
        let ok_form = form.clone();
        let view = view.clone();
        dialog
            .title(super::dialogs::heading_with(
                Ph::ArrowLineDown,
                fl!("pull-title"),
                Some(fl!("pull-hint").into()),
                cx,
            ))
            .w(super::dialogs::width(cx))
            .child(form.clone())
            .footer(super::dialogs::footer(fl!("pull-ok"), true, false))
            .on_ok(move |_, window, cx| {
                let Some(operation) = ok_form.read(cx).operation() else {
                    return false;
                };
                view.update(cx, |view, cx| {
                    view.start_remote(RunningKind::Pull, operation, window, cx);
                });
                true
            })
    });
}

impl Render for PullForm {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let entity = cx.entity();
        let current = self.target.clone();
        let choices = self.choices.clone();
        let label = current
            .as_ref()
            .map(RemoteRef::display)
            .unwrap_or_else(|| fl!("pull-choose-branch"));
        let picker = Button::new("pull-target")
            .outline()
            .w_full()
            .dropdown_caret(true)
            .label(label)
            .dropdown_menu(move |menu, _, _| {
                choices.iter().fold(menu, |menu, choice| {
                    let entity = entity.clone();
                    let picked = choice.clone();
                    menu.item(
                        PopupMenuItem::new(choice.display())
                            .checked(current.as_ref() == Some(choice))
                            .on_click(move |_, _, cx| {
                                entity.update(cx, |form, cx| {
                                    form.target = Some(picked.clone());
                                    cx.notify();
                                });
                            }),
                    )
                })
            });
        let command = self.operation().as_ref().and_then(command_lines);
        Form::new()
            .label_layout(Axis::Vertical)
            .child(
                super::dialogs::labeled(fl!("pull-remote-branch")).child(
                    div()
                        .w_full()
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(picker),
                ),
            )
            .child(
                Field::new().child(
                    Checkbox::new("pull-rebase")
                        .label(fl!("pull-rebase"))
                        .checked(self.rebase)
                        .on_click(cx.listener(|form, checked: &bool, _, cx| {
                            form.rebase = *checked;
                            cx.notify();
                        })),
                ),
            )
            .child(
                Field::new().child(
                    Checkbox::new("pull-autostash")
                        .label(fl!("pull-autostash"))
                        .checked(self.autostash)
                        .on_click(cx.listener(|form, checked: &bool, _, cx| {
                            form.autostash = *checked;
                            cx.notify();
                        })),
                ),
            )
            .when_some(command, |form, lines| {
                form.child(Field::new().child(super::dialogs::will_run(lines, cx)))
            })
    }
}

/// One local branch in the Push dialog.
struct PushRow {
    local: String,
    checked: bool,
    track: bool,
    /// The branch name on the remote.
    remote_branch: Entity<InputState>,
}

struct PushForm {
    refs: RefsSnapshot,
    remotes: Vec<String>,
    remote: String,
    rows: Vec<PushRow>,
    tags: bool,
    force: bool,
}

impl PushForm {
    /// The remote branch name typed for the row.
    fn target_of(&self, row: &PushRow, cx: &App) -> String {
        row.remote_branch.read(cx).value().trim().to_owned()
    }

    /// Whether the row's push makes the remote branch its upstream: asked for, and not
    /// already so.
    fn tracks(&self, row: &PushRow, cx: &App) -> bool {
        row.track
            && !sync::is_upstream(
                &self.refs,
                &row.local,
                &self.remote,
                &self.target_of(row, cx),
            )
    }

    /// Whether Push can run: something to send, and every checked row has a usable name.
    fn can_push(&self, cx: &App) -> bool {
        let checked: Vec<&PushRow> = self.rows.iter().filter(|row| row.checked).collect();
        (!checked.is_empty() || self.tags)
            && checked
                .iter()
                .all(|row| sync::valid_remote_branch(&self.target_of(row, cx)))
    }

    /// The push the choices make, `None` while it cannot run.
    fn operation(&self, cx: &App) -> Option<Operation> {
        if !self.can_push(cx) {
            return None;
        }
        let branches = self
            .rows
            .iter()
            .filter(|row| row.checked)
            .map(|row| PushBranch {
                local: row.local.clone(),
                remote_branch: self.target_of(row, cx),
                track: self.tracks(row, cx),
            })
            .collect();
        Some(Operation::Push {
            remote: Some(self.remote.clone()),
            branches,
            force_with_lease: self.force,
            tags: self.tags,
        })
    }

    /// Picks another remote: every row goes back to that remote's defaults.
    fn set_remote(&mut self, remote: String, window: &mut Window, cx: &mut Context<Self>) {
        self.remote = remote;
        for row in &mut self.rows {
            let name = sync::default_remote_branch(&self.refs, &row.local, &self.remote);
            row.remote_branch
                .update(cx, |input, cx| input.set_value(name, window, cx));
            row.track = sync::default_track(&self.refs, &row.local);
        }
        cx.notify();
    }
}

/// Opens the Push dialog for the repository shown by `view`, with the local `branches`
/// (the current one when there are none) checked.
pub(super) fn open_push(
    view: Entity<RepoView>,
    refs: &RefsSnapshot,
    branches: &[String],
    remote: Option<&str>,
    window: &mut Window,
    cx: &mut App,
) {
    let default = match branches.first() {
        Some(branch) => sync::push_default_for(refs, branch),
        None => sync::push_default(refs),
    };
    let Some(default) = default else {
        let message = if refs.remotes.is_empty() {
            fl!("push-no-remote")
        } else {
            fl!("push-detached")
        };
        window.push_notification(message, cx);
        return;
    };
    let remotes = refs
        .remotes
        .iter()
        .map(|remote| remote.name.clone())
        .collect();
    let remote = remote.map_or(default.target.remote, str::to_owned);
    let rows: Vec<PushRow> = sync::push_order(refs)
        .into_iter()
        .map(|local| {
            let name = sync::default_remote_branch(refs, &local, &remote);
            PushRow {
                checked: if branches.is_empty() {
                    local == default.local
                } else {
                    branches.contains(&local)
                },
                track: sync::default_track(refs, &local),
                remote_branch: cx.new(|cx| InputState::new(window, cx).default_value(name)),
                local,
            }
        })
        .collect();
    let inputs: Vec<Entity<InputState>> =
        rows.iter().map(|row| row.remote_branch.clone()).collect();
    let form = cx.new(|cx| {
        // The command and the Push button follow the names as they are typed.
        for input in &inputs {
            cx.observe(input, |_, _, cx| cx.notify()).detach();
        }
        PushForm {
            refs: refs.clone(),
            remotes,
            remote,
            rows,
            tags: false,
            force: false,
        }
    });
    window
        .observe(&form, cx, |_, window, _| window.refresh())
        .detach();
    window.open_dialog(cx, move |dialog, _, cx| {
        let ok_form = form.clone();
        let view = view.clone();
        let (enabled, force) = {
            let form = form.read(cx);
            (form.can_push(cx), form.force)
        };
        dialog
            .title(super::dialogs::heading_with(
                Ph::ArrowLineUp,
                fl!("push-title"),
                Some(fl!("push-hint").into()),
                cx,
            ))
            .w(super::dialogs::width(cx))
            .child(form.clone())
            // Overwriting remote branches is a destructive push.
            .footer(super::dialogs::footer(fl!("push-ok"), enabled, force))
            .on_ok(move |_, window, cx| {
                let Some(operation) = ok_form.read(cx).operation(cx) else {
                    return false;
                };
                view.update(cx, |view, cx| {
                    view.start_remote(RunningKind::Push, operation, window, cx);
                });
                true
            })
    });
}

/// What a row shows about its push, `None` when there is nothing to say.
fn pending_text(pending: Pending) -> Option<String> {
    match pending {
        Pending::NewBranch => Some(fl!("push-pending-new")),
        Pending::UpToDate => Some(fl!("push-pending-up-to-date")),
        Pending::Ahead { ahead, behind: 0 } => Some(fl!("push-pending-ahead", ahead = ahead)),
        Pending::Ahead { ahead: 0, behind } => Some(fl!("push-pending-behind", behind = behind)),
        Pending::Ahead { ahead, behind } => {
            Some(fl!("push-pending-diverged", ahead = ahead, behind = behind))
        }
        Pending::Unknown => None,
    }
}

impl Render for PushForm {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let entity = cx.entity();
        let current = self.remote.clone();
        let remotes = self.remotes.clone();
        let remote_picker = Button::new("push-remote")
            .outline()
            .w_full()
            .dropdown_caret(true)
            .label(current.clone())
            .dropdown_menu(move |menu, _, _| {
                remotes.iter().fold(menu, |menu, remote| {
                    let entity = entity.clone();
                    let picked = remote.clone();
                    menu.item(
                        PopupMenuItem::new(remote.clone())
                            .checked(*remote == current)
                            .on_click(move |_, window, cx| {
                                entity.update(cx, |form, cx| {
                                    form.set_remote(picked.clone(), window, cx);
                                });
                            }),
                    )
                })
            });
        let command = self.operation(cx).as_ref().and_then(command_lines);
        let rows: Vec<_> = self
            .rows
            .iter()
            .enumerate()
            .map(|(index, row)| {
                let target = self.target_of(row, cx);
                let is_upstream = sync::is_upstream(&self.refs, &row.local, &self.remote, &target);
                let pending =
                    pending_text(sync::pending(&self.refs, &row.local, &self.remote, &target));
                h_flex()
                    .w_full()
                    .gap_2()
                    .items_center()
                    .child(
                        div().w_40().min_w_0().flex_none().child(
                            Checkbox::new(("push-branch", index))
                                .label(row.local.clone())
                                .checked(row.checked)
                                .on_click(cx.listener(move |form, checked: &bool, _, cx| {
                                    form.rows[index].checked = *checked;
                                    cx.notify();
                                })),
                        ),
                    )
                    .child(
                        Input::new(&row.remote_branch)
                            .small()
                            .disabled(!row.checked)
                            .flex_1(),
                    )
                    .child(
                        div()
                            .w_24()
                            .flex_none()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .when(!row.checked, |label| label.opacity(0.5))
                            .children(pending),
                    )
                    .child(
                        div()
                            .w_20()
                            .flex_none()
                            .when(row.checked && !is_upstream, |slot| {
                                slot.child(
                                    Checkbox::new(("push-track", index))
                                        .label(fl!("push-track"))
                                        .checked(row.track)
                                        .on_click(cx.listener(
                                            move |form, checked: &bool, _, cx| {
                                                form.rows[index].track = *checked;
                                                cx.notify();
                                            },
                                        )),
                                )
                            }),
                    )
            })
            .collect();
        let checkbox = |id: &'static str, label: String, checked: bool| {
            Checkbox::new(id).label(label).checked(checked)
        };
        Form::new()
            .label_layout(Axis::Vertical)
            .child(
                super::dialogs::labeled(fl!("push-to")).child(
                    div()
                        .w_full()
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(remote_picker),
                ),
            )
            .child(
                super::dialogs::labeled(fl!("push-branches")).child(
                    v_flex()
                        .id("push-rows")
                        .w_full()
                        .max_h(gpui_kit::rems(14.))
                        .overflow_y_scrollbar()
                        .gap_1()
                        .children(rows),
                ),
            )
            .child(
                Field::new().child(checkbox("push-tags", fl!("push-tags"), self.tags).on_click(
                    cx.listener(|form, checked: &bool, _, cx| {
                        form.tags = *checked;
                        cx.notify();
                    }),
                )),
            )
            .child(
                Field::new().child(
                    v_flex()
                        .gap_1()
                        .child(
                            checkbox("push-force", fl!("push-force"), self.force).on_click(
                                cx.listener(|form, checked: &bool, _, cx| {
                                    form.force = *checked;
                                    cx.notify();
                                }),
                            ),
                        )
                        .child(
                            div()
                                .pl_6()
                                .text_xs()
                                .text_color(if self.force {
                                    theme.danger
                                } else {
                                    theme.muted_foreground
                                })
                                .child(fl!("push-force-description")),
                        ),
                ),
            )
            .when_some(command, |form, lines| {
                form.child(Field::new().child(super::dialogs::will_run(lines, cx)))
            })
    }
}
