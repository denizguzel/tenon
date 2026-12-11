//! The window's content: repository tabs in the title bar, the active repository, and the
//! status bar. Owns the settings and saves them when tabs or preferences change.

use std::path::PathBuf;
use std::sync::Arc;

use crate::ui::icons::Ph;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _, StyledExt as _, TitleBar, WindowExt as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    menu::{AppMenuBar, ContextMenuExt as _, DropdownMenu as _, PopupMenu, PopupMenuItem},
    spinner::Spinner,
    tag::Tag,
    tooltip::Tooltip,
    v_flex,
};
use gpui_kit::{
    AnyElement, AppContext as _, ClickEvent, Context, ElementId, Entity, FocusHandle,
    InteractiveElement as _, IntoElement, MouseButton, ParentElement as _, PathPromptOptions,
    Render, Role, SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, Task,
    Window, WindowBounds, actions, div, prelude::FluentBuilder as _, rems,
};
use tenon_backend::{Backend, Router};
use tenon_model::{Error, ErrorKind, LfsCommand, OpId, OpProgress, RepoEvent, RepoId};

use super::clone::CloneRequest;
use super::palette::PaletteCommand;
use super::repo::next_op_id;
use super::repo_view::{Mode, OpenedRepo, RepoView, RepoViewEvent, linux_path, repo_title};
use super::start::{StartEvent, StartView};
use super::theme;
use super::updates::Updates;
use super::{app_menu, clone, dialogs, diff_settings, palette, preferences};
use crate::i18n::fl;
use crate::settings::{Settings, ThemePreference, WindowGeometry};
use crate::text;

actions!(
    tenon,
    [
        OpenRepository,
        OpenStartPage,
        CloneRepository,
        InitRepository,
        CloseTab,
        ReopenClosedTab,
        NextTab,
        PreviousTab,
        ShowLocalChanges,
        ShowHistory,
        CommandPalette,
        OpenPreferences,
    ]
);

/// Key bindings of the workspace, registered once at startup.
pub(super) fn key_bindings() -> Vec<gpui_kit::KeyBinding> {
    use gpui_kit::KeyBinding;
    let context = Some("Workspace");
    vec![
        KeyBinding::new("ctrl-t", OpenStartPage, context),
        KeyBinding::new("ctrl-o", OpenRepository, context),
        KeyBinding::new("ctrl-n", CloneRepository, context),
        KeyBinding::new("ctrl-shift-n", InitRepository, context),
        KeyBinding::new("ctrl-w", CloseTab, context),
        KeyBinding::new("ctrl-shift-t", ReopenClosedTab, context),
        KeyBinding::new("ctrl-tab", NextTab, context),
        KeyBinding::new("ctrl-shift-tab", PreviousTab, context),
        KeyBinding::new("ctrl-1", ShowLocalChanges, context),
        KeyBinding::new("ctrl-2", ShowHistory, context),
        KeyBinding::new("ctrl-p", CommandPalette, context),
        KeyBinding::new("ctrl-k", CommandPalette, context),
        KeyBinding::new("ctrl-,", OpenPreferences, context),
    ]
}

enum TabState {
    Cloning(Cloning),
    Opening,
    Failed(Error),
    Open(Entity<RepoView>),
    /// The Start page; its tab has an empty path and is not saved.
    Start(Entity<StartView>),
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
    /// Source folders and the repositories found in them, refreshed whenever Command palette
    /// or the Start page opens.
    found: Vec<(String, Vec<String>)>,
    pub(super) updates: Updates,
    menu_bar: Entity<AppMenuBar>,
    _update_checks: Task<()>,
    _auto_fetch: Task<()>,
    _subscriptions: Vec<Subscription>,
}

/// A repository tab being dragged to a new place.
struct DraggedTab {
    key: u64,
    /// Where it was when the drag started.
    ix: usize,
    title: SharedString,
}

/// The dragged tab's ghost: the tab itself, translucent in the accent color.
struct TabGhost {
    title: SharedString,
    width: gpui_kit::Pixels,
}

impl Render for TabGhost {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        h_flex()
            .w(self.width)
            .h_8()
            .px_6()
            .justify_center()
            .rounded(theme.radius)
            .bg(theme.primary.opacity(0.55))
            .text_sm()
            .text_color(theme.primary_foreground.opacity(0.9))
            .child(div().min_w_0().truncate().child(self.title.clone()))
    }
}

/// What the Preferences dialog saves into the settings.
pub(super) struct AppliedPreferences {
    pub(super) theme: ThemePreference,
    pub(super) language: Option<String>,
    pub(super) source_folders: Vec<String>,
    pub(super) auto_fetch_minutes: u32,
    pub(super) custom_commands: Vec<crate::custom::CustomCommand>,
    pub(super) hosting: Vec<crate::hosting::HostService>,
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
        window.set_window_title(&if crate::update::RELEASE_BUILD {
            fl!("app-name")
        } else {
            fl!("app-name-dev")
        });
        let appearance = cx.observe_window_appearance(window, |_, window, cx| {
            theme::appearance_changed(window, cx);
        });
        let focus_handle = cx.focus_handle();
        focus_handle.focus(window, cx);

        // Remember the window's place for the next start.
        let weak = cx.weak_entity();
        window.on_window_should_close(cx, move |window, cx| {
            let _ = weak.update(cx, |this, cx| this.remember_window(window, cx));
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

        super::app_menu::install(cx);
        let menu_bar = AppMenuBar::new(cx);
        let mut this = Self {
            menu_bar,
            router,
            settings_path,
            tabs: Vec::new(),
            active: 0,
            closed: Vec::new(),
            next_key: 0,
            focus_handle,
            found: Vec::new(),
            updates: Updates::default(),
            _update_checks: Task::ready(()),
            _auto_fetch: auto_fetch,
            _subscriptions: vec![
                appearance,
                // Keep the focus inside the workspace: the menu bar resolves the shortcuts
                // it shows against the focus it opened from, and without one they only
                // appear a frame later.
                cx.on_focus_lost(window, |this, window, cx| {
                    this.focus_handle.focus(window, cx)
                }),
                cx.observe_global::<diff_settings::DiffSettings>(|this, cx| {
                    super::theme::apply_font_sizes(cx);
                    this.settings.diff = diff_settings::get(cx);
                    this.save(cx);
                }),
                cx.observe_global::<super::sync_dialogs::PullSettings>(|this, cx| {
                    this.settings.pull = super::sync_dialogs::pull_preferences(cx);
                    this.save(cx);
                }),
                cx.observe_global::<super::repo_view::BranchViews>(|this, cx| {
                    this.settings.branch_views =
                        cx.global::<super::repo_view::BranchViews>().0.clone();
                    this.save(cx);
                }),
                cx.observe_global::<super::avatars::AvatarSeeds>(|this, cx| {
                    this.settings.avatar_seeds =
                        cx.global::<super::avatars::AvatarSeeds>().0.clone();
                    this.save(cx);
                }),
                cx.observe_global::<super::RepoLabels>(|this, cx| {
                    this.settings.repo_labels = cx.global::<super::RepoLabels>().0.clone();
                    this.save(cx);
                    cx.notify();
                }),
                cx.observe_global::<super::ViewState>(|this, cx| {
                    this.settings.view = super::view_options(cx);
                    this.save(cx);
                    super::app_menu::install(cx);
                    this.menu_bar.update(cx, |bar, cx| bar.reload(cx));
                    cx.notify();
                }),
                cx.observe_global::<super::repo_view::SidebarWidth>(|this, cx| {
                    this.settings.sidebar_width = super::repo_view::sidebar_width(cx);
                    this.save(cx);
                    // Every repository tab shows the new width.
                    cx.notify();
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
        this._update_checks = this.start_update_checks(window, cx);
        this
    }

    /// Saves the window's place and size for the next start.
    pub(super) fn remember_window(&mut self, window: &Window, cx: &mut Context<Self>) {
        let (bounds, maximized) = match window.window_bounds() {
            WindowBounds::Windowed(bounds) => (bounds, false),
            WindowBounds::Maximized(bounds) | WindowBounds::Fullscreen(bounds) => (bounds, true),
        };
        self.settings.window = Some(WindowGeometry {
            x: bounds.origin.x.as_f32(),
            y: bounds.origin.y.as_f32(),
            width: bounds.size.width.as_f32(),
            height: bounds.size.height.as_f32(),
            maximized,
        });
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
        self.refresh_start_pages(cx);
        cx.notify();
    }

    /// Opens the Start page, or switches to it if a tab shows it already.
    fn open_start_page(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(ix) = self
            .tabs
            .iter()
            .position(|tab| matches!(tab.state, TabState::Start(_)))
        {
            self.activate(ix, cx);
            self.rescan(cx);
            return;
        }
        let (router, recent) = (Arc::clone(&self.router), self.settings.recent.clone());
        let folders = self.found.clone();
        let start = cx.new(|cx| StartView::new(router, recent, folders, cx));
        let key = self.next_key;
        self.next_key += 1;
        cx.subscribe_in(
            &start,
            window,
            move |this, _, event: &StartEvent, window, cx| match event {
                StartEvent::Open(path) => this.open_from_start_page(key, path.clone(), cx),
                StartEvent::PickFolder => this.pick_repository(window, cx),
                StartEvent::Forget(path) => {
                    this.settings.recent.retain(|recent| recent != path);
                    this.save(cx);
                    this.refresh_start_pages(cx);
                }
                StartEvent::Rescan => this.rescan_and_report(window, cx),
            },
        )
        .detach();
        self.tabs.push(Tab {
            key,
            path: String::new(),
            title: fl!("start-title").into(),
            state: TabState::Start(start),
            _task: Task::ready(()),
        });
        self.active = self.tabs.len() - 1;
        self.save(cx);
        self.rescan(cx);
        cx.notify();
    }

    /// Opens `path` in place of the Start page tab `key`; switches to its tab
    /// instead if it is open already.
    fn open_from_start_page(&mut self, key: u64, path: String, cx: &mut Context<Self>) {
        let existing = self.tabs.iter().any(|tab| tab.path == path.trim());
        self.open(path, true, cx);
        if existing {
            return;
        }
        let Some(start) = self.tabs.iter().position(|tab| tab.key == key) else {
            return;
        };
        if let Some(opened) = self.tabs.pop() {
            self.tabs[start] = opened;
            self.active = start;
        }
        self.save(cx);
        cx.notify();
    }

    /// Looks through the source folders again, off the UI thread (folders on WSL can be
    /// slow over 9P), and shows the result in The command palette and the Start page.
    fn rescan(&mut self, cx: &mut Context<Self>) {
        let folders = self.settings.source_folders.clone();
        self.set_start_pages_scanning(true, cx);
        cx.spawn(async move |this, cx| {
            let found = cx
                .background_spawn(async move { scan_folders(folders) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.found = found;
                this.set_start_pages_scanning(false, cx);
                this.refresh_start_pages(cx);
            });
        })
        .detach();
    }

    /// "Rescan repositories" from the Start page: like [`Self::rescan`], then says what it
    /// found, or that there are no source folders to look in.
    fn rescan_and_report(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings.source_folders.is_empty() {
            window.push_notification(super::toast::warning(fl!("start-rescan-no-folders")), cx);
            return;
        }
        let folders = self.settings.source_folders.clone();
        self.set_start_pages_scanning(true, cx);
        cx.spawn_in(window, async move |this, cx| {
            let found = cx
                .background_spawn(async move { scan_folders(folders) })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                let count: usize = found.iter().map(|(_, repos)| repos.len()).sum();
                this.found = found;
                this.set_start_pages_scanning(false, cx);
                this.refresh_start_pages(cx);
                window.push_notification(
                    super::toast::success(fl!("start-rescan-done", count = count)),
                    cx,
                );
            });
        })
        .detach();
    }

    fn set_start_pages_scanning(&mut self, scanning: bool, cx: &mut Context<Self>) {
        for tab in &self.tabs {
            if let TabState::Start(start) = &tab.state {
                start.update(cx, |start, cx| start.set_scanning(scanning, cx));
            }
        }
    }

    /// Shows the current recent list and source folders in the Start page tabs.
    fn refresh_start_pages(&mut self, cx: &mut Context<Self>) {
        for tab in &self.tabs {
            if let TabState::Start(start) = &tab.state {
                let (recent, folders) = (self.settings.recent.clone(), self.found.clone());
                start.update(cx, |start, cx| start.set_lists(recent, folders, cx));
            }
        }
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
        self.refresh_start_pages(cx);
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
                        super::toast::error(text::error(&error)).title(fl!("init-failed")),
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
        if !tab.path.is_empty() {
            self.closed.push(tab.path);
        }
        if self.active > ix || self.active >= self.tabs.len() {
            self.active = self.active.saturating_sub(1);
        }
        self.save(cx);
        cx.notify();
    }

    /// Closes every tab but the one with `key` (`right_only`: only those to its right).
    fn close_others(&mut self, key: u64, right_only: bool, cx: &mut Context<Self>) {
        let Some(keep) = self.tabs.iter().position(|tab| tab.key == key) else {
            return;
        };
        let active_key = self.tabs.get(self.active).map(|tab| tab.key);
        let mut ix = 0;
        let mut closed = Vec::new();
        self.tabs.retain(|tab| {
            let stays = ix == keep || (right_only && ix < keep);
            ix += 1;
            if !stays && !tab.path.is_empty() {
                closed.push(tab.path.clone());
            }
            stays
        });
        self.closed.extend(closed);
        self.active = active_key
            .and_then(|active| self.tabs.iter().position(|tab| tab.key == active))
            .unwrap_or_else(|| self.tabs.iter().position(|tab| tab.key == key).unwrap_or(0));
        self.save(cx);
        cx.notify();
    }

    /// Moves the tab `key` to `to`, keeping the same tab active; the order is saved.
    fn move_tab(&mut self, key: u64, to: usize, cx: &mut Context<Self>) {
        let Some(from) = self.tabs.iter().position(|tab| tab.key == key) else {
            return;
        };
        if from == to || to >= self.tabs.len() {
            return;
        }
        let active = self.tabs.get(self.active).map(|tab| tab.key);
        let tab = self.tabs.remove(from);
        self.tabs.insert(to, tab);
        if let Some(active) = active {
            self.active = self
                .tabs
                .iter()
                .position(|tab| tab.key == active)
                .unwrap_or(0);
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

    /// Asks for a repository path as text (any path, including `\\wsl.localhost\...`), when
    /// there is no system folder dialog.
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

    fn open_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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
        palette::open(
            cx.weak_entity(),
            &self.settings.recent,
            &found,
            commands,
            self.active_repo().is_some(),
            window,
            cx,
        );
        // Rescan for the next opening.
        self.rescan(cx);
    }

    pub(super) fn palette(
        &mut self,
        entry: palette::Entry,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use palette::{Entry, PaletteCommand};
        let repo = self.active_repo().cloned();
        match entry {
            Entry::Open(path) => self.open(path, true, cx),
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
                            super::patch::apply(repo.handle(), window, cx);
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

    fn open_preferences(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_preferences_at(0, window, cx);
    }

    fn open_preferences_at(&mut self, tab: usize, window: &mut Window, cx: &mut Context<Self>) {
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
        preferences::open(
            cx.weak_entity(),
            tab,
            &self.settings,
            router,
            distros,
            window,
            cx,
        );
    }

    pub(super) fn apply_preferences(
        &mut self,
        applied: AppliedPreferences,
        cx: &mut Context<Self>,
    ) {
        cx.set_global(super::HostServices(applied.hosting.clone()));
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

    fn active_repo(&self) -> Option<&Entity<RepoView>> {
        match &self.tabs.get(self.active)?.state {
            TabState::Open(view) => Some(view),
            _ => None,
        }
    }

    /// Writes the settings with the current tabs. Failures are logged, not shown: losing
    /// the tab list is not worth interrupting the user.
    fn save(&mut self, _cx: &mut Context<Self>) {
        // Start page tabs are not saved; the active tab is counted among the others.
        let saved = |tab: &&Tab| !tab.path.is_empty();
        self.settings.open_tabs = self
            .tabs
            .iter()
            .filter(saved)
            .map(|tab| tab.path.clone())
            .collect();
        self.settings.active_tab = self.tabs.iter().take(self.active).filter(saved).count();
        if let Some(path) = &self.settings_path
            && let Err(err) = self.settings.save(path)
        {
            tracing::warn!("cannot save settings to {}: {err}", path.display());
        }
    }

    /// The repository tabs on a row of their own: evenly wide, "+" at the end.
    fn render_tabs(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let mut strip = h_flex()
            .flex_none()
            .w_full()
            .h_8()
            .min_w_0()
            .overflow_hidden()
            .bg(theme.tab_bar)
            .border_t_1()
            .border_b_1()
            .border_color(theme.border);
        let tab_count = self.tabs.len().max(1);
        for (ix, tab) in self.tabs.iter().enumerate() {
            let active = ix == self.active;
            let dirty = match &tab.state {
                TabState::Open(view) => view.read(cx).has_changes(),
                _ => false,
            };
            let loading = matches!(tab.state, TabState::Opening | TabState::Cloning(_));
            let (workspace, key) = (cx.entity(), tab.key);
            // The full path as opened; the title is only the folder name.
            let full_path = (!tab.path.is_empty()).then(|| SharedString::from(tab.path.clone()));
            // Where the repository lives: a WSL distribution or Windows.
            let place = (!tab.path.is_empty()).then(|| match tenon_backend::locate(&tab.path) {
                tenon_backend::Location::Wsl { .. } => Ph::LinuxLogo,
                tenon_backend::Location::Local(_) => Ph::WindowsLogo,
            });
            let element = h_flex()
                .id(ElementId::Name(format!("tab-{}", tab.key).into()))
                .role(Role::Tab)
                .aria_label(tab.title.clone())
                .aria_selected(active)
                .group("tab")
                .relative()
                .h_full()
                .pl_3()
                .pr_1()
                .gap_1p5()
                .text_sm()
                .when(active, |this| {
                    this.bg(theme.tab_active)
                        .text_color(theme.tab_active_foreground)
                        // The active tab carries the accent along its top edge.
                        .child(
                            div()
                                .absolute()
                                .top_0()
                                .left_0()
                                .right_0()
                                .h(gpui_kit::px(2.))
                                .bg(theme.primary),
                        )
                })
                .when(!active, |this| {
                    this.text_color(theme.tab_foreground)
                        .hover(|this| this.bg(theme.list_hover))
                })
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.activate(ix, cx)))
                // Drag a tab to move it; a bar on the side it will land on marks the place.
                .on_drag(
                    DraggedTab {
                        key: tab.key,
                        ix,
                        title: tab.title.clone(),
                    },
                    move |drag, _, window, cx| {
                        let width = window.viewport_size().width / tab_count as f32;
                        cx.new(|_| TabGhost {
                            title: drag.title.clone(),
                            width,
                        })
                    },
                )
                .drag_over::<DraggedTab>(move |style, drag, _, cx| {
                    let marker = cx.theme().primary;
                    match drag.ix.cmp(&ix) {
                        std::cmp::Ordering::Greater => style.border_l_2().border_color(marker),
                        std::cmp::Ordering::Less => {
                            style.border_l_0().border_r_2().border_color(marker)
                        }
                        std::cmp::Ordering::Equal => style,
                    }
                })
                .on_drop(cx.listener(move |this, drag: &DraggedTab, _, cx| {
                    this.move_tab(drag.key, ix, cx)
                }))
                .on_mouse_down(
                    MouseButton::Middle,
                    cx.listener(move |this, _, _, cx| this.close(ix, cx)),
                )
                .when(loading, |this| this.child(Spinner::new().xsmall()))
                .when_some(place.filter(|_| !loading), |this, icon| {
                    this.child(Icon::new(icon).size_4().text_color(if active {
                        theme.primary
                    } else {
                        theme.foreground.opacity(0.7)
                    }))
                })
                .when_some(full_path, |this, path| {
                    this.tooltip(move |window, cx| Tooltip::new(path.clone()).build(window, cx))
                })
                .child(div().flex_1().min_w_0().truncate().child(tab.title.clone()))
                // The trailing slot: a dot while the repository has changes, the close
                // button on hover (and on the active tab when it is clean), so titles never
                // move.
                .child(
                    div()
                        .flex_none()
                        .relative()
                        .size_5()
                        .flex()
                        .items_center()
                        .justify_center()
                        .when(dirty, |this| {
                            this.child(
                                div()
                                    .size_1p5()
                                    .rounded_full()
                                    .bg(if active {
                                        theme.primary
                                    } else {
                                        theme.muted_foreground
                                    })
                                    .group_hover("tab", |s| s.invisible()),
                            )
                        })
                        .child(
                            div()
                                .absolute()
                                .inset_0()
                                .flex()
                                .items_center()
                                .justify_center()
                                .when(!active || dirty, |this| {
                                    this.invisible().group_hover("tab", |s| s.visible())
                                })
                                .child(
                                    Button::new(ElementId::Name(
                                        format!("tab-close-{}", tab.key).into(),
                                    ))
                                    .ghost()
                                    .xsmall()
                                    .compact()
                                    .icon(Ph::X)
                                    .accessibility_label(fl!("tab-menu-close"))
                                    .on_click(cx.listener(
                                        move |this, _: &ClickEvent, _, cx| {
                                            cx.stop_propagation();
                                            this.close(ix, cx)
                                        },
                                    )),
                                ),
                        ),
                );
            strip = strip.child(
                div()
                    .flex_none()
                    .min_w(rems(5.5))
                    .max_w(rems(15.))
                    .h_full()
                    .border_r_1()
                    .border_color(theme.border)
                    .child(element)
                    .context_menu(move |menu, _, cx| tab_menu(menu, &workspace, key, cx)),
            );
        }
        strip.child(
            div()
                .flex_none()
                .px_1()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(
                    Button::new("tab-new")
                        .ghost()
                        .xsmall()
                        .icon(Ph::Plus)
                        .accessibility_label(fl!("tab-new-tooltip"))
                        .tooltip(fl!("tab-new-tooltip"))
                        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                            this.open_start_page(window, cx)
                        })),
                ),
        )
    }

    fn set_zoom(&mut self, zoom: f32, cx: &mut Context<Self>) {
        self.settings.zoom = zoom;
        theme::set_zoom(zoom, cx);
        self.save(cx);
    }

    /// Runs a Command palette command for a menu action.
    fn command<A: gpui_kit::Action>(
        command: PaletteCommand,
        cx: &mut Context<Self>,
    ) -> impl Fn(&A, &mut Window, &mut gpui_kit::App) + 'static {
        cx.listener(move |this, _: &A, window, cx| {
            this.palette(palette::Entry::Command(command), window, cx)
        })
    }

    /// A Git Flow item of the menu bar, for the active repository.
    fn flow<A: gpui_kit::Action>(
        request: super::flow::Request,
        cx: &mut Context<Self>,
    ) -> impl Fn(&A, &mut Window, &mut gpui_kit::App) + 'static {
        cx.listener(move |this, _: &A, window, cx| {
            this.with_repo(cx, |repo, cx| repo.flow_request(request, window, cx));
        })
    }

    /// A Bisect item of the menu bar, for the active repository's checked-out commit.
    fn bisect<A: gpui_kit::Action>(
        step: crate::bisect::Step,
        cx: &mut Context<Self>,
    ) -> impl Fn(&A, &mut Window, &mut gpui_kit::App) + 'static {
        cx.listener(move |this, _: &A, window, cx| {
            this.with_repo(cx, |repo, cx| repo.bisect(step, None, window, cx));
        })
    }

    /// File > Configure SSH keys, for Windows and the WSL distributions in use.
    fn configure_ssh_keys(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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
        super::ssh_keys::open(distros, active, window, cx);
    }

    /// Repository > Repository statistics: the Start page's statistics of the active
    /// repository.
    fn show_statistics(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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

    /// Runs `f` on the active repository, if any.
    fn with_repo(
        &self,
        cx: &mut Context<Self>,
        f: impl FnOnce(&mut RepoView, &mut Context<RepoView>),
    ) {
        if let Some(view) = self.active_repo().cloned() {
            view.update(cx, f);
        }
    }

    /// The first row: the menu bar, the app's name in the middle, then the
    /// badges, theme and preferences next to the window buttons.
    fn render_title_bar(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let title = if crate::update::RELEASE_BUILD {
            fl!("app-name")
        } else {
            fl!("app-name-dev")
        };
        TitleBar::new().h(gpui_kit::rems(2.25)).child(
            h_flex()
                .relative()
                .size_full()
                .justify_between()
                .child(
                    h_flex()
                        .absolute()
                        .inset_0()
                        .justify_center()
                        .text_sm()
                        .text_color(theme.muted_foreground)
                        .child(title),
                )
                .child(div().flex_none().h_full().child(self.menu_bar.clone()))
                .child(
                    h_flex()
                        .px_1()
                        .gap_1()
                        .when(!crate::update::RELEASE_BUILD, |this| {
                            this.child(Tag::warning().xsmall().child(fl!("dev-badge")))
                        })
                        .children(self.render_update_badge(cx))
                        .child(self.render_theme_menu(cx))
                        .child(
                            div()
                                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                .child(
                                    Button::new("preferences")
                                        .ghost()
                                        .small()
                                        .icon(Ph::Gear)
                                        .accessibility_label(fl!("preferences-tooltip"))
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
    }

    fn render_theme_menu(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let current = self.settings.theme;
        let this = cx.entity();
        let icon = match current {
            ThemePreference::Light => Ph::Sun,
            ThemePreference::Dark => Ph::Moon,
            ThemePreference::System => Ph::Monitor,
        };
        div()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                Button::new("theme")
                    .ghost()
                    .small()
                    .icon(icon)
                    .accessibility_label(fl!("theme-menu"))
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
            TabState::Start(start) => start.clone().into_any_element(),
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
                .child(Icon::new(Ph::Warning).size_8().text_color(theme.danger))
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
                Icon::new(Ph::GitBranch)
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
                            .icon(Ph::FolderOpen)
                            .label(fl!("open-dialog-title"))
                            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                                this.pick_repository(window, cx)
                            })),
                    )
                    .child(
                        Button::new("welcome-clone")
                            .small()
                            .outline()
                            .icon(Ph::DownloadSimple)
                            .label(fl!("clone-title"))
                            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                                this.ask_to_clone(window, cx)
                            })),
                    )
                    .child(
                        Button::new("welcome-init")
                            .small()
                            .outline()
                            .icon(Ph::Plus)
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
        // Without a repository (the Start page), how many there are to open.
        let known = line.is_none().then(|| {
            let mut paths: Vec<&String> = self.settings.recent.iter().collect();
            for (_, repos) in &self.found {
                paths.extend(repos.iter());
            }
            paths.sort();
            paths.dedup();
            let count = paths.len() as i64;
            fl!("status-repositories", count = count)
        });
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
            .children(known)
            .when_some(line, |this, line| {
                this.child(
                    h_flex()
                        .gap_1()
                        .child(Icon::new(line.place).size_3())
                        .child(line.location),
                )
                .when_some(line.live, |this, pulse| this.child(live_badge(pulse, cx)))
                .when_some(line.watch_problem, |this, problem| {
                    this.child(
                        h_flex()
                            .min_w_0()
                            .gap_1()
                            .text_color(theme.warning)
                            .child(Icon::new(Ph::Warning).size_3())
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
                .children(line.fetched)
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
                cx.listener(|this, _: &CommandPalette, window, cx| this.open_palette(window, cx)),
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
            .on_action(
                cx.listener(|this, _: &OpenStartPage, window, cx| this.open_start_page(window, cx)),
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
            .on_action(Self::command::<app_menu::Fetch>(PaletteCommand::Fetch, cx))
            .on_action(Self::command::<app_menu::Pull>(PaletteCommand::Pull, cx))
            .on_action(Self::command::<app_menu::Push>(PaletteCommand::Push, cx))
            .on_action(Self::command::<app_menu::ApplyPatch>(
                PaletteCommand::ApplyPatch,
                cx,
            ))
            .on_action(Self::command::<app_menu::LfsFetch>(
                PaletteCommand::LfsFetch,
                cx,
            ))
            .on_action(Self::command::<app_menu::LfsPull>(
                PaletteCommand::LfsPull,
                cx,
            ))
            .on_action(Self::command::<app_menu::LfsPush>(
                PaletteCommand::LfsPush,
                cx,
            ))
            .on_action(Self::command::<app_menu::LfsPrune>(
                PaletteCommand::LfsPrune,
                cx,
            ))
            .on_action(Self::command::<app_menu::LfsInstall>(
                PaletteCommand::LfsInstall,
                cx,
            ))
            .on_action(Self::command::<app_menu::CheckForUpdates>(
                PaletteCommand::CheckForUpdates,
                cx,
            ))
            .on_action(cx.listener(|this, _: &app_menu::Stash, window, cx| {
                this.with_repo(cx, |repo, cx| repo.stash(window, cx));
            }))
            .on_action(cx.listener(|this, _: &app_menu::NewBranch, window, cx| {
                this.with_repo(cx, |repo, cx| repo.new_branch(None, window, cx));
            }))
            .on_action(|_: &app_menu::ToggleSidebar, _, cx| {
                super::update_view_options(cx, |view| view.sidebar_hidden = !view.sidebar_hidden)
            })
            .on_action(|_: &app_menu::ToggleCommitDetails, _, cx| {
                super::update_view_options(cx, |view| view.details_hidden = !view.details_hidden)
            })
            .on_action(|_: &app_menu::ToggleTags, _, cx| {
                super::update_view_options(cx, |view| view.hide_tags = !view.hide_tags)
            })
            .on_action(|_: &app_menu::ToggleStashes, _, cx| {
                super::update_view_options(cx, |view| view.hide_stashes = !view.hide_stashes)
            })
            .on_action(|_: &app_menu::ToggleLostCommits, _, cx| {
                super::update_view_options(cx, |view| view.lost_commits = !view.lost_commits)
            })
            .on_action(|_: &app_menu::ToggleFirstParent, _, cx| {
                super::update_view_options(cx, |view| view.first_parent = !view.first_parent)
            })
            .on_action(|_: &app_menu::ToggleActiveBranch, _, cx| {
                super::update_view_options(cx, |view| {
                    view.active_branch_only = !view.active_branch_only
                })
            })
            .on_action(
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
            .on_action(Self::flow::<app_menu::FlowSetup>(
                super::flow::Request::Setup,
                cx,
            ))
            .on_action(Self::flow::<app_menu::FlowStartFeature>(
                super::flow::Request::Start(tenon_model::FlowKind::Feature),
                cx,
            ))
            .on_action(Self::flow::<app_menu::FlowStartRelease>(
                super::flow::Request::Start(tenon_model::FlowKind::Release),
                cx,
            ))
            .on_action(Self::flow::<app_menu::FlowStartHotfix>(
                super::flow::Request::Start(tenon_model::FlowKind::Hotfix),
                cx,
            ))
            .on_action(Self::flow::<app_menu::FlowFinish>(
                super::flow::Request::Finish,
                cx,
            ))
            .on_action(Self::bisect::<app_menu::BisectStart>(
                crate::bisect::Step::Start,
                cx,
            ))
            .on_action(Self::bisect::<app_menu::BisectGood>(
                crate::bisect::Step::Good,
                cx,
            ))
            .on_action(Self::bisect::<app_menu::BisectBad>(
                crate::bisect::Step::Bad,
                cx,
            ))
            .on_action(Self::bisect::<app_menu::BisectSkip>(
                crate::bisect::Step::Skip,
                cx,
            ))
            .on_action(Self::bisect::<app_menu::BisectReset>(
                crate::bisect::Step::Reset,
                cx,
            ))
            .on_action(
                cx.listener(|this, _: &app_menu::RepositoryStatistics, window, cx| {
                    this.show_statistics(window, cx)
                }),
            )
            .on_action(cx.listener(|this, _: &app_menu::Accounts, window, cx| {
                this.open_preferences_at(preferences::INTEGRATIONS_TAB, window, cx)
            }))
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
                cx.listener(|this, _: &app_menu::RepositorySettings, window, cx| {
                    this.with_repo(cx, |repo, cx| repo.open_settings(window, cx));
                }),
            )
            .on_action(cx.listener(|this, _: &app_menu::ZoomIn, _, cx| {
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
            .on_action(|_: &app_menu::OpenLogFolder, _, cx| {
                if let Some(dir) =
                    crate::logging::log_file().and_then(|f| f.parent().map(Into::into))
                {
                    let dir: PathBuf = dir;
                    cx.open_with_system(&dir);
                }
            })
            .child(self.render_title_bar(cx))
            .child(self.render_tabs(cx))
            .children(
                self.active_repo().cloned().map(|view| {
                    view.update(cx, |view, cx| view.render_toolbar(cx).into_any_element())
                }),
            )
            .child(div().flex_1().min_h_0().child(self.render_body(cx)))
            .child(self.render_status_bar(cx))
    }
}

/// "Live" with a green dot that lights up once for every change the watcher reports.
fn live_badge(pulse: u64, cx: &gpui_kit::App) -> impl IntoElement {
    use gpui_kit::{Animation, AnimationExt as _};
    let green = cx.theme().success;
    let dot = div().size_2().rounded_full().bg(green).with_animation(
        ElementId::NamedInteger("live-dot".into(), pulse),
        Animation::new(std::time::Duration::from_millis(700))
            .with_easing(gpui_kit::ease_out_quint()),
        // Bright and large when a change arrives, settling back to a quiet dot.
        move |dot, delta| {
            let grow = 1. - delta;
            dot.opacity(0.55 + 0.45 * grow)
                .shadow(vec![gpui_kit::BoxShadow {
                    color: green.opacity(0.6 * grow),
                    offset: gpui_kit::point(gpui_kit::px(0.), gpui_kit::px(0.)),
                    blur_radius: gpui_kit::px(6. * grow),
                    spread_radius: gpui_kit::px(3. * grow),
                    inset: false,
                }])
        },
    );
    h_flex()
        .id("live")
        .gap_1p5()
        .child(dot)
        .child(fl!("status-live"))
        .tooltip(|window, cx| Tooltip::new(fl!("status-live-tooltip")).build(window, cx))
}

/// The repositories inside each of `folders`, a few levels deep.
fn scan_folders(folders: Vec<String>) -> Vec<(String, Vec<String>)> {
    folders
        .into_iter()
        .map(|folder| {
            let repos = crate::repo_scan::scan(&folder, crate::repo_scan::DEPTH);
            (folder, repos)
        })
        .collect()
}

/// The menu of a repository tab: its paths, where to open it, and closing tabs.
fn tab_menu(
    menu: PopupMenu,
    workspace: &Entity<Workspace>,
    key: u64,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    let this = workspace.read(cx);
    let Some(tab) = this.tabs.iter().find(|tab| tab.key == key) else {
        return menu;
    };
    let path = tab.path.clone();
    let view = match &tab.state {
        TabState::Open(view) => Some(view.clone()),
        _ => None,
    };
    let web_url = view.as_ref().and_then(|view| view.read(cx).web_url(cx));
    let has_right = this.tabs.last().is_some_and(|last| last.key != key);
    let has_others = this.tabs.len() > 1;

    let copy = |label: String, text: String| {
        PopupMenuItem::new(label).on_click(move |_, window, cx| {
            super::copy_to_clipboard(text.clone(), window, cx);
        })
    };
    let mut menu = menu;
    if !path.is_empty() {
        menu = menu.item(copy(fl!("tab-menu-copy-path"), path.clone()));
        if let Some(linux) = linux_path(&path) {
            menu = menu.item(copy(fl!("tab-menu-copy-linux-path"), linux));
        }
    }
    if let Some(view) = view {
        let console = view.clone();
        menu = menu
            .separator()
            .item(
                PopupMenuItem::new(fl!("menu-open-explorer")).on_click(move |_, window, cx| {
                    view.update(cx, |view, cx| view.open_in_explorer(window, cx))
                }),
            )
            .item(
                PopupMenuItem::new(fl!("menu-open-console")).on_click(move |_, window, cx| {
                    console.update(cx, |view, cx| view.open_terminal(window, cx))
                }),
            );
        if let Some(url) = web_url {
            menu = menu.item(
                PopupMenuItem::new(fl!("tab-menu-open-web"))
                    .on_click(move |_, _, cx| cx.open_url(&url)),
            );
        }
    }
    let close =
        |label: String, enabled: bool, action: fn(&mut Workspace, u64, &mut Context<Workspace>)| {
            let workspace = workspace.clone();
            PopupMenuItem::new(label)
                .disabled(!enabled)
                .on_click(move |_, _, cx| workspace.update(cx, |this, cx| action(this, key, cx)))
        };
    menu.separator()
        .item(close(fl!("tab-menu-close"), true, |this, key, cx| {
            if let Some(ix) = this.tabs.iter().position(|tab| tab.key == key) {
                this.close(ix, cx);
            }
        }))
        .item(close(
            fl!("tab-menu-close-others"),
            has_others,
            |this, key, cx| this.close_others(key, false, cx),
        ))
        .item(close(
            fl!("tab-menu-close-right"),
            has_right,
            |this, key, cx| this.close_others(key, true, cx),
        ))
}
