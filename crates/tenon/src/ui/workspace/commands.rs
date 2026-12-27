//! What menu items and the Command palette do at the workspace level: palette entries,
//! Preferences, SSH keys, statistics and the menu bar's command handlers.

use std::path::PathBuf;
use std::sync::Arc;

use gpui_kit::{Context, Window};
use tenon_model::LfsCommand;

use crate::ui::palette::PaletteCommand;
use crate::ui::repo_view::Mode;
use crate::ui::{palette, preferences};

use super::{TabState, Workspace};

impl Workspace {
    pub(super) fn open_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let commands = if self.active_repo().is_some() {
            self.settings.custom_commands.clone()
        } else {
            Vec::new()
        };
        let found: Vec<String> = self
            .found
            .iter()
            .flat_map(|(_, repos)| repos.iter().cloned())
            .collect();
        let context = self
            .active_repo()
            .map(|repo| repo.read(cx).palette_context());
        let distro =
            self.tabs
                .get(self.active)
                .and_then(|tab| match tenon_backend::locate(&tab.path) {
                    tenon_backend::Location::Wsl { distro, .. } => Some(distro),
                    tenon_backend::Location::Local(_) => None,
                });
        palette::open(
            cx.weak_entity(),
            (&self.settings.recent, &found),
            commands,
            context,
            distro,
            window,
            cx,
        );
        // Rescan for the next opening.
        self.rescan(cx);
    }

    pub(in crate::ui) fn palette(
        &mut self,
        entry: palette::Entry,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use palette::{Entry, PaletteCommand};
        let repo = self.active_repo().cloned();
        match entry {
            Entry::Open(path) => self.open(path, true, cx),
            Entry::Go(nav) => {
                if let Some(repo) = repo {
                    repo.update(cx, |repo, cx| repo.palette_go(nav, window, cx));
                }
            }
            // The workspace's root handles every menu action.
            Entry::Menu(action) => {
                let focus = self.focus_handle.clone();
                window.defer(cx, move |window, cx| {
                    focus.dispatch_action(action.0.as_ref(), window, cx);
                });
            }
            Entry::Custom(command) => {
                if let Some(repo) = repo {
                    repo.update(cx, |repo, cx| repo.run_custom(&command, window, cx));
                }
            }
            Entry::Command(PaletteCommand::OpenRepository) => self.pick_repository(window, cx),
            Entry::Command(PaletteCommand::Preferences) => self.open_preferences(window, cx),
            Entry::Command(PaletteCommand::CheckForUpdates) => self.check_for_update(window, cx),
            Entry::Command(PaletteCommand::CloneRepository) => self.ask_to_clone(window, cx),
            Entry::Command(PaletteCommand::InitRepository) => self.ask_to_init(window, cx),
            Entry::Command(command) => {
                if let Some(repo) = repo {
                    repo.update(cx, |repo, cx| match command {
                        PaletteCommand::Fetch => repo.fetch(window, cx),
                        PaletteCommand::Pull => repo.pull(window, cx),
                        PaletteCommand::Push => repo.push(window, cx),
                        PaletteCommand::ApplyPatch => {
                            crate::ui::patch::apply(repo.handle(), window, cx);
                        }
                        PaletteCommand::LfsFetch => repo.run_lfs(LfsCommand::Fetch, window, cx),
                        PaletteCommand::LfsPull => repo.run_lfs(LfsCommand::Pull, window, cx),
                        PaletteCommand::LfsPush => repo.run_lfs(
                            LfsCommand::Push {
                                remote: String::new(),
                            },
                            window,
                            cx,
                        ),
                        PaletteCommand::LfsPrune => repo.run_lfs(LfsCommand::Prune, window, cx),
                        PaletteCommand::LfsInstall => repo.run_lfs(LfsCommand::Install, window, cx),
                        PaletteCommand::LocalChanges => repo.set_mode(Mode::LocalChanges, cx),
                        PaletteCommand::History => repo.set_mode(Mode::History, cx),
                        PaletteCommand::Worktrees => repo.show_worktrees(window, cx),
                        PaletteCommand::CheckpointChanges => {
                            repo.show_checkpoint_changes(window, cx);
                        }
                        PaletteCommand::SetCheckpoint => {
                            repo.change_checkpoint(tenon_model::CheckpointAction::Set, window, cx)
                        }
                        PaletteCommand::OpenRepository
                        | PaletteCommand::CloneRepository
                        | PaletteCommand::InitRepository
                        | PaletteCommand::Preferences
                        | PaletteCommand::CheckForUpdates => {}
                    });
                }
            }
        }
    }

    pub(super) fn open_preferences(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_preferences_at(preferences::Target::General, window, cx);
    }

    pub(in crate::ui) fn open_preferences_at(
        &mut self,
        target: preferences::Target,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // WSL distributions with a repository open or a source folder, for their identity.
        let mut distros: Vec<String> = Vec::new();
        let paths = self.tabs.iter().map(|tab| tab.path.as_str());
        for path in paths.chain(self.settings.source_folders.iter().map(String::as_str)) {
            if let tenon_backend::Location::Wsl { distro, .. } = tenon_backend::locate(path)
                && !distros.contains(&distro)
            {
                distros.push(distro);
            }
        }
        let router = Arc::clone(&self.router);
        // The repository of the active tab, whose own AI settings show.
        let repo = self
            .tabs
            .get(self.active)
            .map(|tab| tab.path.clone())
            .filter(|path| !path.is_empty());
        preferences::open(
            cx.weak_entity(),
            target,
            &self.settings,
            router,
            distros,
            repo,
            window,
            cx,
        );
    }

    pub(in crate::ui) fn apply_preferences(
        &mut self,
        applied: super::AppliedPreferences,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.settings.git_program != applied.git_program {
            self.settings.git_program = applied.git_program;
            self.detect_git(true, window, cx);
        }
        cx.set_global(crate::ui::HostServices(applied.hosting.clone()));
        self.settings.hosting = applied.hosting;
        self.settings.custom_commands = applied.custom_commands;
        self.settings.theme = applied.theme;
        self.settings.language = applied.language;
        let folders_changed = self.settings.source_folders != applied.source_folders;
        self.settings.source_folders = applied.source_folders;
        self.settings.auto_fetch_minutes = applied.auto_fetch_minutes;
        self.save(cx);
        // The command palette and the Start page list what the new folders hold.
        if folders_changed {
            self.rescan(cx);
        }
        cx.notify();
    }

    /// The git program set in Preferences, if any.
    pub(in crate::ui) fn configured_git(&self) -> Option<PathBuf> {
        self.settings
            .git_program
            .as_deref()
            .map(str::trim)
            .filter(|program| !program.is_empty())
            .map(PathBuf::from)
    }

    /// Runs a Command palette command for a menu action.
    pub(super) fn command<A: gpui_kit::Action>(
        command: PaletteCommand,
        cx: &mut Context<Self>,
    ) -> impl Fn(&A, &mut Window, &mut gpui_kit::App) + 'static {
        cx.listener(move |this, _: &A, window, cx| {
            this.palette(palette::Entry::Command(command), window, cx)
        })
    }

    /// A Git Flow item of the menu bar, for the active repository.
    pub(super) fn flow<A: gpui_kit::Action>(
        request: crate::ui::flow::Request,
        cx: &mut Context<Self>,
    ) -> impl Fn(&A, &mut Window, &mut gpui_kit::App) + 'static {
        cx.listener(move |this, _: &A, window, cx| {
            this.with_repo(cx, |repo, cx| repo.flow_request(request, window, cx));
        })
    }

    /// A Bisect item of the menu bar, for the active repository's checked-out commit.
    pub(super) fn bisect<A: gpui_kit::Action>(
        step: crate::bisect::Step,
        cx: &mut Context<Self>,
    ) -> impl Fn(&A, &mut Window, &mut gpui_kit::App) + 'static {
        cx.listener(move |this, _: &A, window, cx| {
            this.with_repo(cx, |repo, cx| repo.bisect(step, None, window, cx));
        })
    }

    /// File > Configure SSH keys, for Windows and the WSL distributions in use.
    pub(super) fn configure_ssh_keys(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut distros: Vec<String> = Vec::new();
        let paths = self.tabs.iter().map(|tab| tab.path.as_str());
        for path in paths.chain(self.settings.source_folders.iter().map(String::as_str)) {
            if let tenon_backend::Location::Wsl { distro, .. } = tenon_backend::locate(path)
                && !distros.contains(&distro)
            {
                distros.push(distro);
            }
        }
        let active =
            self.tabs
                .get(self.active)
                .and_then(|tab| match tenon_backend::locate(&tab.path) {
                    tenon_backend::Location::Wsl { distro, .. } => Some(distro),
                    tenon_backend::Location::Local(_) => None,
                });
        crate::ui::ssh_keys::open(distros, active, window, cx);
    }

    /// Repository > Repository statistics: the Start page's statistics of the active
    /// repository.
    pub(super) fn show_statistics(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.tabs.get(self.active).map(|tab| tab.path.clone()) else {
            return;
        };
        if self.active_repo().is_none() {
            return;
        }
        self.open_start_page(window, cx);
        if let Some(TabState::Start(start)) = self.tabs.get(self.active).map(|tab| &tab.state) {
            start.update(cx, |start, cx| start.show_statistics(path, cx));
        }
    }
}
