//! The menu bar at the top of the window (File, View, Repository, Window, Help), laid out
//! the way desktop git clients do. Every item is an action handled by the workspace, so its shortcut shows next
//! to it and works without opening the menu.

use gpui_kit::component::GlobalState;
use gpui_kit::{Action, App, KeyBinding, Menu, MenuItem, SharedString, actions};

use crate::i18n::fl;
use crate::ui::workspace::{
    CloneRepository, CloseTab, CommandPalette, InitRepository, NextTab, OpenPreferences,
    OpenRepository, OpenStartPage, PreviousTab, ReopenClosedTab, ShowHistory, ShowLocalChanges,
    ShowReferences,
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
        ShowShortcuts,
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
        ShowWorktrees,
        SetCheckpoint,
        ShowCheckpointChanges,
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
        HideApp,
        HideOtherApps,
        ShowAllApps,
        MinimizeWindow,
    ]
);

/// Shortcuts of the menu items that have one beyond the workspace's own.
pub(super) fn key_bindings() -> Vec<KeyBinding> {
    let context = Some("Workspace");
    vec![
        KeyBinding::new(crate::ui::primary!("shift-f"), Fetch, context),
        KeyBinding::new(crate::ui::primary!("shift-l"), Pull, context),
        KeyBinding::new(crate::ui::primary!("shift-p"), Push, context),
        KeyBinding::new(crate::ui::primary!("shift-h"), Stash, context),
        KeyBinding::new(crate::ui::primary!("shift-b"), NewBranch, context),
        KeyBinding::new(crate::ui::primary!("shift-g"), NewTag, context),
        KeyBinding::new(crate::ui::primary!("b"), ToggleSidebar, context),
        KeyBinding::new(crate::ui::primary!("shift-d"), ToggleCommitDetails, context),
        KeyBinding::new(crate::ui::primary!("shift-a"), ToggleActiveBranch, context),
        KeyBinding::new(crate::ui::primary!("alt-h"), ShowHead, context),
        KeyBinding::new(crate::ui::primary!("shift-w"), ShowWorktrees, context),
        KeyBinding::new(
            crate::ui::primary!("shift-k"),
            ShowCheckpointChanges,
            context,
        ),
        KeyBinding::new(crate::ui::primary!("alt-k"), SetCheckpoint, context),
        KeyBinding::new("f1", ShowShortcuts, context),
        KeyBinding::new("f6", FocusNextPane, context),
        KeyBinding::new("shift-f6", FocusPreviousPane, context),
        KeyBinding::new(crate::ui::primary!("alt-o"), OpenInExplorer, context),
        KeyBinding::new(crate::ui::primary!("alt-t"), OpenInConsole, context),
        // Ctrl+= is the unshifted key of Ctrl++ on US layouts; Ctrl++ covers the others.
        KeyBinding::new(crate::ui::primary!("="), ZoomIn, context),
        KeyBinding::new(crate::ui::primary!("+"), ZoomIn, context),
        KeyBinding::new(crate::ui::primary!("-"), ZoomOut, context),
        KeyBinding::new(crate::ui::primary!("0"), ResetZoom, context),
        // The shortcuts every macOS app has; the native menu bar shows them.
        #[cfg(target_os = "macos")]
        KeyBinding::new("cmd-q", Exit, context),
        #[cfg(target_os = "macos")]
        KeyBinding::new("cmd-h", HideApp, context),
        #[cfg(target_os = "macos")]
        KeyBinding::new("cmd-m", MinimizeWindow, context),
    ]
}

/// Registers the menus for the in-window menu bar. Call before creating `AppMenuBar`, and
/// again (then reload the bar) when the View menu's checks change.
pub(super) fn install(cx: &mut App) {
    let view = super::view_options(cx);
    #[cfg(target_os = "macos")]
    cx.set_menus(mac_menus(menus(view)));
    let menus = menus(view).into_iter().map(Menu::owned).collect();
    GlobalState::global_mut(cx).set_app_menus(menus);
}

/// The menus for macOS's own menu bar: the application menu first (About, Preferences,
/// Services, Hide, Quit, where every macOS app has them), then the same menus as the
/// in-window bar elsewhere, without the items that moved into the application menu.
#[cfg(target_os = "macos")]
fn mac_menus(menus: Vec<Menu>) -> Vec<Menu> {
    use gpui_kit::SystemMenuType;

    let moved = |item: &MenuItem| match item {
        MenuItem::Action { action, .. } => {
            action.as_any().is::<Exit>()
                || action.as_any().is::<OpenPreferences>()
                || action.as_any().is::<ShowAbout>()
        }
        _ => false,
    };
    let app = Menu::new(fl!("app-name")).items([
        MenuItem::action(fl!("menu-about"), ShowAbout),
        MenuItem::action(fl!("menu-check-updates"), CheckForUpdates),
        MenuItem::separator(),
        MenuItem::action(fl!("menu-preferences"), OpenPreferences),
        MenuItem::separator(),
        MenuItem::os_submenu(fl!("menu-mac-services"), SystemMenuType::Services),
        MenuItem::separator(),
        MenuItem::action(fl!("menu-mac-hide"), HideApp),
        MenuItem::action(fl!("menu-mac-hide-others"), HideOtherApps),
        MenuItem::action(fl!("menu-mac-show-all"), ShowAllApps),
        MenuItem::separator(),
        MenuItem::action(fl!("menu-mac-quit"), Exit),
    ]);
    let mut result = vec![app];
    for mut menu in menus {
        menu.items.retain(|item| {
            !moved(item)
                && !matches!(item, MenuItem::Action { action, .. } if action.as_any().is::<CheckForUpdates>())
        });
        // No separator may end a menu or follow another once items are gone.
        let mut items: Vec<MenuItem> = Vec::with_capacity(menu.items.len());
        for item in menu.items {
            let separator = matches!(item, MenuItem::Separator);
            if separator && (items.is_empty() || matches!(items.last(), Some(MenuItem::Separator)))
            {
                continue;
            }
            items.push(item);
        }
        while matches!(items.last(), Some(MenuItem::Separator)) {
            items.pop();
        }
        menu.items = items;
        if !menu.items.is_empty() {
            result.push(menu);
        }
    }
    if let Some(window) = result
        .iter_mut()
        .find(|menu| menu.name.as_ref() == fl!("menu-window"))
    {
        window.items.insert(
            0,
            MenuItem::action(fl!("menu-mac-minimize"), MinimizeWindow),
        );
        window.items.insert(1, MenuItem::separator());
    }
    result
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
            MenuItem::action(fl!("menu-references"), ShowReferences),
            MenuItem::action(fl!("menu-worktrees-overview"), ShowWorktrees),
            MenuItem::action(fl!("checkpoint-show"), ShowCheckpointChanges),
            MenuItem::action(fl!("menu-checkpoint-set"), SetCheckpoint),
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
            // A submenu, so this menu stays at 20 entries too.
            MenuItem::submenu(Menu::new(fl!("menu-zoom")).items([
                MenuItem::action(fl!("menu-zoom-in"), ZoomIn),
                MenuItem::action(fl!("menu-zoom-out"), ZoomOut),
                MenuItem::action(fl!("menu-zoom-reset"), ResetZoom),
            ])),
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
            MenuItem::action(
                crate::i18n::fl_os!(
                    "menu-open-explorer",
                    "menu-open-explorer-macos",
                    "menu-open-explorer-linux"
                ),
                OpenInExplorer,
            ),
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
            MenuItem::action(fl!("menu-shortcuts"), ShowShortcuts),
            MenuItem::action(fl!("menu-log-folder"), OpenLogFolder),
            MenuItem::separator(),
            MenuItem::action(fl!("menu-about"), ShowAbout),
        ]),
    ]
}

/// A command of the menu bar on its own, for the command palette and the list of shortcuts.
pub(super) struct MenuCommand {
    /// The item's text, with its submenu's before it ("Bisect: Stop bisect").
    pub(super) label: SharedString,
    /// The menu it is in ("Repository").
    pub(super) menu: SharedString,
    pub(super) action: Box<dyn Action>,
    /// A toggle that is on.
    pub(super) checked: bool,
    /// Does nothing without an open repository.
    pub(super) needs_repo: bool,
}

/// Every command of the menu bar, in its order.
pub(super) fn commands(view: crate::settings::ViewOptions) -> Vec<MenuCommand> {
    let mut commands = Vec::new();
    for menu in menus(view) {
        let name = menu.name.clone();
        for item in menu.items {
            match item {
                MenuItem::Submenu(submenu) => {
                    for item in submenu.items {
                        push_command(&mut commands, item, &name, Some(&submenu.name));
                    }
                }
                item => push_command(&mut commands, item, &name, None),
            }
        }
    }
    commands
}

fn push_command(
    commands: &mut Vec<MenuCommand>,
    item: MenuItem,
    menu: &SharedString,
    submenu: Option<&SharedString>,
) {
    let MenuItem::Action {
        name,
        action,
        checked,
        ..
    } = item
    else {
        return;
    };
    let any = action.as_any();
    let zoom = any.is::<ZoomIn>() || any.is::<ZoomOut>() || any.is::<ResetZoom>();
    let needs_repo =
        menu.as_ref() == fl!("menu-repository") || (menu.as_ref() == fl!("menu-view") && !zoom);
    // Zoom in says what it is by itself.
    let label = match submenu.filter(|_| !zoom) {
        Some(submenu) => fl!(
            "palette-submenu-command",
            menu = submenu.as_ref(),
            command = name.as_ref()
        )
        .into(),
        None => name,
    };
    commands.push(MenuCommand {
        label,
        menu: menu.clone(),
        action,
        checked,
        needs_repo,
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_menu_bars_commands_are_listed_with_their_submenus() {
        let commands = commands(Default::default());
        let find = |action: &dyn Action| {
            commands
                .iter()
                .find(|command| command.action.partial_eq(action))
                .expect("in the menu bar")
        };
        assert!(find(&NewBranch).needs_repo);
        assert!(find(&ShowReferences).needs_repo);
        assert!(!find(&ZoomIn).needs_repo);
        assert!(!find(&OpenRepository).needs_repo);
        let bisect = find(&BisectReset);
        assert_eq!(bisect.menu.as_ref(), fl!("menu-repository"));
        assert!(bisect.label.contains(&fl!("menu-bisect-reset")));
        assert!(bisect.label.contains(&fl!("menu-bisect")));
    }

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
