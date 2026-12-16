//! The Add submodule dialog: the URL, where it goes in the worktree (following the URL's
//! name until edited) and, optionally, the branch to follow.

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::component::{
    WindowExt as _,
    input::{InputEvent, InputState},
};
use gpui_kit::{App, AppContext as _, Entity, Focusable as _, ParentElement as _, Window};
use tenon_kit::form::{FormGrid, FormRow, TextInput};
use tenon_model::Operation;

use super::icons::Ph;
use super::repo_view::RepoView;
use crate::i18n::fl;
use crate::paths;

pub(super) fn open_add(view: Entity<RepoView>, window: &mut Window, cx: &mut App) {
    let url = cx.new(|cx| InputState::new(window, cx).placeholder(fl!("clone-url-placeholder")));
    let path = cx.new(|cx| InputState::new(window, cx));
    let branch =
        cx.new(|cx| InputState::new(window, cx).placeholder(fl!("submodule-branch-placeholder")));
    // The path follows the URL until the user edits it.
    let path_edited = Rc::new(Cell::new(false));
    {
        let path = path.clone();
        let path_edited = Rc::clone(&path_edited);
        window
            .subscribe(&url, cx, move |url, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::Change) && !path_edited.get() {
                    let derived =
                        paths::repo_name_from_url(&url.read(cx).value()).unwrap_or_default();
                    // `set_value` emits no change event, so this does not count as an edit.
                    path.update(cx, |path, cx| path.set_value(derived, window, cx));
                }
            })
            .detach();
    }
    {
        let path_edited = Rc::clone(&path_edited);
        cx.subscribe(&path, move |_, event: &InputEvent, _| {
            if matches!(event, InputEvent::Change) {
                path_edited.set(true);
            }
        })
        .detach();
    }

    super::dialogs::follow_input(&url, window, cx);
    super::dialogs::follow_input(&path, window, cx);
    let initial_focus = Cell::new(true);
    window.open_dialog(cx, move |dialog, window, cx| {
        if initial_focus.replace(false) {
            url.focus_handle(cx).focus(window, cx);
        }
        let ok = (url.clone(), path.clone(), branch.clone(), view.clone());
        let filled =
            !url.read(cx).value().trim().is_empty() && !path.read(cx).value().trim().is_empty();
        dialog
            .title(super::dialogs::heading_with(
                Ph::Package,
                fl!("submodule-add-title"),
                Some(fl!("submodule-add-hint").into()),
                cx,
            ))
            .w(super::dialogs::width(cx))
            .child(
                FormGrid::new()
                    .cell(FormRow::new(fl!("clone-url")).child(TextInput::new(
                        "submodule-url",
                        &url,
                        fl!("clone-url"),
                    )))
                    .cell(
                        FormRow::new(fl!("submodule-path"))
                            .hint(fl!("submodule-path-description"))
                            .child(
                                TextInput::new("submodule-path", &path, fl!("submodule-path"))
                                    .mono(true),
                            ),
                    )
                    .cell(FormRow::new(fl!("submodule-branch")).child(TextInput::new(
                        "submodule-branch",
                        &branch,
                        fl!("submodule-branch"),
                    ))),
            )
            .footer(super::dialogs::footer(
                fl!("submodule-add-ok"),
                filled,
                false,
            ))
            .on_ok(move |_, window, cx| {
                let (url, path, branch, view) = &ok;
                let url = url.read(cx).value().trim().to_owned();
                let path = path
                    .read(cx)
                    .value()
                    .trim()
                    .replace('\\', "/")
                    .trim_matches('/')
                    .to_owned();
                let branch = branch.read(cx).value().trim().to_owned();
                if url.is_empty() || path.is_empty() {
                    return false;
                }
                let operation = Operation::SubmoduleAdd {
                    url,
                    path,
                    branch: (!branch.is_empty()).then_some(branch),
                };
                view.update(cx, |this, cx| this.run(operation, window, cx));
                true
            })
    });
}
