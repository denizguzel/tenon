//! The Start page: a tab of its own listing recently opened
//! repositories and those found in the source folders, with an overview and statistics
//! of the selected one. Everything it shows comes through the repository's backend, so a
//! WSL repository is read by its agent.

use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::TestSupportExt as _;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _, StyledExt as _,
    button::{Button, ButtonVariants as _},
    chart::{AreaChart, PieChart},
    h_flex,
    menu::{ContextMenuExt as _, PopupMenu, PopupMenuItem},
    scroll::ScrollableElement as _,
    spinner::Spinner,
    tab::{Tab, TabBar},
    tooltip::Tooltip,
    v_flex,
};
use gpui_kit::{
    AnyElement, App, AppContext as _, ClickEvent, Context, ElementId, EventEmitter, FocusHandle,
    Hsla, InteractiveElement as _, IntoElement, KeyBinding, ParentElement as _, Render, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, Task, Window, actions, div,
    prelude::FluentBuilder as _, px,
};
use tenon_backend::Router;
use tenon_model::{CommitSummary, Error, RefSummary, RepoOverview, RepoStatistics, Signature};

use super::icons::Ph;
use super::repo_view::{linux_path, repo_title};
use crate::commits::{self, Age};
use crate::i18n::fl;
use crate::settings::LabelColor;
use crate::text;

actions!(
    start,
    [
        OpenSelected,
        RenameSelected,
        ForgetSelected,
        SelectPrevious,
        SelectNext,
    ]
);

const KEY_CONTEXT: &str = "Start";

pub(super) fn key_bindings() -> Vec<KeyBinding> {
    let context = Some(KEY_CONTEXT);
    vec![
        KeyBinding::new("enter", OpenSelected, context),
        KeyBinding::new("f2", RenameSelected, context),
        KeyBinding::new("delete", ForgetSelected, context),
        KeyBinding::new("up", SelectPrevious, context),
        KeyBinding::new("down", SelectNext, context),
    ]
}

/// The color of a repository's or a group's label.
pub(super) fn label_color(color: LabelColor, cx: &App) -> Hsla {
    let theme = cx.theme();
    match color {
        LabelColor::Red => theme.red,
        LabelColor::Orange => gpui_kit::hsla(25. / 360., 0.9, 0.55, 1.),
        LabelColor::Yellow => theme.yellow,
        LabelColor::Green => theme.green,
        LabelColor::Blue => theme.blue,
        LabelColor::Purple => theme.magenta,
    }
}

pub(super) fn color_name(color: LabelColor) -> String {
    match color {
        LabelColor::Red => fl!("label-red"),
        LabelColor::Orange => fl!("label-orange"),
        LabelColor::Yellow => fl!("label-yellow"),
        LabelColor::Green => fl!("label-green"),
        LabelColor::Blue => fl!("label-blue"),
        LabelColor::Purple => fl!("label-purple"),
    }
}

/// The name the Start page shows for `path`: the one given to it, or its folder's.
fn shown_name(path: &str, cx: &App) -> String {
    super::repo_label(path, cx)
        .name
        .unwrap_or_else(|| repo_title(path))
}

/// What the Start page asks the workspace to do.
pub(super) enum StartEvent {
    /// Open the repository in place of the Start page's tab.
    Open(String),
    /// Show the system folder dialog ("Open…").
    PickFolder,
    /// Ask what to clone.
    Clone,
    /// Ask where to create a repository.
    Init,
    /// Drop the path from the recent list.
    Forget(String),
    /// Look through the source folders again.
    Rescan,
}

/// The date range of the Statistics tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Range {
    All,
    Year,
    HalfYear,
    Month,
}

impl Range {
    const ALL: [Range; 4] = [Range::All, Range::Year, Range::HalfYear, Range::Month];

    fn label(self) -> String {
        match self {
            Range::All => fl!("start-range-all"),
            Range::Year => fl!("start-range-year"),
            Range::HalfYear => fl!("start-range-half-year"),
            Range::Month => fl!("start-range-month"),
        }
    }

    /// The first second the range covers, `None` for all of history.
    fn since(self, now: i64) -> Option<i64> {
        let days = match self {
            Range::All => return None,
            Range::Year => 365,
            Range::HalfYear => 182,
            Range::Month => 30,
        };
        Some(now - days * 86_400)
    }
}

enum Load<T> {
    Loading,
    Ready(T),
    Failed(Error),
}

/// A repository being dragged onto a group.
struct DraggedRepo {
    path: String,
    name: SharedString,
}

/// The dragged repository's ghost: its name on a translucent accent pill.
struct RepoGhost {
    name: SharedString,
}

impl Render for RepoGhost {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        div()
            .px_3()
            .py_1()
            .rounded(theme.radius)
            .bg(theme.primary.opacity(0.55))
            .text_sm()
            .text_color(theme.primary_foreground.opacity(0.9))
            .child(self.name.clone())
    }
}

pub(super) struct StartView {
    router: Arc<Router>,
    recent: Vec<String>,
    /// Source folders and the repositories found directly in them.
    folders: Vec<(String, Vec<String>)>,
    selected: Option<String>,
    /// The recent repositories whose folder is gone, found in the background.
    missing: std::collections::HashSet<String>,
    overview: Option<Load<RepoOverview>>,
    /// The statistics shown, with the path and range they are for.
    statistics: Option<(String, Range, Load<RepoStatistics>)>,
    tab: usize,
    range: Range,
    /// The source folders are being looked through.
    scanning: bool,
    focus: FocusHandle,
    _overview_task: Task<()>,
    _statistics_task: Task<()>,
    _missing_task: Task<()>,
    _labels: gpui_kit::Subscription,
}

impl EventEmitter<StartEvent> for StartView {}

impl StartView {
    pub(super) fn new(
        router: Arc<Router>,
        recent: Vec<String>,
        folders: Vec<(String, Vec<String>)>,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut this = Self {
            router,
            recent: Vec::new(),
            folders: Vec::new(),
            selected: None,
            missing: Default::default(),
            overview: None,
            statistics: None,
            tab: 0,
            range: Range::All,
            scanning: false,
            focus: cx.focus_handle(),
            _overview_task: Task::ready(()),
            _statistics_task: Task::ready(()),
            _missing_task: Task::ready(()),
            _labels: cx.observe_global::<super::RepoLabels>(|_, cx| cx.notify()),
        };
        this.set_lists(recent, folders, cx);
        this
    }

    /// Replaces the lists on the left; selects the first repository if none is selected.
    pub(super) fn set_lists(
        &mut self,
        recent: Vec<String>,
        folders: Vec<(String, Vec<String>)>,
        cx: &mut Context<Self>,
    ) {
        self.recent = recent;
        self.folders = folders;
        // The recent list remembers folders that were since moved or deleted; they are
        // shown as such. Looked up off the UI thread: a WSL path can be slow to answer.
        let paths = self.recent.clone();
        self._missing_task = cx.spawn(async move |this, cx| {
            let missing = cx
                .background_spawn(async move {
                    paths
                        .into_iter()
                        .filter(|path| std::fs::metadata(path).is_err())
                        .collect::<std::collections::HashSet<_>>()
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.missing != missing {
                    this.missing = missing;
                    cx.notify();
                }
            });
        });
        let first = self
            .recent
            .first()
            .or_else(|| self.folders.iter().find_map(|(_, repos)| repos.first()))
            .cloned();
        let listed = |path: &String| {
            self.recent.contains(path) || self.folders.iter().any(|(_, repos)| repos.contains(path))
        };
        match &self.selected {
            Some(selected) if listed(selected) => {}
            _ => match first {
                Some(first) => self.select(first, cx),
                None => {
                    self.selected = None;
                    self.overview = None;
                    self.statistics = None;
                }
            },
        }
        cx.notify();
    }

    pub(super) fn set_scanning(&mut self, scanning: bool, cx: &mut Context<Self>) {
        self.scanning = scanning;
        cx.notify();
    }

    fn select(&mut self, path: String, cx: &mut Context<Self>) {
        if self.selected.as_ref() == Some(&path) {
            return;
        }
        self.selected = Some(path.clone());
        self.overview = Some(Load::Loading);
        let router = Arc::clone(&self.router);
        self._overview_task = cx.spawn(async move |this, cx| {
            let task_path = path.clone();
            let loaded = cx
                .background_spawn(async move {
                    let resolved = router.resolve(&task_path)?;
                    resolved.backend.overview(resolved.path)
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.selected.as_ref() == Some(&path) {
                    this.overview = Some(match loaded {
                        Ok(overview) => Load::Ready(overview),
                        Err(error) => Load::Failed(error),
                    });
                    cx.notify();
                }
            });
        });
        if self.tab == 1 {
            self.load_statistics(cx);
        }
        cx.notify();
    }

    /// Loads the statistics of the selected repository for the current range, unless
    /// they are already shown.
    fn load_statistics(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self.selected.clone() else {
            return;
        };
        if let Some((shown, range, _)) = &self.statistics
            && *shown == path
            && *range == self.range
        {
            return;
        }
        let range = self.range;
        self.statistics = Some((path.clone(), range, Load::Loading));
        let router = Arc::clone(&self.router);
        let since = range.since(now());
        self._statistics_task = cx.spawn(async move |this, cx| {
            let task_path = path.clone();
            let loaded = cx
                .background_spawn(async move {
                    let resolved = router.resolve(&task_path)?;
                    resolved.backend.statistics(resolved.path, since, None)
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if let Some((shown, shown_range, load)) = &mut this.statistics
                    && *shown == path
                    && *shown_range == range
                {
                    *load = match loaded {
                        Ok(statistics) => Load::Ready(statistics),
                        Err(error) => Load::Failed(error),
                    };
                    cx.notify();
                }
            });
        });
    }

    /// Selects `path` and shows its statistics (Repository > Repository statistics).
    pub(super) fn show_statistics(&mut self, path: String, cx: &mut Context<Self>) {
        self.select(path, cx);
        self.set_tab(1, cx);
    }

    fn set_tab(&mut self, tab: usize, cx: &mut Context<Self>) {
        self.tab = tab;
        if tab == 1 {
            self.load_statistics(cx);
        }
        cx.notify();
    }

    fn set_range(&mut self, range: Range, cx: &mut Context<Self>) {
        self.range = range;
        self.load_statistics(cx);
        cx.notify();
    }

    fn render_list(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let scanning = self.scanning;
        // A section header; a repository dropped on a group's header (or on Recent's, with
        // `Some(None)`) moves to that group (or out of its own).
        let header = |label: String, drop_group: Option<Option<String>>| {
            div()
                .px_3()
                .pt_3()
                .pb_1()
                .text_xs()
                .font_semibold()
                .text_color(theme.muted_foreground)
                .child(label)
                .when_some(drop_group, |this, group| {
                    this.drag_over::<DraggedRepo>(|style, _, _, cx| {
                        style.bg(cx.theme().drop_target)
                    })
                    .on_drop(move |drag: &DraggedRepo, _, cx| {
                        let group = group.clone();
                        super::update_repo_label(&drag.path, cx, |label| label.group = group);
                    })
                })
        };
        let mut list = v_flex()
            .id("start-list")
            .key_context(KEY_CONTEXT)
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &SelectPrevious, _, cx| this.move_selection(-1, cx)))
            .on_action(cx.listener(|this, _: &SelectNext, _, cx| this.move_selection(1, cx)))
            .on_action(cx.listener(|this, _: &OpenSelected, _, cx| {
                if let Some(path) = this.selected.clone() {
                    cx.emit(StartEvent::Open(path));
                }
            }))
            .on_action(cx.listener(|this, _: &RenameSelected, window, cx| {
                if let Some(path) = this.selected.clone() {
                    rename(path, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &ForgetSelected, _, cx| {
                if let Some(path) = this.selected.clone()
                    && this.recent.contains(&path)
                {
                    cx.emit(StartEvent::Forget(path));
                }
            }))
            .flex_none()
            .w(px(280.))
            .h_full()
            .border_r_1()
            .border_color(theme.border)
            .bg(theme.sidebar)
            .child(
                h_flex()
                    .px_3()
                    .h_10()
                    .justify_between()
                    .border_b_1()
                    .border_color(theme.border)
                    .child(
                        h_flex()
                            .gap_2()
                            .child(div().text_sm().font_semibold().child(fl!("start-title")))
                            .when(scanning, |this| this.child(Spinner::new().xsmall())),
                    )
                    .child(
                        Button::new("start-pick")
                            .ghost()
                            .xsmall()
                            .icon(Ph::FolderOpen)
                            .accessibility_label(crate::i18n::fl_os!(
                                "start-open-folder",
                                "start-open-folder-macos"
                            ))
                            .tooltip(crate::i18n::fl_os!(
                                "start-open-folder",
                                "start-open-folder-macos"
                            ))
                            .on_click(cx.listener(|_, _: &ClickEvent, _, cx| {
                                cx.emit(StartEvent::PickFolder)
                            })),
                    ),
            );
        let mut body = v_flex().pb_2();
        if self.recent.is_empty() && self.folders.iter().all(|(_, repos)| repos.is_empty()) {
            body = body.child(
                div()
                    .p_3()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child(fl!("start-no-repositories")),
            );
        }
        // Groups first, by name, then the recent repositories not in one.
        for (group_ix, (group, paths)) in self.groups(cx).into_iter().enumerate() {
            body = body.child(header(group.clone(), Some(Some(group.clone()))));
            for (ix, path) in paths.iter().enumerate() {
                let recent = self.recent.contains(path);
                let id = ("start-group", group_ix * 10_000 + ix);
                let drop_group = Some(Some(group.clone()));
                body = body.child(self.repo_row(id, path, 0, recent, drop_group, cx));
            }
        }
        let ungrouped = self.ungrouped_recent(cx);
        if !ungrouped.is_empty() {
            body = body.child(header(fl!("start-recent"), Some(None)));
            for (ix, path) in ungrouped.iter().enumerate() {
                let id = ("start-recent", ix);
                body = body.child(self.repo_row(id, path, 0, true, Some(None), cx));
            }
        }
        if self.folders.iter().any(|(_, repos)| !repos.is_empty()) {
            body = body.child(header(fl!("start-repositories"), None));
            for (folder_ix, (folder, repos)) in self.folders.iter().enumerate() {
                if repos.is_empty() {
                    continue;
                }
                body = body.child(
                    h_flex()
                        .h_6()
                        .px_3()
                        .gap_1p5()
                        .text_sm()
                        .text_color(theme.muted_foreground)
                        .child(Icon::new(Ph::FolderOpen).size_4().flex_none())
                        .child(div().min_w_0().truncate().child(repo_title(folder)))
                        // "Development" on Windows and "development" in WSL look
                        // alike; the logo tells them apart.
                        .child(div().flex_1())
                        .child(Icon::new(place_icon(folder)).size_3p5().flex_none()),
                );
                for (ix, row) in crate::repo_scan::tree(folder, repos)
                    .into_iter()
                    .enumerate()
                {
                    match row {
                        crate::repo_scan::Row::Folder { name, depth } => {
                            body = body.child(
                                h_flex()
                                    .h_6()
                                    .pl(px(12. + 18. * (depth + 1) as f32))
                                    .gap_1p5()
                                    .text_sm()
                                    .text_color(theme.muted_foreground)
                                    .child(Icon::new(Ph::Folder).size_4().flex_none())
                                    .child(div().min_w_0().truncate().child(name)),
                            );
                        }
                        crate::repo_scan::Row::Repo { path, depth } => {
                            let id = ("start-found", folder_ix * 10_000 + ix);
                            body = body.child(self.repo_row(id, &path, depth + 1, false, None, cx));
                        }
                    }
                }
            }
        }
        list = list.child(div().flex_1().min_h_0().overflow_y_scrollbar().child(body));
        list
    }

    /// The groups with their repositories (recent ones and those in the source folders),
    /// sorted by name.
    fn groups(&self, cx: &App) -> Vec<(String, Vec<String>)> {
        let mut groups: std::collections::BTreeMap<String, Vec<String>> = Default::default();
        let found = self.folders.iter().flat_map(|(_, repos)| repos.iter());
        for path in self.recent.iter().chain(found) {
            if let Some(group) = super::repo_label(path, cx).group {
                let paths = groups.entry(group).or_default();
                if !paths.contains(path) {
                    paths.push(path.clone());
                }
            }
        }
        groups.into_iter().collect()
    }

    fn ungrouped_recent(&self, cx: &App) -> Vec<String> {
        self.recent
            .iter()
            .filter(|path| super::repo_label(path, cx).group.is_none())
            .cloned()
            .collect()
    }

    /// Every repository in the order the list shows them, for the arrow keys.
    fn listed(&self, cx: &App) -> Vec<String> {
        let mut paths: Vec<String> = self
            .groups(cx)
            .into_iter()
            .flat_map(|(_, paths)| paths)
            .collect();
        paths.extend(self.ungrouped_recent(cx));
        for (folder, repos) in &self.folders {
            for row in crate::repo_scan::tree(folder, repos) {
                if let crate::repo_scan::Row::Repo { path, .. } = row {
                    paths.push(path);
                }
            }
        }
        paths
    }

    fn move_selection(&mut self, step: isize, cx: &mut Context<Self>) {
        let listed = self.listed(cx);
        if listed.is_empty() {
            return;
        }
        let current = self
            .selected
            .as_ref()
            .and_then(|selected| listed.iter().position(|path| path == selected));
        let next = match current {
            Some(ix) => ix.saturating_add_signed(step).min(listed.len() - 1),
            None => 0,
        };
        self.select(listed[next].clone(), cx);
    }

    /// A repository's row; it can be dragged onto a group. `drop_group` makes it a drop
    /// target too: a repository dropped on it joins that group (`Some(None)`: none).
    fn repo_row(
        &self,
        id: (&'static str, usize),
        path: &str,
        depth: usize,
        recent: bool,
        drop_group: Option<Option<String>>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let dragged = DraggedRepo {
            path: path.to_owned(),
            name: shown_name(path, cx).into(),
        };
        let theme = cx.theme().clone();
        let selected = self.selected.as_deref() == Some(path);
        let missing = self.missing.contains(path);
        let entity = cx.entity();
        let (select_path, open_path) = (path.to_owned(), path.to_owned());
        let menu_path = path.to_owned();
        h_flex()
            .id(ElementId::NamedInteger(id.0.into(), id.1 as u64))
            .test_support()
            .role(Role::ListItem)
            .aria_label(shown_name(path, cx))
            .aria_selected(selected)
            .h_7()
            .pl(px(12. + 18. * depth as f32))
            .pr_3()
            .gap_1p5()
            .text_sm()
            .when(selected, |this| this.bg(theme.list_active))
            .when(!selected, |this| {
                this.hover(|this| this.bg(theme.list_hover))
            })
            .child(if missing {
                Icon::new(Ph::Warning)
                    .size_4()
                    .flex_none()
                    .text_color(theme.warning)
            } else {
                Icon::new(place_icon(path))
                    .size_4()
                    .flex_none()
                    .text_color(theme.muted_foreground)
            })
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .when(missing, |name| name.text_color(theme.muted_foreground))
                    .child(shown_name(path, cx)),
            )
            .children(super::repo_label(path, cx).color.map(|color| {
                div()
                    .flex_none()
                    .size_2()
                    .rounded_full()
                    .bg(label_color(color, cx))
            }))
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                this.focus.focus(window, cx);
                if event.click_count() >= 2 {
                    cx.emit(StartEvent::Open(open_path.clone()));
                } else {
                    this.select(select_path.clone(), cx);
                }
            }))
            .on_drag(dragged, |drag, _, _, cx| {
                cx.new(|_| RepoGhost {
                    name: drag.name.clone(),
                })
            })
            .when_some(drop_group, |this, group| {
                this.drag_over::<DraggedRepo>(|style, _, _, cx| style.bg(cx.theme().drop_target))
                    .on_drop(move |drag: &DraggedRepo, _, cx| {
                        let group = group.clone();
                        super::update_repo_label(&drag.path, cx, |label| label.group = group);
                    })
            })
            .context_menu(move |menu, window, cx| {
                repo_menu(menu, &entity, &menu_path, recent, window, cx)
            })
    }

    fn render_details(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let Some(path) = self.selected.clone() else {
            return v_flex()
                .flex_1()
                .size_full()
                .items_center()
                .justify_center()
                .text_sm()
                .text_color(theme.muted_foreground)
                .child(fl!("start-select"))
                .into_any_element();
        };
        let (open_path, explorer_path, terminal_path) = (path.clone(), path.clone(), path.clone());
        // The repository's glyph on a tinted tile, its name with the actions right beside
        // it, and where it lives below.
        let head = h_flex()
            .gap_3()
            .child(
                div()
                    .flex_none()
                    .size_10()
                    .rounded(theme.radius_lg)
                    .bg(theme.primary.opacity(0.15))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        Icon::new(Ph::BookBookmark)
                            .size_5()
                            .text_color(theme.primary),
                    ),
            )
            .child(
                v_flex()
                    .min_w_0()
                    .child(
                        h_flex()
                            .gap_3()
                            .child(div().text_lg().font_semibold().child(repo_title(&path)))
                            .child(
                                Button::new("start-open")
                                    .primary()
                                    .label(fl!("start-open"))
                                    .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                                        cx.emit(StartEvent::Open(open_path.clone()))
                                    })),
                            )
                            .child(
                                Button::new("start-explorer")
                                    .ghost()
                                    .small()
                                    .icon(Ph::FolderOpen)
                                    .accessibility_label(crate::i18n::fl_os!(
                                        "menu-open-explorer",
                                        "menu-open-explorer-macos",
                                        "menu-open-explorer-linux"
                                    ))
                                    .tooltip(crate::i18n::fl_os!(
                                        "menu-open-explorer",
                                        "menu-open-explorer-macos",
                                        "menu-open-explorer-linux"
                                    ))
                                    .on_click(move |_, window, cx| {
                                        super::launch(
                                            &mut crate::os::open_path(&explorer_path),
                                            window,
                                            cx,
                                        );
                                    }),
                            )
                            .child(
                                Button::new("start-terminal")
                                    .ghost()
                                    .small()
                                    .icon(Ph::TerminalWindow)
                                    .accessibility_label(fl!("menu-open-console"))
                                    .tooltip(fl!("menu-open-console"))
                                    .on_click(move |_, window, cx| {
                                        super::repo_view::open_terminal_at(
                                            &terminal_path,
                                            window,
                                            cx,
                                        );
                                    }),
                            ),
                    )
                    .child(
                        h_flex()
                            .gap_1()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(Icon::new(place_icon(&path)).size_3().flex_none())
                            .child(div().truncate().child(shown_path(&path))),
                    ),
            );

        let body: AnyElement = match &self.overview {
            None | Some(Load::Loading) => h_flex()
                .p_4()
                .justify_center()
                .child(Spinner::new())
                .into_any_element(),
            Some(Load::Failed(error)) => failure(error, cx),
            Some(Load::Ready(overview)) => {
                let overview = overview.clone();
                let tabs = TabBar::new("start-tabs")
                    .segmented()
                    .small()
                    .selected_index(self.tab)
                    .on_click(cx.listener(|this, ix: &usize, _, cx| this.set_tab(*ix, cx)))
                    .child(Tab::new().label(fl!("start-tab-summary")))
                    .child(Tab::new().label(fl!("start-tab-statistics")));
                let page = if self.tab == 0 {
                    summary(&overview, cx)
                } else {
                    self.render_statistics(cx)
                };
                v_flex()
                    .gap_4()
                    .child(stat_strip(&overview, cx))
                    .child(remotes(&overview, cx))
                    .child(v_flex().gap_3().child(h_flex().child(tabs)).child(page))
                    .into_any_element()
            }
        };

        div()
            .id("start-details")
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_y_scrollbar()
            .child(
                v_flex()
                    .w_full()
                    .max_w(px(1100.))
                    .mx_auto()
                    .p_6()
                    .gap_4()
                    .child(head)
                    .child(body),
            )
            .into_any_element()
    }

    fn render_statistics(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let current = self.range;
        let mut ranges = h_flex().gap_1();
        for (ix, range) in Range::ALL.into_iter().enumerate() {
            ranges = ranges.child(
                Button::new(("start-range", ix))
                    .xsmall()
                    .when(range == current, |this| this.primary())
                    .when(range != current, |this| this.ghost())
                    .label(range.label())
                    .on_click(
                        cx.listener(move |this, _: &ClickEvent, _, cx| this.set_range(range, cx)),
                    ),
            );
        }
        let content: AnyElement = match self.statistics.as_ref().map(|(_, _, load)| load) {
            None | Some(Load::Loading) => h_flex()
                .p_4()
                .justify_center()
                .child(Spinner::new())
                .into_any_element(),
            Some(Load::Failed(error)) => failure(error, cx),
            Some(Load::Ready(statistics)) if statistics.authors.is_empty() => div()
                .text_sm()
                .text_color(theme.muted_foreground)
                .child(fl!("start-no-commits"))
                .into_any_element(),
            Some(Load::Ready(statistics)) => statistics_page(statistics, cx),
        };
        v_flex()
            .gap_3()
            .child(ranges)
            .child(content)
            .into_any_element()
    }
}

impl StartView {
    /// What the page shows while there is no repository to list: three ways to get one,
    /// with drawings at the lower corners.
    fn render_empty(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let cards = [
            (
                "start-empty-clone",
                StartEvent::Clone,
                Ph::DownloadSimple,
                fl!("start-empty-clone"),
                fl!("start-empty-clone-hint"),
            ),
            (
                "start-empty-create",
                StartEvent::Init,
                Ph::Plus,
                fl!("start-empty-create"),
                fl!("start-empty-create-hint"),
            ),
            (
                "start-empty-add",
                StartEvent::PickFolder,
                Ph::FolderOpen,
                fl!("start-empty-add"),
                fl!("start-empty-add-hint"),
            ),
        ]
        .map(|(id, event, icon, title, hint)| {
            let event = Rc::new(event);
            v_flex()
                .id(id)
                .test_support()
                .role(Role::Button)
                .aria_label(title.clone())
                .cursor_pointer()
                .w(gpui_kit::rems(15.))
                .gap_4()
                .p_5()
                .rounded(theme.radius_lg)
                .border_1()
                .border_color(theme.border)
                .bg(theme.background)
                .hover(|this| this.border_color(theme.primary))
                .child(super::welcome::tile(icon, &theme))
                .child(
                    v_flex()
                        .gap_1()
                        .child(div().text_lg().font_semibold().child(title))
                        .child(
                            div()
                                .text_sm()
                                .text_color(theme.muted_foreground)
                                .child(hint),
                        ),
                )
                .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                    cx.emit(match *event {
                        StartEvent::Clone => StartEvent::Clone,
                        StartEvent::Init => StartEvent::Init,
                        _ => StartEvent::PickFolder,
                    });
                }))
        });
        let art = |cx: &App| {
            div()
                .absolute()
                .bottom(px(-90.))
                .opacity(0.45)
                .child(super::welcome::graph_art(px(400.), cx))
        };
        div()
            .relative()
            .size_full()
            .overflow_hidden()
            .child(art(cx).left(px(-70.)))
            .child(art(cx).right(px(-70.)))
            .child(
                v_flex()
                    .relative()
                    .size_full()
                    .items_center()
                    .justify_center()
                    .gap_10()
                    .pb_20()
                    .child(
                        v_flex()
                            .items_center()
                            .gap_3()
                            .child(
                                div()
                                    .text_3xl()
                                    .font_semibold()
                                    .child(fl!("start-empty-title")),
                            )
                            .child(
                                div()
                                    .text_color(theme.muted_foreground)
                                    .child(fl!("start-empty-lead")),
                            ),
                    )
                    .child(h_flex().gap_4().items_stretch().children(cards))
                    .child(
                        h_flex()
                            .gap_2()
                            .text_sm()
                            .text_color(theme.muted_foreground)
                            .child(Icon::new(Ph::FolderDashed).small())
                            .child(fl!("start-empty-drop")),
                    ),
            )
            .into_any_element()
    }
}

impl Render for StartView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.scanning && self.listed(cx).is_empty() {
            return self.render_empty(cx);
        }
        h_flex()
            .size_full()
            .child(self.render_list(cx))
            .child(self.render_details(cx))
            .into_any_element()
    }
}

fn repo_menu(
    menu: PopupMenu,
    start: &gpui_kit::Entity<StartView>,
    path: &str,
    recent: bool,
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    let item = |label: String, event: fn(String) -> StartEvent| {
        let (start, path) = (start.clone(), path.to_owned());
        PopupMenuItem::new(label).on_click(move |_, _, cx| {
            start.update(cx, |_, cx| cx.emit(event(path.clone())));
        })
    };
    let copy = |label: String, text: String| {
        PopupMenuItem::new(label).on_click(move |_, window, cx| {
            super::copy_to_clipboard(text.clone(), window, cx);
        })
    };
    let label = super::repo_label(path, cx);
    // The shortcuts apply to the selected repository, which a right click selects.
    start.update(cx, |start, cx| start.select(path.to_owned(), cx));
    let menu = menu.action_context(start.read(cx).focus.clone());
    let explorer_path = path.to_owned();
    let rename_path = path.to_owned();
    let mut menu = menu
        .item(item(fl!("start-open"), StartEvent::Open).action(Box::new(OpenSelected)))
        .item(
            PopupMenuItem::new(crate::i18n::fl_os!(
                "menu-open-explorer",
                "menu-open-explorer-macos",
                "menu-open-explorer-linux"
            ))
            .on_click(move |_, window, cx| {
                super::launch(&mut crate::os::open_path(&explorer_path), window, cx);
            }),
        )
        .separator()
        .item(
            PopupMenuItem::new(fl!("start-menu-rename"))
                .action(Box::new(RenameSelected))
                .on_click(move |_, window, cx| rename(rename_path.clone(), window, cx)),
        );
    if label.name.is_some() {
        let path = path.to_owned();
        menu = menu.item(PopupMenuItem::new(fl!("start-menu-folder-name")).on_click(
            move |_, _, cx| {
                super::update_repo_label(&path, cx, |label| label.name = None);
            },
        ));
    }
    menu = repo_color_menu(menu, path, label.color, window, cx);
    let groups: Vec<String> = start
        .read(cx)
        .groups(cx)
        .into_iter()
        .map(|(group, _)| group)
        .collect();
    menu = repo_group_menu(menu, path, label.group, groups, window, cx);
    menu = menu
        .separator()
        .item(copy(fl!("tab-menu-copy-path"), path.to_owned()));
    if let Some(linux) = linux_path(path) {
        menu = menu.item(copy(fl!("tab-menu-copy-linux-path"), linux));
    }
    menu = menu.separator();
    if recent {
        menu = menu.item(
            item(fl!("start-menu-forget"), StartEvent::Forget).action(Box::new(ForgetSelected)),
        );
    }
    menu.item(item(fl!("start-menu-rescan"), |_| StartEvent::Rescan))
}

/// Applies a color picked in [`color_menu`] (`None`: no color).
pub(super) type SetColor = Rc<dyn Fn(Option<LabelColor>, &mut App)>;

/// A "Color" submenu: the label colors and "No color", `current` checked; `set` applies
/// the choice.
pub(super) fn color_menu(
    menu: PopupMenu,
    current: Option<LabelColor>,
    set: SetColor,
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    menu.submenu(
        fl!("start-menu-color"),
        window,
        cx,
        move |mut menu, _, _| {
            for color in LabelColor::ALL {
                let set = set.clone();
                menu = menu.item(
                    PopupMenuItem::element(move |_, cx| {
                        h_flex()
                            .gap_2()
                            .child(div().size_2p5().rounded_full().bg(label_color(color, cx)))
                            .child(color_name(color))
                    })
                    .checked(current == Some(color))
                    .on_click(move |_, _, cx| set(Some(color), cx)),
                );
            }
            let set = set.clone();
            menu.separator().item(
                PopupMenuItem::new(fl!("start-menu-no-color"))
                    .checked(current.is_none())
                    .on_click(move |_, _, cx| set(None, cx)),
            )
        },
    )
}

/// The "Color" submenu of the repository `path`.
pub(super) fn repo_color_menu(
    menu: PopupMenu,
    path: &str,
    current: Option<LabelColor>,
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    let path = path.to_owned();
    color_menu(
        menu,
        current,
        Rc::new(move |color, cx| super::update_repo_label(&path, cx, |label| label.color = color)),
        window,
        cx,
    )
}

/// The "Move to group" submenu of the repository `path`: the `groups`, a new group, or none.
pub(super) fn repo_group_menu(
    menu: PopupMenu,
    path: &str,
    current: Option<String>,
    groups: Vec<String>,
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    let group_path = path.to_owned();
    menu.submenu(
        fl!("start-menu-group"),
        window,
        cx,
        move |mut menu, _, _| {
            for group in &groups {
                let (path, group) = (group_path.clone(), group.clone());
                menu = menu.item(
                    PopupMenuItem::new(group.clone())
                        .checked(current.as_ref() == Some(&group))
                        .on_click(move |_, _, cx| {
                            let group = group.clone();
                            super::update_repo_label(&path, cx, |label| label.group = Some(group));
                        }),
                );
            }
            if !groups.is_empty() {
                menu = menu.separator();
            }
            let path = group_path.clone();
            menu = menu.item(PopupMenuItem::new(fl!("start-menu-new-group")).on_click(
                move |_, window, cx| {
                    let path = path.clone();
                    super::dialogs::prompt(
                        window,
                        cx,
                        fl!("start-new-group-title"),
                        Some(fl!("start-new-group-description")),
                        String::new(),
                        fl!("start-new-group-ok"),
                        move |group, _, cx| {
                            super::update_repo_label(&path, cx, |label| label.group = Some(group));
                        },
                    );
                },
            ));
            let path = group_path.clone();
            menu.item(
                PopupMenuItem::new(fl!("start-menu-no-group"))
                    .checked(current.is_none())
                    .on_click(move |_, _, cx| {
                        super::update_repo_label(&path, cx, |label| label.group = None);
                    }),
            )
        },
    )
}

/// Asks for the name the Start page shows for `path`.
fn rename(path: String, window: &mut Window, cx: &mut App) {
    let current = shown_name(&path, cx);
    super::dialogs::prompt(
        window,
        cx,
        fl!("start-rename-title"),
        Some(fl!("start-rename-description")),
        current,
        fl!("start-rename-ok"),
        move |name, _, cx| {
            let folder = repo_title(&path);
            super::update_repo_label(&path, cx, |label| {
                label.name = (name != folder).then_some(name);
            });
        },
    );
}

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs() as i64)
}

/// A tooltip with the exact time of `signature` in its own zone, for a relative date.
fn exact_date(
    signature: &Signature,
) -> impl Fn(&mut Window, &mut App) -> gpui_kit::AnyView + use<> {
    let text: SharedString = format!(
        "{} {}",
        commits::format_date(signature),
        commits::format_offset(signature)
    )
    .into();
    move |window, cx| Tooltip::new(text.clone()).build(window, cx)
}

/// "3 days ago".
pub(super) fn age_text(time: i64) -> String {
    match commits::age(time, now()) {
        Age::JustNow => fl!("age-just-now"),
        Age::Minutes(count) => fl!("age-minutes", count = count),
        Age::Hours(count) => fl!("age-hours", count = count),
        Age::Days(count) => fl!("age-days", count = count),
        Age::Months(count) => fl!("age-months", count = count),
        Age::Years(count) => fl!("age-years", count = count),
    }
}

fn failure(error: &Error, cx: &App) -> AnyElement {
    let theme = cx.theme();
    h_flex()
        .gap_2()
        .text_sm()
        .text_color(theme.danger)
        .child(Icon::new(Ph::Warning).size_4())
        .child(text::error(error))
        .into_any_element()
}

/// The environment a path lives in, as its logo.
fn place_icon(path: &str) -> Ph {
    match tenon_backend::locate(path) {
        tenon_backend::Location::Wsl { .. } => Ph::FaLinux,
        tenon_backend::Location::Local(_) => super::icons::LOCAL_LOGO,
    }
}

/// A path as its own environment writes it: the Linux path for WSL.
fn shown_path(path: &str) -> String {
    match tenon_backend::locate(path) {
        tenon_backend::Location::Wsl { distro, path } => format!("{distro}: {path}"),
        tenon_backend::Location::Local(path) => path,
    }
}

/// The repository at a glance, in a row of tiles: the branch with how far it is from its
/// upstream, uncommitted files, commits, and the first and last commit.
fn stat_strip(overview: &RepoOverview, cx: &App) -> impl IntoElement + use<> {
    let theme = cx.theme().clone();
    let tile = |label: String, value: AnyElement| {
        v_flex()
            .flex_1()
            .min_w_0()
            .px_4()
            .py_3()
            .gap_0p5()
            .child(
                div()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(label),
            )
            .child(div().min_w_0().text_base().font_medium().child(value))
    };
    let number = |n: u64| div().child(n.to_string()).into_any_element();
    let date = |id: &'static str, signature: Option<&Signature>| match signature {
        Some(signature) => div()
            .id(id)
            .truncate()
            .child(age_text(signature.time))
            .tooltip(exact_date(signature))
            .into_any_element(),
        None => div()
            .text_color(theme.muted_foreground)
            .child(fl!("start-none"))
            .into_any_element(),
    };
    let branch_name = match &overview.head {
        Some(tenon_model::Head::Branch(name) | tenon_model::Head::Unborn(name)) => name.clone(),
        Some(tenon_model::Head::Detached(id)) => {
            fl!("head-detached-short", commit = id.get(..8).unwrap_or(id))
        }
        None => fl!("start-none"),
    };
    let (ahead, behind) = overview.upstream.as_ref().map_or((0, 0), |upstream| {
        (upstream.ahead.unwrap_or(0), upstream.behind.unwrap_or(0))
    });
    let branch = h_flex()
        .gap_1p5()
        .min_w_0()
        .child(div().min_w_0().truncate().child(branch_name))
        .when(ahead > 0, |this| {
            this.child(super::repo_view::sync_chip(
                Ph::ArrowUp,
                ahead,
                theme.success,
                &theme,
            ))
        })
        .when(behind > 0, |this| {
            this.child(super::repo_view::sync_chip(
                Ph::ArrowDown,
                behind,
                theme.warning,
                &theme,
            ))
        })
        .into_any_element();
    let divider = || div().flex_none().w_px().my_3().bg(theme.border);
    h_flex()
        .items_stretch()
        .rounded(theme.radius_lg)
        .border_1()
        .border_color(theme.border)
        .child(tile(fl!("start-branch"), branch))
        .child(divider())
        .child(tile(
            fl!("start-uncommitted"),
            number(u64::from(overview.uncommitted)),
        ))
        .child(divider())
        .child(tile(fl!("start-commits"), number(overview.commits)))
        .child(divider())
        .child(tile(
            fl!("start-first-commit"),
            date("start-first-commit", overview.first_commit.as_ref()),
        ))
        .child(divider())
        .child(tile(
            fl!("start-last-commit"),
            date("start-last-commit", overview.last_commit.as_ref()),
        ))
}

/// The remotes, one per line, with a link to the hosting service's page.
fn remotes(overview: &RepoOverview, cx: &App) -> impl IntoElement + use<> {
    let theme = cx.theme().clone();
    let services = super::host_services(cx).to_vec();
    h_flex()
        .items_start()
        .gap_4()
        .text_sm()
        .child(
            div()
                .flex_none()
                .min_h_6()
                .flex()
                .items_center()
                .text_color(theme.muted_foreground)
                .child(fl!("start-remotes")),
        )
        .child(if overview.remotes.is_empty() {
            div()
                .min_h_6()
                .flex()
                .items_center()
                .text_color(theme.muted_foreground)
                .child(fl!("start-none"))
                .into_any_element()
        } else {
            v_flex()
                .flex_1()
                .min_w_0()
                .children(overview.remotes.iter().enumerate().map(|(ix, remote)| {
                    let url = remote.fetch_url.clone().unwrap_or_default();
                    let web = crate::hosting::repo_url(&url, &services);
                    h_flex()
                        .min_h_6()
                        .gap_2()
                        .min_w_0()
                        .child(div().flex_none().font_medium().child(remote.name.clone()))
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .text_color(theme.muted_foreground)
                                .child(url),
                        )
                        .when_some(web, |this, web| {
                            this.child(
                                Button::new(("start-remote-web", ix))
                                    .ghost()
                                    .xsmall()
                                    .icon(Ph::ArrowSquareOut)
                                    .accessibility_label(fl!("tab-menu-open-web"))
                                    .tooltip(fl!("tab-menu-open-web"))
                                    .on_click(move |_, _, cx| cx.open_url(&web)),
                            )
                        })
                }))
                .into_any_element()
        })
}

/// The Summary tab: cards for the branches, the tags and the latest commits.
fn summary(overview: &RepoOverview, cx: &App) -> AnyElement {
    const SHOWN: usize = 5;
    let refs = |refs: &[RefSummary]| -> Vec<(Option<String>, CommitSummary)> {
        refs.iter()
            .take(SHOWN)
            .map(|summary| (Some(summary.name.clone()), summary.commit.clone()))
            .collect()
    };
    let commits = overview
        .recent
        .iter()
        .map(|commit| (None, commit.clone()))
        .collect();
    h_flex()
        .items_start()
        .gap_3()
        .child(card(
            "start-branches",
            fl!("start-branches"),
            overview.branches.len(),
            Ph::GitBranch,
            refs(&overview.branches),
            cx,
        ))
        // No card for what the repository does not have; the others take its room.
        .when(!overview.tags.is_empty(), |cards| {
            cards.child(card(
                "start-tags",
                fl!("start-tags"),
                overview.tags.len(),
                Ph::Tag,
                refs(&overview.tags),
                cx,
            ))
        })
        .child(card(
            "start-recent-commits",
            fl!("start-recent-commits"),
            overview.recent.len(),
            Ph::GitCommit,
            commits,
            cx,
        ))
        .into_any_element()
}

/// A card of refs (or commits, without a name): the name, then the commit's subject,
/// author and age.
fn card(
    id: &'static str,
    title: String,
    total: usize,
    icon: Ph,
    rows: Vec<(Option<String>, CommitSummary)>,
    cx: &App,
) -> impl IntoElement + use<> {
    let theme = cx.theme().clone();
    let mut list = v_flex().gap_2().p_3();
    if rows.is_empty() {
        list = list.child(
            div()
                .text_sm()
                .text_color(theme.muted_foreground)
                .child(fl!("start-none")),
        );
    }
    for (ix, (name, commit)) in rows.into_iter().enumerate() {
        list = list.child(
            v_flex()
                .min_w_0()
                .gap_0p5()
                .text_sm()
                .when_some(name, |this, name| {
                    this.child(
                        h_flex()
                            .gap_1p5()
                            .min_w_0()
                            .child(
                                Icon::new(icon)
                                    .size_3p5()
                                    .flex_none()
                                    .text_color(theme.muted_foreground),
                            )
                            .child(div().min_w_0().truncate().font_medium().child(name)),
                    )
                })
                .child(div().min_w_0().truncate().child(commit.summary.clone()))
                .child(
                    div()
                        .id((id, ix))
                        .min_w_0()
                        .truncate()
                        .text_xs()
                        .tooltip(exact_date(&commit.author))
                        .text_color(theme.muted_foreground)
                        .child(fl!(
                            "start-commit-by",
                            author = commit.author.name.clone(),
                            age = age_text(commit.author.time)
                        )),
                ),
        );
    }
    v_flex()
        .flex_1()
        .min_w_0()
        .rounded(theme.radius_lg)
        .border_1()
        .border_color(theme.border)
        .child(
            h_flex()
                .px_3()
                .h_9()
                .gap_2()
                .justify_between()
                .border_b_1()
                .border_color(theme.border)
                .child(div().text_sm().font_semibold().child(title))
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(total.to_string()),
                ),
        )
        .child(list)
}

/// How many authors get a line and a slice of their own; the rest are "Others".
const TOP_AUTHORS: usize = 5;

fn statistics_page(statistics: &RepoStatistics, cx: &App) -> AnyElement {
    let theme = cx.theme().clone();
    let palette = [
        theme.chart_1,
        theme.chart_2,
        theme.chart_3,
        theme.chart_4,
        theme.chart_5,
    ];
    let top = statistics.authors.len().min(TOP_AUTHORS);

    // One row per month from the first to the last, with a column per top author.
    let last = statistics
        .monthly
        .iter()
        .map(|m| m.month)
        .max()
        .unwrap_or(0);
    // At least two months, so a single month still draws a line.
    let first = statistics
        .monthly
        .iter()
        .map(|m| m.month)
        .min()
        .unwrap_or(0)
        .min(last - 1);
    let mut rows: Vec<(String, Vec<f64>)> = (first..=last)
        .map(|month| (commits::month_label(month), vec![0.; top]))
        .collect();
    for monthly in &statistics.monthly {
        let author = monthly.author as usize;
        if author < top {
            let row = &mut rows[(monthly.month - first) as usize];
            row.1[author] += f64::from(monthly.commits);
        }
    }
    let months = rows.len();
    let mut chart = AreaChart::new(rows)
        .x(|row: &(String, Vec<f64>)| row.0.clone())
        .tick_margin((months / 8).max(1))
        .linear();
    for (ix, author) in statistics.authors.iter().take(top).enumerate() {
        let color = palette[ix % palette.len()];
        chart = chart
            .y(move |row: &(String, Vec<f64>)| row.1[ix])
            .stroke(color)
            .fill(color.opacity(0.08))
            .name(author.name.clone());
    }

    let total: u32 = statistics.authors.iter().map(|a| a.commits).sum();
    let mut slices: Vec<(SharedString, f32, Hsla)> = statistics
        .authors
        .iter()
        .take(top)
        .enumerate()
        .map(|(ix, author)| {
            (
                author.name.clone().into(),
                author.commits as f32,
                palette[ix % palette.len()],
            )
        })
        .collect();
    let others: u32 = statistics.authors.iter().skip(top).map(|a| a.commits).sum();
    if others > 0 {
        slices.push((
            fl!("start-others").into(),
            others as f32,
            theme.muted_foreground,
        ));
    }
    let legend =
        v_flex()
            .gap_1()
            .text_sm()
            .children(slices.iter().map(|(name, commits, color)| {
                let share = if total == 0 {
                    0.
                } else {
                    commits / total as f32 * 100.
                };
                h_flex()
                    .gap_2()
                    .child(div().flex_none().size_2p5().rounded_full().bg(*color))
                    .child(div().min_w_0().truncate().child(name.clone()))
                    .child(
                        div()
                            .text_color(theme.muted_foreground)
                            .child(format!("{share:.0}%")),
                    )
            }));
    let pie = PieChart::new(slices.clone())
        .value(|slice: &(SharedString, f32, Hsla)| slice.1)
        .color(|slice: &(SharedString, f32, Hsla)| slice.2)
        .tooltip_name(|slice: &(SharedString, f32, Hsla)| slice.0.clone())
        .inner_radius_ratio(0.55)
        .pad_angle(0.02);

    let contributors =
        v_flex().children(statistics.authors.iter().enumerate().map(|(ix, author)| {
            h_flex()
                .h_7()
                .px_3()
                .gap_3()
                .text_sm()
                .when(ix > 0, |this| this.border_t_1().border_color(theme.border))
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .child(div().truncate().child(author.name.clone())),
                )
                .child(
                    div()
                        .flex_none()
                        .text_color(theme.muted_foreground)
                        .child(fl!("start-author-commits", count = author.commits)),
                )
        }));

    let section = |title: String| div().text_sm().font_semibold().pb_1().child(title);
    let boxed = || {
        v_flex()
            .rounded(theme.radius_lg)
            .border_1()
            .border_color(theme.border)
    };
    v_flex()
        .gap_4()
        .child(
            v_flex()
                .child(section(fl!("start-commits-per-month")))
                .child(boxed().p_3().child(div().h(px(240.)).child(chart))),
        )
        .child(
            h_flex()
                .items_start()
                .gap_4()
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .child(section(fl!("start-all-contributors")))
                        .child(boxed().py_1().child(contributors)),
                )
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .child(section(fl!("start-top-contributors")))
                        .child(
                            boxed().p_3().child(
                                h_flex()
                                    .gap_4()
                                    .child(div().flex_none().size(px(180.)).child(pie))
                                    .child(legend),
                            ),
                        ),
                ),
        )
        .into_any_element()
}
