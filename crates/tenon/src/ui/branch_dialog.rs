//! The New branch dialog: the name (spaces become dashes),
//! where it starts, and whether to check it out. The button stays off until git would
//! accept the name and no branch has it yet.

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _, WindowExt as _,
    checkbox::Checkbox,
    form::{Field, Form},
    h_flex,
    input::{Input, InputState},
};
use gpui_kit::{
    App, AppContext as _, Axis, Focusable as _, ParentElement as _, SharedString, Styled as _,
    Window, div, prelude::FluentBuilder as _,
};
use tenon_backend::git_commands::command_lines;
use tenon_model::{Head, Operation, RefsSnapshot};

use super::dialogs;
use super::icons::Ph;
use super::repo::RepoHandle;
use crate::i18n::fl;
use crate::ref_tree::valid_ref_name;

/// Opens the dialog for a branch starting at `start` (a branch, tag or commit), or at
/// HEAD when there is none.
pub(super) fn open(
    handle: RepoHandle,
    refs: Option<&RefsSnapshot>,
    start: Option<String>,
    window: &mut Window,
    cx: &mut App,
) {
    let taken: Vec<String> = refs
        .map(|refs| refs.branches.iter().map(|b| b.name.clone()).collect())
        .unwrap_or_default();
    // What the start is called and drawn with.
    let (start_label, start_icon) = match &start {
        Some(start) if is_commit_id(start) => {
            (start.get(..7).unwrap_or(start).to_owned(), Ph::GitCommit)
        }
        Some(start) => (start.clone(), Ph::GitBranch),
        None => match refs.map(|refs| &refs.head) {
            Some(Head::Branch(name) | Head::Unborn(name)) => (name.clone(), Ph::GitBranch),
            Some(Head::Detached(id)) => (id.get(..7).unwrap_or(id).to_owned(), Ph::GitCommit),
            None => ("HEAD".to_owned(), Ph::GitCommit),
        },
    };
    let start_label = SharedString::from(start_label);
    let name = cx.new(|cx| InputState::new(window, cx));
    dialogs::follow_input(&name, window, cx);
    let checkout = Rc::new(Cell::new(true));
    let initial_focus = Cell::new(true);
    window.open_dialog(cx, move |dialog, window, cx| {
        if initial_focus.replace(false) {
            name.focus_handle(cx).focus(window, cx);
        }
        let muted = cx.theme().muted_foreground;
        let typed = super::repo_view::branch_name(&name.read(cx).value());
        let exists = taken.contains(&typed);
        let valid = valid_ref_name(&typed) && !exists;
        let command = valid
            .then(|| Operation::CreateBranch {
                name: typed.clone(),
                start: start.clone(),
                checkout: checkout.get(),
            })
            .as_ref()
            .and_then(command_lines);
        let toggle = Rc::clone(&checkout);
        let ok = (
            name.clone(),
            handle.clone(),
            start.clone(),
            Rc::clone(&checkout),
            taken.clone(),
        );
        dialog
            .title(dialogs::heading_with(
                Ph::GitBranch,
                fl!("branch-new-title"),
                Some(fl!("branch-new-hint").into()),
                cx,
            ))
            .w(dialogs::width(cx))
            .child(
                Form::new()
                    .label_layout(Axis::Vertical)
                    .child(
                        super::dialogs::labeled(fl!("branch-new-name"))
                            .child(
                                Input::new(&name)
                                    .prefix(Icon::new(Ph::GitBranch).small().text_color(muted)),
                            )
                            .when(exists, |field| field.error(fl!("branch-new-exists"))),
                    )
                    .child(
                        super::dialogs::labeled(fl!("branch-new-start")).child(
                            h_flex()
                                .h_8()
                                .gap_2()
                                .items_center()
                                .child(Icon::new(start_icon).small().text_color(muted))
                                .child(div().text_sm().child(start_label.clone())),
                        ),
                    )
                    .child(
                        Field::new().child(
                            Checkbox::new("branch-new-checkout")
                                .label(fl!("branch-new-checkout"))
                                .checked(checkout.get())
                                .on_click(move |checked, window, _| {
                                    toggle.set(*checked);
                                    window.refresh();
                                }),
                        ),
                    )
                    .when_some(command, |form, lines| {
                        form.child(Field::new().child(dialogs::will_run(lines, cx)))
                    }),
            )
            .footer(dialogs::footer(fl!("branch-new-create"), valid, false))
            .on_ok(move |_, window, cx| {
                let (name, handle, start, checkout, taken) = &ok;
                let name = super::repo_view::branch_name(&name.read(cx).value());
                if !valid_ref_name(&name) || taken.contains(&name) {
                    return false;
                }
                let operation = Operation::CreateBranch {
                    name,
                    start: start.clone(),
                    checkout: checkout.get(),
                };
                handle.run(operation, window, cx).detach();
                true
            })
    });
}

fn is_commit_id(text: &str) -> bool {
    text.len() == 40 && text.chars().all(|c| c.is_ascii_hexdigit())
}
