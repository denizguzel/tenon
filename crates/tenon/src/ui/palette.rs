//! the command palette (Ctrl+K): open a repository from the recent list or the source folders, or
//! run a command, by typing a few letters.

use std::cell::Cell;
use std::path::Path;
use std::rc::Rc;

use crate::ui::icons::Ph;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _, WindowExt as _,
    command::{Command, CommandGroup, CommandItem, CommandState},
    h_flex,
    kbd::Kbd,
};
use gpui_kit::{
    Action, AnyElement, App, AppContext as _, Focusable as _, IntoElement, ParentElement as _,
    SharedString, Styled as _, WeakEntity, Window, div,
};

use super::repo_view::repo_title;
use super::workspace::Workspace;
use crate::custom::CustomCommand;
use crate::i18n::fl;

/// What a Command palette entry does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Entry {
    Open(String),
    Command(PaletteCommand),
    Custom(CustomCommand),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PaletteCommand {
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

/// How many repositories the palette lists before anything is typed; typing searches
/// all of them.
const REPOS_AT_REST: usize = 6;

/// The shortcut shown beside a command: the action its key binding runs.
fn command_action(command: PaletteCommand) -> Option<Box<dyn Action>> {
    use super::app_menu as menu;
    use super::workspace as ws;
    Some(match command {
        PaletteCommand::OpenRepository => Box::new(ws::OpenRepository),
        PaletteCommand::CloneRepository => Box::new(ws::CloneRepository),
        PaletteCommand::InitRepository => Box::new(ws::InitRepository),
        PaletteCommand::Fetch => Box::new(menu::Fetch),
        PaletteCommand::Pull => Box::new(menu::Pull),
        PaletteCommand::Push => Box::new(menu::Push),
        PaletteCommand::LocalChanges => Box::new(ws::ShowLocalChanges),
        PaletteCommand::History => Box::new(ws::ShowHistory),
        PaletteCommand::Preferences => Box::new(ws::OpenPreferences),
        _ => return None,
    })
}

/// A palette row: an icon, the label, an optional muted detail (a repository's folder)
/// and, at the end, the command's shortcut.
fn row(
    icon: Ph,
    label: SharedString,
    detail: Option<SharedString>,
    action: Option<Rc<dyn Action>>,
) -> impl Fn(&mut Window, &mut App) -> AnyElement + 'static {
    move |window, cx| {
        let theme = cx.theme();
        let shortcut = action
            .as_ref()
            .and_then(|action| Kbd::binding_for_action(action.as_ref(), Some("Workspace"), window));
        h_flex()
            .flex_1()
            .min_w_0()
            .gap_2()
            .child(
                Icon::new(icon)
                    .size_4()
                    .flex_none()
                    .text_color(theme.muted_foreground),
            )
            .child(div().flex_none().child(label.clone()))
            .children(detail.clone().map(|detail| {
                div()
                    .min_w_0()
                    .truncate()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child(detail)
            }))
            .child(div().flex_1())
            .children(shortcut)
            .into_any_element()
    }
}

/// Where a repository's palette row says it lives: its environment's logo and its parent
/// folder.
fn repo_place(path: &str) -> (Ph, SharedString) {
    // A WSL repository shows its Linux path, the way the shell there writes it.
    let (icon, path) = match tenon_backend::locate(path) {
        tenon_backend::Location::Wsl { path, .. } => (Ph::LinuxLogo, path),
        tenon_backend::Location::Local(path) => (Ph::WindowsLogo, path),
    };
    let trimmed = path.trim_end_matches(['/', '\\']);
    let parent = trimmed
        .rsplit_once(['/', '\\'])
        .map_or("", |(parent, _)| parent);
    (icon, SharedString::from(parent.to_owned()))
}

/// The palette's groups, in the order shown.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Group {
    Repositories,
    Commands,
    Custom,
}

/// Opens the palette. `recent` and `found` are repository paths; `found` comes from the
/// source folders and may overlap with `recent`. In a repository's tab (`in_repo`) the
/// commands come first.
pub(super) fn open(
    workspace: WeakEntity<Workspace>,
    recent: &[String],
    found: &[String],
    custom: Vec<CustomCommand>,
    in_repo: bool,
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
            PaletteCommand::OpenRepository,
            fl!("open-dialog-title"),
            Ph::FolderOpen,
        ),
        (
            PaletteCommand::CloneRepository,
            fl!("clone-title"),
            Ph::DownloadSimple,
        ),
        (PaletteCommand::InitRepository, fl!("init-title"), Ph::Plus),
        (
            PaletteCommand::Fetch,
            fl!("toolbar-fetch"),
            Ph::ArrowClockwise,
        ),
        (PaletteCommand::Pull, fl!("toolbar-pull"), Ph::ArrowLineDown),
        (PaletteCommand::Push, fl!("toolbar-push"), Ph::ArrowLineUp),
        (
            PaletteCommand::ApplyPatch,
            fl!("patch-apply-title"),
            Ph::GitDiff,
        ),
        (
            PaletteCommand::LfsFetch,
            fl!("lfs-fetch"),
            Ph::ArrowClockwise,
        ),
        (PaletteCommand::LfsPull, fl!("lfs-pull"), Ph::ArrowLineDown),
        (PaletteCommand::LfsPush, fl!("lfs-push"), Ph::ArrowLineUp),
        (PaletteCommand::LfsPrune, fl!("lfs-prune"), Ph::Archive),
        (PaletteCommand::LfsInstall, fl!("lfs-install"), Ph::Package),
        (
            PaletteCommand::LocalChanges,
            fl!("sidebar-local-changes"),
            Ph::GitDiff,
        ),
        (
            PaletteCommand::History,
            fl!("sidebar-all-commits"),
            Ph::GitCommit,
        ),
        (
            PaletteCommand::Preferences,
            fl!("preferences-title"),
            Ph::Gear,
        ),
        (
            PaletteCommand::CheckForUpdates,
            fl!("update-check"),
            Ph::DownloadSimple,
        ),
    ];

    let state = cx.new(|cx| CommandState::new(window, cx));
    let focus_on_mount = Rc::new(Cell::new(true));
    let repos = Rc::new(repos);
    let commands = Rc::new(commands);
    let custom = Rc::new(custom);
    let groups: Rc<Vec<Group>> = Rc::new(
        if in_repo {
            vec![Group::Commands, Group::Custom, Group::Repositories]
        } else {
            vec![Group::Repositories, Group::Commands, Group::Custom]
        }
        .into_iter()
        .filter(|group| *group != Group::Custom || !custom.is_empty())
        .collect(),
    );
    // A little above the middle, where the eye already is.
    let top = window.viewport_size().height * 0.18;
    let window_rem = window.rem_size();
    window.open_dialog(cx, move |dialog, _, _| {
        let state = state.clone();
        let workspace = workspace.clone();
        let focus_on_mount = Rc::clone(&focus_on_mount);
        let repos = Rc::clone(&repos);
        let commands = Rc::clone(&commands);
        let custom = Rc::clone(&custom);
        let groups = Rc::clone(&groups);
        dialog
            .close_button(false)
            .p_0()
            .w(window_rem * 40.)
            .margin_top(top)
            .content(move |content, window, cx| {
                if focus_on_mount.replace(false) {
                    let state = state.clone();
                    window.defer(cx, move |window, cx| {
                        state.read(cx).focus_handle(cx).focus(window, cx);
                    });
                }
                let typing = !state.read(cx).query(cx).is_empty();
                let shown_repos = if typing {
                    repos.len()
                } else {
                    repos.len().min(REPOS_AT_REST)
                };
                let repo_items: Vec<CommandItem> = repos[..shown_repos]
                    .iter()
                    .map(|path| {
                        let title = SharedString::from(repo_title(path));
                        let (icon, parent) = repo_place(path);
                        CommandItem::new()
                            .label(title.clone())
                            .keywords([path.clone()])
                            .child(row(icon, title, Some(parent), None))
                    })
                    .collect();
                let command_items: Vec<CommandItem> = commands
                    .iter()
                    .map(|(command, label, icon)| {
                        let action: Option<Rc<dyn Action>> = command_action(*command).map(Rc::from);
                        CommandItem::new().label(label.clone()).child(row(
                            *icon,
                            label.clone().into(),
                            None,
                            action,
                        ))
                    })
                    .collect();
                let custom_items: Vec<CommandItem> = custom
                    .iter()
                    .map(|command| {
                        let label = SharedString::from(command.name.clone());
                        CommandItem::new()
                            .label(label.clone())
                            .keywords([command.command.clone()])
                            .child(row(Ph::TerminalWindow, label, None, None))
                    })
                    .collect();
                let mut items = [repo_items, command_items, custom_items].map(Some);
                let workspace = workspace.clone();
                let theme = cx.theme().clone();
                let mut palette = Command::new(&state)
                    .large()
                    .bordered(false)
                    .rounded(theme.radius_lg)
                    .placeholder(fl!("palette-placeholder"))
                    .footer(move |_, _, _| {
                        h_flex()
                            .h_8()
                            .px_3()
                            .gap_4()
                            .border_t_1()
                            .border_color(theme.border)
                            .bg(theme.muted.opacity(0.5))
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(fl!("palette-hint-move"))
                            .child(fl!("palette-hint-run"))
                            .child(fl!("palette-hint-close"))
                    });
                for group in groups.iter() {
                    let (label, slot) = match group {
                        Group::Repositories => (fl!("palette-repositories"), 0),
                        Group::Commands => (fl!("palette-commands"), 1),
                        Group::Custom => (fl!("palette-custom"), 2),
                    };
                    let group_items = items[slot].take().unwrap_or_default();
                    palette = palette.group(CommandGroup::new().label(label).items(group_items));
                }
                let groups = Rc::clone(&groups);
                let repos = Rc::clone(&repos);
                let commands = Rc::clone(&commands);
                let custom = Rc::clone(&custom);
                content.child(palette.on_confirm(move |index, window, cx| {
                    let entry = match groups.get(index.section) {
                        Some(Group::Repositories) => repos.get(index.row).cloned().map(Entry::Open),
                        Some(Group::Commands) => commands
                            .get(index.row)
                            .map(|(command, _, _)| Entry::Command(*command)),
                        Some(Group::Custom) => custom.get(index.row).cloned().map(Entry::Custom),
                        None => None,
                    };
                    let Some(entry) = entry else {
                        return;
                    };
                    window.close_dialog(cx);
                    let _ = workspace.update(cx, |workspace, cx| {
                        workspace.palette(entry, window, cx);
                    });
                }))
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
