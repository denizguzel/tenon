//! The window's content: repository tabs in the title bar, the active repository, and the
//! status bar. Owns the settings and saves them when tabs or preferences change.

use std::path::PathBuf;
use std::sync::Arc;

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _, StyledExt as _, TitleBar, WindowExt as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    menu::{DropdownMenu as _, PopupMenuItem},
    notification::Notification,
    spinner::Spinner,
    v_flex,
};
use gpui_kit::{
    AnyElement, AppContext as _, ClickEvent, Context, ElementId, Entity, FocusHandle,
    InteractiveElement as _, IntoElement, MouseButton, ParentElement as _, PathPromptOptions,
    Render, SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, Task, Window,
    WindowBounds, actions, div, prelude::FluentBuilder as _,
};
use tenon_backend::{Backend, Router};
use tenon_model::{Error, ErrorKind, LfsCommand, OpId, OpProgress, RepoEvent, RepoId};

use super::clone::CloneRequest;
use super::repo::next_op_id;
use super::repo_view::{Mode, OpenedRepo, RepoView, RepoViewEvent, repo_title};
use super::theme;
use super::{clone, dialogs, diff_settings, preferences, quick_launch};
use crate::i18n::fl;
use crate::settings::{Settings, ThemePreference, WindowGeometry};
use crate::text;

actions!(
    tenon,
    [
        OpenRepository,
        CloneRepository,
        InitRepository,
        CloseTab,
        ReopenClosedTab,
        NextTab,
        PreviousTab,
        ShowLocalChanges,
        ShowHistory,
        QuickLaunch,
        OpenPreferences,
    ]
);

/// Key bindings of the workspace, registered once at startup.
pub(super) fn key_bindings() -> Vec<gpui_kit::KeyBinding> {
    use gpui_kit::KeyBinding;
    let context = Some("Workspace");
    vec![
        KeyBinding::new("ctrl-t", OpenRepository, context),
        KeyBinding::new("ctrl-o", OpenRepository, context),
        KeyBinding::new("ctrl-n", CloneRepository, context),
        KeyBinding::new("ctrl-shift-n", InitRepository, context),
        KeyBinding::new("ctrl-w", CloseTab, context),
        KeyBinding::new("ctrl-shift-t", ReopenClosedTab, context),
        KeyBinding::new("ctrl-tab", NextTab, context),
        KeyBinding::new("ctrl-shift-tab", PreviousTab, context),
        KeyBinding::new("ctrl-1", ShowLocalChanges, context),
        KeyBinding::new("ctrl-2", ShowHistory, context),
        KeyBinding::new("ctrl-p", QuickLaunch, context),
        KeyBinding::new("ctrl-,", OpenPreferences, context),
    ]
}

enum TabState {
    Cloning(Cloning),
    Opening,
    Failed(Error),
    Open(Entity<RepoView>),
}

/// A clone running for a tab; the repository opens in the tab when it is done.
struct Cloning {
    op: OpId,
    backend: Arc<dyn Backend>,
    progress: Option<OpProgress>,
    /// Shows the clone's progress and credential prompts; dropped with the state.
    _events: Task<()>,
}

struct Tab {
    /// Unique for the lifetime of the window; tabs keep it when reordered.
    key: u64,
    path: String,
    title: SharedString,
    state: TabState,
    _task: Task<()>,
}

pub(super) struct Workspace {
    router: Arc<Router>,
    settings: Settings,
    settings_path: Option<PathBuf>,
    tabs: Vec<Tab>,
    active: usize,
    closed: Vec<String>,
    next_key: u64,
    focus_handle: FocusHandle,
    /// Repositories found in the source folders, refreshed whenever Quick Launch opens.
    found: Vec<String>,
    _auto_fetch: Task<()>,
    _subscriptions: Vec<Subscription>,
}

impl Workspace {
    pub(super) fn new(
        router: Arc<Router>,
        settings: Settings,
        settings_path: Option<PathBuf>,
        initial_path: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        window.set_window_title(&fl!("app-name"));
        let appearance = cx.observe_window_appearance(window, |_, window, cx| {
            theme::appearance_changed(window, cx);
        });
        let focus_handle = cx.focus_handle();
        focus_handle.focus(window, cx);

        // Remember the window's place for the next start.
        let weak = cx.weak_entity();
        window.on_window_should_close(cx, move |window, cx| {
            let (bounds, maximized) = match window.window_bounds() {
                WindowBounds::Windowed(bounds) => (bounds, false),
                WindowBounds::Maximized(bounds) | WindowBounds::Fullscreen(bounds) => {
                    (bounds, true)
                }
            };
            let geometry = WindowGeometry {
                x: bounds.origin.x.as_f32(),
                y: bounds.origin.y.as_f32(),
                width: bounds.size.width.as_f32(),
                height: bounds.size.height.as_f32(),
                maximized,
            };
            let _ = weak.update(cx, |this, cx| {
                this.settings.window = Some(geometry);
                this.save(cx);
            });
            true
        });

        let auto_fetch = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_secs(60))
                    .await;
                let alive = this.update(cx, |this, cx| this.auto_fetch_tick(cx));
                if alive.is_err() {
                    return;
                }
            }
        });

        let mut this = Self {
            router,
            settings_path,
            tabs: Vec::new(),
            active: 0,
            closed: Vec::new(),
            next_key: 0,
            focus_handle,
            found: Vec::new(),
            _auto_fetch: auto_fetch,
            _subscriptions: vec![
                appearance,
                cx.observe_global::<diff_settings::DiffSettings>(|this, cx| {
                    super::theme::apply_code_font_size(cx);
                    this.settings.diff = diff_settings::get(cx);
                    this.save(cx);
                }),
                cx.observe_global::<super::sync_dialogs::PullSettings>(|this, cx| {
                    this.settings.pull = super::sync_dialogs::pull_preferences(cx);
                    this.save(cx);
                }),
            ],
            settings,
        };
        let restored = std::mem::take(&mut this.settings.open_tabs);
        let active = this.settings.active_tab;
        for path in restored {
            this.open(path, false, cx);
        }
        this.active = active.min(this.tabs.len().saturating_sub(1));
        if let Some(path) = initial_path {
            this.open(path, true, cx);
        }
        this.save(cx);
        this.check_for_update(false, window, cx);
        this
    }

    /// Installs a newer release from the update folder, if there is one; it runs after a
    /// restart. `manual` (from Quick Launch) also reports "no update" and missing setup;
    /// the check at start stays quiet unless it installed something or failed.
    pub(super) fn check_for_update(
        &mut self,
        manual: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(folder) = self.settings.update_folder.clone() else {
            if manual {
                window.push_notification(fl!("update-no-folder"), cx);
            }
            return;
        };
        cx.spawn_in(window, async move |_, cx| {
            let result: std::io::Result<Option<crate::update::Manifest>> = cx
                .background_spawn(async move {
                    let folder = std::path::Path::new(&folder);
                    let build = crate::update::current_build();
                    match crate::update::available(folder, build)? {
                        Some(manifest) => {
                            crate::update::apply(folder, &std::env::current_exe()?)?;
                            Ok(Some(manifest))
                        }
                        None => Ok(None),
                    }
                })
                .await;
            let _ = cx.update(|window, cx| match result {
                Ok(Some(manifest)) => window.push_notification(
                    fl!(
                        "update-installed",
                        version = manifest.version.as_str(),
                        build = manifest.build
                    ),
                    cx,
                ),
                Ok(None) if manual => window.push_notification(fl!("update-none"), cx),
                Ok(None) => {}
                Err(error) => {
                    tracing::warn!("update check failed: {error}");
                    window.push_notification(
                        gpui_kit::component::notification::Notification::error(fl!(
                            "update-failed"
                        )),
                        cx,
                    );
                }
            });
        })
        .detach();
    }

    pub(super) fn set_update_folder(&mut self, folder: Option<String>, cx: &mut Context<Self>) {
        self.settings.update_folder = folder;
        self.save(cx);
    }

    /// Opens `path` in a new tab (or switches to it if it is already open). Opening runs
    /// off the UI thread; starting a WSL agent can take a moment.
    fn open(&mut self, path: String, activate: bool, cx: &mut Context<Self>) {
        let path = path.trim().to_owned();
        if path.is_empty() {
            return;
        }
        if let Some(ix) = self.tabs.iter().position(|tab| tab.path == path) {
            if activate {
                self.active = ix;
                cx.notify();
            }
            return;
        }
        let key = self.next_key;
        self.next_key += 1;
        let router = Arc::clone(&self.router);
        let task_path = path.clone();
        let task = cx.spawn(async move |this, cx| {
            let opened = cx
                .background_spawn(async move { OpenedRepo::open(&router, &task_path) })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.opened(key, opened, window, cx);
            });
        });
        self.tabs.push(Tab {
            key,
            title: repo_title(&path).into(),
            path: path.clone(),
            state: TabState::Opening,
            _task: task,
        });
        if activate {
            self.active = self.tabs.len() - 1;
        }
        self.settings.remember(&path);
        self.save(cx);
        cx.notify();
    }

    /// Shows the result of opening the repository of tab `key`.
    fn opened(
        &mut self,
        key: u64,
        opened: tenon_model::Result<OpenedRepo>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(tab) = self.tabs.iter_mut().find(|tab| tab.key == key) else {
            if let Ok(stale) = opened {
                stale.close_in_background();
            }
            return;
        };
        tab.state = match opened {
            Ok(opened) => {
                let view = cx.new(|cx| RepoView::new(opened, window, cx));
                cx.observe(&view, |_, _, cx| cx.notify()).detach();
                cx.subscribe(&view, |this, _, event: &RepoViewEvent, cx| match event {
                    RepoViewEvent::Open(path) => this.open(path.clone(), true, cx),
                })
                .detach();
                TabState::Open(view)
            }
            Err(error) => TabState::Failed(error),
        };
        cx.notify();
    }

    fn ask_to_clone(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let folder = self
            .settings
            .clone_folder
            .clone()
            .or_else(|| self.settings.source_folders.first().cloned())
            .unwrap_or_default();
        clone::open(cx.weak_entity(), folder, window, cx);
    }

    /// Clones into a new tab that shows the progress, then opens the repository there.
    pub(super) fn clone_repository(
        &mut self,
        request: CloneRequest,
        folder: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.settings.clone_folder = Some(folder);
        let key = self.next_key;
        self.next_key += 1;
        let op = next_op_id();
        let router = Arc::clone(&self.router);
        let CloneRequest {
            url,
            path,
            recursive,
        } = request;
        let task_path = path.clone();
        let task = cx.spawn_in(window, async move |this, cx| {
            let resolve_path = task_path.clone();
            let resolve_router = Arc::clone(&router);
            let resolved = cx
                .background_spawn(async move { resolve_router.resolve(&resolve_path) })
                .await;
            let resolved = match resolved {
                Ok(resolved) => resolved,
                Err(error) => {
                    let _ = this.update(cx, |this, cx| this.set_failed(key, error, cx));
                    return;
                }
            };
            let backend = Arc::clone(&resolved.backend);
            let _ = this.update_in(cx, |this, window, cx| {
                let events = this.watch_clone(key, op, Arc::clone(&backend), window, cx);
                if let Some(tab) = this.tabs.iter_mut().find(|tab| tab.key == key) {
                    tab.state = TabState::Cloning(Cloning {
                        op,
                        backend: Arc::clone(&backend),
                        progress: None,
                        _events: events,
                    });
                    cx.notify();
                }
            });
            let target = resolved.path.clone();
            let result = cx
                .background_spawn(async move { backend.clone_repo(op, url, target, recursive) })
                .await;
            match result {
                Ok(()) => {
                    let _ = this.update(cx, |this, cx| {
                        if let Some(tab) = this.tabs.iter_mut().find(|tab| tab.key == key) {
                            tab.state = TabState::Opening;
                            cx.notify();
                        }
                    });
                    let opened = cx
                        .background_spawn(async move { OpenedRepo::open(&router, &task_path) })
                        .await;
                    let _ = this.update_in(cx, |this, window, cx| {
                        this.opened(key, opened, window, cx);
                    });
                }
                Err(error) if error.kind == ErrorKind::Cancelled => {
                    let _ = this.update(cx, |this, cx| {
                        if let Some(ix) = this.tabs.iter().position(|tab| tab.key == key) {
                            this.tabs.remove(ix);
                            this.active = this.active.min(this.tabs.len().saturating_sub(1));
                            this.save(cx);
                            cx.notify();
                        }
                    });
                }
                Err(error) => {
                    let _ = this.update(cx, |this, cx| this.set_failed(key, error, cx));
                }
            }
        });
        self.tabs.push(Tab {
            key,
            title: repo_title(&path).into(),
            path: path.clone(),
            state: TabState::Opening,
            _task: task,
        });
        self.active = self.tabs.len() - 1;
        self.settings.remember(&path);
        self.save(cx);
        cx.notify();
    }

    /// Follows the events of clone `op`: progress for the tab, questions in dialogs.
    fn watch_clone(
        &mut self,
        key: u64,
        op: OpId,
        backend: Arc<dyn Backend>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<()> {
        let events = backend.subscribe();
        cx.spawn_in(window, async move |this, cx| {
            while let Ok(event) = events.recv_async().await {
                let alive = this.update_in(cx, |this, window, cx| match event {
                    RepoEvent::Progress(progress)
                        if progress.op == op && progress.repo == RepoId::NONE =>
                    {
                        if let Some(TabState::Cloning(cloning)) = this
                            .tabs
                            .iter_mut()
                            .find(|tab| tab.key == key)
                            .map(|tab| &mut tab.state)
                        {
                            cloning.progress = Some(progress);
                            cx.notify();
                        }
                    }
                    RepoEvent::CredentialRequested(request)
                        if request.op == op && request.repo == RepoId::NONE =>
                    {
                        let backend = Arc::clone(&backend);
                        let id = request.id;
                        dialogs::credential(window, cx, &request, move |answer, cx| {
                            let backend = Arc::clone(&backend);
                            cx.background_executor()
                                .spawn(async move { backend.answer_credential(id, answer) })
                                .detach();
                        });
                    }
                    _ => {}
                });
                if alive.is_err() {
                    return;
                }
            }
        })
    }

    fn cancel_clone(&mut self, cx: &mut Context<Self>) {
        if let Some(TabState::Cloning(cloning)) = self.tabs.get(self.active).map(|tab| &tab.state) {
            let backend = Arc::clone(&cloning.backend);
            let op = cloning.op;
            cx.background_executor()
                .spawn(async move { backend.cancel(op) })
                .detach();
        }
    }

    fn set_failed(&mut self, key: u64, error: Error, cx: &mut Context<Self>) {
        if let Some(tab) = self.tabs.iter_mut().find(|tab| tab.key == key) {
            tab.state = TabState::Failed(error);
            cx.notify();
        }
    }

    /// Asks for a folder, creates a repository there and opens it.
    fn ask_to_init(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(fl!("init-title").into()),
        });
        let router = Arc::clone(&self.router);
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = picked.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            let path = path.display().to_string();
            let init_path = path.clone();
            let result = cx
                .background_spawn(async move {
                    let resolved = router.resolve(&init_path)?;
                    resolved.backend.init_repo(resolved.path)
                })
                .await;
            let _ = this.update_in(cx, |this, window, cx| match result {
                Ok(()) => this.open(path, true, cx),
                Err(error) => {
                    window.push_notification(
                        Notification::error(text::error(&error)).title(fl!("init-failed")),
                        cx,
                    );
                }
            });
        })
        .detach();
    }

    fn close(&mut self, ix: usize, cx: &mut Context<Self>) {
        if ix >= self.tabs.len() {
            return;
        }
        let tab = self.tabs.remove(ix);
        self.closed.push(tab.path);
        if self.active > ix || self.active >= self.tabs.len() {
            self.active = self.active.saturating_sub(1);
        }
        self.save(cx);
        cx.notify();
    }

    fn activate(&mut self, ix: usize, cx: &mut Context<Self>) {
        if ix < self.tabs.len() && ix != self.active {
            self.active = ix;
            self.save(cx);
            cx.notify();
        }
    }

    /// Asks for a repository folder with the system's folder dialog.
    fn pick_repository(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(fl!("open-button").into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            match picked.await {
                Ok(Ok(Some(paths))) => {
                    if let Some(path) = paths.into_iter().next() {
                        let _ = this.update(cx, |this, cx| {
                            this.open(path.display().to_string(), true, cx);
                        });
                    }
                }
                Ok(Ok(None)) => {}
                // No system dialog: ask for the path as text.
                _ => {
                    let _ = this.update_in(cx, |this, window, cx| {
                        this.ask_for_repository(window, cx);
                    });
                }
            }
        })
        .detach();
    }

    /// Asks for a repository path as text (any path, including `\\wsl.localhost\...`).
    fn ask_for_repository(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let this = cx.entity();
        dialogs::prompt(
            window,
            cx,
            fl!("open-dialog-title"),
            Some(fl!("open-dialog-description")),
            String::new(),
            fl!("open-button"),
            move |path, _, cx| {
                this.update(cx, |this, cx| this.open(path, true, cx));
            },
        );
    }

    fn set_theme(
        &mut self,
        preference: ThemePreference,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        theme::set_preference(preference, Some(window), cx);
        self.settings.theme = preference;
        self.save(cx);
    }

    /// Runs every minute: fetches repositories whose last fetch is older than the
    /// configured interval.
    fn auto_fetch_tick(&mut self, cx: &mut Context<Self>) {
        let minutes = self.settings.auto_fetch_minutes;
        if minutes == 0 {
            return;
        }
        let interval = std::time::Duration::from_secs(u64::from(minutes) * 60);
        for tab in &self.tabs {
            if let TabState::Open(view) = &tab.state {
                view.update(cx, |view, cx| view.auto_fetch(interval, cx));
            }
        }
    }

    fn open_quick_launch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let commands = if self.active_repo().is_some() {
            self.settings.custom_commands.clone()
        } else {
            Vec::new()
        };
        quick_launch::open(
            cx.weak_entity(),
            &self.settings.recent,
            &self.found,
            commands,
            window,
            cx,
        );
        // Rescan for the next opening; folders on WSL can be slow over 9P.
        let folders = self.settings.source_folders.clone();
        cx.spawn(async move |this, cx| {
            let found = cx
                .background_spawn(async move {
                    folders
                        .iter()
                        .flat_map(|folder| quick_launch::scan(folder))
                        .collect::<Vec<_>>()
                })
                .await;
            let _ = this.update(cx, |this, _| this.found = found);
        })
        .detach();
    }

    pub(super) fn quick_launch(
        &mut self,
        entry: quick_launch::Entry,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use quick_launch::{Entry, QuickCommand};
        let repo = self.active_repo().cloned();
        match entry {
            Entry::Open(path) => self.open(path, true, cx),
            Entry::Custom(command) => {
                if let Some(repo) = repo {
                    repo.update(cx, |repo, cx| repo.run_custom(&command, window, cx));
                }
            }
            Entry::Command(QuickCommand::OpenRepository) => self.ask_for_repository(window, cx),
            Entry::Command(QuickCommand::Preferences) => self.open_preferences(window, cx),
            Entry::Command(QuickCommand::CheckForUpdates) => {
                self.check_for_update(true, window, cx)
            }
            Entry::Command(QuickCommand::CloneRepository) => self.ask_to_clone(window, cx),
            Entry::Command(QuickCommand::InitRepository) => self.ask_to_init(window, cx),
            Entry::Command(command) => {
                if let Some(repo) = repo {
                    repo.update(cx, |repo, cx| match command {
                        QuickCommand::Fetch => repo.fetch(window, cx),
                        QuickCommand::Pull => repo.pull(window, cx),
                        QuickCommand::Push => repo.push(window, cx),
                        QuickCommand::ApplyPatch => {
                            super::patch::apply(repo.handle(), window, cx);
                        }
                        QuickCommand::LfsFetch => repo.run_lfs(LfsCommand::Fetch, window, cx),
                        QuickCommand::LfsPull => repo.run_lfs(LfsCommand::Pull, window, cx),
                        QuickCommand::LfsPush => repo.run_lfs(
                            LfsCommand::Push {
                                remote: String::new(),
                            },
                            window,
                            cx,
                        ),
                        QuickCommand::LfsPrune => repo.run_lfs(LfsCommand::Prune, window, cx),
                        QuickCommand::LfsInstall => repo.run_lfs(LfsCommand::Install, window, cx),
                        QuickCommand::LocalChanges => repo.set_mode(Mode::LocalChanges, cx),
                        QuickCommand::History => repo.set_mode(Mode::History, cx),
                        QuickCommand::OpenRepository
                        | QuickCommand::CloneRepository
                        | QuickCommand::InitRepository
                        | QuickCommand::Preferences
                        | QuickCommand::CheckForUpdates => {}
                    });
                }
            }
        }
    }

    fn open_preferences(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        preferences::open(cx.weak_entity(), &self.settings, window, cx);
    }

    pub(super) fn apply_preferences(
        &mut self,
        theme: ThemePreference,
        language: Option<String>,
        source_folders: Vec<String>,
        auto_fetch_minutes: u32,
        custom_commands: Vec<crate::custom::CustomCommand>,
        cx: &mut Context<Self>,
    ) {
        self.settings.custom_commands = custom_commands;
        self.settings.theme = theme;
        self.settings.language = language;
        self.settings.source_folders = source_folders;
        self.settings.auto_fetch_minutes = auto_fetch_minutes;
        self.save(cx);
        cx.notify();
    }

    fn active_repo(&self) -> Option<&Entity<RepoView>> {
        match &self.tabs.get(self.active)?.state {
            TabState::Open(view) => Some(view),
            _ => None,
        }
    }

    /// Writes the settings with the current tabs. Failures are logged, not shown: losing
    /// the tab list is not worth interrupting the user.
    fn save(&mut self, _cx: &mut Context<Self>) {
        self.settings.open_tabs = self.tabs.iter().map(|tab| tab.path.clone()).collect();
        self.settings.active_tab = self.active;
        if let Some(path) = &self.settings_path
            && let Err(err) = self.settings.save(path)
        {
            tracing::warn!("cannot save settings to {}: {err}", path.display());
        }
    }

    fn render_tabs(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let mut strip = h_flex()
            .h_full()
            .items_end()
            .gap_0p5()
            .min_w_0()
            .overflow_hidden();
        for (ix, tab) in self.tabs.iter().enumerate() {
            let active = ix == self.active;
            let dirty = match &tab.state {
                TabState::Open(view) => view.read(cx).has_changes(),
                _ => false,
            };
            let loading = matches!(tab.state, TabState::Opening | TabState::Cloning(_));
            strip = strip.child(
                h_flex()
                    .id(ElementId::Name(format!("tab-{}", tab.key).into()))
                    .group("tab")
                    .h_7()
                    .max_w_48()
                    .pl_3()
                    .pr_1()
                    .gap_1p5()
                    .rounded_t(theme.radius)
                    .text_sm()
                    .when(active, |this| {
                        this.bg(theme.tab_active)
                            .text_color(theme.tab_active_foreground)
                    })
                    .when(!active, |this| {
                        this.text_color(theme.tab_foreground)
                            .hover(|this| this.bg(theme.list_hover))
                    })
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.activate(ix, cx)))
                    .on_mouse_down(
                        MouseButton::Middle,
                        cx.listener(move |this, _, _, cx| this.close(ix, cx)),
                    )
                    .when(loading, |this| this.child(Spinner::new().xsmall()))
                    .when(dirty, |this| {
                        this.child(
                            div()
                                .flex_none()
                                .size_1p5()
                                .rounded_full()
                                .bg(theme.muted_foreground),
                        )
                    })
                    .child(div().min_w_0().truncate().child(tab.title.clone()))
                    .child(
                        div()
                            .flex_none()
                            .when(!active, |this| {
                                this.invisible().group_hover("tab", |s| s.visible())
                            })
                            .child(
                                Button::new(ElementId::Name(
                                    format!("tab-close-{}", tab.key).into(),
                                ))
                                .ghost()
                                .xsmall()
                                .compact()
                                .icon(IconName::X)
                                .on_click(cx.listener(
                                    move |this, _: &ClickEvent, _, cx| {
                                        cx.stop_propagation();
                                        this.close(ix, cx)
                                    },
                                )),
                            ),
                    ),
            );
        }
        strip.child(
            div()
                .flex_none()
                .pb_1()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(
                    Button::new("tab-new")
                        .ghost()
                        .xsmall()
                        .icon(IconName::Plus)
                        .tooltip(fl!("tab-new-tooltip"))
                        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                            this.ask_for_repository(window, cx)
                        })),
                ),
        )
    }

    fn render_theme_menu(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let current = self.settings.theme;
        let this = cx.entity();
        let icon = match current {
            ThemePreference::Light => IconName::Sun,
            ThemePreference::Dark => IconName::Moon,
            ThemePreference::System => IconName::Monitor,
        };
        div()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                Button::new("theme")
                    .ghost()
                    .small()
                    .icon(icon)
                    .tooltip(fl!("theme-menu"))
                    .dropdown_menu(move |menu, _, _| {
                        let item = |label: String, preference: ThemePreference| {
                            let this = this.clone();
                            PopupMenuItem::new(label)
                                .checked(current == preference)
                                .on_click(move |_, window, cx| {
                                    this.update(cx, |this, cx| {
                                        this.set_theme(preference, window, cx)
                                    });
                                })
                        };
                        menu.item(item(fl!("theme-light"), ThemePreference::Light))
                            .item(item(fl!("theme-dark"), ThemePreference::Dark))
                            .item(item(fl!("theme-system"), ThemePreference::System))
                    }),
            )
    }

    fn render_body(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let muted = theme.muted_foreground;
        let Some(tab) = self.tabs.get(self.active) else {
            return self.render_welcome(cx);
        };
        let centered = || v_flex().size_full().items_center().justify_center().gap_2();
        match &tab.state {
            TabState::Open(view) => view.clone().into_any_element(),
            TabState::Cloning(cloning) => {
                let phase = cloning
                    .progress
                    .as_ref()
                    .map(|progress| match progress.percent {
                        Some(percent) => fl!(
                            "progress-percent",
                            action = progress.phase.clone(),
                            percent = u32::from(percent)
                        ),
                        None => progress.phase.clone(),
                    });
                centered()
                    .text_sm()
                    .text_color(muted)
                    .child(Spinner::new())
                    .child(fl!("clone-in-progress", path = tab.path.clone()))
                    .children(phase.map(|phase| div().text_xs().child(phase)))
                    .child(
                        Button::new("clone-cancel")
                            .small()
                            .outline()
                            .label(fl!("dialog-cancel"))
                            .on_click(
                                cx.listener(|this, _: &ClickEvent, _, cx| this.cancel_clone(cx)),
                            ),
                    )
                    .into_any_element()
            }
            TabState::Opening => centered()
                .text_sm()
                .text_color(muted)
                .child(Spinner::new())
                .child(fl!("open-in-progress"))
                .into_any_element(),
            TabState::Failed(error) => centered()
                .px_8()
                .child(
                    Icon::new(IconName::TriangleAlert)
                        .size_8()
                        .text_color(theme.danger),
                )
                .child(
                    div()
                        .text_sm()
                        .max_w_128()
                        .text_center()
                        .child(text::error(error)),
                )
                .child(
                    div()
                        .text_xs()
                        .font_family(theme.mono_font_family.clone())
                        .text_color(muted)
                        .max_w_128()
                        .child(text::error_details(error)),
                )
                .into_any_element(),
        }
    }

    fn render_welcome(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let recent: Vec<String> = self.settings.recent.iter().take(8).cloned().collect();
        v_flex()
            .size_full()
            .items_center()
            .justify_center()
            .gap_3()
            .child(
                Icon::new(IconName::GitBranch)
                    .size_8()
                    .text_color(theme.muted_foreground),
            )
            .child(div().text_sm().child(fl!("welcome-title")))
            .child(
                div()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child(fl!("welcome-description")),
            )
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        Button::new("welcome-open")
                            .small()
                            .primary()
                            .icon(IconName::FolderOpen)
                            .label(fl!("open-dialog-title"))
                            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                                this.pick_repository(window, cx)
                            })),
                    )
                    .child(
                        Button::new("welcome-clone")
                            .small()
                            .outline()
                            .icon(IconName::Download)
                            .label(fl!("clone-title"))
                            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                                this.ask_to_clone(window, cx)
                            })),
                    )
                    .child(
                        Button::new("welcome-init")
                            .small()
                            .outline()
                            .icon(IconName::Plus)
                            .label(fl!("init-title"))
                            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                                this.ask_to_init(window, cx)
                            })),
                    ),
            )
            .when(!recent.is_empty(), |this| {
                this.child(
                    v_flex()
                        .mt_4()
                        .w_96()
                        .gap_0p5()
                        .child(
                            div()
                                .px_2()
                                .pb_1()
                                .text_xs()
                                .font_medium()
                                .text_color(theme.muted_foreground)
                                .child(fl!("welcome-recent")),
                        )
                        .children(recent.into_iter().enumerate().map(|(ix, path)| {
                            let open_path = path.clone();
                            h_flex()
                                .id(ElementId::NamedInteger("recent".into(), ix as u64))
                                .h_6()
                                .px_2()
                                .gap_2()
                                .rounded(theme.radius)
                                .text_sm()
                                .hover(|this| this.bg(theme.list_hover))
                                .child(div().flex_none().child(repo_title(&path)))
                                .child(
                                    div()
                                        .min_w_0()
                                        .truncate()
                                        .text_xs()
                                        .text_color(theme.muted_foreground)
                                        .child(path),
                                )
                                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                    this.open(open_path.clone(), true, cx)
                                }))
                        })),
                )
            })
            .into_any_element()
    }

    fn render_status_bar(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let line = self.active_repo().map(|view| view.read(cx).status_line());
        h_flex()
            .flex_none()
            .h_6()
            .px_2()
            .gap_3()
            .text_xs()
            .text_color(theme.muted_foreground)
            .bg(theme.status_bar)
            .border_t_1()
            .border_color(theme.border)
            .when_some(line, |this, line| {
                this.child(line.location)
                    .when_some(line.watch_problem, |this, problem| {
                        this.child(
                            h_flex()
                                .min_w_0()
                                .gap_1()
                                .text_color(theme.warning)
                                .child(Icon::new(IconName::TriangleAlert).size_3())
                                .child(div().truncate().child(problem)),
                        )
                    })
                    .child(div().flex_1())
                    .when_some(line.progress, |this, progress| {
                        this.child(
                            h_flex()
                                .gap_1()
                                .child(Spinner::new().xsmall())
                                .child(progress),
                        )
                    })
            })
    }
}

impl Render for Workspace {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let (background, foreground) = (theme.background, theme.foreground);
        v_flex()
            .key_context("Workspace")
            .track_focus(&self.focus_handle)
            .size_full()
            .bg(background)
            .text_color(foreground)
            .on_action(
                cx.listener(|this, _: &QuickLaunch, window, cx| this.open_quick_launch(window, cx)),
            )
            .on_action(cx.listener(|this, _: &OpenPreferences, window, cx| {
                this.open_preferences(window, cx)
            }))
            .on_action(
                cx.listener(|this, _: &CloneRepository, window, cx| this.ask_to_clone(window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &InitRepository, window, cx| this.ask_to_init(window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &OpenRepository, window, cx| {
                    this.pick_repository(window, cx)
                }),
            )
            .on_action(cx.listener(|this, _: &CloseTab, _, cx| this.close(this.active, cx)))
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
            .child(
                TitleBar::new()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .child(self.render_tabs(cx)),
                    )
                    .child(
                        h_flex()
                            .px_1()
                            .gap_0p5()
                            .child(self.render_theme_menu(cx))
                            .child(
                                div()
                                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                        cx.stop_propagation()
                                    })
                                    .child(
                                        Button::new("preferences")
                                            .ghost()
                                            .small()
                                            .icon(IconName::Settings)
                                            .tooltip(fl!("preferences-tooltip"))
                                            .on_click(cx.listener(
                                                |this, _: &ClickEvent, window, cx| {
                                                    this.open_preferences(window, cx)
                                                },
                                            )),
                                    ),
                            ),
                    ),
            )
            .child(div().flex_1().min_h_0().child(self.render_body(cx)))
            .child(self.render_status_bar(cx))
    }
}
