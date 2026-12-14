//! The Pull and Push dialogs: pick the remote branch and the options, then run
//! with progress (and cancel) on the toolbar button.

use gpui_kit::component::{
    ActiveTheme as _, Icon, WindowExt as _,
    button::Button,
    checkbox::Checkbox,
    form::{Field, Form},
    h_flex,
    input::{Input, InputState},
    menu::{DropdownMenu as _, PopupMenuItem},
    v_flex,
};
use gpui_kit::{
    App, AppContext as _, Axis, Context, Entity, Global, InteractiveElement as _, IntoElement,
    MouseButton, ParentElement as _, Render, Styled as _, Window, div, prelude::FluentBuilder as _,
};
use tenon_backend::git_commands::command_lines;
use tenon_model::{Operation, RefsSnapshot};

use super::icons::Ph;
use super::repo_view::{RepoView, RunningKind};
use crate::i18n::fl;
use crate::settings::PullPreferences;
use crate::sync::{self, RemoteRef};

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

struct PushForm {
    local: String,
    remotes: Vec<String>,
    remote: String,
    branch: Entity<InputState>,
    set_upstream: bool,
    tags: bool,
    force: bool,
}

impl PushForm {
    /// The push the choices make, `None` without a usable remote branch name.
    fn operation(&self, cx: &App) -> Option<Operation> {
        let remote_branch = self.branch.read(cx).value().trim().to_owned();
        if remote_branch.is_empty() || remote_branch.starts_with('-') {
            return None;
        }
        Some(Operation::Push {
            remote: Some(self.remote.clone()),
            branch: Some(sync::refspec(&self.local, &remote_branch)),
            set_upstream: self.set_upstream,
            force_with_lease: self.force,
            tags: self.tags,
        })
    }
}

/// Opens the Push dialog for local branch `branch` (the current one when `None`) of the
/// repository shown by `view`.
pub(super) fn open_push(
    view: Entity<RepoView>,
    refs: &RefsSnapshot,
    branch: Option<&str>,
    remote: Option<&str>,
    window: &mut Window,
    cx: &mut App,
) {
    let default = match branch {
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
    let branch = cx.new(|cx| InputState::new(window, cx).default_value(default.target.branch));
    let form = cx.new(|cx| {
        // The command shown follows the remote branch name as it is typed.
        cx.observe(&branch, |_, _, cx| cx.notify()).detach();
        PushForm {
            local: default.local,
            remotes,
            remote: remote.map_or(default.target.remote, str::to_owned),
            branch,
            set_upstream: default.set_upstream,
            tags: false,
            force: false,
        }
    });
    window.open_dialog(cx, move |dialog, _, cx| {
        let ok_form = form.clone();
        let view = view.clone();
        dialog
            .title(super::dialogs::heading_with(
                Ph::ArrowLineUp,
                fl!("push-title"),
                Some(fl!("push-hint").into()),
                cx,
            ))
            .w(super::dialogs::width(cx))
            .child(form.clone())
            // Overwriting the remote branch is a destructive push.
            .footer(super::dialogs::footer(
                fl!("push-ok"),
                true,
                form.read(cx).force,
            ))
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

impl Render for PushForm {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let entity = cx.entity();
        let current = self.remote.clone();
        let remotes = self.remotes.clone();
        let remote_picker = Button::new("push-remote")
            .outline()
            .dropdown_caret(true)
            .label(current.clone())
            .dropdown_menu(move |menu, _, _| {
                remotes.iter().fold(menu, |menu, remote| {
                    let entity = entity.clone();
                    let picked = remote.clone();
                    menu.item(
                        PopupMenuItem::new(remote.clone())
                            .checked(*remote == current)
                            .on_click(move |_, _, cx| {
                                entity.update(cx, |form, cx| {
                                    form.remote = picked.clone();
                                    cx.notify();
                                });
                            }),
                    )
                })
            });
        let command = self.operation(cx).as_ref().and_then(command_lines);
        let checkbox = |id: &'static str, label: String, checked: bool| {
            Checkbox::new(id).label(label).checked(checked)
        };
        Form::new()
            .label_layout(Axis::Vertical)
            .child(
                super::dialogs::labeled(fl!("push-branch")).child(
                    // The branch as a pill, like the refs elsewhere.
                    h_flex()
                        .h_6()
                        .px_2()
                        .gap_1()
                        .rounded_full()
                        .border_1()
                        .border_color(theme.border)
                        .bg(theme.muted)
                        .text_sm()
                        .font_weight(gpui_kit::FontWeight::MEDIUM)
                        .child(
                            Icon::new(Ph::GitBranch)
                                .size_3p5()
                                .text_color(theme.muted_foreground),
                        )
                        .child(self.local.clone()),
                ),
            )
            .child(
                super::dialogs::labeled(fl!("push-to")).child(
                    h_flex()
                        .w_full()
                        .gap_2()
                        .child(
                            div()
                                .flex_none()
                                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                .child(remote_picker),
                        )
                        .child(Input::new(&self.branch).flex_1()),
                ),
            )
            .child(Field::new().child(
                checkbox("push-upstream", fl!("push-set-upstream"), self.set_upstream).on_click(
                    cx.listener(|form, checked: &bool, _, cx| {
                        form.set_upstream = *checked;
                        cx.notify();
                    }),
                ),
            ))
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
