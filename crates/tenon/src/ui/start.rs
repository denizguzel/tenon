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
    input::{Input, InputEvent, InputState},
    menu::{ContextMenuExt as _, DropdownMenu as _, PopupMenu, PopupMenuItem},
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

mod row_state;

use row_state::{Chip, RowState};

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
        ShowDetails,
        CloseDetails,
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
        KeyBinding::new("right", ShowDetails, context),
        KeyBinding::new("left", CloseDetails, context),
        KeyBinding::new("escape", CloseDetails, context),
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

/// The repositories open in tabs, for the "In a tab" chip. The workspace keeps it current
/// with [`set_open_repos`].
#[derive(Clone, Default)]
struct OpenRepos(Vec<String>);

impl gpui_kit::Global for OpenRepos {}

/// Tells the Start page which repositories are open in tabs (paths as the tabs hold them).
pub(super) fn set_open_repos(paths: Vec<String>, cx: &mut App) {
    if cx
        .try_global::<OpenRepos>()
        .is_none_or(|open| open.0 != paths)
    {
        cx.set_global(OpenRepos(paths));
    }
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

/// Which repositories the list shows, picked on the left.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Section {
    All,
    Group(String),
    /// A source folder, by its path.
    Folder(String),
}

/// The order of the repositories in a block.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Sort {
    /// As the recent list has them; source folders as found.
    Recent,
    Name,
}

impl Sort {
    fn label(self) -> String {
        match self {
            Sort::Recent => fl!("start-sort-recent"),
            Sort::Name => fl!("start-sort-name"),
        }
    }
}

/// A block of the list: a header that folds it, and its rows.
struct Block {
    /// What remembers whether the block is folded.
    key: String,
    title: String,
    /// A repository dropped on the header joins this group (`Some(None)`: none).
    drop_group: Option<Option<String>>,
    /// The source folder the block lists, for its environment's logo.
    folder: Option<String>,
    lines: Vec<Line>,
}

enum Line {
    Repo {
        path: String,
        depth: usize,
        recent: bool,
    },
    /// A folder between a source folder and the repositories in it.
    Folder { name: String, depth: usize },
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
    /// What the rows show, by path: kept for the session and replaced as each
    /// repository is read again whenever the lists are set.
    states: std::collections::HashMap<String, RowState>,
    /// The statistics shown, with the path and range they are for.
    statistics: Option<(String, Range, Load<RepoStatistics>)>,
    tab: usize,
    range: Range,
    section: Section,
    sort: Sort,
    filter: gpui_kit::Entity<InputState>,
    /// The blocks folded by their header, by [`Block::key`].
    collapsed: std::collections::HashSet<String>,
    /// The selected repository's overview and statistics are shown in place of the list.
    details: bool,
    /// The source folders are being looked through.
    scanning: bool,
    focus: FocusHandle,
    _overview_task: Task<()>,
    _statistics_task: Task<()>,
    _missing_task: Task<()>,
    _states_task: Task<()>,
    _labels: gpui_kit::Subscription,
    _open_repos: gpui_kit::Subscription,
    _filter_changed: gpui_kit::Subscription,
}

impl EventEmitter<StartEvent> for StartView {}

impl StartView {
    pub(super) fn new(
        router: Arc<Router>,
        recent: Vec<String>,
        folders: Vec<(String, Vec<String>)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let filter =
            cx.new(|cx| InputState::new(window, cx).placeholder(fl!("start-filter-placeholder")));
        let filter_changed = cx.subscribe(&filter, |_, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        });
        let mut this = Self {
            router,
            recent: Vec::new(),
            folders: Vec::new(),
            selected: None,
            missing: Default::default(),
            overview: None,
            states: Default::default(),
            statistics: None,
            tab: 0,
            range: Range::All,
            section: Section::All,
            sort: Sort::Recent,
            filter,
            collapsed: Default::default(),
            details: false,
            scanning: false,
            focus: cx.focus_handle(),
            _overview_task: Task::ready(()),
            _statistics_task: Task::ready(()),
            _missing_task: Task::ready(()),
            _states_task: Task::ready(()),
            _labels: cx.observe_global::<super::RepoLabels>(|_, cx| cx.notify()),
            _open_repos: cx.observe_global::<OpenRepos>(|_, cx| cx.notify()),
            _filter_changed: filter_changed,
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
        self.refresh_states(cx);
        let first = self
            .recent
            .first()
            .or_else(|| self.folders.iter().find_map(|(_, repos)| repos.first()))
            .cloned();
        let listed = |path: &String| {
            self.recent.contains(path)
                || self.folders.iter().any(|(_, repos)| repos.contains(path))
                || self
                    .states
                    .values()
                    .any(|state| state.linked.iter().any(|linked| &linked.path == path))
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

    /// Reads the state of the recent and grouped repositories in the background, one after
    /// the other (a WSL repository goes through its agent), and shows each as it arrives.
    /// Repositories only found in source folders are left out: there can be hundreds.
    fn refresh_states(&mut self, cx: &mut Context<Self>) {
        let mut paths = self.recent.clone();
        for (_, grouped) in self.groups(cx) {
            for path in grouped {
                if !paths.contains(&path) {
                    paths.push(path);
                }
            }
        }
        let router = Arc::clone(&self.router);
        self._states_task = cx.spawn(async move |this, cx| {
            for path in paths {
                let (router, task_path) = (Arc::clone(&router), path.clone());
                let state = cx
                    .background_spawn(async move {
                        let resolved = router.resolve(&task_path).ok()?;
                        let overview = resolved.backend.overview(resolved.path).ok()?;
                        Some(RowState::from_overview(
                            &overview,
                            resolved.distro.as_deref(),
                        ))
                    })
                    .await;
                let updated = this.update(cx, |this, cx| {
                    let changed = match state {
                        Some(state) if this.states.get(&path) != Some(&state) => {
                            this.states.insert(path, state);
                            true
                        }
                        Some(_) => false,
                        None => this.states.remove(&path).is_some(),
                    };
                    if changed {
                        cx.notify();
                    }
                });
                if updated.is_err() {
                    return;
                }
            }
        });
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
        self.show_details(path, cx);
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

    /// The left column: which repositories the list shows, and ways to get a new one.
    fn render_nav(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let item = |id: ElementId, icon: Ph, label: String, count: Option<usize>, active: bool| {
            h_flex()
                .id(id)
                .test_support()
                .role(Role::Button)
                .aria_label(label.clone())
                .h_8()
                .px_2()
                .gap_2()
                .rounded(theme.radius)
                .text_sm()
                .cursor_pointer()
                .when(active, |this| this.bg(theme.list_active).font_medium())
                .when(!active, |this| this.hover(|this| this.bg(theme.list_hover)))
                .child(
                    Icon::new(icon)
                        .size_4()
                        .flex_none()
                        .text_color(theme.muted_foreground),
                )
                .child(div().flex_1().min_w_0().truncate().child(label))
                .children(count.map(|count| {
                    div()
                        .flex_none()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(count.to_string())
                }))
        };
        let heading = |text: String| {
            div()
                .px_2()
                .pt_4()
                .pb_1()
                .text_xs()
                .font_medium()
                .text_color(theme.muted_foreground)
                .child(text)
        };
        let section = self.section.clone();
        let mut nav = v_flex().w_full().px_2().py_2().child(
            item(
                "start-nav-all".into(),
                Ph::SquaresFour,
                fl!("start-nav-all"),
                Some(self.all_paths().len()),
                section == Section::All,
            )
            .on_click(
                cx.listener(|this, _: &ClickEvent, _, cx| this.set_section(Section::All, cx)),
            ),
        );
        let groups = self.groups(cx);
        if !groups.is_empty() {
            nav = nav.child(heading(fl!("start-nav-groups")));
            for (ix, (group, paths)) in groups.into_iter().enumerate() {
                let active = section == Section::Group(group.clone());
                let (picked, dropped) = (group.clone(), group.clone());
                nav = nav.child(
                    item(
                        ElementId::NamedInteger("start-nav-group".into(), ix as u64),
                        Ph::FolderNotch,
                        group,
                        Some(paths.len()),
                        active,
                    )
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.set_section(Section::Group(picked.clone()), cx)
                    }))
                    .drag_over::<DraggedRepo>(|style, _, _, cx| style.bg(cx.theme().drop_target))
                    .on_drop(move |drag: &DraggedRepo, _, cx| {
                        let group = Some(dropped.clone());
                        super::update_repo_label(&drag.path, cx, |label| label.group = group);
                    }),
                );
            }
        }
        if self.folders.iter().any(|(_, repos)| !repos.is_empty()) {
            nav = nav.child(heading(fl!("start-nav-folders")));
            for (ix, (folder, repos)) in self.folders.iter().enumerate() {
                if repos.is_empty() {
                    continue;
                }
                let active = section == Section::Folder(folder.clone());
                let picked = folder.clone();
                nav = nav.child(
                    item(
                        ElementId::NamedInteger("start-nav-folder".into(), ix as u64),
                        place_icon(folder),
                        repo_title(folder),
                        Some(repos.len()),
                        active,
                    )
                    .tooltip({
                        let text: SharedString = shown_path(folder).into();
                        move |window, cx| Tooltip::new(text.clone()).build(window, cx)
                    })
                    .on_click(cx.listener(
                        move |this, _: &ClickEvent, _, cx| {
                            this.set_section(Section::Folder(picked.clone()), cx)
                        },
                    )),
                );
            }
        }
        nav = nav
            .child(heading(fl!("start-nav-new")))
            .child(
                item(
                    "start-nav-clone".into(),
                    Ph::DownloadSimple,
                    fl!("start-nav-clone"),
                    None,
                    false,
                )
                .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(StartEvent::Clone))),
            )
            .child(
                item(
                    "start-nav-open".into(),
                    Ph::FolderOpen,
                    fl!("start-nav-open"),
                    None,
                    false,
                )
                .tooltip(|window, cx| {
                    Tooltip::new(crate::i18n::fl_os!(
                        "start-open-folder",
                        "start-open-folder-macos"
                    ))
                    .build(window, cx)
                })
                .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(StartEvent::PickFolder))),
            )
            .child(
                item(
                    "start-nav-init".into(),
                    Ph::Plus,
                    fl!("start-nav-init"),
                    None,
                    false,
                )
                .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(StartEvent::Init))),
            );
        div()
            .id("start-nav")
            .flex_none()
            .w(px(232.))
            .h_full()
            .overflow_y_scrollbar()
            .child(nav)
    }

    fn set_section(&mut self, section: Section, cx: &mut Context<Self>) {
        self.section = section;
        self.details = false;
        cx.notify();
    }

    /// Shows the overview and statistics of `path` in place of the list.
    fn show_details(&mut self, path: String, cx: &mut Context<Self>) {
        self.select(path, cx);
        self.details = true;
        cx.notify();
    }

    /// The main card: the list of repositories, or the selected one's details.
    fn render_main(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let details = self.details && self.selected.is_some();
        let content: AnyElement = if details {
            v_flex()
                .flex_1()
                .min_h_0()
                .child(
                    h_flex().h_12().flex_none().px_3().child(
                        Button::new("start-back")
                            .ghost()
                            .small()
                            .icon(Ph::CaretLeft)
                            .label(fl!("start-back"))
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.details = false;
                                cx.notify();
                            })),
                    ),
                )
                .child(self.render_details(cx))
                .into_any_element()
        } else {
            v_flex()
                .flex_1()
                .min_h_0()
                .child(self.render_header(cx))
                .child(self.render_list(cx))
                .into_any_element()
        };
        let footer = self.selected.clone().map(|path| {
            let open_path = path.clone();
            h_flex()
                .h_12()
                .flex_none()
                .px_4()
                .gap_3()
                .border_t_1()
                .border_color(theme.border)
                .child(
                    h_flex()
                        .flex_1()
                        .min_w_0()
                        .gap_1p5()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(Icon::new(place_icon(&path)).size_3p5().flex_none())
                        .child(div().min_w_0().truncate().child(shown_path(&path))),
                )
                .child(
                    Button::new("start-open")
                        .primary()
                        .small()
                        .label(fl!("start-open-named", name = shown_name(&path, cx)))
                        .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                            cx.emit(StartEvent::Open(open_path.clone()))
                        })),
                )
        });
        v_flex()
            .id("start-main")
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
            .on_action(cx.listener(|this, _: &ShowDetails, _, cx| {
                if let Some(path) = this.selected.clone() {
                    this.show_details(path, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &CloseDetails, _, cx| {
                this.details = false;
                cx.notify();
            }))
            .flex_1()
            .min_w_0()
            .h_full()
            .my_2()
            .mr_2()
            .rounded(theme.radius_lg)
            .border_1()
            .border_color(theme.border)
            .bg(theme.background)
            .overflow_hidden()
            .child(content)
            .children(footer)
    }

    /// The bar above the list: what it shows, its order, the filter and Rescan.
    fn render_header(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let title = match &self.section {
            Section::All => fl!("start-nav-all"),
            Section::Group(group) => group.clone(),
            Section::Folder(folder) => repo_title(folder),
        };
        let entity = cx.entity();
        let current = self.sort;
        let sort = Button::new("start-sort")
            .outline()
            .xsmall()
            .dropdown_caret(true)
            .label(current.label())
            .dropdown_menu(move |menu, _, _| {
                [Sort::Recent, Sort::Name]
                    .into_iter()
                    .fold(menu, |menu, sort| {
                        let entity = entity.clone();
                        menu.item(
                            PopupMenuItem::new(sort.label())
                                .checked(sort == current)
                                .on_click(move |_, _, cx| {
                                    entity.update(cx, |this, cx| {
                                        this.sort = sort;
                                        cx.notify();
                                    });
                                }),
                        )
                    })
            });
        let theme = cx.theme().clone();
        h_flex()
            .h_12()
            .flex_none()
            .px_4()
            .gap_2()
            .child(div().text_sm().font_semibold().child(title))
            .child(sort)
            .when(self.scanning, |this| this.child(Spinner::new().xsmall()))
            .child(div().flex_1())
            .child(
                div().w(px(240.)).child(
                    Input::new(&self.filter).small().cleanable(true).prefix(
                        Icon::new(Ph::MagnifyingGlass)
                            .size_3p5()
                            .text_color(theme.muted_foreground),
                    ),
                ),
            )
            .child(
                Button::new("start-rescan")
                    .outline()
                    .small()
                    .label(fl!("start-rescan"))
                    .tooltip(fl!("start-menu-rescan"))
                    .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(StartEvent::Rescan))),
            )
    }

    fn render_list(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        // Every repository with a row of its own; a linked worktree among them is not
        // listed again under its repository.
        let rows: std::collections::HashSet<String> = self.all_paths().into_iter().collect();
        let blocks = self.blocks(cx);
        let mut body = v_flex().pb_3();
        if blocks.is_empty() {
            body = body.child(
                div()
                    .px_4()
                    .py_6()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child(fl!("start-no-matches")),
            );
        }
        for (block_ix, block) in blocks.into_iter().enumerate() {
            let collapsed = self.collapsed.contains(&block.key);
            let count = block
                .lines
                .iter()
                .filter(|line| matches!(line, Line::Repo { .. }))
                .count();
            let key = block.key.clone();
            body = body.child(
                h_flex()
                    .id(ElementId::NamedInteger(
                        "start-block".into(),
                        block_ix as u64,
                    ))
                    .h_8()
                    .mt_1()
                    .px_4()
                    .gap_1p5()
                    .text_xs()
                    .font_medium()
                    .text_color(theme.muted_foreground)
                    .cursor_pointer()
                    .child(
                        Icon::new(if collapsed {
                            Ph::CaretRight
                        } else {
                            Ph::CaretDown
                        })
                        .size_3(),
                    )
                    .child(block.title.clone())
                    .child(div().child(count.to_string()))
                    .children(
                        block
                            .folder
                            .as_deref()
                            .map(|folder| Icon::new(place_icon(folder)).size_3()),
                    )
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        if !this.collapsed.remove(&key) {
                            this.collapsed.insert(key.clone());
                        }
                        cx.notify();
                    }))
                    .when_some(block.drop_group.clone(), |this, group| {
                        this.drag_over::<DraggedRepo>(|style, _, _, cx| {
                            style.bg(cx.theme().drop_target)
                        })
                        .on_drop(move |drag: &DraggedRepo, _, cx| {
                            let group = group.clone();
                            super::update_repo_label(&drag.path, cx, |label| label.group = group);
                        })
                    }),
            );
            if collapsed {
                continue;
            }
            for (ix, line) in block.lines.into_iter().enumerate() {
                match line {
                    Line::Folder { name, depth } => {
                        body = body.child(
                            h_flex()
                                .h_7()
                                .mx_2()
                                .pl(px(12. + 20. * depth as f32))
                                .gap_1p5()
                                .text_xs()
                                .text_color(theme.muted_foreground)
                                .child(Icon::new(Ph::Folder).size_3p5().flex_none())
                                .child(div().min_w_0().truncate().child(name)),
                        );
                    }
                    Line::Repo {
                        path,
                        depth,
                        recent,
                    } => {
                        let id = ("start-row", block_ix * 10_000 + ix);
                        body = body
                            .child(self.repo_row(
                                id,
                                &path,
                                depth,
                                recent,
                                block.drop_group.clone(),
                                cx,
                            ))
                            .children(self.worktree_rows(id, &path, depth, &rows, cx));
                    }
                }
            }
        }
        div()
            .id("start-list")
            .flex_1()
            .min_h_0()
            .overflow_y_scrollbar()
            .child(body)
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

    /// Every repository the page knows, recent ones first, each once.
    fn all_paths(&self) -> Vec<String> {
        let mut paths = self.recent.clone();
        for (_, repos) in &self.folders {
            for path in repos {
                if !paths.contains(path) {
                    paths.push(path.clone());
                }
            }
        }
        paths
    }

    /// The blocks of the list for the section picked on the left, filtered and sorted:
    /// the groups, then the recent repositories in none, then the source folders.
    fn blocks(&self, cx: &App) -> Vec<Block> {
        let query = self.filter.read(cx).value().trim().to_lowercase();
        // Names only, unless the query looks like a path.
        let in_path = query.contains(['/', '\\']);
        let matches = |path: &str| {
            query.is_empty()
                || shown_name(path, cx).to_lowercase().contains(&query)
                || (in_path && short_path(path).to_lowercase().contains(&query))
        };
        let repo_lines = |mut paths: Vec<String>| -> Vec<Line> {
            if self.sort == Sort::Name {
                paths.sort_by_cached_key(|path| shown_name(path, cx).to_lowercase());
            }
            paths
                .into_iter()
                .filter(|path| matches(path))
                .map(|path| Line::Repo {
                    recent: self.recent.contains(&path),
                    path,
                    depth: 0,
                })
                .collect()
        };
        let mut blocks = Vec::new();
        if !matches!(self.section, Section::Folder(_)) {
            for (group, paths) in self.groups(cx) {
                if matches!(&self.section, Section::Group(picked) if *picked != group) {
                    continue;
                }
                blocks.push(Block {
                    key: format!("group:{group}"),
                    title: group.clone(),
                    drop_group: Some(Some(group)),
                    folder: None,
                    lines: repo_lines(paths),
                });
            }
            if self.section == Section::All {
                blocks.push(Block {
                    key: "recent".into(),
                    title: fl!("start-recent"),
                    drop_group: Some(None),
                    folder: None,
                    lines: repo_lines(self.ungrouped_recent(cx)),
                });
            }
        }
        if !matches!(self.section, Section::Group(_)) {
            for (folder, repos) in &self.folders {
                if matches!(&self.section, Section::Folder(picked) if picked != folder) {
                    continue;
                }
                // The folders between a source folder and its repositories only help
                // while nothing is filtered out.
                let lines = if query.is_empty() && self.sort == Sort::Recent {
                    crate::repo_scan::tree(folder, repos)
                        .into_iter()
                        .map(|row| match row {
                            crate::repo_scan::Row::Folder { name, depth } => {
                                Line::Folder { name, depth }
                            }
                            crate::repo_scan::Row::Repo { path, depth } => Line::Repo {
                                recent: self.recent.contains(&path),
                                path,
                                depth,
                            },
                        })
                        .collect()
                } else {
                    repo_lines(repos.clone())
                };
                blocks.push(Block {
                    key: format!("folder:{folder}"),
                    title: repo_title(folder),
                    drop_group: None,
                    folder: Some(folder.clone()),
                    lines,
                });
            }
        }
        blocks.retain(|block| {
            block
                .lines
                .iter()
                .any(|line| matches!(line, Line::Repo { .. }))
        });
        blocks
    }

    /// Every repository row in the order the list shows them, for the arrow keys.
    fn listed(&self, cx: &App) -> Vec<String> {
        self.blocks(cx)
            .into_iter()
            .filter(|block| !self.collapsed.contains(&block.key))
            .flat_map(|block| block.lines)
            .filter_map(|line| match line {
                Line::Repo { path, .. } => Some(path),
                Line::Folder { .. } => None,
            })
            .collect()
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

    /// A repository's row: its badge, name and path, branch, status chips and a button to
    /// its details. It can be dragged onto a group; `drop_group` makes it a drop target
    /// too: a repository dropped on it joins that group (`Some(None)`: none).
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
        let in_tab = self.in_tab(path, cx);
        let state = self.states.get(path);
        let branch = state.and_then(|state| state.head.as_ref()).map(branch_text);
        let chips = row_state::chips(state, in_tab);
        let entity = cx.entity();
        let (select_path, open_path) = (path.to_owned(), path.to_owned());
        let menu_path = path.to_owned();
        h_flex()
            .id(ElementId::NamedInteger(id.0.into(), id.1 as u64))
            .test_support()
            .role(Role::ListItem)
            .aria_label(shown_name(path, cx))
            .aria_selected(selected)
            .h(px(54.))
            .mx_2()
            .pl(px(10. + 20. * depth as f32))
            .pr_1()
            .gap_3()
            .rounded(theme.radius_lg)
            .when(selected, |this| this.bg(theme.list_active))
            .when(!selected, |this| {
                this.hover(|this| this.bg(theme.list_hover))
            })
            .child(if missing {
                div()
                    .flex_none()
                    .size_9()
                    .rounded_lg()
                    .bg(theme.muted)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        Icon::new(Ph::Warning)
                            .size_4()
                            .text_color(theme.muted_foreground),
                    )
                    .into_any_element()
            } else {
                initials_badge(&repo_title(path), &shown_name(path, cx), cx).into_any_element()
            })
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(
                        h_flex()
                            .gap_1p5()
                            .min_w_0()
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text_sm()
                                    .font_semibold()
                                    .when(missing, |name| name.text_color(theme.muted_foreground))
                                    .child(shown_name(path, cx)),
                            )
                            .children(super::repo_label(path, cx).color.map(|color| {
                                div()
                                    .flex_none()
                                    .size_2()
                                    .rounded_full()
                                    .bg(label_color(color, cx))
                            })),
                    )
                    .child(path_line(path, &theme)),
            )
            .child(branch_cell(branch, &theme))
            .child(chips_cell(chips, &theme))
            .child(self.details_button(id, 0, path, cx))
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

    /// The chevron at a row's end that shows the repository's overview and statistics.
    fn details_button(
        &self,
        id: (&'static str, usize),
        sub: usize,
        path: &str,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let path = path.to_owned();
        Button::new(ElementId::NamedInteger(
            format!("{}-details", id.0).into(),
            (id.1 * 64 + sub) as u64,
        ))
        .ghost()
        .small()
        .icon(Ph::CaretRight)
        .accessibility_label(fl!("start-show-details"))
        .tooltip(fl!("start-show-details"))
        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
            cx.stop_propagation();
            this.show_details(path.clone(), cx);
        }))
    }

    /// Whether the repository is open in a tab.
    fn in_tab(&self, path: &str, cx: &App) -> bool {
        cx.try_global::<OpenRepos>()
            .is_some_and(|open| open.0.iter().any(|open| open == path))
    }

    /// The linked worktrees of the repository at `path`, indented under its row with a
    /// guide; those that have a row of their own (in `rows`) are left out. Clicking
    /// selects, a double click opens.
    fn worktree_rows(
        &self,
        id: (&'static str, usize),
        path: &str,
        depth: usize,
        rows: &std::collections::HashSet<String>,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let Some(state) = self.states.get(path) else {
            return Vec::new();
        };
        let theme = cx.theme().clone();
        let mut elements = Vec::new();
        for (ix, linked) in state
            .linked
            .iter()
            .filter(|linked| !rows.contains(&linked.path))
            .enumerate()
        {
            let selected = self.selected.as_deref() == Some(linked.path.as_str());
            let in_tab = self.in_tab(&linked.path, cx);
            let (select_path, open_path) = (linked.path.clone(), linked.path.clone());
            let name = repo_title(&linked.path);
            let chips = row_state::chips(None, in_tab);
            elements.push(
                h_flex()
                    .id(ElementId::NamedInteger(
                        format!("{}-linked", id.0).into(),
                        (id.1 * 64 + ix) as u64,
                    ))
                    .test_support()
                    .role(Role::ListItem)
                    .aria_label(name.clone())
                    .aria_selected(selected)
                    .h(px(46.))
                    .mx_2()
                    .pl(px(10. + 20. * depth as f32))
                    .pr_1()
                    .gap_3()
                    .rounded(theme.radius_lg)
                    .when(selected, |this| this.bg(theme.list_active))
                    .when(!selected, |this| {
                        this.hover(|this| this.bg(theme.list_hover))
                    })
                    // The guide runs down from the repository's badge.
                    .child(
                        div()
                            .flex_none()
                            .w_9()
                            .h_full()
                            .flex()
                            .justify_center()
                            .child(div().w_px().h_full().bg(theme.border)),
                    )
                    .child(
                        Icon::new(Ph::TreeStructure)
                            .size_4()
                            .flex_none()
                            .text_color(theme.muted_foreground),
                    )
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text_sm()
                                    .font_medium()
                                    .child(name),
                            )
                            .child(path_line(&linked.path, &theme)),
                    )
                    .child(branch_cell(linked.branch.clone(), &theme))
                    .child(chips_cell(chips, &theme))
                    .child(self.details_button(id, ix + 1, &linked.path, cx))
                    .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                        this.focus.focus(window, cx);
                        if event.click_count() >= 2 {
                            cx.emit(StartEvent::Open(open_path.clone()));
                        } else {
                            this.select(select_path.clone(), cx);
                        }
                    }))
                    .into_any_element(),
            );
        }
        elements
    }

    fn render_details(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let Some(path) = self.selected.clone() else {
            return div().into_any_element();
        };
        let (explorer_path, terminal_path) = (path.clone(), path.clone());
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
            .min_h_0()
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
        if !self.scanning && self.all_paths().is_empty() {
            return self.render_empty(cx);
        }
        // A group or folder picked on the left that is gone shows everything again.
        let gone = match &self.section {
            Section::All => false,
            Section::Group(group) => !self.groups(cx).iter().any(|(name, _)| name == group),
            Section::Folder(folder) => !self
                .folders
                .iter()
                .any(|(name, repos)| name == folder && !repos.is_empty()),
        };
        if gone {
            self.section = Section::All;
        }
        h_flex()
            .size_full()
            .bg(cx.theme().sidebar)
            .child(self.render_nav(cx))
            .child(self.render_main(cx))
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

/// The branch a row shows: its name, or the start of the commit it is detached at.
fn branch_text(head: &tenon_model::Head) -> String {
    match head {
        tenon_model::Head::Branch(name) | tenon_model::Head::Unborn(name) => name.clone(),
        tenon_model::Head::Detached(id) => {
            fl!("head-detached-short", commit = id.get(..8).unwrap_or(id))
        }
    }
}

/// A repository's initials on a tile whose color comes from `color_name`, its folder's
/// name, so renaming it on the page leaves the color alone.
fn initials_badge(color_name: &str, name: &str, cx: &App) -> impl IntoElement + use<> {
    let (fill, letters) = badge_colors(color_name, cx);
    div()
        .flex_none()
        .size_9()
        .rounded_lg()
        .flex()
        .items_center()
        .justify_center()
        .bg(fill)
        .text_color(letters)
        .text_sm()
        .font_semibold()
        .child(row_state::initials(name))
}

/// A pinned tab's badge: the repository's initials in its Start page colors, small.
pub(super) fn tab_badge(path: &str, title: &str, cx: &App) -> impl IntoElement + use<> {
    let (fill, letters) = badge_colors(&repo_title(path), cx);
    div()
        .flex_none()
        .size_5()
        .rounded_md()
        .flex()
        .items_center()
        .justify_center()
        .bg(fill)
        .text_color(letters)
        .text_size(px(10.))
        .font_semibold()
        .child(row_state::initials(title))
}

/// The fill and letter colors of a repository's badge, from `color_name`, its folder's
/// name.
fn badge_colors(color_name: &str, cx: &App) -> (Hsla, Hsla) {
    let hues = row_state::HUES;
    let hue = f32::from(hues[row_state::color_index(color_name, hues.len())]) / 360.;
    // A faint tint with letters of the same hue: the color tells repositories apart
    // without a column of bright tiles.
    if cx.theme().is_dark() {
        (
            gpui_kit::hsla(hue, 0.3, 0.55, 0.16),
            gpui_kit::hsla(hue, 0.4, 0.72, 1.),
        )
    } else {
        (
            gpui_kit::hsla(hue, 0.35, 0.5, 0.14),
            gpui_kit::hsla(hue, 0.45, 0.36, 1.),
        )
    }
}

/// The second line of a row: where the repository lives, home written as `~`.
fn path_line(path: &str, theme: &gpui_kit::component::theme::Theme) -> impl IntoElement + use<> {
    div()
        .min_w_0()
        .truncate()
        .text_xs()
        .font_family(theme.mono_font_family.clone())
        .text_color(theme.muted_foreground)
        .child(short_path(path))
}

/// A row's branch column, at the same place on every row.
fn branch_cell(
    branch: Option<String>,
    theme: &gpui_kit::component::theme::Theme,
) -> impl IntoElement + use<> {
    h_flex()
        .flex_none()
        .w(px(200.))
        .gap_1p5()
        .text_sm()
        .text_color(theme.muted_foreground)
        .when_some(branch, |this, branch| {
            this.child(Icon::new(Ph::GitBranch).size_3p5().flex_none())
                .child(div().min_w_0().truncate().child(branch))
        })
}

/// A row's status chips, right-aligned in a column of their own.
fn chips_cell(
    chips: Vec<Chip>,
    theme: &gpui_kit::component::theme::Theme,
) -> impl IntoElement + use<> {
    h_flex()
        .flex_none()
        .w(px(190.))
        .justify_end()
        .gap_1()
        .children(chips.into_iter().map(|chip| chip_element(chip, theme)))
}

/// A status chip: a small pill, tinted by what it says.
fn chip_element(chip: Chip, theme: &gpui_kit::component::theme::Theme) -> gpui_kit::AnyElement {
    let tinted = |color: Hsla| {
        h_flex()
            .flex_none()
            .gap_0p5()
            .px_1p5()
            .py_0p5()
            .rounded(theme.radius)
            .bg(color.opacity(0.14))
            .text_color(color)
            .text_xs()
            .font_medium()
    };
    match chip {
        Chip::Changes(count) => tinted(theme.warning)
            .child(fl!("start-chip-changes", count = count))
            .into_any_element(),
        Chip::InSync => tinted(theme.success)
            .child(fl!("start-chip-in-sync"))
            .into_any_element(),
        Chip::Apart { ahead, behind } => h_flex()
            .flex_none()
            .gap_1()
            .when(ahead > 0, |this| {
                this.child(
                    tinted(theme.success)
                        .child(Icon::new(Ph::ArrowUp).size_3())
                        .child(ahead.to_string()),
                )
            })
            .when(behind > 0, |this| {
                this.child(
                    tinted(theme.warning)
                        .child(Icon::new(Ph::ArrowDown).size_3())
                        .child(behind.to_string()),
                )
            })
            .into_any_element(),
        Chip::InTab => tinted(theme.muted_foreground)
            .child(fl!("start-chip-in-tab"))
            .into_any_element(),
    }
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

/// A path as a row shows it: [`shown_path`] with the home folder written as `~`.
fn short_path(path: &str) -> String {
    match tenon_backend::locate(path) {
        tenon_backend::Location::Wsl { distro, path } => {
            format!("{distro}: {}", row_state::tilde_linux(&path))
        }
        tenon_backend::Location::Local(path) => match crate::os::home_dir() {
            Some(home) => row_state::tilde(&path, &home.to_string_lossy()),
            None => path,
        },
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
