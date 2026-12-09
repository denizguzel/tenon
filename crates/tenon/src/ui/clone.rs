//! The clone dialog: URL, target folder and name, and whether to clone submodules.

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    WindowExt as _,
    button::{Button, ButtonVariants as _},
    checkbox::Checkbox,
    dialog::{DialogAction, DialogClose, DialogFooter},
    form::{Field, Form},
    h_flex,
    input::{Input, InputEvent, InputState},
};
use gpui_kit::{
    App, AppContext as _, Axis, Focusable as _, ParentElement as _, PathPromptOptions, Styled as _,
    WeakEntity, Window,
};

use super::workspace::Workspace;
use crate::i18n::fl;
use crate::paths;

/// What the user asked to clone.
pub(super) struct CloneRequest {
    pub(super) url: String,
    /// Where the repository goes, in the syntax of the chosen folder.
    pub(super) path: String,
    pub(super) recursive: bool,
}

pub(super) fn open(
    workspace: WeakEntity<Workspace>,
    folder: String,
    window: &mut Window,
    cx: &mut App,
) {
    let url = cx.new(|cx| InputState::new(window, cx).placeholder(fl!("clone-url-placeholder")));
    let folder = cx.new(|cx| InputState::new(window, cx).default_value(folder));
    let name = cx.new(|cx| InputState::new(window, cx));
    let recursive = Rc::new(Cell::new(true));
    // The name follows the URL until the user edits it.
    let name_edited = Rc::new(Cell::new(false));
    {
        let name = name.clone();
        let name_edited = Rc::clone(&name_edited);
        window
            .subscribe(&url, cx, move |url, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::Change) && !name_edited.get() {
                    let derived =
                        paths::repo_name_from_url(&url.read(cx).value()).unwrap_or_default();
                    // `set_value` emits no change event, so this does not count as an edit.
                    name.update(cx, |name, cx| name.set_value(derived, window, cx));
                }
            })
            .detach();
    }
    {
        let name_edited = Rc::clone(&name_edited);
        cx.subscribe(&name, move |_, event: &InputEvent, _| {
            if matches!(event, InputEvent::Change) {
                name_edited.set(true);
            }
        })
        .detach();
    }

    let initial_focus = Cell::new(true);
    window.open_dialog(cx, move |dialog, window, cx| {
        if initial_focus.replace(false) {
            url.focus_handle(cx).focus(window, cx);
        }
        let browse_folder = folder.clone();
        let ok = (
            url.clone(),
            folder.clone(),
            name.clone(),
            Rc::clone(&recursive),
        );
        let workspace = workspace.clone();
        let toggle = Rc::clone(&recursive);
        dialog
            .title(fl!("clone-title"))
            .w_128()
            .child(
                Form::new()
                    .label_layout(Axis::Horizontal)
                    .child(Field::new().label(fl!("clone-url")).child(Input::new(&url)))
                    .child(
                        Field::new().label(fl!("clone-folder")).child(
                            h_flex().gap_2().child(Input::new(&folder).flex_1()).child(
                                Button::new("clone-browse")
                                    .icon(IconName::FolderOpen)
                                    .outline()
                                    .tooltip(fl!("clone-browse"))
                                    .on_click(move |_, window, cx| {
                                        browse(browse_folder.clone(), window, cx);
                                    }),
                            ),
                        ),
                    )
                    .child(
                        Field::new()
                            .label(fl!("clone-name"))
                            .child(Input::new(&name)),
                    )
                    .child(
                        Field::new().child(
                            Checkbox::new("clone-recursive")
                                .label(fl!("clone-recursive"))
                                .checked(recursive.get())
                                .on_click(move |checked, window, _| {
                                    toggle.set(*checked);
                                    window.refresh();
                                }),
                        ),
                    ),
            )
            .footer(
                DialogFooter::new()
                    .child(super::dialogs::slot(DialogClose::new().child(
                        Button::new("cancel").label(fl!("dialog-cancel")).outline(),
                    )))
                    .child(super::dialogs::slot(
                        DialogAction::new()
                            .child(Button::new("ok").label(fl!("clone-ok")).primary()),
                    )),
            )
            .on_ok(move |_, window, cx| {
                let (url, folder, name, recursive) = &ok;
                let url = url.read(cx).value().trim().to_owned();
                let folder = folder.read(cx).value().trim().to_owned();
                let name = name.read(cx).value().trim().to_owned();
                if url.is_empty() || folder.is_empty() || name.is_empty() {
                    return false;
                }
                let request = CloneRequest {
                    url,
                    path: paths::join(&folder, &name),
                    recursive: recursive.get(),
                };
                let _ = workspace.update(cx, |workspace, cx| {
                    workspace.clone_repository(request, folder, window, cx);
                });
                true
            })
    });
}

/// Lets the user pick the target folder with the system's folder dialog.
fn browse(folder: gpui_kit::Entity<InputState>, window: &mut Window, cx: &mut App) {
    let picked = cx.prompt_for_paths(PathPromptOptions {
        files: false,
        directories: true,
        multiple: false,
        prompt: Some(fl!("clone-browse").into()),
    });
    window
        .spawn(cx, async move |cx| {
            if let Ok(Ok(Some(paths))) = picked.await
                && let Some(path) = paths.into_iter().next()
            {
                let _ = cx.update(|window, cx| {
                    folder.update(cx, |folder, cx| {
                        folder.set_value(path.display().to_string(), window, cx);
                    });
                });
            }
        })
        .detach();
}
