//! The context menus of Local Changes: file rows, folders and diff hunks.

use gpui_kit::component::menu::{PopupMenu, PopupMenuItem};
use gpui_kit::{App, Context, Entity, Window};
use tenon_model::{LfsCommand, Operation};

use super::conflicts::conflict_menu;
use super::stash_files;
use super::{LocalChangesView, PatchAction};
use crate::changes::{self, IgnoreRule, Section};
use crate::i18n::fl;
use crate::ui::file_view::{self, FileTab};

/// The file row a context menu is for.
#[derive(Clone, Copy)]
pub(super) struct MenuRow<'a> {
    pub(super) section: Section,
    pub(super) path: &'a str,
    pub(super) conflicted: bool,
    pub(super) untracked: bool,
}

pub(super) fn change_menu(
    menu: PopupMenu,
    view: &Entity<LocalChangesView>,
    row: MenuRow<'_>,
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    let MenuRow {
        section,
        path,
        conflicted,
        untracked,
    } = row;
    if conflicted {
        return conflict_menu(menu, view, section, path);
    }
    let stage_label = match section {
        Section::Unstaged => fl!("changes-menu-stage"),
        Section::Staged => fl!("changes-menu-unstage"),
    };
    let stage = {
        let (view, path) = (view.clone(), path.to_owned());
        PopupMenuItem::new(stage_label).on_click(move |_, window, cx| {
            view.update(cx, |this, cx| {
                let paths = this.targets(section, &path);
                this.toggle_stage(section, paths, window, cx);
            });
        })
    };
    let (copy, explorer) = path_items(view, path);
    let open = {
        let (view, path) = (view.clone(), path.to_owned());
        PopupMenuItem::new(fl!("changes-menu-open")).on_click(move |_, window, cx| {
            view.update(cx, |view, cx| view.open_file(&path, window, cx))
        })
    };
    let file_item = |label: String, tab: FileTab| {
        let (view, path) = (view.clone(), path.to_owned());
        PopupMenuItem::new(label).on_click(move |_, window, cx| {
            let repo = view.read(cx).repo.clone();
            file_view::open(repo, path.clone(), tab, None, window, cx);
        })
    };
    let stash = {
        let (view, path) = (view.clone(), path.to_owned());
        PopupMenuItem::new(fl!("changes-menu-stash")).on_click(move |_, window, cx| {
            let paths = view.read(cx).targets(section, &path);
            let repo = view.read(cx).repo.clone();
            stash_files(repo, paths, window, cx);
        })
    };
    let mut menu = menu.item(stage).item(stash).separator();
    // An untracked file has no history to show.
    if !untracked {
        menu = menu
            .item(file_item(fl!("file-menu-history"), FileTab::History))
            .item(file_item(fl!("file-menu-blame"), FileTab::Blame))
            .separator();
    }
    menu = menu.item(open).item(copy).item(explorer);
    if untracked {
        menu = ignore_submenu(menu, view, path, window, cx);
    }
    menu = lfs_submenu(menu, view, path, window, cx);
    if section == Section::Unstaged {
        let (view, path) = (view.clone(), path.to_owned());
        menu = menu.separator().item(
            PopupMenuItem::new(fl!("changes-menu-discard"))
                .danger()
                .on_click(move |_, window, cx| {
                    view.update(cx, |this, cx| {
                        let paths = this.targets(Section::Unstaged, &path);
                        this.discard_files(paths, window, cx);
                    });
                }),
        );
    }
    menu
}

/// The "Ignore" submenu of an untracked file: one item per rule that would cover it.
fn ignore_submenu(
    menu: PopupMenu,
    view: &Entity<LocalChangesView>,
    path: &str,
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    let rules = changes::ignore_rules(path);
    let view = view.clone();
    menu.submenu(fl!("changes-menu-ignore"), window, cx, move |sub, _, _| {
        rules.iter().fold(sub, |sub, rule| {
            let label = match rule {
                IgnoreRule::File(_) => fl!("changes-ignore-file"),
                IgnoreRule::Extension(pattern) => {
                    fl!("changes-ignore-extension", pattern = pattern.as_str())
                }
                IgnoreRule::Folder(pattern) => {
                    fl!("changes-ignore-folder", folder = pattern.trim_matches('/'))
                }
            };
            let view = view.clone();
            let pattern = rule.pattern().to_owned();
            sub.item(PopupMenuItem::new(label).on_click(move |_, window, cx| {
                let operation = Operation::Ignore {
                    pattern: pattern.clone(),
                };
                view.read(cx).repo.run(operation, window, cx).detach();
            }))
        })
    })
}

/// The "Git LFS" submenu of a file: track it or its extension, lock and unlock it.
fn lfs_submenu(
    menu: PopupMenu,
    view: &Entity<LocalChangesView>,
    path: &str,
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    // Git LFS: this file, or every file with its extension.
    let mut patterns = vec![(fl!("changes-lfs-file"), path.to_owned())];
    patterns.extend(
        changes::ignore_rules(path)
            .into_iter()
            .find_map(|rule| match rule {
                IgnoreRule::Extension(pattern) => Some((
                    fl!("changes-lfs-extension", pattern = pattern.as_str()),
                    pattern,
                )),
                _ => None,
            }),
    );
    let (view, file) = (view.clone(), path.to_owned());
    menu.submenu(fl!("changes-menu-lfs"), window, cx, move |sub, _, _| {
        let run = |label: String, command: LfsCommand| {
            let view = view.clone();
            PopupMenuItem::new(label).on_click(move |_, window, cx| {
                let operation = Operation::Lfs(command.clone());
                view.read(cx).repo.run(operation, window, cx).detach();
            })
        };
        let sub = patterns.iter().fold(sub, |sub, (label, pattern)| {
            sub.item(run(
                label.clone(),
                LfsCommand::Track {
                    pattern: pattern.clone(),
                },
            ))
        });
        sub.separator()
            .item(run(
                fl!("changes-lfs-lock"),
                LfsCommand::Lock { path: file.clone() },
            ))
            .item(run(
                fl!("changes-lfs-unlock"),
                LfsCommand::Unlock {
                    path: file.clone(),
                    force: false,
                },
            ))
            .item(run(
                fl!("changes-lfs-unlock-force"),
                LfsCommand::Unlock {
                    path: file.clone(),
                    force: true,
                },
            ))
    })
}

/// Copy path and Show in Explorer, for the menus of a file.
pub(super) fn path_items(
    view: &Entity<LocalChangesView>,
    path: &str,
) -> (PopupMenuItem, PopupMenuItem) {
    let copy = {
        let path = path.to_owned();
        PopupMenuItem::new(fl!("changes-menu-copy-path")).on_click(move |_, window, cx| {
            crate::ui::copy_to_clipboard(path.clone(), window, cx);
        })
    };
    let explorer = {
        let (view, path) = (view.clone(), path.to_owned());
        PopupMenuItem::new(crate::i18n::fl_os!(
            "changes-menu-show-in-explorer",
            "changes-menu-show-in-explorer-macos",
            "changes-menu-show-in-explorer-linux"
        ))
        .on_click(move |_, window, cx| {
            view.update(cx, |view, cx| view.show_in_explorer(&path, window, cx));
        })
    };
    (copy, explorer)
}

/// The menu of a folder of the tree: the actions that make sense for all files inside.
pub(super) fn folder_menu(
    menu: PopupMenu,
    view: &Entity<LocalChangesView>,
    section: Section,
    folder: &str,
    _cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    let files = {
        let (view, folder) = (view.clone(), folder.to_owned());
        move |cx: &App| view.read(cx).list(section).folder_files(&folder)
    };
    let stage_label = match section {
        Section::Unstaged => fl!("changes-menu-stage"),
        Section::Staged => fl!("changes-menu-unstage"),
    };
    let stage = {
        let (view, files) = (view.clone(), files.clone());
        PopupMenuItem::new(stage_label).on_click(move |_, window, cx| {
            let paths = files(cx);
            view.update(cx, |this, cx| this.toggle_stage(section, paths, window, cx));
        })
    };
    let stash = {
        let (view, files) = (view.clone(), files.clone());
        PopupMenuItem::new(fl!("changes-menu-stash")).on_click(move |_, window, cx| {
            let paths = files(cx);
            let repo = view.read(cx).repo.clone();
            stash_files(repo, paths, window, cx);
        })
    };
    let copy = {
        let folder = folder.to_owned();
        PopupMenuItem::new(fl!("changes-menu-copy-path")).on_click(move |_, window, cx| {
            crate::ui::copy_to_clipboard(folder.clone(), window, cx);
        })
    };
    let explorer = {
        let (view, folder) = (view.clone(), folder.to_owned());
        PopupMenuItem::new(crate::i18n::fl_os!(
            "changes-menu-show-in-explorer",
            "changes-menu-show-in-explorer-macos",
            "changes-menu-show-in-explorer-linux"
        ))
        .on_click(move |_, window, cx| {
            view.update(cx, |view, cx| view.show_in_explorer(&folder, window, cx));
        })
    };
    let mut menu = menu
        .item(stage)
        .item(stash)
        .separator()
        .item(copy)
        .item(explorer);
    if section == Section::Unstaged {
        let view = view.clone();
        menu = menu.separator().item(
            PopupMenuItem::new(fl!("changes-menu-discard"))
                .danger()
                .on_click(move |_, window, cx| {
                    let paths = files(cx);
                    view.update(cx, |this, cx| this.discard_files(paths, window, cx));
                }),
        );
    }
    menu
}

pub(super) fn hunk_menu(
    menu: PopupMenu,
    view: &Entity<LocalChangesView>,
    section: Section,
    hunk: usize,
) -> PopupMenu {
    let (action, label) = match section {
        Section::Unstaged => (PatchAction::Stage, fl!("diff-stage-hunk")),
        Section::Staged => (PatchAction::Unstage, fl!("diff-unstage-hunk")),
    };
    let stage = {
        let view = view.clone();
        PopupMenuItem::new(label).on_click(move |_, window, cx| {
            view.update(cx, |this, cx| this.patch_hunk(action, hunk, window, cx));
        })
    };
    let menu = menu.item(stage);
    if section == Section::Unstaged {
        let view = view.clone();
        menu.separator().item(
            PopupMenuItem::new(fl!("diff-discard-hunk"))
                .danger()
                .on_click(move |_, window, cx| {
                    view.update(cx, |this, cx| {
                        this.patch_hunk(PatchAction::Discard, hunk, window, cx);
                    });
                }),
        )
    } else {
        menu
    }
}
