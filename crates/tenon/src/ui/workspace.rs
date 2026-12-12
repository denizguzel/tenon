//! The window's content: repository tabs in the title bar, the active repository, and the
//! status bar. Owns the settings and saves them when tabs or preferences change.

use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use crate::ui::icons::Ph;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _, StyledExt as _, TitleBar, WindowExt as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    menu::{AppMenuBar, ContextMenuExt as _, DropdownMenu as _, PopupMenu, PopupMenuItem},
    spinner::Spinner,
    tooltip::Tooltip,
    v_flex,
};
use gpui_kit::{
    AnyElement, AppContext as _, ClickEvent, Context, ElementId, Entity, FocusHandle,
    InteractiveElement as _, IntoElement, MouseButton, ParentElement as _, PathPromptOptions,
    Render, Role, ScrollHandle, SharedString, StatefulInteractiveElement as _, Styled as _,
    Subscription, Task, Window, WindowBounds, actions, canvas, div, prelude::FluentBuilder as _,
    px, rems,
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
    pub(super) settings_path: Option<PathBuf>,
    tabs: Vec<Tab>,
    /// Each tab's group when the strip was last arranged, by tab key; a tab whose group
    /// changed since joined it and goes to the group's end (see `arrange_groups`).
    known_groups: std::collections::HashMap<u64, Option<String>>,
    active: usize,
    closed: Vec<String>,
    /// The tab (by key) whose failure shows its technical details.
    failure_details: Option<u64>,
    next_key: u64,
    /// The scroll position of the tab strip, which scrolls sideways once the tabs no longer
    /// fit at their narrowest.
    tab_scroll: ScrollHandle,
    /// The key of the tab last scrolled into view, so a newly active tab is revealed once.
    revealed_tab: Option<u64>,
    /// Whether the tab strip overflowed when it was last laid out; shows the "All tabs" menu.
    tabs_overflow: Rc<Cell<bool>>,
    focus_handle: FocusHandle,
    /// Source folders and the repositories found in them, refreshed whenever Command palette
    /// or the Start page opens.
    found: Vec<(String, Vec<String>)>,
    pub(super) updates: Updates,
    menu_bar: Entity<AppMenuBar>,
    pub(super) git: super::git_setup::GitSetup,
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

/// A group of tabs being dragged, by its chip, to a new place.
struct DraggedGroup {
    name: String,
    /// The index of its first tab when the drag started.
    ix: usize,
}

/// The dragged tab's (or group's) ghost: its name on a translucent accent pill, as wide
/// as the name (up to a tab's widest).
struct TabGhost {
    title: SharedString,
}

impl Render for TabGhost {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        h_flex()
            .h_8()
            .px_4()
            .max_w(rems(15.))
            .rounded(theme.radius)
            .bg(theme.primary.opacity(0.7))
            .border_1()
            .border_color(theme.primary)
            .shadow_md()
            .text_sm()
            .text_color(theme.primary_foreground)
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
    pub(super) git_program: Option<String>,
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
            known_groups: Default::default(),
            active: 0,
            closed: Vec::new(),
            failure_details: None,
            next_key: 0,
            tab_scroll: ScrollHandle::new(),
            revealed_tab: None,
            tabs_overflow: Rc::default(),
            focus_handle,
            found: Vec::new(),
            updates: Updates::default(),
            git: Default::default(),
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
                    this.arrange_groups(cx);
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
        // Before any tab opens, so Windows repositories run the git from the settings.
        this.detect_git(false, window, cx);
        let restored = std::mem::take(&mut this.settings.open_tabs);
        let active = this.settings.active_tab;
        for path in restored {
            this.open(path, false, cx);
        }
        this.active = active.min(this.tabs.len().saturating_sub(1));
        if let Some(path) = initial_path {
            this.open(path, true, cx);
        }
        this.arrange_groups(cx);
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
        let task = self.start_opening(key, path.clone(), cx);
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
        self.arrange_groups(cx);
        self.settings.remember(&path);
        self.save(cx);
        self.refresh_start_pages(cx);
        cx.notify();
    }

    /// Opens `path` in the background for the tab `key`.
    fn start_opening(&mut self, key: u64, path: String, cx: &mut Context<Self>) -> Task<()> {
        let router = Arc::clone(&self.router);
        cx.spawn(async move |this, cx| {
            let opened = cx
                .background_spawn(async move { OpenedRepo::open(&router, &path) })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.opened(key, opened, window, cx);
            });
        })
    }

    /// Opens a tab's repository again after it failed to open.
    fn retry_opening(&mut self, key: u64, cx: &mut Context<Self>) {
        let Some(path) = self
            .tabs
            .iter()
            .find(|tab| tab.key == key)
            .map(|tab| tab.path.clone())
        else {
            return;
        };
        let task = self.start_opening(key, path, cx);
        if let Some(tab) = self.tabs.iter_mut().find(|tab| tab.key == key) {
            tab.state = TabState::Opening;
            tab._task = task;
        }
        cx.notify();
    }

    /// Creates a repository in the folder of the tab `key`, which is not one yet, then
    /// opens it there.
    fn init_in_tab(&mut self, key: u64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self
            .tabs
            .iter()
            .find(|tab| tab.key == key)
            .map(|tab| tab.path.clone())
        else {
            return;
        };
        let router = Arc::clone(&self.router);
        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_spawn(async move {
                    let resolved = router.resolve(&path)?;
                    resolved.backend.init_repo(resolved.path)
                })
                .await;
            let _ = this.update_in(cx, |this, window, cx| match result {
                Ok(()) => this.retry_opening(key, cx),
                Err(error) => window.push_notification(
                    super::toast::error(text::error(&error)).title(fl!("init-failed")),
                    cx,
                ),
            });
        })
        .detach();
    }

    /// Closes the tab `key` and takes its path off the recent list, for a folder that
    /// is gone.
    fn forget_tab(&mut self, key: u64, cx: &mut Context<Self>) {
        let Some(ix) = self.tabs.iter().position(|tab| tab.key == key) else {
            return;
        };
        let path = self.tabs[ix].path.clone();
        self.settings.recent.retain(|recent| *recent != path);
        self.close(ix, cx);
        self.closed.retain(|closed| *closed != path);
        self.refresh_start_pages(cx);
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
        // A tab dropped among another group's tabs goes back next to its own group.
        self.arrange_groups(cx);
        self.save(cx);
        cx.notify();
    }

    /// A tab dropped on the tab at `to` moves there and joins the target's group, or leaves
    /// its own when dropped on an ungrouped tab. (Between groups is a chip's edge.)
    fn drop_tab(&mut self, key: u64, to: usize, cx: &mut Context<Self>) {
        let Some(from) = self.tabs.iter().position(|tab| tab.key == key) else {
            return;
        };
        let Some(target) = self.tabs.get(to) else {
            return;
        };
        let group = tab_group(&self.tabs[from].path, cx);
        let target_group = tab_group(&target.path, cx);
        let path = self.tabs[from].path.clone();
        if !path.is_empty() && group != target_group {
            // Dropped at a place inside the group: it stays there rather than going to
            // the group's end like a tab added from the menu.
            self.known_groups.insert(key, target_group.clone());
            super::update_repo_label(&path, cx, |label| label.group = target_group);
        }
        self.move_tab(key, to, cx);
    }

    /// Moves the tabs of the group `name` next to the tab at `to` (see
    /// [`crate::tab_groups::move_block`]); `on_chip`: dropped on that tab's group chip.
    fn move_group(&mut self, name: &str, to: usize, on_chip: bool, cx: &mut Context<Self>) {
        let groups = self.tab_groups(cx);
        let Some(start) = groups.iter().position(|g| g.as_deref() == Some(name)) else {
            return;
        };
        let end = groups
            .iter()
            .rposition(|g| g.as_deref() == Some(name))
            .map_or(start + 1, |last| last + 1);
        let order = crate::tab_groups::move_block(&groups, start..end, to, on_chip);
        self.reorder(&order, cx);
    }

    fn tab_groups(&self, cx: &gpui_kit::App) -> Vec<Option<String>> {
        self.tabs
            .iter()
            .map(|tab| tab_group(&tab.path, cx))
            .collect()
    }

    /// Puts the tabs in `order` (old indices in their new order), keeping the active tab.
    fn reorder(&mut self, order: &[usize], cx: &mut Context<Self>) {
        if order.len() != self.tabs.len() || order.iter().enumerate().all(|(ix, &o)| ix == o) {
            return;
        }
        let active = self.tabs.get(self.active).map(|tab| tab.key);
        let mut tabs: Vec<Option<Tab>> = std::mem::take(&mut self.tabs)
            .into_iter()
            .map(Some)
            .collect();
        self.tabs = order.iter().filter_map(|&ix| tabs[ix].take()).collect();
        self.active = active
            .and_then(|key| self.tabs.iter().position(|tab| tab.key == key))
            .unwrap_or(0);
        self.save(cx);
        cx.notify();
    }

    /// The tabs of the group `name`, as a range (they are kept together).
    fn group_range(&self, name: &str, cx: &gpui_kit::App) -> Option<std::ops::Range<usize>> {
        let groups = self.tab_groups(cx);
        let start = groups.iter().position(|g| g.as_deref() == Some(name))?;
        let end = groups.iter().rposition(|g| g.as_deref() == Some(name))?;
        Some(start..end + 1)
    }

    /// A tab dropped on an edge of the chip of the group `name`: it goes right before (or
    /// after) the group, out of any group.
    fn place_tab_beside(&mut self, key: u64, name: &str, before: bool, cx: &mut Context<Self>) {
        let Some(from) = self.tabs.iter().position(|tab| tab.key == key) else {
            return;
        };
        let Some(target) = self.group_range(name, cx) else {
            return;
        };
        let path = self.tabs[from].path.clone();
        let order = crate::tab_groups::place_block(self.tabs.len(), from..from + 1, target, before);
        self.reorder(&order, cx);
        if !path.is_empty() && tab_group(&path, cx).is_some() {
            // Leaving its group; the label change rearranges the strip afterwards.
            super::update_repo_label(&path, cx, |label| label.group = None);
        }
    }

    /// A group dropped on an edge of another group's chip goes right before (or after) it.
    fn place_group_beside(
        &mut self,
        name: &str,
        other: &str,
        before: bool,
        cx: &mut Context<Self>,
    ) {
        let (Some(block), Some(target)) = (self.group_range(name, cx), self.group_range(other, cx))
        else {
            return;
        };
        let order = crate::tab_groups::place_block(self.tabs.len(), block, target, before);
        self.reorder(&order, cx);
    }

    /// A tab dropped on the chip of the group `name` joins it.
    fn join_group(&mut self, key: u64, name: &str, cx: &mut Context<Self>) {
        let Some(path) = self
            .tabs
            .iter()
            .find(|tab| tab.key == key && !tab.path.is_empty())
            .map(|tab| tab.path.clone())
        else {
            return;
        };
        let group = Some(name.to_owned());
        super::update_repo_label(&path, cx, |label| label.group = group);
        cx.notify();
    }

    /// Keeps every group's tabs next to each other, gives groups new to the tab strip a
    /// color of their own and forgets the state of groups that no longer exist.
    fn arrange_groups(&mut self, cx: &mut Context<Self>) {
        let groups: Vec<Option<String>> = self
            .tabs
            .iter()
            .map(|tab| tab_group(&tab.path, cx))
            .collect();
        // Tabs that joined their group since the last arrangement go to its end instead of
        // pulling the group to where they were.
        let newcomers: Vec<bool> = self
            .tabs
            .iter()
            .zip(&groups)
            .map(|(tab, group)| {
                group.is_some()
                    && self
                        .known_groups
                        .get(&tab.key)
                        .is_some_and(|known| known != group)
            })
            .collect();
        self.known_groups = self
            .tabs
            .iter()
            .zip(&groups)
            .map(|(tab, group)| (tab.key, group.clone()))
            .collect();
        let order = crate::tab_groups::clustered(&groups, &newcomers);
        if order.iter().enumerate().any(|(ix, &from)| ix != from) {
            let active = self.tabs.get(self.active).map(|tab| tab.key);
            let mut tabs: Vec<Option<Tab>> = std::mem::take(&mut self.tabs)
                .into_iter()
                .map(Some)
                .collect();
            self.tabs = order.iter().filter_map(|&ix| tabs[ix].take()).collect();
            self.active = active
                .and_then(|key| self.tabs.iter().position(|tab| tab.key == key))
                .unwrap_or(0);
        }
        let known = super::repo_groups(cx);
        self.settings
            .tab_groups
            .retain(|name, _| known.contains(name));
        for group in groups.into_iter().flatten() {
            if !self.settings.tab_groups.contains_key(&group) {
                let used: Vec<_> = self
                    .settings
                    .tab_groups
                    .values()
                    .filter_map(|group| group.color)
                    .collect();
                let color = crate::tab_groups::free_color(&used);
                self.settings.tab_groups.insert(
                    group,
                    crate::settings::TabGroup {
                        color: Some(color),
                        collapsed: false,
                    },
                );
            }
        }
    }

    /// Collapses or expands the group `name`. Collapsing it moves away from its active tab
    /// when there is a tab outside the group to go to.
    fn toggle_group(&mut self, name: &str, cx: &mut Context<Self>) {
        let collapse = !self
            .settings
            .tab_groups
            .get(name)
            .is_some_and(|group| group.collapsed);
        self.settings
            .tab_groups
            .entry(name.to_owned())
            .or_default()
            .collapsed = collapse;
        // Move away to the nearest tab that stays visible (ungrouped or in an expanded
        // group), to the right first; a tab in another collapsed group would pop up beside
        // that group's chip.
        let tab_groups = &self.settings.tab_groups;
        let visible = |tab: &Tab| match tab_group(&tab.path, cx) {
            None => true,
            Some(group) => group != name && !tab_groups.get(&group).is_some_and(|g| g.collapsed),
        };
        let in_group = |tab: &Tab| tab_group(&tab.path, cx).as_deref() == Some(name);
        if collapse && self.tabs.get(self.active).is_some_and(in_group) {
            let outside = (self.active + 1..self.tabs.len())
                .chain((0..self.active).rev())
                .find(|&ix| visible(&self.tabs[ix]));
            if let Some(ix) = outside {
                self.active = ix;
            }
        }
        self.save(cx);
        cx.notify();
    }

    fn set_group_color(
        &mut self,
        name: &str,
        color: Option<crate::settings::LabelColor>,
        cx: &mut Context<Self>,
    ) {
        self.settings
            .tab_groups
            .entry(name.to_owned())
            .or_default()
            .color = color;
        self.save(cx);
        cx.notify();
    }

    /// Asks for a new name for the group `name`; its repositories and look move along.
    fn ask_to_rename_group(&mut self, name: String, window: &mut Window, cx: &mut Context<Self>) {
        let workspace = cx.entity();
        dialogs::prompt(
            window,
            cx,
            fl!("tab-group-rename-title"),
            Some(fl!("tab-group-rename-description")),
            name.clone(),
            fl!("tab-group-rename-ok"),
            move |new_name, _, cx| {
                if new_name == name {
                    return;
                }
                workspace.update(cx, |this, _| {
                    if let Some(group) = this.settings.tab_groups.remove(&name) {
                        this.settings
                            .tab_groups
                            .entry(new_name.clone())
                            .or_insert(group);
                    }
                });
                super::regroup_repos(&name, Some(new_name), cx);
            },
        );
    }

    /// Closes every tab in the group `name`.
    fn close_group(&mut self, name: &str, cx: &mut Context<Self>) {
        let groups: Vec<Option<String>> = self
            .tabs
            .iter()
            .map(|tab| tab_group(&tab.path, cx))
            .collect();
        let active_key = self.tabs.get(self.active).map(|tab| tab.key);
        let mut ix = 0;
        let mut closed = Vec::new();
        self.tabs.retain(|tab| {
            let stays = groups[ix].as_deref() != Some(name);
            ix += 1;
            if !stays {
                closed.push(tab.path.clone());
            }
            stays
        });
        self.closed.extend(closed);
        self.active = active_key
            .and_then(|key| self.tabs.iter().position(|tab| tab.key == key))
            .unwrap_or(0);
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

    pub(super) fn open_preferences_at(
        &mut self,
        tab: usize,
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
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.settings.git_program != applied.git_program {
            self.settings.git_program = applied.git_program;
            self.detect_git(true, window, cx);
        }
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

    /// The git program set in Preferences, if any.
    pub(super) fn configured_git(&self) -> Option<PathBuf> {
        self.settings
            .git_program
            .as_deref()
            .map(str::trim)
            .filter(|program| !program.is_empty())
            .map(PathBuf::from)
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

    /// The repository tabs on a row of their own, "+" after them. Tabs shrink down to a
    /// minimum width; past that the strip scrolls sideways (the mouse wheel scrolls it too),
    /// the active tab is kept in view and an "All tabs" menu lists every tab.
    fn render_tabs(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let active_key = self.tabs.get(self.active).map(|tab| tab.key);
        let labels: Vec<crate::settings::RepoLabel> = self
            .tabs
            .iter()
            .map(|tab| super::repo_label(&tab.path, cx))
            .collect();
        // The strip's children: group chips among the tabs, so the active tab's child index
        // differs from its tab index.
        let mut children = 0;
        let mut active_child = 0;
        let mut previous_group: Option<&str> = None;
        let mut strip = h_flex()
            .id("repo-tabs")
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_x_scroll()
            .track_scroll(&self.tab_scroll);
        for (ix, tab) in self.tabs.iter().enumerate() {
            let active = ix == self.active;
            let label = &labels[ix];
            let group = label.group.as_deref();
            let group_state = group.and_then(|name| self.settings.tab_groups.get(name));
            let group_color = group_state
                .and_then(|state| state.color)
                .map(|color| super::start::label_color(color, cx));
            if let Some(name) = group.filter(|&name| previous_group != Some(name)) {
                let collapsed = group_state.is_some_and(|state| state.collapsed);
                let count = labels
                    .iter()
                    .filter(|label| label.group.as_deref() == Some(name))
                    .count();
                let chip = GroupChip {
                    first_ix: ix,
                    color: group_color,
                    collapsed,
                    count,
                };
                strip = strip.child(group_chip(name, chip, &cx.entity(), cx));
                children += 1;
            }
            previous_group = group;
            // A collapsed group shows only its chip, and its tab if that is the active one.
            if group_state.is_some_and(|state| state.collapsed) && !active {
                continue;
            }
            if active {
                active_child = children;
            }
            children += 1;
            let tab_color = label
                .color
                .map(|color| super::start::label_color(color, cx));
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
                        // The active tab carries the accent (or its repository's color)
                        // along its top edge.
                        .child(
                            div()
                                .absolute()
                                .top_0()
                                .left_0()
                                .right_0()
                                .h(gpui_kit::px(2.))
                                .bg(tab_color.unwrap_or(theme.primary)),
                        )
                })
                .when(!active, |this| {
                    this.text_color(theme.tab_foreground)
                        .when_some(tab_color, |this, color| this.bg(color.opacity(0.12)))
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
                    move |drag, _, _, cx| {
                        cx.new(|_| TabGhost {
                            title: drag.title.clone(),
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
                    this.drop_tab(drag.key, ix, cx)
                }))
                // A group dropped on a tab moves before or after it, the side it came from.
                .drag_over::<DraggedGroup>(move |style, drag, _, cx| {
                    group_drop_marker(style, drag.ix, ix, cx)
                })
                .on_drop(cx.listener(move |this, drag: &DraggedGroup, _, cx| {
                    this.move_group(&drag.name, ix, false, cx)
                }))
                .on_mouse_down(
                    MouseButton::Middle,
                    cx.listener(move |this, _, _, cx| this.close(ix, cx)),
                )
                .when(loading, |this| this.child(Spinner::new().xsmall()))
                .when_some(place.filter(|_| !loading), |this, icon| {
                    this.child(Icon::new(icon).size_4().text_color(match tab_color {
                        Some(color) => color,
                        None if active => theme.primary,
                        None => theme.foreground.opacity(0.7),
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
                    .relative()
                    .min_w(rems(7.5))
                    .max_w(rems(15.))
                    .h_full()
                    .border_r_1()
                    .border_color(theme.border)
                    .child(element)
                    // A group's tabs are underlined in its color.
                    .when(group.is_some(), |this| {
                        this.child(
                            div()
                                .absolute()
                                .bottom_0()
                                .left_0()
                                .right_0()
                                .h(gpui_kit::px(2.))
                                .bg(group_color.unwrap_or(theme.muted_foreground)),
                        )
                    })
                    .context_menu(move |menu, window, cx| {
                        tab_menu(menu, &workspace, key, window, cx)
                    }),
            );
        }
        // After the last group in the strip (expanded or not), a drop edge for what goes
        // after it; elsewhere the next chip's or tab's edge is that place.
        if let Some(name) = labels.last().and_then(|label| label.group.as_deref()) {
            strip = strip.child(group_edge(name, false, &cx.entity()));
        }
        if active_key != self.revealed_tab {
            self.revealed_tab = active_key;
            self.tab_scroll.scroll_to_item(active_child);
        }
        // The strip's overflow is known only after layout: note it while painting and redraw
        // once when it changes, so the "All tabs" menu appears and disappears with it.
        let overflow = self.tabs_overflow.clone();
        let scroll = self.tab_scroll.clone();
        let watch_overflow = canvas(
            move |_, window, _| {
                let now = scroll.max_offset().x > px(0.);
                if overflow.replace(now) != now {
                    window.refresh();
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_0();
        let all_tabs = self.tabs_overflow.get().then(|| {
            let workspace = cx.entity();
            let entries: Vec<(SharedString, bool)> = self
                .tabs
                .iter()
                .enumerate()
                .map(|(ix, tab)| (tab.title.clone(), ix == self.active))
                .collect();
            Button::new("tab-all")
                .ghost()
                .xsmall()
                .icon(Ph::CaretDown)
                .accessibility_label(fl!("tab-all-tooltip"))
                .tooltip(fl!("tab-all-tooltip"))
                .dropdown_menu(move |menu, _, _| {
                    entries.iter().enumerate().fold(
                        menu.scrollable(true),
                        |menu, (ix, (title, active))| {
                            let workspace = workspace.clone();
                            menu.item(PopupMenuItem::new(title.clone()).checked(*active).on_click(
                                move |_, _, cx| {
                                    workspace.update(cx, |this, cx| this.activate(ix, cx))
                                },
                            ))
                        },
                    )
                })
        });
        h_flex()
            .flex_none()
            .w_full()
            .h_8()
            .min_w_0()
            .overflow_hidden()
            .bg(theme.tab_bar)
            .border_t_1()
            .border_b_1()
            .border_color(theme.border)
            .child(strip)
            .child(watch_overflow)
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .px_1()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .children(all_tabs)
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
                            this.child(self.render_dev_badge(cx))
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
            let welcome = self.render_welcome(cx);
            return match self.render_git_notice(cx) {
                Some(notice) => v_flex()
                    .size_full()
                    .child(notice)
                    .child(div().flex_1().min_h_0().child(welcome))
                    .into_any_element(),
                None => welcome,
            };
        };
        let centered = || v_flex().size_full().items_center().justify_center().gap_2();
        match &tab.state {
            TabState::Open(view) => view.clone().into_any_element(),
            TabState::Start(start) => {
                let start = start.clone();
                match self.render_git_notice(cx) {
                    Some(notice) => v_flex()
                        .size_full()
                        .child(notice)
                        .child(div().flex_1().min_h_0().child(start))
                        .into_any_element(),
                    None => start.into_any_element(),
                }
            }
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
            TabState::Failed(error) => {
                let (key, path, error) = (tab.key, tab.path.clone(), error.clone());
                self.render_failure(key, path, &error, cx)
            }
        }
    }

    /// A tab whose repository did not open: what happened in words, what can be done,
    /// and git's own message behind "Show details".
    fn render_failure(
        &self,
        key: u64,
        path: String,
        error: &Error,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let missing = matches!(error.kind, ErrorKind::PathNotFound { .. });
        let (icon, title, body) = match &error.kind {
            ErrorKind::PathNotFound { .. } => (
                Ph::FolderDashed,
                fl!("failure-missing-title"),
                fl!("failure-missing-body"),
            ),
            ErrorKind::NotARepository { .. } => (
                Ph::Folder,
                fl!("failure-not-repo-title"),
                fl!("failure-not-repo-body"),
            ),
            ErrorKind::BareRepository { .. } => (
                Ph::Folder,
                fl!("failure-bare-title"),
                fl!("failure-bare-body"),
            ),
            _ => (Ph::Warning, fl!("failure-title"), text::error(error)),
        };
        let not_a_repo = matches!(error.kind, ErrorKind::NotARepository { .. });
        // Red only for a real failure; a missing folder or a plain folder is a state.
        let alarming = !matches!(
            error.kind,
            ErrorKind::PathNotFound { .. }
                | ErrorKind::NotARepository { .. }
                | ErrorKind::BareRepository { .. }
        );
        let recent = self.settings.recent.contains(&path);
        let details_shown = self.failure_details == Some(key);
        let detail = error.detail.trim().to_owned();

        let retry = Button::new("failure-retry")
            .icon(Ph::ArrowClockwise)
            .label(fl!("failure-retry"))
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.retry_opening(key, cx)));
        let leave = if missing && recent {
            Button::new("failure-forget")
                .label(fl!("failure-forget"))
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.forget_tab(key, cx)))
        } else {
            Button::new("failure-close")
                .label(fl!("failure-close"))
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    if let Some(ix) = this.tabs.iter().position(|tab| tab.key == key) {
                        this.close(ix, cx);
                    }
                }))
        };
        // The way out is the main action when the folder is gone, making it a repository
        // when it is not one, and trying again otherwise.
        let actions = if missing {
            h_flex()
                .gap_2()
                .child(retry.outline())
                .child(leave.primary())
        } else if not_a_repo {
            h_flex()
                .gap_2()
                .child(
                    Button::new("failure-init")
                        .icon(Ph::GitBranch)
                        .label(fl!("failure-init"))
                        .primary()
                        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                            this.init_in_tab(key, window, cx)
                        })),
                )
                .child(leave.outline())
        } else {
            h_flex()
                .gap_2()
                .child(retry.primary())
                .child(leave.outline())
        };

        v_flex()
            .size_full()
            .items_center()
            .justify_center()
            .px_8()
            .child(
                v_flex()
                    .w_full()
                    .max_w(rems(32.))
                    .items_center()
                    .gap_4()
                    .child(
                        div()
                            .size(rems(3.5))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(theme.radius_lg)
                            .bg(if alarming {
                                theme.danger.opacity(0.12)
                            } else {
                                theme.muted
                            })
                            .child(Icon::new(icon).size_7().text_color(if alarming {
                                theme.danger
                            } else {
                                theme.muted_foreground
                            })),
                    )
                    .child(
                        v_flex()
                            .items_center()
                            .gap_1p5()
                            .child(div().text_lg().font_semibold().child(title))
                            .child(
                                div()
                                    .text_sm()
                                    .text_center()
                                    .text_color(theme.muted_foreground)
                                    .child(body),
                            ),
                    )
                    .when(!path.is_empty(), |this| {
                        this.child(
                            h_flex()
                                .max_w_full()
                                .gap_1p5()
                                .px_2()
                                .py_1()
                                .rounded(theme.radius)
                                .border_1()
                                .border_color(theme.border)
                                .bg(theme.muted.opacity(0.5))
                                .child(
                                    Icon::new(Ph::Folder)
                                        .size_3p5()
                                        .text_color(theme.muted_foreground),
                                )
                                .child(
                                    div()
                                        .min_w_0()
                                        .truncate()
                                        .text_xs()
                                        .font_family(theme.mono_font_family.clone())
                                        .child(path.clone()),
                                ),
                        )
                    })
                    .child(actions)
                    .when(!detail.is_empty(), |this| {
                        this.child(
                            Button::new("failure-details")
                                .ghost()
                                .xsmall()
                                .icon(if details_shown {
                                    Ph::CaretUp
                                } else {
                                    Ph::CaretDown
                                })
                                .label(if details_shown {
                                    fl!("failure-hide-details")
                                } else {
                                    fl!("failure-show-details")
                                })
                                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                    this.failure_details =
                                        (this.failure_details != Some(key)).then_some(key);
                                    cx.notify();
                                })),
                        )
                        .when(details_shown, |this| {
                            let copied = detail.clone();
                            this.child(
                                v_flex()
                                    .w_full()
                                    .gap_2()
                                    .p_3()
                                    .rounded(theme.radius)
                                    .border_1()
                                    .border_color(theme.border)
                                    .bg(theme.muted.opacity(0.5))
                                    .child(
                                        div()
                                            .id("failure-detail-text")
                                            .max_h(rems(12.))
                                            .overflow_y_scroll()
                                            .text_xs()
                                            .font_family(theme.mono_font_family.clone())
                                            .text_color(theme.muted_foreground)
                                            .child(detail.clone()),
                                    )
                                    .child(
                                        h_flex().justify_end().child(
                                            Button::new("failure-copy")
                                                .ghost()
                                                .xsmall()
                                                .icon(Ph::Copy)
                                                .label(fl!("failure-copy-details"))
                                                .on_click(move |_, window, cx| {
                                                    super::copy_to_clipboard(
                                                        copied.clone(),
                                                        window,
                                                        cx,
                                                    )
                                                }),
                                        ),
                                    ),
                            )
                        })
                    }),
            )
            .into_any_element()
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
            .relative()
            .size_full()
            .bg(background)
            .text_color(foreground)
            // A development build's window is marked along its top edge, so it is not
            // mistaken for the installed Tenon.
            .when(!crate::update::RELEASE_BUILD, |this| {
                // Drawn last, over the title bar.
                this.child(gpui_kit::deferred(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .right_0()
                        .h(px(2.))
                        .bg(theme.warning),
                ))
            })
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
                cx.listener(|this, _: &app_menu::MeasurePerformance, window, cx| {
                    this.with_repo(cx, |repo, cx| repo.measure_performance(window, cx));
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
    window: &mut Window,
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
    if !path.is_empty() {
        let label = super::repo_label(&path, cx);
        let groups = super::repo_groups(cx);
        menu = menu.separator();
        menu = super::start::repo_color_menu(menu, &path, label.color, window, cx);
        menu = super::start::repo_group_menu(menu, &path, label.group, groups, window, cx);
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

/// The group of the repository at `path` (none for the Start page).
fn tab_group(path: &str, cx: &gpui_kit::App) -> Option<String> {
    if path.is_empty() {
        return None;
    }
    super::repo_label(path, cx).group
}

/// Text that reads on `background`: near-black on light colors, white on dark ones.
fn text_on(background: gpui_kit::Hsla) -> gpui_kit::Hsla {
    let rgb = background.to_rgb();
    let linear = |c: f32| {
        if c <= 0.040_45 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    let luminance = 0.2126 * linear(rgb.r) + 0.7152 * linear(rgb.g) + 0.0722 * linear(rgb.b);
    // The luminance where black and white text have the same contrast.
    if luminance > 0.179 {
        gpui_kit::rgb(0x1d1e22).into()
    } else {
        gpui_kit::white()
    }
}

/// How a group's chip shows.
struct GroupChip {
    /// The index of the group's first tab.
    first_ix: usize,
    color: Option<gpui_kit::Hsla>,
    collapsed: bool,
    /// How many tabs the group has.
    count: usize,
}

/// The chip in front of a group's tabs: its name on its color. A click collapses or
/// expands the group; its menu renames, recolors, ungroups or closes it.
fn group_chip(
    name: &str,
    chip: GroupChip,
    workspace: &Entity<Workspace>,
    cx: &gpui_kit::App,
) -> AnyElement {
    let GroupChip {
        first_ix,
        color,
        collapsed,
        count,
    } = chip;
    let theme = cx.theme();
    let fill = color.unwrap_or(theme.muted);
    let text = if color.is_some() {
        text_on(fill)
    } else {
        theme.foreground
    };
    let tooltip: SharedString = if collapsed {
        fl!("tab-group-expand")
    } else {
        fl!("tab-group-collapse")
    }
    .into();
    let (click, menu, drop) = (workspace.clone(), workspace.clone(), workspace.clone());
    let (click_name, menu_name, drop_name) = (name.to_owned(), name.to_owned(), name.to_owned());
    let group_drop = workspace.clone();
    let dragged = DraggedGroup {
        name: name.to_owned(),
        ix: first_ix,
    };
    // The middle of the chip collapses the group on a click and takes a dropped tab into
    // the group; its left edge is where a tab or group lands right before the group (and,
    // for the last group in the strip, its right edge where one lands after it).
    let chip = h_flex()
        .id(ElementId::Name(format!("tab-group-{name}").into()))
        .h_full()
        .items_center()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(move |_, _, cx| {
            click.update(cx, |this, cx| this.toggle_group(&click_name, cx));
        })
        .tooltip(move |window, cx| Tooltip::new(tooltip.clone()).build(window, cx))
        .drag_over::<DraggedTab>(|style, _, _, cx| style.bg(cx.theme().drop_target))
        .on_drop(move |drag: &DraggedTab, _, cx| {
            drop.update(cx, |this, cx| this.join_group(drag.key, &drop_name, cx));
        })
        // Drag the chip to move the whole group.
        .on_drag(dragged, |drag, _, _, cx| {
            cx.new(|_| TabGhost {
                title: drag.name.clone().into(),
            })
        })
        .drag_over::<DraggedGroup>(move |style, drag, _, cx| {
            group_drop_marker(style, drag.ix, first_ix, cx)
        })
        .on_drop(move |drag: &DraggedGroup, _, cx| {
            group_drop.update(cx, |this, cx| {
                this.move_group(&drag.name, first_ix, true, cx)
            });
        })
        .child(
            h_flex()
                .h_5()
                .px_2()
                .gap_1p5()
                .items_center()
                .rounded(theme.radius)
                .bg(fill)
                .text_color(text)
                .text_xs()
                .font_semibold()
                .child(div().max_w(rems(10.)).truncate().child(name.to_owned()))
                .when(collapsed, |this| {
                    this.child(
                        div()
                            .px_1()
                            .rounded(theme.radius)
                            .bg(text.opacity(0.18))
                            .child(count.to_string()),
                    )
                }),
        )
        .context_menu(move |popup, window, cx| group_menu(popup, &menu, &menu_name, window, cx));
    h_flex()
        .flex_none()
        .h_full()
        .items_center()
        .border_r_1()
        .border_color(theme.border)
        .child(group_edge(name, true, workspace))
        .child(chip)
        .into_any_element()
}

/// Where a tab or group dropped lands right before the group `name` (its chip's left
/// edge) or, `before` false, right after it (after the last group in the strip).
fn group_edge(name: &str, before: bool, workspace: &Entity<Workspace>) -> gpui_kit::Div {
    let (tab_target, group_target) = (workspace.clone(), workspace.clone());
    let (tab_name, group_name) = (name.to_owned(), name.to_owned());
    div()
        .flex_none()
        .w(px(10.))
        .h_full()
        .drag_over::<DraggedTab>(move |style, _, _, cx| edge_marker(style, before, cx))
        .drag_over::<DraggedGroup>(move |style, _, _, cx| edge_marker(style, before, cx))
        .on_drop(move |drag: &DraggedTab, _, cx| {
            tab_target.update(cx, |this, cx| {
                this.place_tab_beside(drag.key, &tab_name, before, cx)
            });
        })
        .on_drop(move |drag: &DraggedGroup, _, cx| {
            group_target.update(cx, |this, cx| {
                this.place_group_beside(&drag.name, &group_name, before, cx)
            });
        })
}

/// The bar of a chip edge a tab or group is dragged over: where it will land.
fn edge_marker(
    style: gpui_kit::StyleRefinement,
    before: bool,
    cx: &gpui_kit::App,
) -> gpui_kit::StyleRefinement {
    let marker = cx.theme().primary;
    if before {
        style.border_l_2().border_color(marker)
    } else {
        style.border_r_2().border_color(marker)
    }
}

/// The menu of a group's chip.
fn group_menu(
    menu: PopupMenu,
    workspace: &Entity<Workspace>,
    name: &str,
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    let current = workspace
        .read(cx)
        .settings
        .tab_groups
        .get(name)
        .and_then(|group| group.color);
    let item =
        |label: String, action: fn(&mut Workspace, &str, &mut Window, &mut Context<Workspace>)| {
            let (workspace, name) = (workspace.clone(), name.to_owned());
            PopupMenuItem::new(label).on_click(move |_, window, cx| {
                workspace.update(cx, |this, cx| action(this, &name, window, cx))
            })
        };
    let menu = menu.item(item(fl!("tab-group-rename"), |this, name, window, cx| {
        this.ask_to_rename_group(name.to_owned(), window, cx)
    }));
    let (color_workspace, color_name) = (workspace.clone(), name.to_owned());
    let menu = super::start::color_menu(
        menu,
        current,
        Rc::new(move |color, cx| {
            color_workspace.update(cx, |this, cx| this.set_group_color(&color_name, color, cx))
        }),
        window,
        cx,
    );
    let ungroup_name = name.to_owned();
    menu.separator()
        .item(
            PopupMenuItem::new(fl!("tab-group-ungroup"))
                .on_click(move |_, _, cx| super::regroup_repos(&ungroup_name, None, cx)),
        )
        .item(item(fl!("tab-group-close"), |this, name, _, cx| {
            this.close_group(name, cx)
        }))
}

/// The bar on the side a dragged group will land on: the right when it comes from the
/// left, the left otherwise.
fn group_drop_marker(
    style: gpui_kit::StyleRefinement,
    from: usize,
    to: usize,
    cx: &gpui_kit::App,
) -> gpui_kit::StyleRefinement {
    let marker = cx.theme().primary;
    match from.cmp(&to) {
        std::cmp::Ordering::Greater => style.border_l_2().border_color(marker),
        std::cmp::Ordering::Less => style.border_l_0().border_r_2().border_color(marker),
        std::cmp::Ordering::Equal => style,
    }
}
