//! Small reusable dialogs: ask for text, confirm an action, answer git's questions, show a
//! command's output.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Sizable as _, StyledExt as _, WindowExt as _,
    button::{Button, ButtonVariant, ButtonVariants as _},
    dialog::{DialogAction, DialogClose, DialogFooter},
    form::{Field, Form},
    h_flex,
    input::{Input, InputEvent, InputState, Textarea, TextareaState},
    scroll::ScrollableElement as _,
    v_flex,
};
use gpui_kit::{
    App, AppContext as _, Axis, Focusable as _, InteractiveElement as _, IntoElement,
    ParentElement as _, PathPromptOptions, RenderOnce, SharedString, Styled as _, Window, div,
    prelude::FluentBuilder as _, px,
};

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
        let filled = !input.read(cx).value().trim().is_empty();
        dialog
            .title(heading(title.clone(), description.clone(), cx))
            .w(width(cx))
            .child(Input::new(&input))
            .footer(footer(ok_text.clone(), filled, false))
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
            .title(heading(title.clone(), None, cx))
            .w(width(cx))
            .child(Textarea::new(&input))
            .footer(footer(ok_text.clone(), true, false))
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
    for (_, input) in &inputs {
        follow_input(input, window, cx);
    }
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
        let filled = submit
            .iter()
            .all(|input| !input.read(cx).value().trim().is_empty());
        dialog
            .title(heading(title.clone(), None, cx))
            .w(width(cx))
            .child(
                Form::new().label_layout(Axis::Vertical).children(
                    inputs
                        .iter()
                        .map(|(label, input)| labeled(label.clone()).child(Input::new(input))),
                ),
            )
            .footer(footer(ok_text.clone(), filled, false))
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
    window.open_dialog(cx, move |dialog, _, cx| {
        let on_ok = Rc::clone(&on_ok);
        dialog
            .title(heading(title.clone(), Some(description.clone()), cx))
            .w(width(cx))
            .footer(footer(ok_text.clone(), true, danger))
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
        window.open_dialog(cx, move |dialog, _, cx| {
            let ok_answered = Rc::clone(&ok_answered);
            let ok_answer = Rc::clone(&ok_answer);
            let close_answered = Rc::clone(&answered);
            let close_answer = Rc::clone(&on_answer);
            dialog
                .title(heading(
                    fl!("credential-host-title"),
                    Some(prompt.clone()),
                    cx,
                ))
                .w(width(cx))
                .footer(footer(fl!("credential-host-trust"), true, false))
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
            .title(heading(fl!("credential-title"), Some(prompt.clone()), cx))
            .w(width(cx))
            .child(field)
            .footer(footer(fl!("credential-ok"), true, false))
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
            .title(heading(title.clone(), None, cx))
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
            .footer(bar(DialogFooter::new().child(slot(
                DialogClose::new().child(Button::new("close").label(fl!("dialog-close")).primary()),
            ))))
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
        let muted = cx.theme().muted_foreground;
        dialog
            .w(super::theme::zoomed(400., cx))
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
                    .child(div().text_sm().text_color(muted).child(version.clone()))
                    .child(div().mt_3().text_sm().child(crate::i18n::fl_os!(
                        "about-description",
                        "about-description-macos",
                        "about-description-linux"
                    )))
                    .child(
                        div()
                            .mt_2()
                            .text_xs()
                            .text_color(muted)
                            .child(fl!("about-built-with")),
                    )
                    .child(
                        div()
                            .mt_3()
                            .text_xs()
                            .text_color(muted)
                            .child(fl!("about-license")),
                    )
                    .child(
                        Button::new("about-licenses")
                            .link()
                            .small()
                            .label(fl!("about-licenses"))
                            .on_click(|_, window, cx| super::licenses::open(window, cx)),
                    ),
            )
            .footer(bar(DialogFooter::new().child(slot(
                DialogClose::new().child(Button::new("close").label(fl!("dialog-close")).primary()),
            ))))
    });
}

/// The width most dialogs share.
pub(super) fn width(cx: &App) -> gpui_kit::Pixels {
    super::theme::zoomed(520., cx)
}

/// The top of a dialog: the title, large and bold, with a one-line hint under it.
pub(super) fn heading(
    title: impl Into<SharedString>,
    hint: Option<SharedString>,
    cx: &App,
) -> gpui_kit::AnyElement {
    heading_text(title, hint, cx).into_any_element()
}

/// Like [`heading`], with what the dialog does as an icon on an accent tint before it.
pub(super) fn heading_with(
    icon: Ph,
    title: impl Into<SharedString>,
    hint: Option<SharedString>,
    cx: &App,
) -> gpui_kit::AnyElement {
    let theme = cx.theme();
    gpui_kit::component::h_flex()
        .items_center()
        .gap_3()
        .child(
            div()
                .flex_none()
                .size_10()
                .rounded(theme.radius_lg)
                .bg(theme.primary.opacity(0.14))
                .flex()
                .items_center()
                .justify_center()
                .child(
                    gpui_kit::component::Icon::new(icon)
                        .size_5()
                        .text_color(theme.primary),
                ),
        )
        .child(heading_text(title, hint, cx))
        .into_any_element()
}

fn heading_text(
    title: impl Into<SharedString>,
    hint: Option<SharedString>,
    cx: &App,
) -> gpui_kit::Div {
    let muted = cx.theme().muted_foreground;
    v_flex()
        .min_w_0()
        .pr_6()
        .gap_0p5()
        .child(div().text_lg().font_semibold().child(title.into()))
        .children(hint.map(|hint| {
            div()
                .text_sm()
                .font_weight(gpui_kit::FontWeight::NORMAL)
                .text_color(muted)
                .child(hint)
        }))
}

/// A dialog's buttons at the bottom right: Cancel, then the action last, disabled until
/// `enabled`. `danger` marks a destructive action.
pub(super) fn footer(ok: impl Into<SharedString>, enabled: bool, danger: bool) -> FooterBar {
    let ok = Button::new("ok")
        .label(ok.into())
        .with_variant(if danger {
            ButtonVariant::Danger
        } else {
            ButtonVariant::Primary
        })
        .disabled(!enabled);
    bar(DialogFooter::new()
        .child(slot(DialogClose::new().child(
            Button::new("cancel").label(fl!("dialog-cancel")).ghost(),
        )))
        .child(slot(DialogAction::new().child(ok))))
}

/// A form field with its label above it, small, medium and muted, so the values stand
/// out.
pub(super) fn labeled(label: impl Into<SharedString>) -> Field {
    let label = label.into();
    Field::new().label_fn(move |_, cx| {
        div()
            .text_xs()
            .font_weight(gpui_kit::FontWeight::MEDIUM)
            .text_color(cx.theme().muted_foreground)
            .child(label.clone())
    })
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
    cx: &App,
) -> gpui_kit::AnyElement {
    let theme = cx.theme();
    let text = lines.join("\n");
    v_flex()
        .w_full()
        .gap_1()
        .child(
            div()
                .text_xs()
                .font_weight(gpui_kit::FontWeight::MEDIUM)
                .text_color(theme.muted_foreground)
                .child(label.clone()),
        )
        .child(
            h_flex()
                .w_full()
                .items_start()
                .gap_1()
                .pl_2()
                .pr_1()
                .py_1()
                .min_h_7()
                .rounded(theme.radius)
                .bg(theme.muted)
                .child(
                    v_flex()
                        .id(SharedString::from(format!("code-block-{label}")))
                        .flex_1()
                        .min_w_0()
                        .max_h(gpui_kit::rems(12.))
                        .overflow_y_scrollbar()
                        .py(px(2.))
                        .text_xs()
                        .font_family(theme.mono_font_family.clone())
                        .children(lines.into_iter().map(|line| div().child(line))),
                )
                .when_some(copy, |block, name| {
                    block.child(
                        Button::new("code-block-copy")
                            .ghost()
                            .xsmall()
                            .icon(gpui_kit::component::Icon::new(Ph::Copy))
                            .accessibility_label(name.clone())
                            .tooltip(name)
                            .on_click(move |_, window, cx| {
                                super::copy_to_clipboard(text.clone(), window, cx);
                            }),
                    )
                }),
        )
        .into_any_element()
}

/// gpui-kit's padding inside a dialog, on every side.
const DIALOG_PADDING: f32 = 16.;

/// A dialog's buttons on a band of their own: it reaches the dialog's edges and bottom,
/// on a light tint under a hairline, so the card reads as content above its actions.
#[derive(IntoElement)]
pub(super) struct FooterBar(DialogFooter);

/// Puts `footer` on the dialog's button band.
pub(super) fn bar(footer: DialogFooter) -> FooterBar {
    FooterBar(footer)
}

impl RenderOnce for FooterBar {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let edge = px(DIALOG_PADDING);
        div()
            .mx(-edge)
            .mb(-edge)
            .mt_1()
            .px(edge)
            .py_3()
            .bg(theme.muted.opacity(0.45))
            .border_t_1()
            .border_color(theme.border)
            .rounded_b(theme.radius_lg - px(1.))
            .child(self.0)
    }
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

/// Keeps a footer button (`DialogClose`, `DialogAction`) at its natural width; on their own
/// they fill the footer, which makes the primary button a wide slab.
pub(super) fn slot(button: impl gpui_kit::IntoElement) -> impl gpui_kit::IntoElement {
    div().flex_none().min_w_20().child(button)
}
