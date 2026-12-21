//! The menu bar and shortcut actions of the workspace, bound to its root element.

use std::path::PathBuf;

use gpui_kit::{Context, Div, InteractiveElement as _};

use super::{
    CloneRepository, CloseTab, CommandPalette, InitRepository, NextTab, OpenPreferences,
    OpenRepository, OpenStartPage, PreviousTab, ReopenClosedTab, ShowHistory, ShowLocalChanges,
    ShowReferences, Workspace,
};
use crate::ui::palette::PaletteCommand;
use crate::ui::repo_view::Mode;
use crate::ui::{app_menu, dialogs, preferences};

/// Binds every action the workspace handles to `root`.
pub(super) fn bind(root: Div, cx: &mut Context<Workspace>) -> Div {
    let root = bind_tab_actions(root, cx);
    let root = bind_command_actions(root, cx);
    let root = bind_view_toggles(root);
    let root = bind_repository_actions(root, cx);
    let root = bind_tools_actions(root, cx);
    bind_app_actions(root, cx)
}

/// Tabs, dialogs and the Command palette.
fn bind_tab_actions(root: Div, cx: &mut Context<Workspace>) -> Div {
    root.on_action(
        cx.listener(|this, _: &CommandPalette, window, cx| this.open_palette(window, cx)),
    )
    .on_action(
        cx.listener(|this, _: &OpenPreferences, window, cx| this.open_preferences(window, cx)),
    )
    .on_action(cx.listener(|this, _: &CloneRepository, window, cx| this.ask_to_clone(window, cx)))
    .on_action(cx.listener(|this, _: &InitRepository, window, cx| this.ask_to_init(window, cx)))
    .on_action(cx.listener(|this, _: &OpenRepository, window, cx| this.pick_repository(window, cx)))
    .on_action(cx.listener(|this, _: &OpenStartPage, window, cx| this.open_start_page(window, cx)))
    .on_action(cx.listener(|this, _: &CloseTab, _, cx| this.close(this.active, cx)))
    .on_action(cx.listener(|this, _: &crate::ui::tasks::ShowTasks, _, cx| this.show_tasks(cx)))
    .on_action(cx.listener(|this, _: &ReopenClosedTab, _, cx| {
        if let Some(path) = this.closed.pop() {
            this.open(path, true, cx);
        }
    }))
    .on_action(cx.listener(|this, _: &NextTab, _, cx| {
        if !this.tabs.is_empty() {
            this.activate((this.active + 1) % this.tabs.len(), cx);
        }
    }))
    .on_action(cx.listener(|this, _: &PreviousTab, _, cx| {
        if !this.tabs.is_empty() {
            let len = this.tabs.len();
            this.activate((this.active + len - 1) % len, cx);
        }
    }))
    .on_action(cx.listener(|this, _: &ShowLocalChanges, _, cx| {
        if let Some(view) = this.active_repo() {
            view.update(cx, |view, cx| view.set_mode(Mode::LocalChanges, cx));
        }
    }))
    .on_action(cx.listener(|this, _: &ShowHistory, _, cx| {
        if let Some(view) = this.active_repo() {
            view.update(cx, |view, cx| view.set_mode(Mode::History, cx));
        }
    }))
    .on_action(cx.listener(|this, _: &ShowReferences, _, cx| {
        this.with_repo(cx, |view, cx| view.set_mode(Mode::References, cx));
    }))
}

/// Commands that run in the active repository like their palette entries.
fn bind_command_actions(root: Div, cx: &mut Context<Workspace>) -> Div {
    root.on_action(Workspace::command::<app_menu::Fetch>(
        PaletteCommand::Fetch,
        cx,
    ))
    .on_action(Workspace::command::<app_menu::Pull>(
        PaletteCommand::Pull,
        cx,
    ))
    .on_action(Workspace::command::<app_menu::Push>(
        PaletteCommand::Push,
        cx,
    ))
    .on_action(Workspace::command::<app_menu::ApplyPatch>(
        PaletteCommand::ApplyPatch,
        cx,
    ))
    .on_action(Workspace::command::<app_menu::LfsFetch>(
        PaletteCommand::LfsFetch,
        cx,
    ))
    .on_action(Workspace::command::<app_menu::LfsPull>(
        PaletteCommand::LfsPull,
        cx,
    ))
    .on_action(Workspace::command::<app_menu::LfsPush>(
        PaletteCommand::LfsPush,
        cx,
    ))
    .on_action(Workspace::command::<app_menu::LfsPrune>(
        PaletteCommand::LfsPrune,
        cx,
    ))
    .on_action(Workspace::command::<app_menu::LfsInstall>(
        PaletteCommand::LfsInstall,
        cx,
    ))
    .on_action(Workspace::command::<app_menu::CheckForUpdates>(
        PaletteCommand::CheckForUpdates,
        cx,
    ))
    .on_action(cx.listener(|this, _: &app_menu::Stash, window, cx| {
        this.with_repo(cx, |repo, cx| repo.stash(window, cx));
    }))
    .on_action(cx.listener(|this, _: &app_menu::NewBranch, window, cx| {
        this.with_repo(cx, |repo, cx| repo.new_branch(None, window, cx));
    }))
}

/// The View menu's toggles.
fn bind_view_toggles(root: Div) -> Div {
    root.on_action(|_: &app_menu::ToggleSidebar, _, cx| {
        crate::ui::update_view_options(cx, |view| view.sidebar_hidden = !view.sidebar_hidden)
    })
    .on_action(|_: &app_menu::ToggleCommitDetails, _, cx| {
        crate::ui::update_view_options(cx, |view| view.details_hidden = !view.details_hidden)
    })
    .on_action(|_: &app_menu::ToggleTags, _, cx| {
        crate::ui::update_view_options(cx, |view| view.hide_tags = !view.hide_tags)
    })
    .on_action(|_: &app_menu::ToggleStashes, _, cx| {
        crate::ui::update_view_options(cx, |view| view.hide_stashes = !view.hide_stashes)
    })
    .on_action(|_: &app_menu::ToggleLostCommits, _, cx| {
        crate::ui::update_view_options(cx, |view| view.lost_commits = !view.lost_commits)
    })
    .on_action(|_: &app_menu::ToggleFirstParent, _, cx| {
        crate::ui::update_view_options(cx, |view| view.first_parent = !view.first_parent)
    })
    .on_action(|_: &app_menu::ToggleActiveBranch, _, cx| {
        crate::ui::update_view_options(cx, |view| {
            view.active_branch_only = !view.active_branch_only
        })
    })
}

/// Branches, tags, worktrees, Git Flow and bisect.
fn bind_repository_actions(root: Div, cx: &mut Context<Workspace>) -> Div {
    root.on_action(
        cx.listener(|this, _: &app_menu::FocusNextPane, window, cx| {
            this.with_repo(cx, |repo, cx| repo.focus_pane(true, window, cx));
        }),
    )
    .on_action(
        cx.listener(|this, _: &app_menu::FocusPreviousPane, window, cx| {
            this.with_repo(cx, |repo, cx| repo.focus_pane(false, window, cx));
        }),
    )
    .on_action(cx.listener(|this, _: &app_menu::ShowHead, window, cx| {
        this.with_repo(cx, |repo, cx| repo.show_head(window, cx));
    }))
    .on_action(cx.listener(|this, _: &app_menu::NewTag, window, cx| {
        this.with_repo(cx, |repo, cx| repo.new_tag(window, cx));
    }))
    .on_action(cx.listener(|this, _: &app_menu::NewWorktree, window, cx| {
        this.with_repo(cx, |repo, cx| repo.new_worktree(window, cx));
    }))
    .on_action(
        cx.listener(|this, _: &app_menu::ShowWorktrees, window, cx| {
            this.with_repo(cx, |repo, cx| repo.show_worktrees(window, cx));
        }),
    )
    .on_action(
        cx.listener(|this, _: &app_menu::SetCheckpoint, window, cx| {
            this.with_repo(cx, |repo, cx| {
                repo.change_checkpoint(tenon_model::CheckpointAction::Set, window, cx);
            });
        }),
    )
    .on_action(
        cx.listener(|this, _: &app_menu::ShowCheckpointChanges, window, cx| {
            this.with_repo(cx, |repo, cx| repo.show_checkpoint_changes(window, cx));
        }),
    )
    .on_action(Workspace::flow::<app_menu::FlowSetup>(
        crate::ui::flow::Request::Setup,
        cx,
    ))
    .on_action(Workspace::flow::<app_menu::FlowStartFeature>(
        crate::ui::flow::Request::Start(tenon_model::FlowKind::Feature),
        cx,
    ))
    .on_action(Workspace::flow::<app_menu::FlowStartRelease>(
        crate::ui::flow::Request::Start(tenon_model::FlowKind::Release),
        cx,
    ))
    .on_action(Workspace::flow::<app_menu::FlowStartHotfix>(
        crate::ui::flow::Request::Start(tenon_model::FlowKind::Hotfix),
        cx,
    ))
    .on_action(Workspace::flow::<app_menu::FlowFinish>(
        crate::ui::flow::Request::Finish,
        cx,
    ))
    .on_action(Workspace::bisect::<app_menu::BisectStart>(
        crate::bisect::Step::Start,
        cx,
    ))
    .on_action(Workspace::bisect::<app_menu::BisectGood>(
        crate::bisect::Step::Good,
        cx,
    ))
    .on_action(Workspace::bisect::<app_menu::BisectBad>(
        crate::bisect::Step::Bad,
        cx,
    ))
    .on_action(Workspace::bisect::<app_menu::BisectSkip>(
        crate::bisect::Step::Skip,
        cx,
    ))
    .on_action(Workspace::bisect::<app_menu::BisectReset>(
        crate::bisect::Step::Reset,
        cx,
    ))
}

/// Statistics, accounts, SSH keys, submodules, explorer and console, performance and repository settings.
fn bind_tools_actions(root: Div, cx: &mut Context<Workspace>) -> Div {
    root.on_action(
        cx.listener(|this, _: &app_menu::RepositoryStatistics, window, cx| {
            this.show_statistics(window, cx)
        }),
    )
    .on_action(cx.listener(|this, _: &app_menu::Accounts, window, cx| {
        this.open_preferences_at(preferences::INTEGRATIONS_TAB, window, cx)
    }))
    .on_action(
        cx.listener(|this, _: &super::OpenAiPreferences, window, cx| {
            this.open_preferences_at(preferences::AI_TAB, window, cx)
        }),
    )
    .on_action(
        cx.listener(|this, _: &app_menu::ConfigureSshKeys, window, cx| {
            this.configure_ssh_keys(window, cx)
        }),
    )
    .on_action(cx.listener(|this, _: &app_menu::AddSubmodule, window, cx| {
        this.with_repo(cx, |repo, cx| repo.add_submodule(window, cx));
    }))
    .on_action(
        cx.listener(|this, _: &app_menu::UpdateSubmodules, window, cx| {
            this.with_repo(cx, |repo, cx| {
                repo.update_submodules(Vec::new(), window, cx)
            });
        }),
    )
    .on_action(
        cx.listener(|this, _: &app_menu::SyncSubmodules, window, cx| {
            this.with_repo(cx, |repo, cx| repo.sync_submodules(window, cx));
        }),
    )
    .on_action(
        cx.listener(|this, _: &app_menu::OpenInExplorer, window, cx| {
            if let Some(repo) = this.active_repo().cloned() {
                repo.update(cx, |repo, cx| repo.open_in_explorer(window, cx));
            }
        }),
    )
    .on_action(
        cx.listener(|this, _: &app_menu::OpenInConsole, window, cx| {
            if let Some(repo) = this.active_repo().cloned() {
                repo.update(cx, |repo, cx| repo.open_terminal(window, cx));
            }
        }),
    )
    .on_action(
        cx.listener(|this, _: &app_menu::MeasurePerformance, window, cx| {
            this.with_repo(cx, |repo, cx| repo.measure_performance(window, cx));
        }),
    )
    .on_action(
        cx.listener(|this, _: &app_menu::RepositorySettings, window, cx| {
            if this.active_repo().is_some() {
                this.open_preferences_at(super::super::preferences::REPO_TAB, window, cx);
            }
        }),
    )
}

/// Zoom, exit, About and the log folder.
fn bind_app_actions(root: Div, cx: &mut Context<Workspace>) -> Div {
    root.on_action(cx.listener(|this, _: &app_menu::ZoomIn, _, cx| {
        this.set_zoom(crate::settings::zoom_step(this.settings.zoom, 1), cx)
    }))
    .on_action(cx.listener(|this, _: &app_menu::ZoomOut, _, cx| {
        this.set_zoom(crate::settings::zoom_step(this.settings.zoom, -1), cx)
    }))
    .on_action(cx.listener(|this, _: &app_menu::ResetZoom, _, cx| this.set_zoom(1., cx)))
    .on_action(cx.listener(|this, _: &app_menu::Exit, window, cx| {
        this.remember_window(window, cx);
        cx.quit();
    }))
    .on_action(|_: &app_menu::ShowAbout, window, cx| dialogs::about(window, cx))
    .on_action(|_: &app_menu::ShowShortcuts, window, cx| crate::ui::shortcuts::open(window, cx))
    .on_action(|_: &app_menu::HideApp, _, cx| cx.hide())
    .on_action(|_: &app_menu::HideOtherApps, _, cx| cx.hide_other_apps())
    .on_action(|_: &app_menu::ShowAllApps, _, cx| cx.unhide_other_apps())
    .on_action(|_: &app_menu::MinimizeWindow, window, _| window.minimize_window())
    .on_action(|_: &app_menu::OpenLogFolder, _, cx| {
        if let Some(dir) = crate::logging::log_file().and_then(|f| f.parent().map(Into::into)) {
            let dir: PathBuf = dir;
            cx.open_with_system(&dir);
        }
    })
}
