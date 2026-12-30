//! The tag dialogs. New tag: a name, an optional message (which makes the tag annotated)
//! and whether to push it right away. Delete tag: which remotes to delete it on too.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gpui_kit::component::{
    WindowExt as _,
    input::{InputState, TextareaState},
};
use gpui_kit::{
    App, AppContext as _, Focusable as _, ParentElement as _, Window, prelude::FluentBuilder as _,
};
use tenon_backend::git_commands::command_lines;
use tenon_kit::dialog::FormDialog;
use tenon_kit::form::{CheckRow, FormGrid, FormRow, TextArea, TextInput};
use tenon_kit::foundations::text;
use tenon_model::Operation;

use super::icons::Ph;
use super::repo::RepoHandle;
use super::toast::ToastExt as _;
use crate::i18n::fl;

/// Opens the dialog for a tag on `target` (shown as `short`). `remote` is where "Push" goes;
/// without one the option is hidden.
pub(super) fn open(
    repo: RepoHandle,
    target: String,
    short: String,
    remote: Option<String>,
    window: &mut Window,
    cx: &mut App,
) {
    let name = cx.new(|cx| InputState::new(window, cx));
    super::dialogs::follow_input(&name, window, cx);
    let message = cx.new(|cx| TextareaState::new(window, cx).auto_grow(2, 6));
    // The command shown follows the message as it is typed.
    window
        .observe(&message, cx, |_, window, _| window.refresh())
        .detach();
    let push = Rc::new(Cell::new(false));
    let initial_focus = Cell::new(true);
    window.open_dialog(cx, move |dialog, window, cx| {
        if initial_focus.replace(false) {
            name.focus_handle(cx).focus(window, cx);
        }
        let toggle = Rc::clone(&push);
        let typed = tag_name(&name.read(cx).value());
        let valid = crate::ref_tree::valid_ref_name(&typed);
        let command = valid.then(|| {
            let text = message.read(cx).value().trim().to_owned();
            let mut lines = command_lines(&Operation::CreateTag {
                name: typed.clone(),
                target: Some(target.clone()),
                message: (!text.is_empty()).then_some(text),
            })
            .unwrap_or_default();
            if let Some(remote) = remote.clone().filter(|_| push.get()) {
                let push = Operation::PushTag {
                    remote,
                    name: typed.clone(),
                };
                lines.extend(command_lines(&push).unwrap_or_default());
            }
            lines
        });
        let ok = (
            name.clone(),
            message.clone(),
            Rc::clone(&push),
            repo.clone(),
            target.clone(),
            remote.clone(),
        );
        dialog
            .title(super::dialogs::heading_with(
                Ph::Tag,
                fl!("history-new-tag-title"),
                Some(fl!("tag-hint").into()),
                cx,
            ))
            .w(super::dialogs::width(cx))
            .child(
                FormGrid::new()
                    .cell(FormRow::new(fl!("tag-commit")).child(text::body(short.clone())))
                    .cell(FormRow::new(fl!("tag-name")).child(TextInput::new(
                        "tag-name",
                        &name,
                        fl!("tag-name"),
                    )))
                    .cell(
                        FormRow::new(fl!("tag-message"))
                            .hint(fl!("tag-message-description"))
                            .child(TextArea::new("tag-message", &message, fl!("tag-message"))),
                    )
                    .when_some(remote.clone(), |grid, remote| {
                        grid.cell(
                            CheckRow::new("tag-push", fl!("tag-push", remote = remote.as_str()))
                                .checked(toggle.get())
                                .on_change(move |checked, window, _| {
                                    toggle.set(checked);
                                    window.refresh();
                                }),
                        )
                    })
                    .when_some(command.filter(|lines| !lines.is_empty()), |grid, lines| {
                        grid.cell(super::dialogs::will_run(lines, cx))
                    }),
            )
            .footer(super::dialogs::footer(
                fl!("history-new-tag-ok"),
                valid,
                false,
            ))
            .on_ok(move |_, window, cx| {
                let (name, message, push, repo, target, remote) = &ok;
                let name = tag_name(&name.read(cx).value());
                if !crate::ref_tree::valid_ref_name(&name) {
                    return false;
                }
                let message = message.read(cx).value().trim().to_owned();
                let operation = Operation::CreateTag {
                    name: name.clone(),
                    target: Some(target.clone()),
                    message: (!message.is_empty()).then_some(message),
                };
                let created = repo.run(operation, window, cx);
                let push_to = remote.clone().filter(|_| push.get());
                let repo = repo.clone();
                window
                    .spawn(cx, async move |cx| {
                        if created.await
                            && let Some(remote) = push_to
                        {
                            let _ = cx.update(|window, cx| {
                                let operation = Operation::PushTag { remote, name };
                                repo.run(operation, window, cx).detach();
                            });
                        }
                    })
                    .detach();
                true
            })
    });
}

/// Asks before deleting the tag `name`, with a checkbox for each of `remotes` to delete it
/// there too. A tag left on a remote comes back with the next fetch, so the only remote is
/// ticked from the start, unless the tag is known to be `local_only`. With several remotes
/// the user picks.
pub(super) fn open_delete(
    repo: RepoHandle,
    name: String,
    remotes: &[String],
    local_only: bool,
    window: &mut Window,
    cx: &mut App,
) {
    let ticked = remotes.len() == 1 && !local_only;
    let choices: Vec<(String, bool)> = remotes.iter().map(|r| (r.clone(), ticked)).collect();
    let choices = Rc::new(RefCell::new(choices));
    let operations = {
        let (choices, name) = (Rc::clone(&choices), name.clone());
        move || {
            let picked: Vec<String> = choices
                .borrow()
                .iter()
                .filter(|(_, on)| *on)
                .map(|(remote, _)| remote.clone())
                .collect();
            crate::ref_selection::delete_tag(&name, &picked)
        }
    };
    let shown = operations.clone();
    let mut dialog = FormDialog::new(
        fl!("tag-delete-title"),
        fl!("dialog-cancel"),
        fl!("tag-delete-ok"),
    )
    .icon(Ph::Tag)
    .danger(true)
    .body(move |_, cx| {
        let rows = choices.borrow().clone();
        let grid = rows.into_iter().enumerate().fold(
            FormGrid::new(),
            |grid, (index, (remote, checked))| {
                let choices = Rc::clone(&choices);
                grid.cell(
                    CheckRow::new(
                        ("tag-delete-remote", index),
                        fl!("tag-delete-remote", remote = remote.as_str()),
                    )
                    .checked(checked)
                    .on_change(move |checked, window, _| {
                        choices.borrow_mut()[index].1 = checked;
                        window.refresh();
                    }),
                )
            },
        );
        let lines = shown()
            .iter()
            .flat_map(|operation| command_lines(operation).unwrap_or_default())
            .collect();
        grid.cell(super::dialogs::will_run(lines, cx))
    });
    dialog = dialog.hint(if remotes.is_empty() {
        fl!("tag-delete-description", name = name.as_str())
    } else {
        fl!("tag-delete-description-remotes", name = name.as_str())
    });
    dialog
        .on_ok(move |window, cx| {
            let (repo, name, operations) = (repo.clone(), name.clone(), operations());
            window
                .spawn(cx, async move |cx| {
                    for operation in operations {
                        let Ok(run) = cx.update(|window, cx| repo.run(operation, window, cx))
                        else {
                            return;
                        };
                        // The failure is shown; the local tag stays, to try again.
                        if !run.await {
                            return;
                        }
                    }
                    let _ = cx.update(|window, cx| {
                        let done = fl!("branch-deleted", name = name.as_str());
                        window.push_toast(super::toast::success(done), cx);
                    });
                })
                .detach();
            true
        })
        .open(window, cx);
}

/// The tag name for what was typed: spaces become dashes.
fn tag_name(typed: &str) -> String {
    typed.split_whitespace().collect::<Vec<_>>().join("-")
}
