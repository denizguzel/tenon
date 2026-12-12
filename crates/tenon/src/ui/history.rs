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
    button::{Button, ButtonVariants as _},
    h_flex,
    input::{Input, InputEvent, InputState},
    menu::{ContextMenuExt as _, PopupMenu, PopupMenuItem},
    resizable::{resizable_panel, v_resizable},
    skeleton::Skeleton,
    tooltip::Tooltip,
    v_flex,
};
use gpui_kit::{
    AnyElement, App, AppContext as _, ClickEvent, Context, ElementId, Entity, EventEmitter,
    FocusHandle, Focusable, InteractiveElement as _, IntoElement, KeyBinding, MouseButton,
    ParentElement as _, Render, Role, SharedString, StatefulInteractiveElement as _, Styled as _,
    Subscription, Task, UniformListScrollHandle, Window, actions, div, prelude::FluentBuilder as _,
    rems, uniform_list,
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
        CopyCommitInfo,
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
        KeyBinding::new("ctrl-shift-c", CopyCommitInfo, context),
    ]
}

/// Commits per request.
const PAGE: u32 = 300;
/// Load the next page when the visible range gets this close to the end.
const PREFETCH: usize = 60;
/// Most commits a reload re-reads in one request, to keep the scroll position.
const RELOAD_MAX: usize = 3000;
/// Most commits one request reads while looking for a commit to reveal; the requests
/// double up to this so an old commit takes a few requests, not hundreds.
const REVEAL_MAX: u32 = 20_000;

/// Emitted when the user wants the Local Changes view (double click on the uncommitted row).
pub(super) struct ShowLocalChanges;

#[derive(Debug, Clone, PartialEq, Eq)]
enum Selected {
    Uncommitted,
    Commit(CommitId),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DetailTab {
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
    /// The repository view around this one; the commit menu offers the sidebar's menus
    /// for the refs on a commit.
    pub(super) repo_view: gpui_kit::WeakEntity<super::repo_view::RepoView>,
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
    /// A commit to scroll to once the log is read far enough to contain it (a click on an
    /// old branch or tag in the sidebar).
    pending_reveal: Option<CommitId>,
    /// Whether the skeleton rows show (the first load took longer than 150 ms).
    show_skeleton: bool,
    load_task: Option<Task<()>>,
    more_task: Option<Task<()>>,
    skeleton_task: Option<Task<()>>,

    refs: Option<RefsSnapshot>,
    labels: Rc<CommitRefs>,
    head_commit: Option<CommitId>,
    uncommitted: usize,
    /// A `git bisect` is in progress; the commit menu can mark commits.
    bisecting: bool,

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
    /// The width of the commit details column beside the diff; kept across commits.
    detail_columns: Entity<gpui_kit::component::resizable::ResizableState>,
    /// The commit message's share of the details column once its divider was dragged.
    header_split: Option<f32>,
    /// The options the shown diff was made with.
    diff_options: tenon_model::DiffOptions,
    /// The order the rows were loaded in.
    order: LogOrder,
    /// The View menu's toggles the rows and labels were made with.
    view: crate::settings::ViewOptions,
    /// The branch filter the rows were loaded with, as `(only, hidden)` full ref names.
    tips: (Vec<String>, Vec<String>),
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<ShowLocalChanges> for HistoryView {}

impl Focusable for HistoryView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl HistoryView {
    /// The panes F6 moves between, in order: the commit list, the search.
    pub(super) fn pane_focuses(&self, cx: &App) -> Vec<FocusHandle> {
        vec![self.focus.clone(), self.search.focus_handle(cx)]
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
            repo_view: gpui_kit::WeakEntity::new_invalid(),
            focus: cx.focus_handle(),
            detail_columns: cx.new(|_| gpui_kit::component::resizable::ResizableState::default()),
            header_split: None,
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
            pending_reveal: None,
            show_skeleton: false,
            load_task: None,
            more_task: None,
            skeleton_task: None,
            refs: None,
            labels: Rc::default(),
            head_commit: None,
            uncommitted: 0,
            bisecting: false,
            search,
            query: None,
            search_task: None,
            selected: None,
            previous: None,
            order: log_order(cx),
            view: super::view_options(cx),
            tips: Default::default(),
            tab: DetailTab::Changes,
            details: None,
            diff,
            diff_options: super::diff_settings::options(cx),
            _subscriptions: vec![
                search_events,
                cx.observe_global::<super::ViewState>(|this, cx| this.view_changed(cx)),
                cx.observe_global::<super::repo_view::BranchViews>(|this, cx| {
                    if this.branch_tips(cx) != this.tips {
                        this.reload(cx);
                    }
                }),
                cx.observe_global::<super::diff_settings::DiffSettings>(|this, cx| {
                    if this.order != log_order(cx) {
                        this.reload(cx);
                    }
                    // The date format may have changed.
                    for row in &mut this.rows {
                        row.date = commits::short_date(&row.summary.author, now()).into();
                    }
                    let tree = super::diff_settings::get(cx).changes_tree;
                    if let Some(details) = this.details.as_mut()
                        && details.lines_tree() != tree
                    {
                        details.arrange_files(tree);
                    }
                    if super::diff_view::follow_settings(&this.diff, &mut this.diff_options, cx)
                        && let Some(path) = this.details.as_ref().and_then(|d| d.selected_file())
                    {
                        this.select_file(path, cx);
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
        self.bisecting = status.bisecting;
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
        self.labels = Rc::new(shown_labels(refs, &self.view));
        self.head_commit = refs.head_commit.clone();
        self.refs = Some(refs.clone());
        if tips_changed || self.branch_tips(cx) != self.tips {
            self.reload(cx);
        }
        cx.notify();
    }

    /// The View menu changed: reload when it changes what the log holds, redraw otherwise.
    fn view_changed(&mut self, cx: &mut Context<Self>) {
        let old = self.view;
        let new = super::view_options(cx);
        if old == new {
            return;
        }
        self.view = new;
        if let Some(refs) = &self.refs {
            self.labels = Rc::new(shown_labels(refs, &new));
        }
        if (old.first_parent, old.lost_commits, old.active_branch_only)
            != (new.first_parent, new.lost_commits, new.active_branch_only)
        {
            self.reload(cx);
        }
        cx.notify();
    }

    /// Selects the checked-out commit and scrolls to it (View > Show HEAD).
    pub(super) fn show_head(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(head) = self.head_commit.clone() {
            self.focus.focus(window, cx);
            self.reveal(head, cx);
        }
    }

    /// A double click on a commit: checks out the branch there (a remote one as a new
    /// tracking branch), or the commit itself. A failure shows as a notification.
    fn check_out(&self, id: &CommitId, window: &mut Window, cx: &mut Context<Self>) {
        let Some(refs) = self.refs.as_ref() else {
            return;
        };
        let labels = commits::ref_labels(refs);
        let labels = labels.get(id).map(Vec::as_slice).unwrap_or_default();
        let local = |name: &str| refs.branches.iter().any(|branch| branch.name == name);
        let target = match commits::double_click(labels, local) {
            commits::DoubleClick::Nothing => return,
            commits::DoubleClick::Branch(name) | commits::DoubleClick::Remote(name) => name,
            commits::DoubleClick::Detached => id.0.clone(),
        };
        self.run(Operation::Checkout { target }, window, cx);
    }

    /// Checks out a ref by name, for a double click on its badge.
    fn checkout_ref(&self, cx: &mut Context<Self>) -> paint::CheckoutRef {
        let view = cx.entity().downgrade();
        Rc::new(move |target, window, cx| {
            let _ = view.update(cx, |this, cx| {
                this.run(Operation::Checkout { target }, window, cx);
            });
        })
    }

    /// The commit's id, author, date and message as text (Copy commit info).
    fn info_of(&self, id: &CommitId) -> Option<String> {
        let row = self.rows.iter().find(|row| &row.summary.id == id)?;
        let message = self.message_of(id)?;
        Some(commits::commit_info(&id.0, &row.summary.author, &message))
    }

    fn copy_info(&self, id: &CommitId, window: &mut Window, cx: &mut App) {
        if let Some(info) = self.info_of(id) {
            super::copy_to_clipboard(info, window, cx);
        }
    }

    /// The sidebar's branch filter for this repository, as `(only, hidden)`; with View >
    /// Filter by active branch, only the checked-out branch.
    fn branch_tips(&self, cx: &App) -> (Vec<String>, Vec<String>) {
        let refs = self.refs.as_ref();
        if self.view.active_branch_only
            && let Some(head) = refs.and_then(|refs| refs.branches.iter().find(|b| b.is_head))
        {
            return (vec![super::repo_view::local_ref(&head.name)], Vec::new());
        }
        super::repo_view::branch_view(&self.repo.path, cx).log_tips(|name| {
            refs.is_some_and(|refs| {
                if let Some(branch) = name.strip_prefix("refs/heads/") {
                    refs.branches.iter().any(|b| b.name == branch)
                } else if let Some(branch) = name.strip_prefix("refs/remotes/") {
                    refs.remote_branches
                        .iter()
                        .any(|b| format!("{}/{}", b.remote, b.name) == branch)
                } else {
                    false
                }
            })
        })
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
        self.tips = self.branch_tips(cx);
        let (only, hidden) = self.tips.clone();
        let query = LogQuery {
            offset: 0,
            limit,
            path: None,
            search: search.clone(),
            order: log_order(cx),
            only,
            hidden,
            first_parent: self.view.first_parent,
            reflog: self.view.lost_commits,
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
                // Where the selected commit was, in case a rewrite (rebase, amend) replaced it.
                let listed = |rows: &[CommitRow], selected: &Option<Selected>| match selected {
                    Some(Selected::Commit(id)) => rows.iter().position(|row| &row.summary.id == id),
                    _ => None,
                };
                let old_index = listed(&self.rows, &self.selected);
                let previous_listed = listed(&self.rows, &self.previous).is_some();
                self.rows.clear();
                self.graph = GraphLayout::new(8);
                self.max_lanes = 1;
                self.has_more = page.has_more;
                self.query = search;
                self.state = ListState::Ready;
                self.append(page.commits);
                if previous_listed && listed(&self.rows, &self.previous).is_none() {
                    self.previous = None;
                }
                if let Some(index) = old_index
                    && listed(&self.rows, &self.selected).is_none()
                {
                    // Gone from the list: select what took its place, which after a reword
                    // or edit is the rewritten commit.
                    self.selected = None;
                    if let Some(row) = self.rows.get(index.min(self.rows.len().saturating_sub(1))) {
                        let id = row.summary.id.clone();
                        self.select(Selected::Commit(id), cx);
                        self.previous = None;
                    }
                }
                if self.selected.is_none()
                    && let Some(first) = self.rows.first()
                {
                    let id = first.summary.id.clone();
                    self.select(Selected::Commit(id), cx);
                }
                self.continue_reveal(cx);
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
            let date = commits::short_date(&summary.author, now()).into();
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
        // Looking for a commit to reveal: read as many again as are loaded, so the requests
        // double.
        let limit = if self.pending_reveal.is_some() {
            (self.rows.len() as u32).clamp(PAGE, REVEAL_MAX)
        } else {
            PAGE
        };
        let query = LogQuery {
            offset: self.rows.len() as u32,
            limit,
            path: None,
            search: self.query.clone(),
            order: log_order(cx),
            only: self.tips.0.clone(),
            hidden: self.tips.1.clone(),
            first_parent: self.view.first_parent,
            reflog: self.view.lost_commits,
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
                this.continue_reveal(cx);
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

    /// Selects a commit and scrolls it into the middle of the list. A commit further back
    /// than the loaded rows shows its details at once while the log is read up to it; one
    /// the log does not contain (a stash, a hidden branch) keeps only its details.
    pub(super) fn reveal(&mut self, id: CommitId, cx: &mut Context<Self>) {
        self.pending_reveal = None;
        if self.scroll_to_commit(&id, cx) {
            return;
        }
        self.select(Selected::Commit(id.clone()), cx);
        self.pending_reveal = Some(id);
        // While the first page is loading, `finish_reload` carries on from here.
        if matches!(self.state, ListState::Ready) {
            self.load_more(cx);
        }
    }

    /// Selects `id` and centers it, if it is loaded.
    fn scroll_to_commit(&mut self, id: &CommitId, cx: &mut Context<Self>) -> bool {
        let offset = usize::from(self.has_uncommitted_row());
        let Some(ix) = self.rows.iter().position(|row| &row.summary.id == id) else {
            return false;
        };
        self.scroll
            .scroll_to_item(ix + offset, gpui_kit::ScrollStrategy::Center);
        self.select(Selected::Commit(id.clone()), cx);
        true
    }

    /// After more of the log arrived: scrolls to the commit being revealed, or reads on.
    fn continue_reveal(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.pending_reveal.clone() else {
            return;
        };
        // The user moved on to another commit meanwhile.
        if self.selected.as_ref() != Some(&Selected::Commit(id.clone())) {
            self.pending_reveal = None;
            return;
        }
        if self.scroll_to_commit(&id, cx) || !self.has_more {
            self.pending_reveal = None;
        } else {
            self.load_more(cx);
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

/// `text` with the matches of the search `query` marked by a `mark` background.
fn marked(text: &str, query: Option<&str>, mark: gpui_kit::Hsla) -> gpui_kit::StyledText {
    let ranges = query.map_or_else(Vec::new, |query| commits::find_matches(text, query));
    let styled = gpui_kit::StyledText::new(text.to_owned());
    if ranges.is_empty() {
        return styled;
    }
    styled.with_highlights(ranges.into_iter().map(|range| {
        (
            range,
            gpui_kit::HighlightStyle {
                background_color: Some(mark),
                ..Default::default()
            },
        )
    }))
}

fn commit_menu(
    menu: PopupMenu,
    id: CommitId,
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
    view: &Entity<HistoryView>,
) -> PopupMenu {
    // Every item has an icon, like the ref submenus at the top.
    let operation_item = |icon: Ph, label: String, operation: Operation| {
        let view = view.clone();
        PopupMenuItem::new(label)
            .icon(icon)
            .on_click(move |_, window, cx| {
                view.read(cx).run(operation.clone(), window, cx);
            })
    };
    let short = id.short(7).to_owned();

    let new_branch = {
        let view = view.clone();
        let id = id.clone();
        PopupMenuItem::new(fl!("menu-commit-new-branch"))
            .icon(Ph::GitBranch)
            .on_click(move |_, window, cx| {
                let history = view.read(cx);
                let (repo, refs) = (history.repo.clone(), history.refs.clone());
                super::branch_dialog::open(repo, refs.as_ref(), Some(id.0.clone()), window, cx);
            })
    };
    let new_tag = {
        let view = view.clone();
        let id = id.clone();
        let short = short.clone();
        PopupMenuItem::new(fl!("menu-commit-new-tag"))
            .icon(Ph::Tag)
            .on_click(move |_, window, cx| {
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
        move || {
            let (view, id) = (view.clone(), id.clone());
            PopupMenuItem::new(fl!("menu-commit-interactive-rebase"))
                .icon(Ph::List)
                .on_click(move |_, window, cx| {
                    let repo = view.read(cx).repo.clone();
                    super::rebase::open(repo, id.clone(), window, cx);
                })
        }
    };
    let save_patch = {
        let view = view.clone();
        let id = id.clone();
        PopupMenuItem::new(fl!("menu-commit-save-patch"))
            .icon(Ph::DownloadSimple)
            .on_click(move |_, window, cx| {
                let repo = view.read(cx).repo.clone();
                super::patch::save_commit(repo, id.clone(), window, cx);
            })
    };
    let compare_item = |label: String, with: super::compare::CompareWith| {
        let view = view.clone();
        let id = id.clone();
        PopupMenuItem::new(label)
            .icon(Ph::GitDiff)
            .on_click(move |_, window, cx| {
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
        crate::hosting::commit_url(
            remote.fetch_url.as_deref()?,
            &id.0,
            super::host_services(cx),
        )
    });
    let open_in_browser = web_url.map(|url| {
        PopupMenuItem::new(fl!("menu-commit-open-in-browser"))
            .icon(Ph::ArrowSquareOut)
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
        PopupMenuItem::new(fl!("menu-commit-copy-sha"))
            .icon(Ph::Copy)
            .on_click(move |_, window, cx| {
                super::copy_to_clipboard(id.0.clone(), window, cx);
            })
    };
    let copy_info = {
        let view = view.clone();
        let id = id.clone();
        PopupMenuItem::new(fl!("menu-commit-copy-info"))
            .icon(Ph::Copy)
            .action(Box::new(CopyCommitInfo))
            .on_click(move |_, window, cx| {
                if let Some(info) = view.read(cx).info_of(&id) {
                    super::copy_to_clipboard(info, window, cx);
                }
            })
    };
    let bisect_items = view.read(cx).bisecting.then(|| {
        let item = |label: String, step: crate::bisect::Step| {
            let view = view.clone();
            let id = id.clone();
            PopupMenuItem::new(label).on_click(move |_, window, cx| {
                let history = view.read(cx);
                let handle = history.repo.clone();
                super::repo_view::run_bisect(
                    handle,
                    true,
                    view.downgrade(),
                    step,
                    Some(id.0.clone()),
                    window,
                    cx,
                );
            })
        };
        (
            item(fl!("bisect-mark-good"), crate::bisect::Step::Good),
            item(fl!("bisect-mark-bad"), crate::bisect::Step::Bad),
        )
    });
    let copy_message = {
        let view = view.clone();
        let id = id.clone();
        PopupMenuItem::new(fl!("menu-commit-copy-message"))
            .icon(Ph::Copy)
            .on_click(move |_, window, cx| {
                if let Some(message) = view.read(cx).message_of(&id) {
                    super::copy_to_clipboard(message, window, cx);
                }
            })
    };
    let rebase_menu = rebase_submenu(view, &id, cx);
    let head = super::repo_view::head_name(view.read(cx).refs.as_ref());
    let is_head_commit = view.read(cx).head_commit.as_ref() == Some(&id);
    let menu = ref_submenus(menu, view, &id, window, cx);
    menu.item(new_branch)
        .item(new_tag)
        .submenu_with_icon(
            Some(Icon::new(Ph::List)),
            fl!("menu-commit-interactive-rebase-submenu"),
            window,
            cx,
            move |sub, _, _| rebase_menu(sub.item(interactive_rebase())),
        )
        .separator()
        .item(operation_item(
            Ph::Check,
            fl!("menu-commit-checkout"),
            Operation::Checkout {
                target: id.0.clone(),
            },
        ))
        // Merging or rebasing the current branch onto its own tip does nothing.
        .when(!is_head_commit, |menu| {
            menu.item(operation_item(
                Ph::GitMerge,
                fl!("menu-commit-merge", head = head.as_str()),
                Operation::Merge {
                    rev: id.0.clone(),
                    no_ff: false,
                    squash: false,
                },
            ))
            .item(operation_item(
                Ph::GitBranch,
                fl!("menu-commit-rebase", head = head.as_str()),
                Operation::Rebase { onto: id.0.clone() },
            ))
        })
        .item(operation_item(
            Ph::GitCommit,
            fl!("menu-commit-cherry-pick"),
            Operation::CherryPick { id: id.clone() },
        ))
        .item(operation_item(
            Ph::ArrowCounterClockwise,
            fl!("menu-commit-revert"),
            Operation::Revert { id: id.clone() },
        ))
        .separator()
        .item(save_patch)
        .item(compare_worktree)
        .item(compare_head)
        .when_some(compare_selected, |menu, item| menu.item(item))
        .separator()
        .when_some(bisect_items, |menu, (good, bad)| {
            menu.item(good).item(bad).separator()
        })
        .item(copy_sha)
        .item(copy_info)
        .item(copy_message)
        .when_some(open_in_browser, |menu, item| menu.item(item))
        // Moving the branch last, on its own: it can throw work away.
        .separator()
        .submenu_with_icon(
            Some(Icon::new(Ph::ArrowUUpLeft)),
            fl!("menu-commit-reset", head = head.as_str()),
            window,
            cx,
            move |sub, _, _| {
                sub.item(reset_item(fl!("menu-commit-reset-soft"), ResetMode::Soft))
                    .item(reset_item(fl!("menu-commit-reset-mixed"), ResetMode::Mixed))
                    .separator()
                    .item(reset_item(fl!("menu-commit-reset-hard"), ResetMode::Hard).danger())
            },
        )
}

/// The refs on commit `id` (branches, remote branches, tags), each a submenu with what
/// the sidebar offers for it, followed by a separator; nothing when there are none.
fn ref_submenus(
    mut menu: PopupMenu,
    view: &Entity<HistoryView>,
    id: &CommitId,
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    let history = view.read(cx);
    let Some(repo_view) = history.repo_view.upgrade() else {
        return menu;
    };
    let Some(refs) = history.refs.clone() else {
        return menu;
    };
    let labels = history.labels.get(id).cloned().unwrap_or_default();
    let head_branch = match &refs.head {
        tenon_model::Head::Branch(name) => Some(name.clone()),
        _ => None,
    };
    let remotes: Vec<String> = refs.remotes.iter().map(|r| r.name.clone()).collect();
    let mut any = false;
    for label in labels {
        // A local branch's badge also stands for its remote branch at the same commit.
        let names: Vec<(commits::RefKind, String)> = match label.kind {
            commits::RefKind::Head | commits::RefKind::Branch => {
                let mut names = Vec::new();
                if refs.branches.iter().any(|branch| branch.name == label.name) {
                    names.push((commits::RefKind::Branch, label.name.clone()));
                }
                names.extend(
                    label
                        .in_sync_remote
                        .iter()
                        .map(|remote| (commits::RefKind::Remote, remote.clone())),
                );
                names
            }
            commits::RefKind::Remote | commits::RefKind::Tag => vec![(label.kind, label.name)],
            commits::RefKind::Stash => Vec::new(),
        };
        for (kind, name) in names {
            let repo_view = repo_view.clone();
            any = true;
            match kind {
                commits::RefKind::Branch => {
                    let is_head = head_branch.as_deref() == Some(name.as_str());
                    let icon = Some(gpui_kit::component::Icon::new(Ph::GitBranch));
                    menu = menu.submenu_with_icon(
                        icon,
                        name.clone(),
                        window,
                        cx,
                        move |sub, window, cx| {
                            super::repo_view::branch_menu(
                                sub, &repo_view, &name, is_head, window, cx,
                            )
                        },
                    );
                }
                commits::RefKind::Remote => {
                    let Some(branch) = refs
                        .remote_branches
                        .iter()
                        .find(|branch| format!("{}/{}", branch.remote, branch.name) == name)
                    else {
                        continue;
                    };
                    let (remote, branch) = (branch.remote.clone(), branch.name.clone());
                    let icon = Some(gpui_kit::component::Icon::new(Ph::Cloud));
                    menu = menu.submenu_with_icon(
                        icon,
                        name.clone(),
                        window,
                        cx,
                        move |sub, _, cx| {
                            super::repo_view::remote_branch_menu(
                                sub, &repo_view, &remote, &branch, cx,
                            )
                        },
                    );
                }
                _ => {
                    let remotes = remotes.clone();
                    let icon = Some(gpui_kit::component::Icon::new(Ph::Tag));
                    menu =
                        menu.submenu_with_icon(icon, name.clone(), window, cx, move |sub, _, _| {
                            super::repo_view::tag_menu(sub, &repo_view, &name, &remotes)
                        });
                }
            }
        }
    }
    if any { menu.separator() } else { menu }
}

/// The quick actions of the Interactive Rebase submenu for commit `id`, after the item
/// that opens the dialog. Merge and root commits get none: a rebase would flatten or
/// cannot reach them.
fn rebase_submenu(
    view: &Entity<HistoryView>,
    id: &CommitId,
    cx: &App,
) -> impl Fn(PopupMenu) -> PopupMenu + 'static {
    let history = view.read(cx);
    let parents = |id: &CommitId| {
        history
            .rows
            .iter()
            .find(|row| &row.summary.id == id)
            .map(|row| row.summary.parents.clone())
    };
    // `None` outside: a merge (a rebase would flatten it) or a commit not loaded.
    // `Some(None)` is the root commit.
    let parent: Option<Option<CommitId>> =
        parents(id).and_then(|parents| match parents.as_slice() {
            [] => Some(None),
            [parent] => Some(Some(parent.clone())),
            _ => None,
        });
    // Melding into the parent needs the parent to be an ordinary commit too;
    // `Some(None)` is a parent that is the root commit.
    let grandparent: Option<Option<CommitId>> = parent.clone().flatten().and_then(|parent| {
        parents(&parent).and_then(|parents| match parents.as_slice() {
            [] => Some(None),
            [grandparent] => Some(Some(grandparent.clone())),
            _ => None,
        })
    });
    let is_head = history.head_commit.as_ref() == Some(id);
    let view = view.clone();
    let id = id.clone();
    move |menu: PopupMenu| {
        let Some(parent) = parent.clone() else {
            return menu;
        };
        let melds = grandparent.is_some();
        let item = |label: String, quick: super::rebase::Quick, enabled: bool| {
            let view = view.clone();
            let id = id.clone();
            let parent = parent.clone();
            let grandparent = grandparent.clone();
            PopupMenuItem::new(label)
                .disabled(!enabled)
                .on_click(move |_, window, cx| {
                    let history = view.read(cx);
                    let repo = history.repo.clone();
                    let message = history.message_of(&id).unwrap_or_default();
                    if quick == super::rebase::Quick::Reword && is_head {
                        // `HEAD`'s message changes in place, with local changes around.
                        super::dialogs::prompt_message(
                            window,
                            cx,
                            fl!("commit-reword-title"),
                            message,
                            fl!("commit-reword-ok"),
                            move |message, window, cx| {
                                repo.run(Operation::RewordHead { message }, window, cx)
                                    .detach();
                            },
                        );
                        return;
                    }
                    let target = super::rebase::QuickTarget {
                        commit: id.clone(),
                        parent: parent.clone(),
                        grandparent: grandparent.clone().flatten(),
                        message,
                    };
                    super::rebase::quick(repo, target, quick, window, cx);
                })
        };
        use super::rebase::Quick;
        menu.separator()
            .item(item(fl!("menu-commit-quick-reword"), Quick::Reword, true))
            .item(item(fl!("menu-commit-quick-edit"), Quick::Edit, true))
            .item(item(
                fl!("menu-commit-quick-squash"),
                Quick::SquashIntoParent,
                melds,
            ))
            .item(item(
                fl!("menu-commit-quick-fixup"),
                Quick::FixupIntoParent,
                melds,
            ))
            .separator()
            .item(item(fl!("menu-commit-quick-drop"), Quick::Drop, true).danger())
    }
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
        let checkout = self.checkout_ref(cx);
        let metrics = GraphMetrics::new(window);
        let graph_width = metrics.width(self.max_lanes, window);
        let focused = self.focus.contains_focused(window, cx) || self.search_focused(window, cx);
        let selected_ix = self.selected_index();
        let uncommitted = self.has_uncommitted_row();
        let view = cx.entity();
        // Rows found by a search show where the text matched.
        let query = self.query.as_deref();
        let mark = theme.warning.opacity(0.35);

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
                    .role(Role::ListItem)
                    .aria_selected(is_selected)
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
                        .aria_label(fl!("history-uncommitted", count = self.uncommitted))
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
                        .group("uncommitted-row")
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_color(theme.muted_foreground)
                                .child(fl!("history-uncommitted", count = self.uncommitted)),
                        )
                        // A double click opens Local Changes; the button says so.
                        .child(
                            div()
                                .flex_none()
                                .invisible()
                                .group_hover("uncommitted-row", |this| this.visible())
                                .when(is_selected, |this| this.visible())
                                .child(
                                    Button::new("show-local-changes")
                                        .ghost()
                                        .xsmall()
                                        .label(fl!("history-show-local-changes"))
                                        .on_click(cx.listener(|_, _: &ClickEvent, _, cx| {
                                            cx.stop_propagation();
                                            cx.emit(ShowLocalChanges);
                                        })),
                                ),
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
                    .aria_label(row.summary.summary.clone())
                    .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                        this.focus.focus(window, cx);
                        this.select(Selected::Commit(click_id.clone()), cx);
                        if event.click_count() == 2 {
                            this.check_out(&click_id, window, cx);
                        }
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
                            .children(paint::ref_badges(
                                labels,
                                colors,
                                &theme,
                                3,
                                &format!("row-{}", row.summary.id.0),
                                Some(&checkout),
                            ))
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .when(is_head, |this| this.font_medium())
                                    .child(marked(&row.summary.summary, query, mark)),
                            ),
                    )
                    .child(
                        h_flex()
                            .w(rems(10.))
                            .flex_none()
                            .pl_2()
                            .gap_1p5()
                            // Toned down, so the faces do not outshine the messages.
                            .child(div().flex_none().opacity(0.8).child(super::avatars::avatar(
                                &row.summary.author.name,
                                &row.summary.author.email,
                                super::theme::zoomed(18., cx),
                                cx,
                            )))
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text_color(theme.muted_foreground)
                                    .child(marked(&row.summary.author.name, query, mark)),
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
                            .child(marked(
                                &row.sha,
                                // The search matches ids by their start only.
                                query.filter(|query| {
                                    row.sha.starts_with(&query.trim().to_lowercase())
                                }),
                                mark,
                            )),
                    )
                    .child({
                        let full: SharedString = commits::format_date(&row.summary.author).into();
                        div()
                            .id(ElementId::from(("commit-date", ix)))
                            .w(rems(8.5))
                            .flex_none()
                            .text_right()
                            .text_color(theme.muted_foreground)
                            .tooltip(move |window, cx| Tooltip::new(full.clone()).build(window, cx))
                            .child(row.date.clone())
                    });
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
                        // Borderless: the bar's hairline already frames it.
                        Input::new(&self.search)
                            .small()
                            .appearance(false)
                            .cleanable(true)
                            .prefix(
                                Icon::new(Ph::MagnifyingGlass)
                                    .size_3p5()
                                    .text_color(theme.muted_foreground),
                            ),
                    ),
            )
            .child(div().flex_1().min_h_0().child(list));
        // View > Hide commit details leaves the list alone, at full height.
        let body = if self.view.details_hidden {
            top.into_any_element()
        } else {
            let bottom = self.render_details(window, cx);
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
                )
                .into_any_element()
        };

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
            .on_action(cx.listener(|this, _: &CopyCommitInfo, window, cx| {
                if let Some(Selected::Commit(id)) = this.selected.clone() {
                    this.copy_info(&id, window, cx);
                }
            }))
            .child(body)
    }
}

/// The commit list's ref labels, without tags or stashes when the View menu hides them.
fn shown_labels(refs: &RefsSnapshot, view: &crate::settings::ViewOptions) -> CommitRefs {
    let mut labels = commits::ref_labels(refs);
    if view.hide_tags || view.hide_stashes {
        for list in labels.values_mut() {
            list.retain(|label| match label.kind {
                commits::RefKind::Tag => !view.hide_tags,
                commits::RefKind::Stash => !view.hide_stashes,
                _ => true,
            });
        }
        labels.retain(|_, list| !list.is_empty());
    }
    labels
}

/// The current time in Unix seconds, for the commit list's short dates.
fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs() as i64)
}
