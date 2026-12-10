//! The Pull and Push dialogs: pick the remote branch and the options, then run
//! with progress (and cancel) on the toolbar button.

use gpui_kit::component::{
    ActiveTheme as _, Sizable as _, WindowExt as _,
    button::{Button, ButtonVariants as _},
    checkbox::Checkbox,
    dialog::{DialogAction, DialogClose, DialogFooter},
    form::{Field, Form},
    h_flex,
    input::{Input, InputState},
    menu::{DropdownMenu as _, PopupMenuItem},
    v_flex,
};
use gpui_kit::{
    App, AppContext as _, Axis, Context, Entity, Global, InteractiveElement as _, IntoElement,
    MouseButton, ParentElement as _, Render, Styled as _, Window, div,
};
use tenon_model::{Operation, RefsSnapshot};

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

/// Opens the Pull dialog for the repository shown by `view`.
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
    window.open_dialog(cx, move |dialog, _, _| {
        let ok_form = form.clone();
        let view = view.clone();
        dialog
            .title(fl!("pull-title"))
            .w_112()
            .child(form.clone())
            .footer(
                DialogFooter::new()
                    .child(super::dialogs::slot(DialogClose::new().child(
                        Button::new("cancel").label(fl!("dialog-cancel")).outline(),
                    )))
                    .child(super::dialogs::slot(
                        DialogAction::new()
                            .child(Button::new("ok").label(fl!("pull-ok")).primary()),
                    )),
            )
            .on_ok(move |_, window, cx| {
                let form = ok_form.read(cx);
                let Some(target) = form.target.clone() else {
                    return false;
                };
                let preferences = PullPreferences {
                    rebase: form.rebase,
                    autostash: form.autostash,
                };
                let operation = Operation::Pull {
                    remote: Some(target.remote),
                    branch: Some(target.branch),
                    rebase: preferences.rebase,
                    autostash: preferences.autostash,
                };
                cx.set_global(PullSettings(preferences));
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
            .small()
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
        Form::new()
            .label_layout(Axis::Horizontal)
            .label_width(super::theme::zoomed(112., cx))
            .child(
                Field::new().label(fl!("pull-remote-branch")).child(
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
    let form = cx.new(|_| PushForm {
        local: default.local,
        remotes,
        remote: remote.map_or(default.target.remote, str::to_owned),
        branch,
        set_upstream: default.set_upstream,
        tags: false,
        force: false,
    });
    window.open_dialog(cx, move |dialog, _, _| {
        let ok_form = form.clone();
        let view = view.clone();
        dialog
            .title(fl!("push-title"))
            .w_112()
            .child(form.clone())
            .footer(
                DialogFooter::new()
                    .child(super::dialogs::slot(DialogClose::new().child(
                        Button::new("cancel").label(fl!("dialog-cancel")).outline(),
                    )))
                    .child(super::dialogs::slot(
                        DialogAction::new()
                            .child(Button::new("ok").label(fl!("push-ok")).primary()),
                    )),
            )
            .on_ok(move |_, window, cx| {
                let form = ok_form.read(cx);
                let remote_branch = form.branch.read(cx).value().trim().to_owned();
                if remote_branch.is_empty() || remote_branch.starts_with('-') {
                    return false;
                }
                let operation = Operation::Push {
                    remote: Some(form.remote.clone()),
                    branch: Some(sync::refspec(&form.local, &remote_branch)),
                    set_upstream: form.set_upstream,
                    force_with_lease: form.force,
                    tags: form.tags,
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
            .small()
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
        let checkbox = |id: &'static str, label: String, checked: bool| {
            Checkbox::new(id).label(label).checked(checked)
        };
        Form::new()
            .label_layout(Axis::Horizontal)
            .label_width(super::theme::zoomed(112., cx))
            .child(
                Field::new()
                    .label(fl!("push-branch"))
                    .child(div().text_sm().child(self.local.clone())),
            )
            .child(
                Field::new().label(fl!("push-to")).child(
                    h_flex()
                        .w_full()
                        .gap_2()
                        .child(
                            div()
                                .flex_none()
                                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                .child(remote_picker),
                        )
                        .child(Input::new(&self.branch).small().flex_1()),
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
                                .text_color(theme.muted_foreground)
                                .child(fl!("push-force-description")),
                        ),
                ),
            )
    }
}
