//! The new tag dialog: a name, an optional message (which makes the tag
//! annotated) and whether to push it right away.

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::component::{
    WindowExt as _,
    checkbox::Checkbox,
    form::{Field, Form},
    input::{Input, InputState, Textarea, TextareaState},
};
use gpui_kit::{
    App, AppContext as _, Axis, Focusable as _, ParentElement as _, Window,
    prelude::FluentBuilder as _,
};
use tenon_backend::git_commands::command_lines;
use tenon_model::Operation;

use super::icons::Ph;
use super::repo::RepoHandle;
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
                Form::new()
                    .label_layout(Axis::Vertical)
                    .child(super::dialogs::labeled(fl!("tag-commit")).child(short.clone()))
                    .child(super::dialogs::labeled(fl!("tag-name")).child(Input::new(&name)))
                    .child(
                        super::dialogs::labeled(fl!("tag-message"))
                            .description(fl!("tag-message-description"))
                            .child(Textarea::new(&message)),
                    )
                    .when_some(remote.clone(), |form, remote| {
                        form.child(
                            Field::new().child(
                                Checkbox::new("tag-push")
                                    .label(fl!("tag-push", remote = remote.as_str()))
                                    .checked(toggle.get())
                                    .on_click(move |checked, window, _| {
                                        toggle.set(*checked);
                                        window.refresh();
                                    }),
                            ),
                        )
                    })
                    .when_some(command.filter(|lines| !lines.is_empty()), |form, lines| {
                        form.child(Field::new().child(super::dialogs::will_run(lines, cx)))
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

/// The tag name for what was typed: spaces become dashes.
fn tag_name(typed: &str) -> String {
    typed.split_whitespace().collect::<Vec<_>>().join("-")
}
