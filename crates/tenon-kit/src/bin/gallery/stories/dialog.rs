//! Stories of `tenon_kit::dialog`.

use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::{ActiveTheme as _, WindowExt as _, h_flex, v_flex};
use gpui_kit::{
    AnyElement, AnyView, App, AppContext as _, Context, Entity, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, Styled as _, Window, div,
};
use tenon_kit::controls::ActionButton;
use tenon_kit::dialog::{
    CodeBlock, DialogFooter, DialogHeading, DialogWidth, Field, FormDialog, ModalShell,
};
use tenon_kit::icons::Ph;
use tenon_kit::theme::zoomed;

use super::preferences::{self, Start};
use super::{Story, specimen, stateless, variants};

pub(crate) fn stories() -> Vec<Story> {
    vec![
        Story {
            id: "dialog.heading",
            section: "Dialogs",
            title: "Heading",
            build: |_, cx| stateless(heading, cx),
        },
        Story {
            id: "dialog.footer",
            section: "Dialogs",
            title: "Footer",
            build: |_, cx| stateless(footer, cx),
        },
        Story {
            id: "dialog.field",
            section: "Dialogs",
            title: "Field",
            build: |window, cx| -> AnyView { cx.new(|cx| FieldDemo::new(window, cx)).into() },
        },
        Story {
            id: "dialog.code-block",
            section: "Dialogs",
            title: "Code block",
            build: |_, cx| stateless(code_block, cx),
        },
        Story {
            id: "dialog.widths",
            section: "Dialogs",
            title: "Widths",
            build: |_, cx| stateless(widths, cx),
        },
        Story {
            id: "dialog.modal-shell",
            section: "Dialogs",
            title: "Modal shell",
            build: |window, cx| -> AnyView {
                preferences::view(Start::General, false, window, cx).into()
            },
        },
        Story {
            id: "dialog.open",
            section: "Dialogs",
            title: "Open a dialog",
            build: |_, cx| -> AnyView { cx.new(|_| OpenDemo).into() },
        },
    ]
}

/// A dialog drawn inline: the card with gpui-kit's 16px padding that the pieces sit in.
fn card(width: DialogWidth, cx: &App, content: impl IntoElement) -> AnyElement {
    let theme = cx.theme();
    v_flex()
        .w(width.pixels(cx))
        .max_w_full()
        .gap_4()
        .p_4()
        .overflow_hidden()
        .bg(theme.background)
        .border_1()
        .border_color(theme.border)
        .rounded(theme.radius_lg)
        .child(content)
        .into_any_element()
}

fn heading(_: &mut Window, cx: &mut App) -> AnyElement {
    let frame = |id: &'static str, heading: DialogHeading| {
        div()
            .id(id)
            .child(card(DialogWidth::Form, cx, heading))
            .into_any_element()
    };
    specimen(
        "Heading",
        "The title is text_lg semibold with a one-line muted hint; the icon tile is the large accent IconTile. Room is kept at the right for the dialog's close button.",
        variants()
            .columns(1)
            .variant(
                "Icon, title and hint",
                frame(
                    "with-icon",
                    DialogHeading::new("Create branch")
                        .hint("Starts at the current commit.")
                        .icon(Ph::GitBranch),
                ),
            )
            .variant(
                "Icon and title",
                frame("icon-only", DialogHeading::new("Preferences").icon(Ph::Gear)),
            )
            .variant(
                "Title and hint",
                frame(
                    "no-icon",
                    DialogHeading::new("Rename branch").hint("Remote branches keep their name."),
                ),
            )
            .variant("Title only", frame("plain", DialogHeading::new("Stash changes")))
            .variant(
                "Long text",
                frame(
                    "long",
                    DialogHeading::new("Delete branch feature/a-very-long-name-that-keeps-going-and-going")
                        .hint("This removes the branch from the repository and from every worktree that has it checked out.")
                        .icon(Ph::Warning),
                ),
            ),
    )
    .into_any_element()
}

fn footer(_: &mut Window, cx: &mut App) -> AnyElement {
    let band = |id: &'static str, footer: DialogFooter| {
        div()
            .id(id)
            .child(card(
                DialogWidth::Form,
                cx,
                v_flex()
                    .gap_4()
                    .child(div().text_sm().child("Content of the dialog."))
                    .child(footer),
            ))
            .into_any_element()
    };
    specimen(
        "Footer",
        "A band on a 40% muted tint with a hairline, reaching the dialog's edges and bottom. Cancel is ghost and sits before the action, which is primary, or danger for destructive actions.",
        variants()
            .columns(1)
            .variant(
                "Cancel and action",
                band("confirm", DialogFooter::confirm("Cancel", "Create")),
            )
            .variant(
                "Action disabled",
                band(
                    "disabled",
                    DialogFooter::confirm("Cancel", "Create").enabled(false),
                ),
            )
            .variant(
                "Danger",
                band(
                    "danger",
                    DialogFooter::confirm("Cancel", "Delete").danger(true),
                ),
            )
            .variant("Close only", band("close", DialogFooter::close("Close")))
            .variant(
                "Close, primary",
                band("close-primary", DialogFooter::close("Close").primary(true)),
            )
            .variant(
                "Secondary button and a status",
                band(
                    "secondary",
                    DialogFooter::close("Close")
                        .primary(true)
                        .secondary(
                            ActionButton::outline("story-copy", "Copy the request").icon(Ph::Copy),
                        )
                        .start(
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child("5,931 characters"),
                        ),
                ),
            )
            .variant(
                "Content at the left",
                band(
                    "start",
                    DialogFooter::confirm("Cancel", "Push").start(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child("2 commits ahead of origin/main"),
                    ),
                ),
            ),
    )
    .into_any_element()
}

/// Fields around real inputs, which need state of their own.
struct FieldDemo {
    inputs: [Entity<InputState>; 5],
}

impl FieldDemo {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut input = |value: &str| {
            let value = value.to_string();
            cx.new(|cx| InputState::new(window, cx).default_value(value))
        };
        Self {
            inputs: [
                input("feature/login"),
                input("main"),
                input("main"),
                input("origin"),
                input("https://example.com/repo.git"),
            ],
        }
    }
}

impl Render for FieldDemo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let cell = |field: Field| div().w(zoomed(420., cx)).max_w_full().child(field);
        let [name, start, taken, remote, url] = &self.inputs;
        specimen(
            "Field",
            "A control with its label above it (text_xs, medium, muted) and an optional hint or error under it.",
            variants()
                .columns(2)
                .variant("Label", cell(Field::new("Name").child(Input::new(name))))
                .variant(
                    "Hint",
                    cell(
                        Field::new("Start point")
                            .hint("A branch, tag or commit.")
                            .child(Input::new(start)),
                    ),
                )
                .variant(
                    "Error",
                    cell(
                        Field::new("Name")
                            .hint("Not shown while there is an error.")
                            .error("A branch with this name already exists.")
                            .child(Input::new(taken)),
                    ),
                )
                .variant(
                    "Two fields in a form",
                    v_flex()
                        .w(zoomed(420., cx))
                        .max_w_full()
                        .gap_3()
                        .child(Field::new("Remote").child(Input::new(remote)))
                        .child(Field::new("URL").child(Input::new(url))),
                ),
        )
    }
}

fn code_block(_: &mut Window, cx: &mut App) -> AnyElement {
    let long = (1..=20).map(|n| format!("git log --oneline -n {n}"));
    specimen(
        "Code block",
        "Lines of code on a tinted block (the well color, which shows in dialogs too), in the mono font; past 12rem it scrolls. The label and the Copy button are optional.",
        variants()
            .columns(1)
            .variant(
                "With Copy",
                div().w(zoomed(480., cx)).max_w_full().child(
                    CodeBlock::new("code-commands").label("Will run")
                        .lines([
                            "git fetch --prune origin",
                            "git merge --no-ff feature/login",
                        ])
                        .copy("Copy commands")
                        .on_copy(|_, _| {}),
                ),
            )
            .variant(
                "Without Copy",
                div()
                    .w(zoomed(480., cx))
                    .max_w_full()
                    .child(CodeBlock::new("code-path").label("Path").lines(["/home/user/projects/tenon"])),
            )
            .variant(
                "Without a label",
                div()
                    .w(zoomed(480., cx))
                    .max_w_full()
                    .child(CodeBlock::new("code-bare").lines(["error: failed to push some refs"])),
            )
            .variant(
                "Scrolling",
                div()
                    .w(zoomed(480., cx))
                    .max_w_full()
                    .child(CodeBlock::new("code-output").label("Output").lines(long).copy("Copy output")),
            ),
    )
    .into_any_element()
}

fn widths(_: &mut Window, cx: &mut App) -> AnyElement {
    let sample = |id: &'static str, width: DialogWidth, name: &'static str| {
        div()
            .id(id)
            .child(card(
                width,
                cx,
                DialogHeading::new(name).hint(format!("{} px at 100% zoom", width.base())),
            ))
            .into_any_element()
    };
    specimen(
        "Widths",
        "Four named widths, scaled with the zoom; a dialog is never wider than its window.",
        variants()
            .columns(1)
            .variant("Small", sample("small", DialogWidth::Small, "A question"))
            .variant("Form", sample("form", DialogWidth::Form, "A form"))
            .variant("Wide", sample("wide", DialogWidth::Wide, "A wide form"))
            .variant(
                "Large",
                sample("large", DialogWidth::Large, "A large modal"),
            ),
    )
    .into_any_element()
}

/// Buttons that open real dialogs built from the frame.
struct OpenDemo;

impl Render for OpenDemo {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        specimen(
            "Open a dialog",
            "Real dialogs, opened with `FormDialog` and `ModalShell::configure`.",
            h_flex()
                .gap_3()
                .child(
                    ActionButton::new("open-form", "Form dialog").on_click(|_, window, cx| {
                        let name =
                            cx.new(|cx| InputState::new(window, cx).placeholder("feature/login"));
                        FormDialog::new("Create branch", "Cancel", "Create")
                            .hint("Starts at the current commit.")
                            .icon(Ph::GitBranch)
                            .body(move |_, _| {
                                Field::new("Name")
                                    .hint("Letters, digits, dashes and slashes.")
                                    .child(Input::new(&name))
                            })
                            .open(window, cx);
                    }),
                )
                .child(
                    ActionButton::new("open-danger", "Destructive dialog").on_click(
                        |_, window, cx| {
                            FormDialog::new("Delete branch", "Cancel", "Delete")
                                .hint("This cannot be undone.")
                                .icon(Ph::Warning)
                                .danger(true)
                                .width(DialogWidth::Small)
                                .body(|_, _| {
                                    CodeBlock::new("delete-commands")
                                        .label("Will run")
                                        .lines(["git branch -D feature/login"])
                                        .copy("Copy commands")
                                })
                                .open(window, cx);
                        },
                    ),
                )
                .child(
                    ActionButton::new("open-modal", "Large modal").on_click(|_, window, cx| {
                        let page = preferences::view(Start::Ai, true, window, cx);
                        window.open_dialog(cx, move |dialog, _, cx| {
                            ModalShell::configure(dialog, cx).child(page.clone())
                        });
                    }),
                ),
        )
    }
}
