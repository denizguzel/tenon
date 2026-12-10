//! Small reusable dialogs: ask for text, confirm an action, answer git's questions, show a
//! command's output.

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::component::{
    ActiveTheme as _, WindowExt as _,
    button::{Button, ButtonVariant, ButtonVariants as _},
    dialog::{DialogAction, DialogClose, DialogFooter},
    form::{Field, Form},
    input::{Input, InputState, Textarea, TextareaState},
    scroll::ScrollableElement as _,
    v_flex,
};
use gpui_kit::{
    App, AppContext as _, Axis, Focusable as _, InteractiveElement as _, ParentElement as _,
    PathPromptOptions, SharedString, Styled as _, Window, div,
};

use tenon_model::CredentialRequest;

use crate::i18n::fl;

/// Lets the user pick a folder with the system's folder dialog; `on_pick` gets its path.
/// Nothing happens if the dialog is cancelled or there is none.
pub(super) fn pick_folder(
    prompt: String,
    window: &mut Window,
    cx: &mut App,
    on_pick: impl FnOnce(String, &mut Window, &mut App) + 'static,
) {
    let picked = cx.prompt_for_paths(PathPromptOptions {
        files: false,
        directories: true,
        multiple: false,
        prompt: Some(prompt.into()),
    });
    window
        .spawn(cx, async move |cx| {
            if let Ok(Ok(Some(paths))) = picked.await
                && let Some(path) = paths.into_iter().next()
            {
                let _ = cx.update(|window, cx| on_pick(path.display().to_string(), window, cx));
            }
        })
        .detach();
}

/// Asks for one line of text. `on_ok` gets the trimmed text and is not called for an empty
/// one.
pub(super) fn prompt(
    window: &mut Window,
    cx: &mut App,
    title: String,
    description: Option<String>,
    initial: String,
    ok_text: String,
    on_ok: impl Fn(String, &mut Window, &mut App) + 'static,
) {
    let input = cx.new(|cx| InputState::new(window, cx).default_value(initial));
    let initial_focus = Cell::new(true);
    let on_ok = Rc::new(on_ok);
    let title = SharedString::from(title);
    let description = description.map(SharedString::from);
    let ok_text = SharedString::from(ok_text);
    window.open_dialog(cx, move |dialog, window, cx| {
        if initial_focus.replace(false) {
            input.focus_handle(cx).focus(window, cx);
        }
        let submit_input = input.clone();
        let on_ok = Rc::clone(&on_ok);
        dialog
            .title(title.clone())
            .child(
                v_flex()
                    .gap_2()
                    .children(description.clone().map(|text| div().text_sm().child(text)))
                    .child(Input::new(&input)),
            )
            .footer(
                DialogFooter::new()
                    .child(slot(DialogClose::new().child(
                        Button::new("cancel").label(fl!("dialog-cancel")).outline(),
                    )))
                    .child(slot(
                        DialogAction::new()
                            .child(Button::new("ok").label(ok_text.clone()).primary()),
                    )),
            )
            .on_ok(move |_, window, cx| {
                let value = submit_input.read(cx).value().trim().to_owned();
                if value.is_empty() {
                    return false;
                }
                on_ok(value, window, cx);
                true
            })
    });
}

/// Asks for a commit message (several lines). `on_ok` gets it without trailing whitespace
/// and is not called for an empty one.
pub(super) fn prompt_message(
    window: &mut Window,
    cx: &mut App,
    title: String,
    initial: String,
    ok_text: String,
    on_ok: impl Fn(String, &mut Window, &mut App) + 'static,
) {
    let input = cx.new(|cx| {
        TextareaState::new(window, cx)
            .auto_grow(4, 12)
            .default_value(initial)
    });
    let initial_focus = Cell::new(true);
    let on_ok = Rc::new(on_ok);
    let title = SharedString::from(title);
    let ok_text = SharedString::from(ok_text);
    window.open_dialog(cx, move |dialog, window, cx| {
        if initial_focus.replace(false) {
            input.focus_handle(cx).focus(window, cx);
        }
        let submit_input = input.clone();
        let on_ok = Rc::clone(&on_ok);
        dialog
            .title(title.clone())
            .w_128()
            .child(Textarea::new(&input))
            .footer(
                DialogFooter::new()
                    .child(slot(DialogClose::new().child(
                        Button::new("cancel").label(fl!("dialog-cancel")).outline(),
                    )))
                    .child(slot(
                        DialogAction::new()
                            .child(Button::new("ok").label(ok_text.clone()).primary()),
                    )),
            )
            .on_ok(move |_, window, cx| {
                let value = submit_input.read(cx).value().trim_end().to_owned();
                if value.trim().is_empty() {
                    return false;
                }
                on_ok(value, window, cx);
                true
            })
    });
}

/// Asks for several lines of text at once, e.g. a remote's name and URL. `on_ok` gets the
/// trimmed values in field order and is only called when none is empty.
pub(super) fn prompt_fields(
    window: &mut Window,
    cx: &mut App,
    title: String,
    fields: Vec<(String, String)>,
    ok_text: String,
    on_ok: impl Fn(Vec<String>, &mut Window, &mut App) + 'static,
) {
    let inputs: Vec<(SharedString, gpui_kit::Entity<InputState>)> = fields
        .into_iter()
        .map(|(label, initial)| {
            (
                SharedString::from(label),
                cx.new(|cx| InputState::new(window, cx).default_value(initial)),
            )
        })
        .collect();
    let initial_focus = Cell::new(true);
    let on_ok = Rc::new(on_ok);
    let title = SharedString::from(title);
    let ok_text = SharedString::from(ok_text);
    window.open_dialog(cx, move |dialog, window, cx| {
        if initial_focus.replace(false)
            && let Some((_, first)) = inputs.first()
        {
            first.focus_handle(cx).focus(window, cx);
        }
        let submit: Vec<gpui_kit::Entity<InputState>> =
            inputs.iter().map(|(_, input)| input.clone()).collect();
        let on_ok = Rc::clone(&on_ok);
        dialog
            .title(title.clone())
            .w_112()
            .child(
                Form::new()
                    .label_layout(Axis::Horizontal)
                    .label_width(super::theme::zoomed(112., cx))
                    .children(inputs.iter().map(|(label, input)| {
                        Field::new().label(label.clone()).child(Input::new(input))
                    })),
            )
            .footer(
                DialogFooter::new()
                    .child(slot(DialogClose::new().child(
                        Button::new("cancel").label(fl!("dialog-cancel")).outline(),
                    )))
                    .child(slot(
                        DialogAction::new()
                            .child(Button::new("ok").label(ok_text.clone()).primary()),
                    )),
            )
            .on_ok(move |_, window, cx| {
                let values: Vec<String> = submit
                    .iter()
                    .map(|input| input.read(cx).value().trim().to_owned())
                    .collect();
                if values.iter().any(String::is_empty) {
                    return false;
                }
                on_ok(values, window, cx);
                true
            })
    });
}

/// Asks the user to confirm an action; `danger` marks destructive ones.
pub(super) fn confirm(
    window: &mut Window,
    cx: &mut App,
    title: String,
    description: String,
    ok_text: String,
    danger: bool,
    on_ok: impl Fn(&mut Window, &mut App) + 'static,
) {
    let title = SharedString::from(title);
    let description = SharedString::from(description);
    let ok_text = SharedString::from(ok_text);
    let on_ok = Rc::new(on_ok);
    window.open_alert_dialog(cx, move |alert, _, _| {
        let on_ok = Rc::clone(&on_ok);
        alert
            .title(title.clone())
            .description(description.clone())
            .show_cancel(true)
            .cancel_text(fl!("dialog-cancel"))
            .ok_text(ok_text.clone())
            .ok_variant(if danger {
                ButtonVariant::Danger
            } else {
                ButtonVariant::Primary
            })
            .on_ok(move |_, window, cx| {
                on_ok(window, cx);
                true
            })
    });
}

/// Asks the user what git asked (a user name, password or passphrase, or whether to trust
/// an SSH host key) and passes the answer, or `None` if cancelled, to `on_answer` exactly
/// once.
pub(super) fn credential(
    window: &mut Window,
    cx: &mut App,
    request: &CredentialRequest,
    on_answer: impl Fn(Option<String>, &mut App) + 'static,
) {
    let answered = Rc::new(Cell::new(false));
    let on_answer = Rc::new(on_answer);
    let prompt = SharedString::from(request.prompt.trim().to_owned());

    // ssh asks whether to trust an unknown host key with a yes/no question.
    if request.prompt.contains("(yes/no") {
        let ok_answered = Rc::clone(&answered);
        let ok_answer = Rc::clone(&on_answer);
        window.open_alert_dialog(cx, move |alert, _, _| {
            let ok_answered = Rc::clone(&ok_answered);
            let ok_answer = Rc::clone(&ok_answer);
            let close_answered = Rc::clone(&answered);
            let close_answer = Rc::clone(&on_answer);
            alert
                .title(fl!("credential-host-title"))
                .description(prompt.clone())
                .show_cancel(true)
                .cancel_text(fl!("dialog-cancel"))
                .ok_text(fl!("credential-host-trust"))
                .on_ok(move |_, _, cx| {
                    ok_answered.set(true);
                    ok_answer(Some("yes".into()), cx);
                    true
                })
                .on_close(move |_, _, cx| {
                    if !close_answered.replace(true) {
                        close_answer(None, cx);
                    }
                })
        });
        return;
    }

    let input = cx.new(|cx| InputState::new(window, cx).masked(request.secret));
    let secret = request.secret;
    let initial_focus = Cell::new(true);
    window.open_dialog(cx, move |dialog, window, cx| {
        if initial_focus.replace(false) {
            input.focus_handle(cx).focus(window, cx);
        }
        let field = if secret {
            Input::new(&input).mask_toggle()
        } else {
            Input::new(&input)
        };
        let ok_input = input.clone();
        let ok_answered = Rc::clone(&answered);
        let ok_answer = Rc::clone(&on_answer);
        let close_answered = Rc::clone(&answered);
        let close_answer = Rc::clone(&on_answer);
        dialog
            .title(fl!("credential-title"))
            .w_112()
            .child(
                v_flex()
                    .gap_2()
                    .child(div().text_sm().child(prompt.clone()))
                    .child(field),
            )
            .footer(
                DialogFooter::new()
                    .child(slot(DialogClose::new().child(
                        Button::new("cancel").label(fl!("dialog-cancel")).outline(),
                    )))
                    .child(slot(DialogAction::new().child(
                        Button::new("ok").label(fl!("credential-ok")).primary(),
                    ))),
            )
            .on_ok(move |_, _, cx| {
                // Passwords are passed as typed; only a trailing newline would break them.
                let value = ok_input.read(cx).value().to_string();
                ok_answered.set(true);
                ok_answer(Some(value), cx);
                true
            })
            .on_close(move |_, _, cx| {
                if !close_answered.replace(true) {
                    close_answer(None, cx);
                }
            })
    });
}

/// Shows what a command printed, in the monospace font, scrollable.
pub(super) fn output(
    window: &mut Window,
    cx: &mut App,
    title: String,
    command: String,
    output: String,
) {
    let title = SharedString::from(title);
    let command = SharedString::from(command);
    let output = SharedString::from(if output.trim().is_empty() {
        fl!("custom-command-no-output")
    } else {
        output
    });
    window.open_dialog(cx, move |dialog, _, cx| {
        let theme = cx.theme().clone();
        dialog
            .title(title.clone())
            .w(super::theme::zoomed(720., cx))
            .child(
                v_flex()
                    .gap_2()
                    .child(
                        div()
                            .text_xs()
                            .font_family(theme.mono_font_family.clone())
                            .text_color(theme.muted_foreground)
                            .child(command.clone()),
                    )
                    .child(
                        div()
                            .id("command-output")
                            .max_h(gpui_kit::rems(28.))
                            .overflow_y_scrollbar()
                            .p_2()
                            .rounded(theme.radius)
                            .bg(theme.muted)
                            .text_xs()
                            .font_family(theme.mono_font_family.clone())
                            .whitespace_normal()
                            .children(
                                output
                                    .lines()
                                    .map(|line| div().child(SharedString::from(line.to_owned())))
                                    .collect::<Vec<_>>(),
                            ),
                    ),
            )
            .footer(DialogFooter::new().child(slot(
                DialogClose::new().child(Button::new("close").label(fl!("dialog-close")).primary()),
            )))
    });
}

/// Keeps a footer button (`DialogClose`, `DialogAction`) at its natural width; on their own
/// they fill the footer, which makes the primary button a wide slab.
pub(super) fn slot(button: impl gpui_kit::IntoElement) -> impl gpui_kit::IntoElement {
    div().flex_none().min_w_20().child(button)
}
