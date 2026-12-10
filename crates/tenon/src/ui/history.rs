//! All Commits: the commit list with its graph, and the details of the selected commit
//! (message, changed files with their diff, file tree). See `docs/DESIGN.md`.

mod details;
mod paint;

use std::ops::Range;
use std::rc::Rc;
use std::time::Duration;

use crate::ui::icons::Ph;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _, StyledExt as _,
    button::Button,
    h_flex,
    input::{Input, InputEvent, InputState},
    menu::{ContextMenuExt as _, PopupMenu, PopupMenuItem},
    resizable::{resizable_panel, v_resizable},
    skeleton::Skeleton,
    v_flex,
};
use gpui_kit::{
    AnyElement, App, AppContext as _, ClickEvent, ClipboardItem, Context, ElementId, Entity,
    EventEmitter, FocusHandle, Focusable, InteractiveElement as _, IntoElement, KeyBinding,
    MouseButton, ParentElement as _, Render, SharedString, StatefulInteractiveElement as _,
    Styled as _, Subscription, Task, UniformListScrollHandle, Window, actions, div,
    prelude::FluentBuilder as _, rems, uniform_list,
};
use tenon_model::{
    CommitId, CommitSummary, Error, LogOrder, LogPage, LogQuery, Operation, RefsSnapshot,
    RepoStatus, ResetMode, Result,
};

use super::dialogs;
use super::repo::RepoHandle;
use super::theme::TenonColors;
use crate::commits::{self, CommitRefs};
use crate::graph::{GraphLayout, GraphRow};
use crate::i18n::fl;
use crate::text;
use paint::{DotStyle, GraphMetrics};

actions!(
    history,
    [
        SelectPrevious,
        SelectNext,
        PageUp,
        PageDown,
        SelectFirst,
        SelectLast,
        FocusSearch,
    ]
);

const KEY_CONTEXT: &str = "History";

pub(super) fn key_bindings() -> Vec<KeyBinding> {
    let context = Some(KEY_CONTEXT);
    vec![
        KeyBinding::new("up", SelectPrevious, context),
        KeyBinding::new("down", SelectNext, context),
        KeyBinding::new("pageup", PageUp, context),
        KeyBinding::new("pagedown", PageDown, context),
        KeyBinding::new("home", SelectFirst, context),
        KeyBinding::new("end", SelectLast, context),
        KeyBinding::new("ctrl-f", FocusSearch, context),
    ]
}

/// Commits per request.
const PAGE: u32 = 300;
/// Load the next page when the visible range gets this close to the end.
const PREFETCH: usize = 60;
/// Most commits a reload re-reads in one request, to keep the scroll position.
const RELOAD_MAX: usize = 3000;

/// Emitted when the user wants the Local Changes view (double click on the uncommitted row).
pub(super) struct ShowLocalChanges;

#[derive(Debug, Clone, PartialEq, Eq)]
enum Selected {
    Uncommitted,
    Commit(CommitId),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DetailTab {
    Commit,
    Changes,
    Tree,
}

enum Loadable<T> {
    Loading,
    Ready(T),
    Failed(Error),
}

struct CommitRow {
    summary: CommitSummary,
    graph: GraphRow,
    date: SharedString,
    sha: SharedString,
}

enum ListState {
    /// Nothing requested yet or the first request is running.
    Loading,
    Ready,
    Failed(Error),
}

pub(super) struct HistoryView {
    repo: RepoHandle,
    focus: FocusHandle,
    scroll: UniformListScrollHandle,
    /// The commit details' Changes list, File Tree list and file content.
    files_scroll: UniformListScrollHandle,
    tree_scroll: UniformListScrollHandle,
    content_scroll: UniformListScrollHandle,

    rows: Vec<CommitRow>,
    graph: GraphLayout,
    max_lanes: usize,
    has_more: bool,
    state: ListState,
    /// Bumped by every reload; results of older requests are dropped.
    revision: u64,
    loading_more: bool,
    /// Whether the skeleton rows show (the first load took longer than 150 ms).
    show_skeleton: bool,
    load_task: Option<Task<()>>,
    more_task: Option<Task<()>>,
    skeleton_task: Option<Task<()>>,

    refs: Option<RefsSnapshot>,
    labels: Rc<CommitRefs>,
    head_commit: Option<CommitId>,
    uncommitted: usize,

    search: Entity<InputState>,
    /// The search the loaded rows belong to.
    query: Option<String>,
    search_task: Option<Task<()>>,

    selected: Option<Selected>,
    /// The selection before the current one: a right click selects the row it is on, and
    /// "Compare with" offers the commit selected before.
    previous: Option<Selected>,
    tab: DetailTab,
    details: Option<details::Details>,
    diff: Entity<gpui_kit::component::diff::DiffState>,
    /// The Commit tab's diff of the whole commit.
    commit_diff: Entity<gpui_kit::component::diff::DiffState>,
    /// The share of the Commit tab's height the details take above the files.
    commit_split: f32,
    /// The options the shown diff was made with.
    diff_options: tenon_model::DiffOptions,
    /// The order the rows were loaded in.
    order: LogOrder,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<ShowLocalChanges> for HistoryView {}

impl Focusable for HistoryView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl HistoryView {
    pub(super) fn new(repo: RepoHandle, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search =
            cx.new(|cx| InputState::new(window, cx).placeholder(fl!("history-search-placeholder")));
        let search_events = cx.subscribe_in(
            &search,
            window,
            |this, _, event: &InputEvent, _window, cx| match event {
                InputEvent::Change => this.search_edited(cx),
                InputEvent::PressEnter { .. } => this.apply_search(cx),
                _ => {}
            },
        );
        let diff = super::diff_view::new_state(cx);
        let mut this = Self {
            repo,
            focus: cx.focus_handle(),
            scroll: UniformListScrollHandle::new(),
            files_scroll: UniformListScrollHandle::new(),
            tree_scroll: UniformListScrollHandle::new(),
            content_scroll: UniformListScrollHandle::new(),
            rows: Vec::new(),
            graph: GraphLayout::new(8),
            max_lanes: 1,
            has_more: false,
            state: ListState::Loading,
            revision: 0,
            loading_more: false,
            show_skeleton: false,
            load_task: None,
            more_task: None,
            skeleton_task: None,
            refs: None,
            labels: Rc::default(),
            head_commit: None,
            uncommitted: 0,
            search,
            query: None,
            search_task: None,
            selected: None,
            previous: None,
            order: log_order(cx),
            tab: DetailTab::Commit,
            details: None,
            diff,
            commit_diff: super::diff_view::new_state(cx),
            commit_split: 0.4,
            diff_options: super::diff_settings::options(cx),
            _subscriptions: vec![
                search_events,
                cx.observe_global::<super::diff_settings::DiffSettings>(|this, cx| {
                    if this.order != log_order(cx) {
                        this.reload(cx);
                    }
                    let tree = super::diff_settings::get(cx).changes_tree;
                    if let Some(details) = this.details.as_mut()
                        && details.lines_tree() != tree
                    {
                        details.arrange_files(tree);
                    }
                    super::diff_view::sync_mode(&this.commit_diff, cx);
                    if super::diff_view::follow_settings(&this.diff, &mut this.diff_options, cx) {
                        if let Some(path) = this.details.as_ref().and_then(|d| d.selected_file()) {
                            this.select_file(path, cx);
                        }
                        if this.details.as_ref().is_some_and(|d| d.has_commit_patch()) {
                            this.load_commit_patch(cx);
                        }
                    }
                    cx.notify();
                }),
            ],
        };
        this.reload(cx);
        this
    }

    /// Called whenever the working tree status changes.
    pub(super) fn set_status(&mut self, status: &RepoStatus, cx: &mut Context<Self>) {
        let count = status.entries.len();
        if count != self.uncommitted {
            self.uncommitted = count;
            if count == 0 && self.selected == Some(Selected::Uncommitted) {
                self.selected = None;
            }
            cx.notify();
        }
    }

    /// Called whenever branches, tags, stashes or HEAD change.
    pub(super) fn set_refs(&mut self, refs: &RefsSnapshot, cx: &mut Context<Self>) {
        let tips = |refs: &RefsSnapshot| {
            let mut tips: Vec<CommitId> = refs
                .branches
                .iter()
                .map(|b| b.target.clone())
                .chain(refs.remote_branches.iter().map(|b| b.target.clone()))
                .chain(refs.tags.iter().map(|t| t.target.clone()))
                .chain(refs.head_commit.clone())
                .collect();
            tips.sort();
            tips
        };
        let tips_changed = self
            .refs
            .as_ref()
            .is_some_and(|old| tips(old) != tips(refs));
        self.labels = Rc::new(commits::ref_labels(refs));
        self.head_commit = refs.head_commit.clone();
        self.refs = Some(refs.clone());
        if tips_changed {
            self.reload(cx);
        }
        cx.notify();
    }

    fn search_text(&self, cx: &App) -> Option<String> {
        let text = self.search.read(cx).value().trim().to_owned();
        (!text.is_empty()).then_some(text)
    }

    fn search_edited(&mut self, cx: &mut Context<Self>) {
        self.search_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(200))
                .await;
            let _ = this.update(cx, |this, cx| this.apply_search(cx));
        }));
    }

    fn apply_search(&mut self, cx: &mut Context<Self>) {
        self.search_task = None;
        if self.search_text(cx) != self.query {
            self.reload(cx);
        }
    }

    /// Reads the log from the start, keeping the old rows on screen until the new ones
    /// arrive.
    fn reload(&mut self, cx: &mut Context<Self>) {
        self.order = log_order(cx);
        self.revision += 1;
        let revision = self.revision;
        self.loading_more = false;
        self.more_task = None;
        let search = self.search_text(cx);
        let limit = (self.rows.len() as u32).clamp(PAGE, RELOAD_MAX as u32);
        let query = LogQuery {
            offset: 0,
            limit,
            path: None,
            search: search.clone(),
            order: log_order(cx),
        };
        if self.rows.is_empty() && !self.show_skeleton {
            self.skeleton_task = Some(cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(150))
                    .await;
                let _ = this.update(cx, |this, cx| {
                    if this.revision == revision && matches!(this.state, ListState::Loading) {
                        this.show_skeleton = true;
                        cx.notify();
                    }
                });
            }));
        }
        let task = self
            .repo
            .call(cx, move |backend, id| backend.log(id, query));
        self.load_task = Some(cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                if this.revision == revision {
                    this.finish_reload(result, search, cx);
                }
            });
        }));
    }

    fn finish_reload(
        &mut self,
        result: Result<LogPage>,
        search: Option<String>,
        cx: &mut Context<Self>,
    ) {
        self.skeleton_task = None;
        self.show_skeleton = false;
        match result {
            Ok(page) => {
                self.rows.clear();
                self.graph = GraphLayout::new(8);
                self.max_lanes = 1;
                self.has_more = page.has_more;
                self.query = search;
                self.state = ListState::Ready;
                self.append(page.commits);
                if self.selected.is_none()
                    && let Some(first) = self.rows.first()
                {
                    let id = first.summary.id.clone();
                    self.select(Selected::Commit(id), cx);
                }
            }
            Err(error) => {
                tracing::warn!("reading the history failed: {error}");
                self.state = ListState::Failed(error);
            }
        }
        cx.notify();
    }

    fn append(&mut self, commits: Vec<CommitSummary>) {
        for summary in commits {
            let graph = self.graph.push(&summary.id, &summary.parents);
            self.max_lanes = self.max_lanes.max(graph.width());
            let date = commits::format_date(&summary.author).into();
            let sha = summary.id.short(7).to_owned().into();
            self.rows.push(CommitRow {
                summary,
                graph,
                date,
                sha,
            });
        }
    }

    fn load_more(&mut self, cx: &mut Context<Self>) {
        if self.loading_more || !self.has_more || matches!(self.state, ListState::Failed(_)) {
            return;
        }
        self.loading_more = true;
        let revision = self.revision;
        let query = LogQuery {
            offset: self.rows.len() as u32,
            limit: PAGE,
            path: None,
            search: self.query.clone(),
            order: log_order(cx),
        };
        let task = self
            .repo
            .call(cx, move |backend, id| backend.log(id, query));
        self.more_task = Some(cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                if this.revision != revision {
                    return;
                }
                this.loading_more = false;
                match result {
                    Ok(page) => {
                        this.has_more = page.has_more;
                        this.append(page.commits);
                    }
                    Err(error) => {
                        tracing::warn!("reading more of the history failed: {error}");
                        this.has_more = false;
                    }
                }
                cx.notify();
            });
        }));
    }

    // Selection

    /// The number of list rows: the synthetic uncommitted row first, if shown.
    fn has_uncommitted_row(&self) -> bool {
        self.uncommitted > 0 && self.query.is_none()
    }

    fn row_count(&self) -> usize {
        self.rows.len() + usize::from(self.has_uncommitted_row())
    }

    fn selected_index(&self) -> Option<usize> {
        let offset = usize::from(self.has_uncommitted_row());
        match self.selected.as_ref()? {
            Selected::Uncommitted => self.has_uncommitted_row().then_some(0),
            Selected::Commit(id) => self
                .rows
                .iter()
                .position(|row| &row.summary.id == id)
                .map(|ix| ix + offset),
        }
    }

    fn selection_at(&self, index: usize) -> Option<Selected> {
        let offset = usize::from(self.has_uncommitted_row());
        if index < offset {
            return Some(Selected::Uncommitted);
        }
        self.rows
            .get(index - offset)
            .map(|row| Selected::Commit(row.summary.id.clone()))
    }

    fn select(&mut self, selected: Selected, cx: &mut Context<Self>) {
        if self.selected.as_ref() == Some(&selected) {
            return;
        }
        self.previous = self.selected.replace(selected.clone());
        match selected {
            Selected::Uncommitted => self.details = None,
            Selected::Commit(id) => self.show_commit(id, cx),
        }
        cx.notify();
    }

    fn move_selection(&mut self, delta: isize, cx: &mut Context<Self>) {
        let count = self.row_count();
        if count == 0 {
            return;
        }
        let target = match self.selected_index() {
            Some(current) => current.saturating_add_signed(delta).min(count - 1),
            None if delta < 0 => count - 1,
            None => 0,
        };
        self.select_index(target, cx);
    }

    fn select_index(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(selected) = self.selection_at(index) {
            self.scroll
                .scroll_to_item(index, gpui_kit::ScrollStrategy::Nearest);
            self.select(selected, cx);
        }
    }

    /// Scrolls to a commit and selects it, if it is loaded.
    fn select_commit(&mut self, id: &CommitId, cx: &mut Context<Self>) -> bool {
        let offset = usize::from(self.has_uncommitted_row());
        match self.rows.iter().position(|row| &row.summary.id == id) {
            Some(ix) => {
                self.select_index(ix + offset, cx);
                true
            }
            None => false,
        }
    }

    /// Selects a commit in the list, or, when it is not loaded (stashes are not part of the
    /// log), shows its details with nothing highlighted.
    pub(super) fn reveal(&mut self, id: CommitId, cx: &mut Context<Self>) {
        if !self.select_commit(&id, cx) {
            self.select(Selected::Commit(id), cx);
        }
    }

    fn page_size(&self) -> isize {
        10
    }

    // Operations

    fn run(&self, operation: Operation, window: &Window, cx: &App) {
        self.repo.run(operation, window, cx).detach();
    }

    fn message_of(&self, id: &CommitId) -> Option<String> {
        match &self.details {
            Some(details) if &details.id == id => match &details.data {
                Loadable::Ready(data) => Some(data.message.clone()),
                _ => None,
            },
            _ => None,
        }
        .or_else(|| {
            self.rows
                .iter()
                .find(|row| &row.summary.id == id)
                .map(|row| row.summary.summary.clone())
        })
    }
}

/// The commit order chosen in the preferences.
fn log_order(cx: &App) -> LogOrder {
    if super::diff_settings::get(cx).topological {
        LogOrder::Topological
    } else {
        LogOrder::Date
    }
}

fn commit_menu(
    menu: PopupMenu,
    id: CommitId,
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
    view: &Entity<HistoryView>,
) -> PopupMenu {
    let operation_item = |label: String, operation: Operation| {
        let view = view.clone();
        PopupMenuItem::new(label).on_click(move |_, window, cx| {
            view.read(cx).run(operation.clone(), window, cx);
        })
    };
    let short = id.short(7).to_owned();

    let new_branch = {
        let view = view.clone();
        let id = id.clone();
        let short = short.clone();
        PopupMenuItem::new(fl!("menu-commit-new-branch")).on_click(move |_, window, cx| {
            let repo = view.read(cx).repo.clone();
            let start = id.0.clone();
            dialogs::prompt(
                window,
                cx,
                fl!("branch-new-title"),
                Some(fl!("branch-new-description", start = short.as_str())),
                String::new(),
                fl!("branch-new-ok"),
                move |name, window, cx| {
                    let operation = Operation::CreateBranch {
                        name: name.split_whitespace().collect::<Vec<_>>().join("-"),
                        start: Some(start.clone()),
                        checkout: true,
                    };
                    repo.run(operation, window, cx).detach();
                },
            );
        })
    };
    let new_tag = {
        let view = view.clone();
        let id = id.clone();
        let short = short.clone();
        PopupMenuItem::new(fl!("menu-commit-new-tag")).on_click(move |_, window, cx| {
            let history = view.read(cx);
            let repo = history.repo.clone();
            let remote = history.refs.as_ref().and_then(|refs| {
                refs.remotes
                    .iter()
                    .find(|remote| remote.name == "origin")
                    .or_else(|| refs.remotes.first())
                    .map(|remote| remote.name.clone())
            });
            super::tag_dialog::open(repo, id.0.clone(), short.clone(), remote, window, cx);
        })
    };
    let reset_item = {
        let view = view.clone();
        let id = id.clone();
        move |label: String, mode: ResetMode| {
            let view = view.clone();
            let id = id.clone();
            let short = short.clone();
            PopupMenuItem::new(label).on_click(move |_, window, cx| {
                let operation = Operation::Reset {
                    target: id.0.clone(),
                    mode,
                };
                if mode == ResetMode::Hard {
                    let repo = view.read(cx).repo.clone();
                    dialogs::confirm(
                        window,
                        cx,
                        fl!("history-reset-hard-title"),
                        fl!("history-reset-hard-description", commit = short.as_str()),
                        fl!("history-reset-hard-ok"),
                        true,
                        move |window, cx| repo.run(operation.clone(), window, cx).detach(),
                    );
                } else {
                    view.read(cx).run(operation, window, cx);
                }
            })
        }
    };
    let interactive_rebase = {
        let view = view.clone();
        let id = id.clone();
        PopupMenuItem::new(fl!("menu-commit-interactive-rebase")).on_click(move |_, window, cx| {
            let repo = view.read(cx).repo.clone();
            super::rebase::open(repo, id.clone(), window, cx);
        })
    };
    let save_patch = {
        let view = view.clone();
        let id = id.clone();
        PopupMenuItem::new(fl!("menu-commit-save-patch")).on_click(move |_, window, cx| {
            let repo = view.read(cx).repo.clone();
            super::patch::save_commit(repo, id.clone(), window, cx);
        })
    };
    let compare_item = |label: String, with: super::compare::CompareWith| {
        let view = view.clone();
        let id = id.clone();
        PopupMenuItem::new(label).on_click(move |_, window, cx| {
            let repo = view.read(cx).repo.clone();
            super::compare::open(repo, id.clone(), with.clone(), window, cx);
        })
    };
    // The selected (or, after the right click selected this row, the previously selected)
    // commit, when it is another one.
    let history = view.read(cx);
    let compare_selected = [&history.selected, &history.previous]
        .into_iter()
        .find_map(|selected| match selected {
            Some(Selected::Commit(other)) if *other != id => Some(other.clone()),
            _ => None,
        })
        .map(|other| {
            compare_item(
                fl!("menu-commit-compare-selected", commit = other.short(7)),
                super::compare::CompareWith::Commit(other),
            )
        });
    // The commit's page on the hosting service of `origin` (or the first remote).
    let web_url = history.refs.as_ref().and_then(|refs| {
        let remote = refs
            .remotes
            .iter()
            .find(|remote| remote.name == "origin")
            .or(refs.remotes.first())?;
        crate::hosting::commit_url(remote.fetch_url.as_deref()?, &id.0)
    });
    let open_in_browser = web_url.map(|url| {
        PopupMenuItem::new(fl!("menu-commit-open-in-browser"))
            .on_click(move |_, _, cx| cx.open_url(&url))
    });
    let compare_head = compare_item(
        fl!("menu-commit-compare-head"),
        super::compare::CompareWith::Head,
    );
    let compare_worktree = compare_item(
        fl!("menu-commit-compare-worktree"),
        super::compare::CompareWith::WorkingTree,
    );
    let copy_sha = {
        let id = id.clone();
        PopupMenuItem::new(fl!("menu-commit-copy-sha")).on_click(move |_, _, cx| {
            cx.write_to_clipboard(ClipboardItem::new_string(id.0.clone()));
        })
    };
    // Only `HEAD`'s message can be changed in place; older ones go through a rebase.
    let reword = (view.read(cx).head_commit.as_ref() == Some(&id)).then(|| {
        let view = view.clone();
        let id = id.clone();
        PopupMenuItem::new(fl!("menu-commit-reword")).on_click(move |_, window, cx| {
            let history = view.read(cx);
            let repo = history.repo.clone();
            let initial = history.message_of(&id).unwrap_or_default();
            super::dialogs::prompt_message(
                window,
                cx,
                fl!("commit-reword-title"),
                initial,
                fl!("commit-reword-ok"),
                move |message, window, cx| {
                    repo.run(Operation::RewordHead { message }, window, cx)
                        .detach();
                },
            );
        })
    });
    let copy_message = {
        let view = view.clone();
        let id = id.clone();
        PopupMenuItem::new(fl!("menu-commit-copy-message")).on_click(move |_, _, cx| {
            if let Some(message) = view.read(cx).message_of(&id) {
                cx.write_to_clipboard(ClipboardItem::new_string(message));
            }
        })
    };
    menu.item(operation_item(
        fl!("menu-commit-checkout"),
        Operation::Checkout {
            target: id.0.clone(),
        },
    ))
    .item(new_branch)
    .item(new_tag)
    .when_some(reword, |menu, item| menu.item(item))
    .separator()
    .item(operation_item(
        fl!("menu-commit-merge"),
        Operation::Merge {
            rev: id.0.clone(),
            no_ff: false,
            squash: false,
        },
    ))
    .item(operation_item(
        fl!("menu-commit-rebase"),
        Operation::Rebase { onto: id.0.clone() },
    ))
    .item(interactive_rebase)
    .separator()
    .item(operation_item(
        fl!("menu-commit-cherry-pick"),
        Operation::CherryPick { id: id.clone() },
    ))
    .item(operation_item(
        fl!("menu-commit-revert"),
        Operation::Revert { id: id.clone() },
    ))
    .submenu(fl!("menu-commit-reset"), window, cx, move |sub, _, _| {
        sub.item(reset_item(fl!("menu-commit-reset-soft"), ResetMode::Soft))
            .item(reset_item(fl!("menu-commit-reset-mixed"), ResetMode::Mixed))
            .separator()
            .item(reset_item(fl!("menu-commit-reset-hard"), ResetMode::Hard).danger())
    })
    .separator()
    .item(compare_head)
    .item(compare_worktree)
    .when_some(compare_selected, |menu, item| menu.item(item))
    .item(save_patch)
    .separator()
    .item(copy_sha)
    .item(copy_message)
    .when_some(open_in_browser, |menu, item| menu.item(item))
}

impl HistoryView {
    // Rendering

    fn render_rows(
        &mut self,
        range: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        if range.end + PREFETCH >= self.row_count() {
            self.load_more(cx);
        }
        let theme = cx.theme().clone();
        let colors = TenonColors::get(cx);
        let metrics = GraphMetrics::new(window);
        let graph_width = metrics.width(self.max_lanes, window);
        let focused = self.focus.contains_focused(window, cx) || self.search_focused(window, cx);
        let selected_ix = self.selected_index();
        let uncommitted = self.has_uncommitted_row();
        let view = cx.entity();

        range
            .map(|ix| {
                let is_selected = selected_ix == Some(ix);
                let fill = if is_selected {
                    if focused {
                        theme.list_active
                    } else {
                        theme.sidebar_accent
                    }
                } else {
                    gpui_kit::transparent_black()
                };
                // What the ring dots are filled with: the row's visible background.
                let behind = theme.background.blend(fill);
                let base = h_flex()
                    .id(ElementId::from(("commit-row", ix)))
                    .w_full()
                    .h_7()
                    .pr_2()
                    .items_center()
                    .bg(fill)
                    .when(!is_selected, |this| {
                        this.hover(|this| this.bg(theme.list_hover))
                    })
                    .text_sm();

                if uncommitted && ix == 0 {
                    let (column, color) = self
                        .head_commit
                        .as_ref()
                        .and_then(|id| self.rows.iter().find(|row| &row.summary.id == id))
                        .map_or((0, 0), |row| (row.graph.column, row.graph.color));
                    let cell = GraphRow {
                        column,
                        color,
                        segments: vec![crate::graph::Segment {
                            from: (column, crate::graph::Anchor::Center),
                            to: (column, crate::graph::Anchor::Bottom),
                            color,
                        }],
                        is_merge: false,
                    };
                    return base
                        .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                            this.focus.focus(window, cx);
                            this.select(Selected::Uncommitted, cx);
                            if event.click_count() >= 2 {
                                cx.emit(ShowLocalChanges);
                            }
                        }))
                        .child(paint::graph_cell(
                            cell,
                            DotStyle::Hollow,
                            metrics,
                            graph_width,
                            colors,
                            behind,
                            theme.muted_foreground,
                        ))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_color(theme.muted_foreground)
                                .child(fl!("history-uncommitted", count = self.uncommitted)),
                        )
                        .into_any_element();
                }

                let row_ix = ix - usize::from(uncommitted);
                let Some(row) = self.rows.get(row_ix) else {
                    return base.into_any_element();
                };
                let id = row.summary.id.clone();
                let is_head = self.head_commit.as_ref() == Some(&id);
                let dot = if is_head {
                    DotStyle::Head
                } else if row.graph.is_merge {
                    DotStyle::Merge
                } else {
                    DotStyle::Normal
                };
                let labels = self.labels.get(&id).map(Vec::as_slice).unwrap_or_default();
                let click_id = id.clone();
                let menu_id = id.clone();
                let menu_view = view.clone();
                let right_click_id = id.clone();
                let element = base
                    .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        this.focus.focus(window, cx);
                        this.select(Selected::Commit(click_id.clone()), cx);
                    }))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, _, window, cx| {
                            this.focus.focus(window, cx);
                            this.select(Selected::Commit(right_click_id.clone()), cx);
                        }),
                    )
                    .child(paint::graph_cell(
                        row.graph.clone(),
                        dot,
                        metrics,
                        graph_width,
                        colors,
                        behind,
                        theme.muted_foreground,
                    ))
                    .child(
                        h_flex()
                            .flex_1()
                            .min_w_0()
                            .gap_1p5()
                            .overflow_hidden()
                            .children(paint::ref_badges(labels, colors, &theme, 3))
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .when(is_head, |this| this.font_medium())
                                    .child(row.summary.summary.clone()),
                            ),
                    )
                    .child(
                        h_flex()
                            .w(rems(10.))
                            .flex_none()
                            .pl_2()
                            .gap_1p5()
                            .child(super::avatars::avatar(
                                &row.summary.author.name,
                                &row.summary.author.email,
                                super::theme::zoomed(18., cx),
                                cx,
                            ))
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text_color(theme.muted_foreground)
                                    .child(row.summary.author.name.clone()),
                            ),
                    )
                    .child(
                        div()
                            .w(rems(4.5))
                            .flex_none()
                            .pl_2()
                            .font_family(theme.mono_font_family.clone())
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(row.sha.clone()),
                    )
                    .child(
                        div()
                            .w(rems(8.5))
                            .flex_none()
                            .text_right()
                            .text_color(theme.muted_foreground)
                            .child(row.date.clone()),
                    );
                div()
                    .id(ElementId::from(("commit-menu", ix)))
                    .w_full()
                    .child(element)
                    .context_menu(move |menu, window, cx| {
                        let view = menu_view.clone();
                        let id = menu_id.clone();
                        commit_menu(menu, id, window, cx, &view)
                    })
                    .into_any_element()
            })
            .collect()
    }

    fn search_focused(&self, window: &Window, cx: &App) -> bool {
        self.search.focus_handle(cx).contains_focused(window, cx)
    }

    fn render_skeleton(&self) -> AnyElement {
        v_flex()
            .size_full()
            .children((0..6).map(|ix| {
                h_flex()
                    .h_7()
                    .px_2()
                    .gap_3()
                    .items_center()
                    .child(Skeleton::new().w_4().h_3())
                    .child(Skeleton::new().w(rems(14. + (ix % 3) as f32 * 8.)).h_3())
                    .child(div().flex_1())
                    .child(Skeleton::new().w(rems(6.)).h_3())
            }))
            .into_any_element()
    }

    fn render_message(
        &self,
        icon: Ph,
        icon_color: gpui_kit::Hsla,
        title: String,
        description: Option<String>,
        action: Option<AnyElement>,
        cx: &App,
    ) -> AnyElement {
        let theme = cx.theme();
        v_flex()
            .size_full()
            .items_center()
            .justify_center()
            .gap_2()
            .child(Icon::new(icon).size_8().text_color(icon_color))
            .child(div().text_sm().child(title))
            .children(description.map(|text| {
                div()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child(text)
            }))
            .children(action)
            .into_any_element()
    }

    fn render_list(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let muted = theme.muted_foreground.opacity(0.6);
        match &self.state {
            ListState::Loading => {
                if self.show_skeleton {
                    self.render_skeleton()
                } else {
                    div().into_any_element()
                }
            }
            ListState::Failed(error) => {
                let retry = Button::new("history-retry")
                    .small()
                    .label(fl!("history-retry"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.state = ListState::Loading;
                        this.reload(cx);
                        cx.notify();
                    }))
                    .into_any_element();
                self.render_message(
                    Ph::Warning,
                    theme.danger,
                    fl!("history-failed-title"),
                    Some(text::error(error)),
                    Some(retry),
                    cx,
                )
            }
            ListState::Ready if self.row_count() == 0 => {
                if self.query.is_some() {
                    self.render_message(
                        Ph::MagnifyingGlass,
                        muted,
                        fl!("history-no-results-title"),
                        Some(fl!("history-no-results-description")),
                        None,
                        cx,
                    )
                } else {
                    self.render_message(
                        Ph::GitCommit,
                        muted,
                        fl!("history-empty-title"),
                        Some(fl!("history-empty-description")),
                        None,
                        cx,
                    )
                }
            }
            ListState::Ready => {
                let _ = window;
                super::scroll::with_scrollbar(
                    uniform_list(
                        "history-commits",
                        self.row_count(),
                        cx.processor(|this, range, window, cx| this.render_rows(range, window, cx)),
                    )
                    .track_scroll(&self.scroll)
                    .size_full(),
                    &self.scroll,
                )
            }
        }
    }
}

impl Render for HistoryView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let list = self.render_list(window, cx);
        let top = v_flex()
            .size_full()
            .min_h_0()
            .child(
                h_flex()
                    .flex_none()
                    .h_8()
                    .px_2()
                    .items_center()
                    .border_b_1()
                    .border_color(theme.border)
                    .child(
                        Input::new(&self.search).small().cleanable(true).prefix(
                            Icon::new(Ph::MagnifyingGlass)
                                .size_3p5()
                                .text_color(theme.muted_foreground),
                        ),
                    ),
            )
            .child(div().flex_1().min_h_0().child(list));
        let bottom = self.render_details(window, cx);

        v_flex()
            .id("history")
            .key_context(KEY_CONTEXT)
            .track_focus(&self.focus)
            .size_full()
            .bg(theme.background)
            .on_action(cx.listener(|this, _: &SelectPrevious, _, cx| this.move_selection(-1, cx)))
            .on_action(cx.listener(|this, _: &SelectNext, _, cx| this.move_selection(1, cx)))
            .on_action(cx.listener(|this, _: &PageUp, _, cx| {
                this.move_selection(-this.page_size(), cx);
            }))
            .on_action(cx.listener(|this, _: &PageDown, _, cx| {
                this.move_selection(this.page_size(), cx);
            }))
            .on_action(cx.listener(|this, _: &SelectFirst, _, cx| this.select_index(0, cx)))
            .on_action(cx.listener(|this, _: &SelectLast, _, cx| {
                let last = this.row_count().saturating_sub(1);
                this.select_index(last, cx);
            }))
            .on_action(cx.listener(|this, _: &FocusSearch, window, cx| {
                this.search.focus_handle(cx).focus(window, cx);
            }))
            .child(
                v_resizable("history-split")
                    .child(
                        resizable_panel()
                            .size(super::theme::zoomed(380., cx))
                            .size_range(super::theme::zoomed(120., cx)..gpui_kit::Pixels::MAX)
                            .child(top),
                    )
                    .child(
                        resizable_panel()
                            .size_range(super::theme::zoomed(120., cx)..gpui_kit::Pixels::MAX)
                            .child(bottom),
                    ),
            )
    }
}
