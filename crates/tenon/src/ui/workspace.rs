//! The window's content: repository tabs in the title bar, the active repository, and the
//! status bar. Owns the settings and saves them when tabs or preferences change.

use std::path::PathBuf;
use std::sync::Arc;

use gpui_kit::component::{ActiveTheme as _, menu::AppMenuBar, v_flex};
use gpui_kit::{
    AppContext as _, Context, Entity, ExternalPaths, FocusHandle, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, ScrollHandle, SharedString, Styled as _, Subscription,
    Task, Window, WindowBounds, actions, div, prelude::FluentBuilder as _,
};
use tenon_backend::{Backend, Router};
use tenon_kit::chrome::DevStripe;
use tenon_model::{Error, OpId, OpProgress};

use super::diff_settings;
use super::repo_view::RepoView;
use super::start::StartView;
use super::theme;
use super::updates::Updates;
use super::welcome::{Choice, WelcomeEvent, WelcomeView};
use crate::i18n::fl;
use crate::settings::{Settings, ThemePreference, WindowGeometry};

mod actions;
mod body;
mod chrome;
mod commands;
mod failure;
mod opening;
mod tab_strip;
mod tabs;
mod task_pill;
#[cfg(test)]
mod tests;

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
        ShowReferences,
        CommandPalette,
        OpenPreferences,
        /// Preferences, opened on AI.
        OpenAiPreferences,
    ]
);

/// Key bindings of the workspace, registered once at startup.
pub(super) fn key_bindings() -> Vec<gpui_kit::KeyBinding> {
    use gpui_kit::KeyBinding;
    let context = Some("Workspace");
    vec![
        KeyBinding::new(crate::ui::primary!("t"), OpenStartPage, context),
        KeyBinding::new(crate::ui::primary!("o"), OpenRepository, context),
        KeyBinding::new(crate::ui::primary!("n"), CloneRepository, context),
        KeyBinding::new(crate::ui::primary!("shift-n"), InitRepository, context),
        KeyBinding::new(crate::ui::primary!("w"), CloseTab, context),
        KeyBinding::new(crate::ui::primary!("shift-t"), ReopenClosedTab, context),
        KeyBinding::new("ctrl-tab", NextTab, context),
        KeyBinding::new("ctrl-shift-tab", PreviousTab, context),
        KeyBinding::new(crate::ui::primary!("1"), ShowLocalChanges, context),
        KeyBinding::new(crate::ui::primary!("2"), ShowHistory, context),
        KeyBinding::new(crate::ui::primary!("3"), ShowReferences, context),
        KeyBinding::new(crate::ui::primary!("p"), CommandPalette, context),
        KeyBinding::new(crate::ui::primary!("k"), CommandPalette, context),
        KeyBinding::new(crate::ui::primary!(","), OpenPreferences, context),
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
    /// Its entry in the title bar's task list, which ends with the state.
    task: super::tasks::TaskHandle,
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
    /// The first start's welcome, shown in place of the tabs until it is answered.
    welcome: Option<Entity<WelcomeView>>,
    /// Each tab's group when the strip was last arranged, by tab key; a tab whose group
    /// changed since joined it and goes to the group's end (see `arrange_groups`).
    known_groups: std::collections::HashMap<u64, Option<String>>,
    active: usize,
    /// What to show in a tab (by key) that is still opening; see `handoff`.
    pending_show: Option<(u64, crate::handoff::Show)>,
    closed: Vec<String>,
    /// The tab (by key) whose failure shows its technical details.
    failure_details: Option<u64>,
    next_key: u64,
    /// The scroll position of the tab strip, which scrolls sideways once the tabs no longer
    /// fit at their narrowest.
    tab_scroll: ScrollHandle,
    /// The key of the tab last scrolled into view, so a newly active tab is revealed once.
    revealed_tab: Option<u64>,
    /// Whether the strip keeps the active tab in view while tabs change width. Expanding or
    /// collapsing a group ends it, so the strip stays where the click was; the next tab
    /// that becomes active starts it again.
    follow_active_tab: bool,
    focus_handle: FocusHandle,
    /// The notifications, in the bottom right corner above everything else.
    toasts: Entity<super::toast::Toasts>,
    /// Source folders and the repositories found in them, refreshed whenever Command palette
    /// or the Start page opens.
    found: Vec<(String, Vec<String>)>,
    pub(super) updates: Updates,
    menu_bar: Entity<AppMenuBar>,
    pub(super) git: super::git_setup::GitSetup,
    /// Whether the title bar's list of running tasks is open.
    tasks_open: bool,
    /// Redraws once a task that just started has run long enough to show.
    _tasks_reveal: Task<()>,
    _update_checks: Task<()>,
    _auto_fetch: Task<()>,
    _status_clock: Task<()>,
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

        // The status bar's "last fetch 3 minutes ago" ages while nothing else happens.
        let status_clock = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_secs(30))
                    .await;
                if this.update(cx, |_, cx| cx.notify()).is_err() {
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
            welcome: None,
            known_groups: Default::default(),
            active: 0,
            pending_show: None,
            closed: Vec::new(),
            failure_details: None,
            next_key: 0,
            tab_scroll: ScrollHandle::new(),
            revealed_tab: None,
            follow_active_tab: true,
            focus_handle,
            toasts: cx.new(|cx| super::toast::Toasts::new(window, cx)),
            found: Vec::new(),
            updates: Updates::default(),
            git: Default::default(),
            tasks_open: false,
            _tasks_reveal: Task::ready(()),
            _update_checks: Task::ready(()),
            _auto_fetch: auto_fetch,
            _status_clock: status_clock,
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
                cx.observe_global::<super::tasks::Tasks>(|this, cx| this.tasks_changed(cx)),
                cx.observe_global::<super::ai::AiState>(|this, cx| {
                    this.settings.ai = super::ai::settings(cx);
                    this.save(cx);
                }),
                cx.observe_global::<super::pane_sizes::Sizes>(|this, cx| {
                    this.settings.pane_sizes = super::pane_sizes::sizes(cx);
                    this.save(cx);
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
        // Only someone who has never opened a repository here is welcomed.
        if !this.settings.welcomed {
            if this.settings.recent.is_empty() && this.settings.open_tabs.is_empty() {
                this.show_welcome(window, cx);
            } else {
                this.settings.welcomed = true;
            }
        }
        let restored = std::mem::take(&mut this.settings.open_tabs);
        // Read before opening, since every tab that opens saves the settings again.
        let (active, start_page_active) =
            (this.settings.active_tab, this.settings.start_page_active);
        for path in restored {
            this.open(path, false, cx);
        }
        this.active = active.min(this.tabs.len().saturating_sub(1));
        this.arrange_groups(cx);
        // A Start page that was active comes back where it was, active again, instead of
        // handing its turn to the tab after it.
        if start_page_active {
            this.open_start_page(window, cx);
            let start = this.tabs.len() - 1;
            let order: Vec<usize> = (0..start)
                .take(active)
                .chain([start])
                .chain((0..start).skip(active))
                .collect();
            this.apply_order(&order);
        }
        this.save(cx);
        this._update_checks = this.start_update_checks(window, cx);
        this
    }

    fn show_welcome(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let router = Arc::clone(&self.router);
        let welcome = cx.new(|cx| WelcomeView::new(router, window, cx));
        cx.subscribe_in(
            &welcome,
            window,
            |this, _, event: &WelcomeEvent, window, cx| match event {
                WelcomeEvent::Done(choice) => {
                    this.end_welcome(cx);
                    // The page behind whatever the choice opens: the Start page, which
                    // offers the same three ways in while it has nothing to list.
                    if this.tabs.is_empty() {
                        this.open_start_page(window, cx);
                    }
                    match choice {
                        Choice::Open => this.pick_repository(window, cx),
                        Choice::Clone => this.ask_to_clone(window, cx),
                        Choice::Wsl => {
                            this.ask_for_repository(r"\\wsl.localhost\".to_owned(), window, cx);
                        }
                        Choice::Skip => {}
                    }
                }
            },
        )
        .detach();
        self.welcome = Some(welcome);
    }

    /// Takes the welcome away for good.
    fn end_welcome(&mut self, cx: &mut Context<Self>) {
        if self.welcome.take().is_some() || !self.settings.welcomed {
            self.settings.welcomed = true;
            self.save(cx);
            cx.notify();
        }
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

    fn active_repo(&self) -> Option<&Entity<RepoView>> {
        match &self.tabs.get(self.active)?.state {
            TabState::Open(view) => Some(view),
            _ => None,
        }
    }

    /// The handle of the repository in the active tab, if one is open there.
    pub(in crate::ui) fn active_repo_handle(
        &self,
        cx: &gpui_kit::App,
    ) -> Option<super::repo::RepoHandle> {
        self.active_repo().map(|view| view.read(cx).handle())
    }

    /// Writes the settings with the current tabs. Failures are logged, not shown: losing
    /// the tab list is not worth interrupting the user.
    fn save(&mut self, cx: &mut Context<Self>) {
        self.publish_open_repos(cx);
        self.record_tabs();
        if let Some(path) = &self.settings_path
            && let Err(err) = self.settings.save(path)
        {
            tracing::warn!("cannot save settings to {}: {err}", path.display());
        }
    }

    /// Brings the tabs in the settings up to date.
    fn record_tabs(&mut self) {
        // Start page tabs are not saved; the active tab is counted among the others.
        let saved = |tab: &&Tab| !tab.path.is_empty();
        self.settings.open_tabs = self
            .tabs
            .iter()
            .filter(saved)
            .map(|tab| tab.path.clone())
            .collect();
        self.settings.active_tab = self.tabs.iter().take(self.active).filter(saved).count();
        self.settings.start_page_active = self
            .tabs
            .get(self.active)
            .is_some_and(|tab| matches!(tab.state, TabState::Start(_)));
    }

    fn set_zoom(&mut self, zoom: f32, cx: &mut Context<Self>) {
        self.settings.zoom = zoom;
        theme::set_zoom(zoom, cx);
        self.save(cx);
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
}

impl Render for Workspace {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (background, foreground) = (theme.background, theme.foreground);
        let root = v_flex()
            .key_context("Workspace")
            .track_focus(&self.focus_handle)
            .relative()
            .size_full()
            .bg(background)
            .text_color(foreground)
            // A development build's window is marked along its top edge, so it is not
            // mistaken for the installed Tenon.
            .when(!crate::update::RELEASE_BUILD, |this| this.child(DevStripe));
        let root = root.child(chrome::title_bar_guard());
        let floor = self
            .active_repo()
            .map_or(gpui_kit::Pixels::ZERO, |repo| repo.read(cx).toast_floor(cx));
        self.toasts
            .update(cx, |toasts, cx| toasts.set_floor(floor, cx));
        // Above the dialogs, which gpui-kit defers at 10 and up.
        let root = root.child(gpui_kit::deferred(self.toasts.clone()).with_priority(100));
        // Folders dropped onto the window open as repositories.
        let root = root.on_drop(cx.listener(|this, dropped: &ExternalPaths, _, cx| {
            for path in dropped.paths().iter().filter(|path| path.is_dir()) {
                this.open(path.display().to_string(), true, cx);
            }
        }));
        if let Some(welcome) = self.welcome.clone() {
            return actions::bind(root, cx)
                .child(self.render_title_bar(cx))
                .child(div().flex_1().min_h_0().child(welcome))
                .child(self.render_status_bar(cx));
        }
        actions::bind(root, cx)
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
