//! Small reusable dialogs: ask for text, confirm an action, answer git's questions, show a
//! command's output. Built on the kit's dialog frame (`tenon_kit::dialog`).

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gpui_kit::component::{
    StyledExt as _, WindowExt as _,
    input::{InputEvent, InputState, TextareaState},
    v_flex,
};
use gpui_kit::{
    App, AppContext as _, Focusable as _, IntoElement, ParentElement as _, PathPromptOptions,
    SharedString, Styled as _, Window, div, prelude::FluentBuilder as _,
};
use tenon_kit::controls::Link;
use tenon_kit::dialog::{CodeBlock, DialogFooter, DialogHeading, DialogWidth, FormDialog};
use tenon_kit::form::{FormGrid, FormRow, TextArea, TextInput};
use tenon_kit::foundations::text;

use super::icons::Ph;

use tenon_model::CredentialRequest;

use crate::i18n::fl;

/// Lets the user pick a folder with the system's folder dialog; `on_pick` gets its path.
/// Nothing happens if the dialog is cancelled. Where there is no folder dialog (on Linux
/// without xdg-desktop-portal's file chooser) the path is asked for as text instead.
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
        prompt: Some(prompt.clone().into()),
    });
    window
        .spawn(cx, async move |cx| match picked.await {
            Ok(Ok(Some(paths))) => {
                if let Some(path) = paths.into_iter().next() {
                    let _ = cx.update(|window, cx| on_pick(path.display().to_string(), window, cx));
                }
            }
            // Cancelled, or the platform dropped the request.
            Ok(Ok(None)) | Err(_) => {}
            Ok(Err(error)) => {
                tracing::warn!("no folder dialog, asking for the path: {error}");
                let on_pick = RefCell::new(Some(on_pick));
                let _ = cx.update(|window, cx| {
                    self::prompt(
                        window,
                        cx,
                        fl!("folder-path-title"),
                        Some(fl!("folder-path-description")),
                        String::new(),
                        prompt,
                        move |path, window, cx| {
                            if let Some(on_pick) = on_pick.borrow_mut().take() {
                                on_pick(path, window, cx);
                            }
                        },
                    );
                });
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
    follow_input(&input, window, cx);
    let initial_focus = Cell::new(true);
    let label = SharedString::from(title.clone());
    let (ready_input, ok_input) = (input.clone(), input.clone());
    let mut dialog = FormDialog::new(title, fl!("dialog-cancel"), ok_text)
        .body(move |window, cx| {
            if initial_focus.replace(false) {
                input.focus_handle(cx).focus(window, cx);
            }
            TextInput::new("prompt-input", &input, label.clone())
        })
        .ready(move |_, cx| !ready_input.read(cx).value().trim().is_empty())
        .on_ok(move |window, cx| {
            let value = ok_input.read(cx).value().trim().to_owned();
            if value.is_empty() {
                return false;
            }
            on_ok(value, window, cx);
            true
        });
    if let Some(description) = description {
        dialog = dialog.hint(description);
    }
    dialog.open(window, cx);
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
    let label = SharedString::from(title.clone());
    let ok_input = input.clone();
    FormDialog::new(title, fl!("dialog-cancel"), ok_text)
        .body(move |window, cx| {
            if initial_focus.replace(false) {
                input.focus_handle(cx).focus(window, cx);
            }
            TextArea::new("prompt-message", &input, label.clone())
        })
        .on_ok(move |window, cx| {
            let value = ok_input.read(cx).value().trim_end().to_owned();
            if value.trim().is_empty() {
                return false;
            }
            on_ok(value, window, cx);
            true
        })
        .open(window, cx);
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
    for (_, input) in &inputs {
        follow_input(input, window, cx);
    }
    let initial_focus = Cell::new(true);
    let ready: Vec<gpui_kit::Entity<InputState>> =
        inputs.iter().map(|(_, input)| input.clone()).collect();
    let submit = ready.clone();
    FormDialog::new(title, fl!("dialog-cancel"), ok_text)
        .body(move |window, cx| {
            if initial_focus.replace(false)
                && let Some((_, first)) = inputs.first()
            {
                first.focus_handle(cx).focus(window, cx);
            }
            inputs
                .iter()
                .enumerate()
                .fold(FormGrid::new(), |grid, (index, (label, input))| {
                    grid.cell(FormRow::new(label.clone()).child(TextInput::new(
                        ("prompt-field", index),
                        input,
                        label.clone(),
                    )))
                })
        })
        .ready(move |_, cx| {
            ready
                .iter()
                .all(|input| !input.read(cx).value().trim().is_empty())
        })
        .on_ok(move |window, cx| {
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
        .open(window, cx);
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
    FormDialog::new(title, fl!("dialog-cancel"), ok_text)
        .hint(description)
        .danger(danger)
        .on_ok(move |window, cx| {
            on_ok(window, cx);
            true
        })
        .open(window, cx);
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
        window.open_dialog(cx, move |dialog, _, cx| {
            let ok_answered = Rc::clone(&ok_answered);
            let ok_answer = Rc::clone(&ok_answer);
            let close_answered = Rc::clone(&answered);
            let close_answer = Rc::clone(&on_answer);
            dialog
                .title(DialogHeading::new(fl!("credential-host-title")).hint(prompt.clone()))
                .w(DialogWidth::Form.pixels(cx))
                .footer(DialogFooter::confirm(
                    fl!("dialog-cancel"),
                    fl!("credential-host-trust"),
                ))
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
        let field = TextInput::new("credential-input", &input, prompt.clone()).reveal(secret);
        let ok_input = input.clone();
        let ok_answered = Rc::clone(&answered);
        let ok_answer = Rc::clone(&on_answer);
        let close_answered = Rc::clone(&answered);
        let close_answer = Rc::clone(&on_answer);
        dialog
            .title(DialogHeading::new(fl!("credential-title")).hint(prompt.clone()))
            .w(DialogWidth::Form.pixels(cx))
            .child(field)
            .footer(DialogFooter::confirm(
                fl!("dialog-cancel"),
                fl!("credential-ok"),
            ))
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
        dialog
            .title(DialogHeading::new(title.clone()))
            .w(DialogWidth::Wide.pixels(cx))
            .child(
                v_flex()
                    .gap_2()
                    .child(CodeBlock::new("command-line").lines([command.clone()]))
                    .child(
                        CodeBlock::new("command-output")
                            .lines(output.lines().map(|line| line.to_owned())),
                    ),
            )
            .footer(DialogFooter::close(fl!("dialog-close")).primary(true))
    });
}

/// Help > About Tenon: the icon, the name, which version this is and what it is for.
pub(super) fn about(window: &mut Window, cx: &mut App) {
    let version = fl!("about-version", version = crate::update::current_version());
    let version = if crate::update::RELEASE_BUILD {
        version
    } else {
        fl!("about-development", version = version)
    };
    let version = SharedString::from(version);
    window.open_dialog(cx, move |dialog, _, cx| {
        dialog
            .w(DialogWidth::Small.pixels(cx))
            .child(
                v_flex()
                    .items_center()
                    .gap_1()
                    .pt_4()
                    .pb_2()
                    .text_center()
                    .child(
                        gpui_kit::img(super::icons::APP_ICON)
                            .flex_none()
                            .size(super::theme::zoomed(80., cx)),
                    )
                    .child(div().mt_3().text_xl().font_semibold().child("Tenon"))
                    .child(text::muted(version.clone(), cx))
                    .child(div().mt_3().child(text::body(crate::i18n::fl_os!(
                        "about-description",
                        "about-description-macos",
                        "about-description-linux"
                    ))))
                    .child(
                        div()
                            .mt_2()
                            .child(text::caption(fl!("about-built-with"), cx)),
                    )
                    .child(div().mt_3().child(text::caption(fl!("about-license"), cx)))
                    .child(
                        div().text_sm().child(
                            Link::new("about-licenses", fl!("about-licenses"))
                                .on_click(|_, window, cx| super::licenses::open(window, cx)),
                        ),
                    ),
            )
            .footer(DialogFooter::close(fl!("dialog-close")).primary(true))
    });
}

/// The width most dialogs share.
pub(super) fn width(cx: &App) -> gpui_kit::Pixels {
    DialogWidth::Form.pixels(cx)
}

/// The width of dialogs with a list or columns.
pub(super) fn wide_width(cx: &App) -> gpui_kit::Pixels {
    DialogWidth::Wide.pixels(cx)
}

/// The top of a dialog: the title, large and bold, with a one-line hint under it.
pub(super) fn heading(
    title: impl Into<SharedString>,
    hint: Option<SharedString>,
    _cx: &App,
) -> gpui_kit::AnyElement {
    let mut heading = DialogHeading::new(title);
    if let Some(hint) = hint {
        heading = heading.hint(hint);
    }
    heading.into_any_element()
}

/// Like [`heading`], with what the dialog does as an icon on an accent tint before it.
pub(super) fn heading_with(
    icon: Ph,
    title: impl Into<SharedString>,
    hint: Option<SharedString>,
    _cx: &App,
) -> gpui_kit::AnyElement {
    let mut heading = DialogHeading::new(title).icon(icon);
    if let Some(hint) = hint {
        heading = heading.hint(hint);
    }
    heading.into_any_element()
}

/// A dialog's buttons at the bottom right: Cancel, then the action last, disabled until
/// `enabled`. `danger` marks a destructive action.
pub(super) fn footer(ok: impl Into<SharedString>, enabled: bool, danger: bool) -> DialogFooter {
    DialogFooter::confirm(fl!("dialog-cancel"), ok)
        .enabled(enabled)
        .danger(danger)
}

/// The git command lines a dialog's choices make, under "Will run", with a button that
/// copies them. Lines from [`tenon_backend::git_commands::command_lines`], updated as the
/// choices change.
pub(super) fn will_run(lines: Vec<String>, cx: &App) -> gpui_kit::AnyElement {
    let copy = Some(fl!("dialog-copy-command"));
    code_block(fl!("dialog-will-run"), lines, copy, cx)
}

/// Lines of code under a small label, on a tinted block; with `copy`, a button with that
/// name copies them.
pub(super) fn code_block(
    label: String,
    lines: Vec<String>,
    copy: Option<String>,
    _cx: &App,
) -> gpui_kit::AnyElement {
    CodeBlock::new(SharedString::from(format!("code-block-{label}")))
        .label(label)
        .lines(lines)
        .when_some(copy, |block, name| block.copy(name))
        .into_any_element()
}

/// Draws the dialog again whenever `input` changes, so its buttons follow what is typed.
pub(super) fn follow_input(
    input: &gpui_kit::Entity<InputState>,
    window: &mut Window,
    cx: &mut App,
) {
    window
        .subscribe(input, cx, |_, event: &InputEvent, window, _| {
            if matches!(event, InputEvent::Change) {
                window.refresh();
            }
        })
        .detach();
}
