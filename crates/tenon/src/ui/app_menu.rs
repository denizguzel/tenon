//! The menu bar at the top of the window (File, View, Repository, Window, Help), laid out
//! the way desktop git clients do. Every item is an action handled by the workspace, so its shortcut shows next
//! to it and works without opening the menu.

use gpui_kit::component::GlobalState;
use gpui_kit::{App, KeyBinding, Menu, MenuItem, actions};

use crate::i18n::fl;
use crate::ui::workspace::{
    CloneRepository, CloseTab, CommandPalette, InitRepository, NextTab, OpenPreferences,
    OpenRepository, OpenStartPage, PreviousTab, ReopenClosedTab, ShowHistory, ShowLocalChanges,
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
        ToggleSidebar,
        ToggleCommitDetails,
        ShowHead,
        ToggleTags,
        ToggleStashes,
        ToggleLostCommits,
        ToggleFirstParent,
        ToggleActiveBranch,
        NewTag,
        NewWorktree,
        FlowSetup,
        FlowStartFeature,
        FlowStartRelease,
        FlowStartHotfix,
        FlowFinish,
        BisectStart,
        BisectGood,
        BisectBad,
        BisectSkip,
        BisectReset,
        RepositoryStatistics,
        MeasurePerformance,
        ConfigureSshKeys,
        Accounts,
        FocusNextPane,
        FocusPreviousPane,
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
        KeyBinding::new("ctrl-shift-g", NewTag, context),
        KeyBinding::new("ctrl-b", ToggleSidebar, context),
        KeyBinding::new("ctrl-shift-d", ToggleCommitDetails, context),
        KeyBinding::new("ctrl-shift-a", ToggleActiveBranch, context),
        KeyBinding::new("ctrl-alt-h", ShowHead, context),
        KeyBinding::new("f6", FocusNextPane, context),
        KeyBinding::new("shift-f6", FocusPreviousPane, context),
        KeyBinding::new("ctrl-alt-o", OpenInExplorer, context),
        KeyBinding::new("ctrl-alt-t", OpenInConsole, context),
        // Ctrl+= is the unshifted key of Ctrl++ on US layouts; Ctrl++ covers the others.
        KeyBinding::new("ctrl-=", ZoomIn, context),
        KeyBinding::new("ctrl-+", ZoomIn, context),
        KeyBinding::new("ctrl--", ZoomOut, context),
        KeyBinding::new("ctrl-0", ResetZoom, context),
    ]
}

/// Registers the menus for the in-window menu bar. Call before creating `AppMenuBar`, and
/// again (then reload the bar) when the View menu's checks change.
pub(super) fn install(cx: &mut App) {
    let menus = menus(super::view_options(cx))
        .into_iter()
        .map(Menu::owned)
        .collect();
    GlobalState::global_mut(cx).set_app_menus(menus);
}

/// A View menu item with a check mark when `checked`.
fn check(label: String, action: impl gpui_kit::Action, checked: bool) -> MenuItem {
    MenuItem::action(label, action).checked(checked)
}

fn menus(view: crate::settings::ViewOptions) -> Vec<Menu> {
    vec![
        Menu::new(fl!("menu-file")).items([
            MenuItem::action(fl!("menu-init"), InitRepository),
            MenuItem::action(fl!("menu-clone"), CloneRepository),
            MenuItem::action(fl!("menu-open"), OpenRepository),
            MenuItem::action(fl!("menu-start-page"), OpenStartPage),
            MenuItem::action(fl!("menu-palette"), CommandPalette),
            MenuItem::separator(),
            MenuItem::action(fl!("menu-close-tab"), CloseTab),
            MenuItem::action(fl!("menu-reopen-tab"), ReopenClosedTab),
            MenuItem::separator(),
            MenuItem::action(fl!("menu-ssh-keys"), ConfigureSshKeys),
            MenuItem::action(fl!("menu-accounts"), Accounts),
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
            check(fl!("menu-hide-sidebar"), ToggleSidebar, view.sidebar_hidden),
            check(
                fl!("menu-hide-details"),
                ToggleCommitDetails,
                view.details_hidden,
            ),
            MenuItem::action(fl!("menu-show-head"), ShowHead),
            MenuItem::action(fl!("menu-next-pane"), FocusNextPane),
            MenuItem::separator(),
            check(fl!("menu-hide-tags"), ToggleTags, view.hide_tags),
            check(fl!("menu-hide-stashes"), ToggleStashes, view.hide_stashes),
            check(
                fl!("menu-lost-commits"),
                ToggleLostCommits,
                view.lost_commits,
            ),
            check(
                fl!("menu-first-parent"),
                ToggleFirstParent,
                view.first_parent,
            ),
            check(
                fl!("menu-active-branch"),
                ToggleActiveBranch,
                view.active_branch_only,
            ),
            MenuItem::separator(),
            MenuItem::action(fl!("menu-zoom-in"), ZoomIn),
            MenuItem::action(fl!("menu-zoom-out"), ZoomOut),
            MenuItem::action(fl!("menu-zoom-reset"), ResetZoom),
        ]),
        // gpui-kit turns a menu with more than 20 entries (separators count)
        // into a short scrolling one, so this menu stays at 20.
        Menu::new(fl!("menu-repository")).items([
            MenuItem::action(fl!("menu-fetch"), Fetch),
            MenuItem::action(fl!("menu-pull"), Pull),
            MenuItem::action(fl!("menu-push"), Push),
            MenuItem::separator(),
            MenuItem::action(fl!("menu-stash"), Stash),
            MenuItem::action(fl!("menu-bar-new-branch"), NewBranch),
            MenuItem::action(fl!("menu-bar-new-tag"), NewTag),
            MenuItem::action(fl!("menu-new-worktree"), NewWorktree),
            MenuItem::separator(),
            MenuItem::submenu(Menu::new(fl!("toolbar-git-flow")).items([
                MenuItem::action(fl!("flow-start-feature"), FlowStartFeature),
                MenuItem::action(fl!("flow-start-release"), FlowStartRelease),
                MenuItem::action(fl!("flow-start-hotfix"), FlowStartHotfix),
                MenuItem::action(fl!("menu-flow-finish"), FlowFinish),
                MenuItem::separator(),
                MenuItem::action(fl!("menu-flow-setup"), FlowSetup),
            ])),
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
            MenuItem::submenu(Menu::new(fl!("menu-bisect")).items([
                MenuItem::action(fl!("menu-bisect-start"), BisectStart),
                MenuItem::separator(),
                MenuItem::action(fl!("menu-bisect-good"), BisectGood),
                MenuItem::action(fl!("menu-bisect-bad"), BisectBad),
                MenuItem::action(fl!("menu-bisect-skip"), BisectSkip),
                MenuItem::separator(),
                MenuItem::action(fl!("menu-bisect-reset"), BisectReset),
            ])),
            MenuItem::separator(),
            MenuItem::action(fl!("menu-open-explorer"), OpenInExplorer),
            MenuItem::action(fl!("menu-open-console"), OpenInConsole),
            MenuItem::action(fl!("menu-statistics"), RepositoryStatistics),
            MenuItem::action(fl!("menu-measure-performance"), MeasurePerformance),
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

#[cfg(test)]
mod tests {
    use super::*;

    /// gpui-kit turns a menu with more than 20 entries into a short scrolling
    /// one; the menu bar's menus should open in full.
    #[test]
    fn menus_do_not_scroll() {
        for menu in menus(Default::default()) {
            assert!(
                menu.items.len() <= 20,
                "{} has {} entries",
                menu.name,
                menu.items.len()
            );
        }
    }
}
