//! The context menus of Local Changes: file rows, folders and diff hunks, as the kit's
//! `Menu`s that the rows and the diff build when they open.

use gpui_kit::{App, Entity};
use tenon_kit::menu::{Menu, MenuItem};
use tenon_model::{LfsCommand, Operation};

use super::conflicts::conflict_menu;
use super::stash_files;
use super::{DiscardFiles, LocalChangesView, PatchAction};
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

pub(super) fn change_menu(view: &Entity<LocalChangesView>, row: MenuRow<'_>) -> Menu {
    let MenuRow {
        section,
        path,
        conflicted,
        untracked,
    } = row;
    if conflicted {
        return conflict_menu(view, section, path);
    }
    let stage_label = match section {
        Section::Unstaged => fl!("changes-menu-stage"),
        Section::Staged => fl!("changes-menu-unstage"),
    };
    let stage = {
        let (view, path) = (view.clone(), path.to_owned());
        MenuItem::new(stage_label).on_click(move |_, window, cx| {
            view.update(cx, |this, cx| {
                let paths = this.targets(section, &path);
                this.toggle_stage(section, paths, window, cx);
            });
        })
    };
    let (copy, explorer) = path_items(view, path);
    let open = {
        let (view, path) = (view.clone(), path.to_owned());
        MenuItem::new(fl!("changes-menu-open")).on_click(move |_, window, cx| {
            view.update(cx, |view, cx| view.open_file(&path, window, cx))
        })
    };
    let file_item = |label: String, tab: FileTab| {
        let (view, path) = (view.clone(), path.to_owned());
        MenuItem::new(label).on_click(move |_, window, cx| {
            let repo = view.read(cx).repo.clone();
            file_view::open(repo, path.clone(), tab, None, window, cx);
        })
    };
    let stash = {
        let (view, path) = (view.clone(), path.to_owned());
        MenuItem::new(fl!("changes-menu-stash")).on_click(move |_, window, cx| {
            let paths = view.read(cx).targets(section, &path);
            let repo = view.read(cx).repo.clone();
            stash_files(repo, paths, window, cx);
        })
    };
    let mut menu = Menu::new().item(stage).item(stash).separator();
    // An untracked file has no history to show.
    if !untracked {
        menu = menu
            .item(file_item(fl!("file-menu-history"), FileTab::History))
            .item(file_item(fl!("file-menu-blame"), FileTab::Blame))
            .separator();
    }
    menu = menu.item(open).item(copy).item(explorer);
    if untracked {
        menu = menu.submenu(fl!("changes-menu-ignore"), ignore_menu(view, path));
    }
    menu = menu.submenu(fl!("changes-menu-lfs"), lfs_menu(view, path));
    if section == Section::Unstaged {
        let (view, path) = (view.clone(), path.to_owned());
        menu = menu.separator().item(
            MenuItem::danger(fl!("changes-menu-discard"))
                .action(Box::new(DiscardFiles))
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

/// The `···` menu above a file's diff: its history and blame (a file git does not track
/// has none), then opening it, copying its path and showing it in the file manager.
pub(super) fn file_actions_menu(
    view: &Entity<LocalChangesView>,
    path: &str,
    untracked: bool,
) -> Menu {
    let file_item = |label: String, tab: FileTab| {
        let (view, path) = (view.clone(), path.to_owned());
        MenuItem::new(label).on_click(move |_, window, cx| {
            let repo = view.read(cx).repo.clone();
            file_view::open(repo, path.clone(), tab, None, window, cx);
        })
    };
    let (copy, explorer) = path_items(view, path);
    let open = {
        let (view, path) = (view.clone(), path.to_owned());
        MenuItem::new(fl!("changes-menu-open")).on_click(move |_, window, cx| {
            view.update(cx, |view, cx| view.open_file(&path, window, cx))
        })
    };
    let mut menu = Menu::new();
    if !untracked {
        menu = menu
            .item(file_item(fl!("file-menu-history"), FileTab::History))
            .item(file_item(fl!("file-menu-blame"), FileTab::Blame))
            .separator();
    }
    menu.item(open).item(copy).item(explorer)
}

/// The "Ignore" submenu of an untracked file: one item per rule that would cover it.
fn ignore_menu(view: &Entity<LocalChangesView>, path: &str) -> Menu {
    changes::ignore_rules(path)
        .iter()
        .fold(Menu::new(), |menu, rule| {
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
            menu.item(MenuItem::new(label).on_click(move |_, window, cx| {
                let operation = Operation::Ignore {
                    pattern: pattern.clone(),
                };
                view.read(cx).repo.run(operation, window, cx).detach();
            }))
        })
}

/// The "Git LFS" submenu of a file: track it or its extension, lock and unlock it.
fn lfs_menu(view: &Entity<LocalChangesView>, path: &str) -> Menu {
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
    let run = |label: String, command: LfsCommand| {
        let view = view.clone();
        MenuItem::new(label).on_click(move |_, window, cx| {
            let operation = Operation::Lfs(command.clone());
            view.read(cx).repo.run(operation, window, cx).detach();
        })
    };
    let file = path.to_owned();
    let menu = patterns
        .into_iter()
        .fold(Menu::new(), |menu, (label, pattern)| {
            menu.item(run(label, LfsCommand::Track { pattern }))
        });
    menu.separator()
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
                path: file,
                force: true,
            },
        ))
}

/// Copy path and Show in Explorer, for the menus of a file or a folder.
pub(super) fn path_items(view: &Entity<LocalChangesView>, path: &str) -> (MenuItem, MenuItem) {
    let copy = {
        let path = path.to_owned();
        MenuItem::new(fl!("changes-menu-copy-path")).on_click(move |_, window, cx| {
            crate::ui::copy_to_clipboard(path.clone(), window, cx);
        })
    };
    let explorer = {
        let (view, path) = (view.clone(), path.to_owned());
        MenuItem::new(crate::i18n::fl_os!(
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
pub(super) fn folder_menu(view: &Entity<LocalChangesView>, section: Section, folder: &str) -> Menu {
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
        MenuItem::new(stage_label).on_click(move |_, window, cx| {
            let paths = files(cx);
            view.update(cx, |this, cx| this.toggle_stage(section, paths, window, cx));
        })
    };
    let stash = {
        let (view, files) = (view.clone(), files.clone());
        MenuItem::new(fl!("changes-menu-stash")).on_click(move |_, window, cx| {
            let paths = files(cx);
            let repo = view.read(cx).repo.clone();
            stash_files(repo, paths, window, cx);
        })
    };
    let (copy, explorer) = path_items(view, folder);
    let mut menu = Menu::new()
        .item(stage)
        .item(stash)
        .separator()
        .item(copy)
        .item(explorer);
    if section == Section::Unstaged {
        let view = view.clone();
        menu = menu.separator().item(
            MenuItem::danger(fl!("changes-menu-discard"))
                .action(Box::new(DiscardFiles))
                .on_click(move |_, window, cx| {
                    let paths = files(cx);
                    view.update(cx, |this, cx| this.discard_files(paths, window, cx));
                }),
        );
    }
    menu
}

pub(super) fn hunk_menu(view: &Entity<LocalChangesView>, section: Section, hunk: usize) -> Menu {
    let (action, label) = match section {
        Section::Unstaged => (PatchAction::Stage, fl!("diff-stage-hunk")),
        Section::Staged => (PatchAction::Unstage, fl!("diff-unstage-hunk")),
    };
    let stage = {
        let view = view.clone();
        MenuItem::new(label).on_click(move |_, window, cx| {
            view.update(cx, |this, cx| this.patch_hunk(action, hunk, window, cx));
        })
    };
    let menu = Menu::new().item(stage);
    if section == Section::Unstaged {
        let view = view.clone();
        menu.separator()
            .item(
                MenuItem::danger(fl!("diff-discard-hunk")).on_click(move |_, window, cx| {
                    view.update(cx, |this, cx| {
                        this.patch_hunk(PatchAction::Discard, hunk, window, cx);
                    });
                }),
            )
    } else {
        menu
    }
}
