//! The menu bar at the top of the window (File, View, Repository, Window, Help), laid out
//! the way desktop git clients do. Every item is an action handled by the workspace, so its shortcut shows next
//! to it and works without opening the menu.

use gpui_kit::component::GlobalState;
use gpui_kit::{App, KeyBinding, Menu, MenuItem, actions};

use crate::i18n::fl;
use crate::ui::workspace::{
    CloneRepository, CloseTab, InitRepository, NextTab, OpenPreferences, OpenRepository,
    OpenRepositoryManager, PreviousTab, QuickLaunch, ReopenClosedTab, ShowHistory,
    ShowLocalChanges,
};

actions!(
    tenon,
    [
        CheckForUpdates,
        Exit,
        Fetch,
        Pull,
        Push,
        Stash,
        NewBranch,
        ApplyPatch,
        LfsFetch,
        LfsPull,
        LfsPush,
        LfsPrune,
        LfsInstall,
        OpenInExplorer,
        OpenInConsole,
        RepositorySettings,
        AddSubmodule,
        UpdateSubmodules,
        SyncSubmodules,
        ShowAbout,
        OpenLogFolder,
        ZoomIn,
        ZoomOut,
        ResetZoom,
    ]
);

/// Shortcuts of the menu items that have one beyond the workspace's own.
pub(super) fn key_bindings() -> Vec<KeyBinding> {
    let context = Some("Workspace");
    vec![
        KeyBinding::new("ctrl-shift-f", Fetch, context),
        KeyBinding::new("ctrl-shift-l", Pull, context),
        KeyBinding::new("ctrl-shift-p", Push, context),
        KeyBinding::new("ctrl-shift-h", Stash, context),
        KeyBinding::new("ctrl-shift-b", NewBranch, context),
        KeyBinding::new("ctrl-alt-o", OpenInExplorer, context),
        KeyBinding::new("ctrl-alt-t", OpenInConsole, context),
        // Ctrl+= is the unshifted key of Ctrl++ on US layouts; Ctrl++ covers the others.
        KeyBinding::new("ctrl-=", ZoomIn, context),
        KeyBinding::new("ctrl-+", ZoomIn, context),
        KeyBinding::new("ctrl--", ZoomOut, context),
        KeyBinding::new("ctrl-0", ResetZoom, context),
    ]
}

/// Registers the menus for the in-window menu bar. Call before creating `AppMenuBar`.
pub(super) fn install(cx: &mut App) {
    let menus = menus().into_iter().map(Menu::owned).collect();
    GlobalState::global_mut(cx).set_app_menus(menus);
}

fn menus() -> Vec<Menu> {
    vec![
        Menu::new(fl!("menu-file")).items([
            MenuItem::action(fl!("menu-init"), InitRepository),
            MenuItem::action(fl!("menu-clone"), CloneRepository),
            MenuItem::action(fl!("menu-open"), OpenRepository),
            MenuItem::action(fl!("menu-repository-manager"), OpenRepositoryManager),
            MenuItem::action(fl!("menu-quick-launch"), QuickLaunch),
            MenuItem::separator(),
            MenuItem::action(fl!("menu-close-tab"), CloseTab),
            MenuItem::action(fl!("menu-reopen-tab"), ReopenClosedTab),
            MenuItem::separator(),
            MenuItem::action(fl!("menu-check-updates"), CheckForUpdates),
            MenuItem::action(fl!("menu-preferences"), OpenPreferences),
            MenuItem::separator(),
            MenuItem::action(fl!("menu-exit"), Exit),
        ]),
        Menu::new(fl!("menu-view")).items([
            MenuItem::action(fl!("menu-local-changes"), ShowLocalChanges),
            MenuItem::action(fl!("menu-all-commits"), ShowHistory),
            MenuItem::separator(),
            MenuItem::action(fl!("menu-zoom-in"), ZoomIn),
            MenuItem::action(fl!("menu-zoom-out"), ZoomOut),
            MenuItem::action(fl!("menu-zoom-reset"), ResetZoom),
        ]),
        Menu::new(fl!("menu-repository")).items([
            MenuItem::action(fl!("menu-fetch"), Fetch),
            MenuItem::action(fl!("menu-pull"), Pull),
            MenuItem::action(fl!("menu-push"), Push),
            MenuItem::separator(),
            MenuItem::action(fl!("menu-stash"), Stash),
            MenuItem::action(fl!("menu-bar-new-branch"), NewBranch),
            MenuItem::separator(),
            MenuItem::submenu(Menu::new(fl!("menu-lfs")).items([
                MenuItem::action(fl!("menu-lfs-fetch"), LfsFetch),
                MenuItem::action(fl!("menu-lfs-pull"), LfsPull),
                MenuItem::action(fl!("menu-lfs-push"), LfsPush),
                MenuItem::action(fl!("menu-lfs-prune"), LfsPrune),
                MenuItem::action(fl!("menu-lfs-install"), LfsInstall),
            ])),
            MenuItem::submenu(Menu::new(fl!("sidebar-submodules")).items([
                MenuItem::action(fl!("menu-submodule-add"), AddSubmodule),
                MenuItem::separator(),
                MenuItem::action(fl!("menu-submodules-update"), UpdateSubmodules),
                MenuItem::action(fl!("menu-submodules-sync"), SyncSubmodules),
            ])),
            MenuItem::action(fl!("menu-apply-patch"), ApplyPatch),
            MenuItem::separator(),
            MenuItem::action(fl!("menu-open-explorer"), OpenInExplorer),
            MenuItem::action(fl!("menu-open-console"), OpenInConsole),
            MenuItem::separator(),
            MenuItem::action(fl!("menu-repo-settings"), RepositorySettings),
        ]),
        Menu::new(fl!("menu-window")).items([
            MenuItem::action(fl!("menu-next-tab"), NextTab),
            MenuItem::action(fl!("menu-previous-tab"), PreviousTab),
        ]),
        Menu::new(fl!("menu-help")).items([
            MenuItem::action(fl!("menu-log-folder"), OpenLogFolder),
            MenuItem::separator(),
            MenuItem::action(fl!("menu-about"), ShowAbout),
        ]),
    ]
}
