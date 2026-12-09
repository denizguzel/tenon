//! The window's content: repository tabs in the title bar, the active repository, and the
//! status bar. Owns the settings and saves them when tabs or preferences change.

use std::path::PathBuf;
use std::sync::Arc;

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _, StyledExt as _, TitleBar,
    button::{Button, ButtonVariants as _},
    h_flex,
    menu::{DropdownMenu as _, PopupMenuItem},
    spinner::Spinner,
    v_flex,
};
use gpui_kit::{
    AnyElement, AppContext as _, ClickEvent, Context, ElementId, Entity, FocusHandle,
    InteractiveElement as _, IntoElement, MouseButton, ParentElement as _, Render, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, Task, Window, actions, div,
    prelude::FluentBuilder as _,
};
use tenon_backend::Router;
use tenon_model::Error;

use super::dialogs;
use super::repo_view::{Mode, OpenedRepo, RepoView, repo_title};
use super::theme;
use crate::i18n::fl;
use crate::settings::{Settings, ThemePreference};
use crate::text;

actions!(
    tenon,
    [
        OpenRepository,
        CloseTab,
        ReopenClosedTab,
        NextTab,
        PreviousTab,
        ShowLocalChanges,
        ShowHistory,
    ]
);

/// Key bindings of the workspace, registered once at startup.
pub(super) fn key_bindings() -> Vec<gpui_kit::KeyBinding> {
    use gpui_kit::KeyBinding;
    let context = Some("Workspace");
    vec![
        KeyBinding::new("ctrl-t", OpenRepository, context),
        KeyBinding::new("ctrl-o", OpenRepository, context),
        KeyBinding::new("ctrl-w", CloseTab, context),
        KeyBinding::new("ctrl-shift-t", ReopenClosedTab, context),
        KeyBinding::new("ctrl-tab", NextTab, context),
        KeyBinding::new("ctrl-shift-tab", PreviousTab, context),
        KeyBinding::new("ctrl-1", ShowLocalChanges, context),
        KeyBinding::new("ctrl-2", ShowHistory, context),
    ]
}

enum TabState {
    Opening,
    Failed(Error),
    Open(Entity<RepoView>),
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

        let mut this = Self {
            router,
            settings_path,
            tabs: Vec::new(),
            active: 0,
            closed: Vec::new(),
            next_key: 0,
            focus_handle,
            _subscriptions: vec![appearance],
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
        this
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
                let Some(tab) = this.tabs.iter_mut().find(|tab| tab.key == key) else {
                    if let Ok(stale) = opened {
                        stale.close_in_background();
                    }
                    return;
                };
                tab.state = match opened {
                    Ok(opened) => {
                        let view = cx.new(|cx| RepoView::new(opened, window, cx));
                        cx.observe(&view, |_, _, cx| cx.notify()).detach();
                        TabState::Open(view)
                    }
                    Err(error) => TabState::Failed(error),
                };
                cx.notify();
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
            let loading = matches!(tab.state, TabState::Opening);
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
                Button::new("welcome-open")
                    .small()
                    .label(fl!("open-dialog-title"))
                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.ask_for_repository(window, cx)
                    })),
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
            .on_action(cx.listener(|this, _: &OpenRepository, window, cx| {
                this.ask_for_repository(window, cx)
            }))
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
                    .child(h_flex().px_1().child(self.render_theme_menu(cx))),
            )
            .child(div().flex_1().min_h_0().child(self.render_body(cx)))
            .child(self.render_status_bar(cx))
    }
}
