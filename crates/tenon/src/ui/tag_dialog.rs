//! The new tag dialog: a name, an optional message (which makes the tag
//! annotated) and whether to push it right away.

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::component::{
    WindowExt as _,
    button::{Button, ButtonVariants as _},
    checkbox::Checkbox,
    dialog::{DialogAction, DialogClose, DialogFooter},
    form::{Field, Form},
    input::{Input, InputState, Textarea, TextareaState},
};
use gpui_kit::{
    App, AppContext as _, Axis, Focusable as _, ParentElement as _, Styled as _, Window,
    prelude::FluentBuilder as _,
};
use tenon_model::Operation;

use super::dialogs::slot;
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
    let message = cx.new(|cx| TextareaState::new(window, cx).auto_grow(2, 6));
    let push = Rc::new(Cell::new(false));
    let initial_focus = Cell::new(true);
    window.open_dialog(cx, move |dialog, window, cx| {
        if initial_focus.replace(false) {
            name.focus_handle(cx).focus(window, cx);
        }
        let toggle = Rc::clone(&push);
        let ok = (
            name.clone(),
            message.clone(),
            Rc::clone(&push),
            repo.clone(),
            target.clone(),
            remote.clone(),
        );
        dialog
            .title(fl!("history-new-tag-title"))
            .w_112()
            .child(
                Form::new()
                    .label_layout(Axis::Horizontal)
                    .label_width(super::theme::zoomed(112., cx))
                    .child(Field::new().label(fl!("tag-commit")).child(short.clone()))
                    .child(Field::new().label(fl!("tag-name")).child(Input::new(&name)))
                    .child(
                        Field::new()
                            .label(fl!("tag-message"))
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
                    }),
            )
            .footer(
                DialogFooter::new()
                    .child(slot(DialogClose::new().child(
                        Button::new("cancel").label(fl!("dialog-cancel")).outline(),
                    )))
                    .child(slot(DialogAction::new().child(
                        Button::new("ok").label(fl!("history-new-tag-ok")).primary(),
                    ))),
            )
            .on_ok(move |_, window, cx| {
                let (name, message, push, repo, target, remote) = &ok;
                let name = name
                    .read(cx)
                    .value()
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join("-");
                if name.is_empty() || name.starts_with('-') {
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
