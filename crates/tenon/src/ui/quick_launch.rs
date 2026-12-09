//! Quick Launch (Ctrl+P): open a repository from the recent list or the source folders, or
//! run a command, by typing a few letters.

use std::cell::Cell;
use std::path::Path;
use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, Sizable as _, WindowExt as _,
    command::{Command, CommandGroup, CommandItem, CommandState},
};
use gpui_kit::{
    App, AppContext as _, Focusable as _, ParentElement as _, SharedString, Styled as _,
    WeakEntity, Window, prelude::FluentBuilder as _,
};

use super::repo_view::repo_title;
use super::workspace::Workspace;
use crate::custom::CustomCommand;
use crate::i18n::fl;

/// What a Quick Launch entry does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Entry {
    Open(String),
    Command(QuickCommand),
    Custom(CustomCommand),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum QuickCommand {
    OpenRepository,
    CloneRepository,
    InitRepository,
    Fetch,
    Pull,
    Push,
    ApplyPatch,
    LfsFetch,
    LfsPull,
    LfsPush,
    LfsPrune,
    LfsInstall,
    LocalChanges,
    History,
    Preferences,
    CheckForUpdates,
}

/// Opens the palette. `recent` and `found` are repository paths; `found` comes from the
/// source folders and may overlap with `recent`.
pub(super) fn open(
    workspace: WeakEntity<Workspace>,
    recent: &[String],
    found: &[String],
    custom: Vec<CustomCommand>,
    window: &mut Window,
    cx: &mut App,
) {
    let mut repos: Vec<String> = recent.to_vec();
    for path in found {
        if !repos.contains(path) {
            repos.push(path.clone());
        }
    }
    let commands = [
        (
            QuickCommand::OpenRepository,
            fl!("open-dialog-title"),
            IconName::FolderOpen,
        ),
        (
            QuickCommand::CloneRepository,
            fl!("clone-title"),
            IconName::Download,
        ),
        (
            QuickCommand::InitRepository,
            fl!("init-title"),
            IconName::Plus,
        ),
        (
            QuickCommand::Fetch,
            fl!("toolbar-fetch"),
            IconName::RefreshCw,
        ),
        (
            QuickCommand::Pull,
            fl!("toolbar-pull"),
            IconName::ArrowDownToLine,
        ),
        (
            QuickCommand::Push,
            fl!("toolbar-push"),
            IconName::ArrowUpFromLine,
        ),
        (
            QuickCommand::ApplyPatch,
            fl!("patch-apply-title"),
            IconName::FileDiff,
        ),
        (
            QuickCommand::LfsFetch,
            fl!("lfs-fetch"),
            IconName::RefreshCw,
        ),
        (
            QuickCommand::LfsPull,
            fl!("lfs-pull"),
            IconName::ArrowDownToLine,
        ),
        (
            QuickCommand::LfsPush,
            fl!("lfs-push"),
            IconName::ArrowUpFromLine,
        ),
        (QuickCommand::LfsPrune, fl!("lfs-prune"), IconName::Archive),
        (
            QuickCommand::LfsInstall,
            fl!("lfs-install"),
            IconName::Package,
        ),
        (
            QuickCommand::LocalChanges,
            fl!("sidebar-local-changes"),
            IconName::FileDiff,
        ),
        (
            QuickCommand::History,
            fl!("sidebar-all-commits"),
            IconName::GitCommitHorizontal,
        ),
        (
            QuickCommand::Preferences,
            fl!("preferences-title"),
            IconName::Settings,
        ),
        (
            QuickCommand::CheckForUpdates,
            fl!("update-check"),
            IconName::Download,
        ),
    ];

    let state = cx.new(|cx| CommandState::new(window, cx));
    let focus_on_mount = Rc::new(Cell::new(true));
    let repos = Rc::new(repos);
    let commands = Rc::new(commands);
    let custom = Rc::new(custom);
    window.open_dialog(cx, move |dialog, _, _| {
        let state = state.clone();
        let workspace = workspace.clone();
        let focus_on_mount = Rc::clone(&focus_on_mount);
        let repos = Rc::clone(&repos);
        let commands = Rc::clone(&commands);
        let custom = Rc::clone(&custom);
        dialog
            .close_button(false)
            .p_0()
            .content(move |content, window, cx| {
                if focus_on_mount.replace(false) {
                    let state = state.clone();
                    window.defer(cx, move |window, cx| {
                        state.read(cx).focus_handle(cx).focus(window, cx);
                    });
                }
                let repo_items = repos.iter().map(|path| {
                    CommandItem::new()
                        .label(SharedString::from(repo_title(path)))
                        .icon(IconName::GitBranch)
                        .keywords([path.clone()])
                });
                let command_items = commands
                    .iter()
                    .map(|(_, label, icon)| CommandItem::new().label(label.clone()).icon(*icon));
                let custom_items: Vec<CommandItem> = custom
                    .iter()
                    .map(|command| {
                        CommandItem::new()
                            .label(SharedString::from(command.name.clone()))
                            .icon(IconName::SquareTerminal)
                            .keywords([command.command.clone()])
                    })
                    .collect();
                let entries: Vec<Entry> = repos
                    .iter()
                    .map(|path| Entry::Open(path.clone()))
                    .chain(
                        commands
                            .iter()
                            .map(|(command, _, _)| Entry::Command(*command)),
                    )
                    .chain(custom.iter().cloned().map(Entry::Custom))
                    .collect();
                let workspace = workspace.clone();
                let repo_count = repos.len();
                let command_count = commands.len();
                content.child(
                    Command::new(&state)
                        .large()
                        .bordered(false)
                        .rounded(cx.theme().radius_lg)
                        .placeholder(fl!("quick-launch-placeholder"))
                        .group(
                            CommandGroup::new()
                                .label(fl!("quick-launch-repositories"))
                                .items(repo_items),
                        )
                        .group(
                            CommandGroup::new()
                                .label(fl!("quick-launch-commands"))
                                .items(command_items),
                        )
                        .when(!custom_items.is_empty(), |palette| {
                            palette.group(
                                CommandGroup::new()
                                    .label(fl!("quick-launch-custom"))
                                    .items(custom_items),
                            )
                        })
                        .on_confirm(move |index, window, cx| {
                            let position = match index.section {
                                0 => index.row,
                                1 => repo_count + index.row,
                                _ => repo_count + command_count + index.row,
                            };
                            let Some(entry) = entries.get(position).cloned() else {
                                return;
                            };
                            window.close_dialog(cx);
                            let _ = workspace.update(cx, |workspace, cx| {
                                workspace.quick_launch(entry, window, cx);
                            });
                        }),
                )
            })
    });
}

/// Git repositories directly inside `folder` (one level deep), sorted by name. Works for
/// Windows paths and `\\wsl.localhost\...` paths alike; slow folders only delay the
/// palette's next opening, as callers run this in the background.
pub(super) fn scan(folder: &str) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut found: Vec<String> = entries
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .map(|entry| entry.path())
        .filter(|path| Path::new(path).join(".git").exists())
        .map(|path| path.display().to_string())
        .collect();
    found.sort_by_key(|path| path.to_lowercase());
    found
}
