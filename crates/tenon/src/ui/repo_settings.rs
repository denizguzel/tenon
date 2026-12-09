//! Repository settings: the commit identity (user name and email) for this repository,
//! stored in its own `.git/config`. Empty fields fall back to the global identity.

use gpui_kit::component::{
    WindowExt as _,
    button::{Button, ButtonVariants as _},
    dialog::{DialogAction, DialogClose, DialogFooter},
    form::{Field, Form},
    input::{Input, InputState},
};
use gpui_kit::{App, AppContext as _, Axis, ParentElement as _, Styled as _, Window};
use tenon_model::{ConfigValue, Operation};

use super::repo::RepoHandle;
use crate::i18n::fl;

const KEYS: [&str; 2] = ["user.name", "user.email"];

/// Loads the current values, then opens the dialog.
pub(super) fn open(repo: RepoHandle, window: &mut Window, cx: &mut App) {
    let keys: Vec<String> = KEYS.iter().map(|key| (*key).to_owned()).collect();
    let task = repo.call(cx, move |backend, id| backend.config(id, keys));
    window
        .spawn(cx, async move |cx| {
            let values = match task.await {
                Ok(values) => values,
                Err(error) => {
                    tracing::warn!("reading the repository config failed: {error}");
                    return;
                }
            };
            let _ = cx.update(|window, cx| show(repo, values, window, cx));
        })
        .detach();
}

fn show(repo: RepoHandle, values: Vec<ConfigValue>, window: &mut Window, cx: &mut App) {
    // The placeholder shows what applies when the field is left empty: the global value.
    let inputs: Vec<_> = values
        .iter()
        .map(|value| {
            let fallback = if value.local.is_some() {
                String::new()
            } else {
                value.effective.clone().unwrap_or_default()
            };
            cx.new(|cx| {
                InputState::new(window, cx)
                    .default_value(value.local.clone().unwrap_or_default())
                    .placeholder(fallback)
            })
        })
        .collect();
    window.open_dialog(cx, move |dialog, _, _| {
        let save_inputs = inputs.clone();
        let save_values = values.clone();
        let repo = repo.clone();
        dialog
            .title(fl!("repo-settings-title"))
            .w_128()
            .child(
                Form::new()
                    .label_layout(Axis::Horizontal)
                    .child(
                        Field::new()
                            .label(fl!("repo-settings-name"))
                            .child(Input::new(&inputs[0])),
                    )
                    .child(
                        Field::new()
                            .label(fl!("repo-settings-email"))
                            .child(Input::new(&inputs[1]))
                            .description(fl!("repo-settings-identity-description")),
                    ),
            )
            .footer(
                DialogFooter::new()
                    .child(
                        DialogClose::new()
                            .child(Button::new("cancel").label(fl!("dialog-cancel")).outline()),
                    )
                    .child(
                        DialogAction::new()
                            .child(Button::new("ok").label(fl!("preferences-save")).primary()),
                    ),
            )
            .on_ok(move |_, window, cx| {
                for (input, old) in save_inputs.iter().zip(&save_values) {
                    let text = input.read(cx).value().trim().to_owned();
                    let new = (!text.is_empty()).then_some(text);
                    if new != old.local {
                        repo.run(
                            Operation::SetConfig {
                                key: old.key.clone(),
                                value: new,
                            },
                            window,
                            cx,
                        )
                        .detach();
                    }
                }
                true
            })
    });
}
