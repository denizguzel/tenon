//! All Commits: the commit list with its graph, and the details of the selected commit
//! (message, changed files with their diff, file tree). See `docs/DESIGN.md`.

mod card;
mod details;
mod filters;
mod graph_walk;
mod menus;
mod paint;
mod walk;

// The title bar's task indicator reads `HistoryView::walk_progress` and listens for
// `WalkChanged`.
pub(super) use walk::WalkChanged;

use std::ops::Range;
use std::rc::Rc;
use std::time::Duration;

use crate::ui::icons::Ph;
use gpui_kit::TestSupportExt as _;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _, StyledExt as _, Theme,
    button::{Button, ButtonVariants as _},
    h_flex,
    input::{Input, InputEvent, InputState},
    menu::ContextMenuExt as _,
    resizable::{resizable_panel, v_resizable},
    skeleton::Skeleton,
    tooltip::Tooltip,
    v_flex,
};
use gpui_kit::{
    AnyElement, App, AppContext as _, ClickEvent, Context, ElementId, Entity, EventEmitter,
    FocusHandle, Focusable, InteractiveElement as _, IntoElement, KeyBinding, MouseButton,
    MouseMoveEvent, ParentElement as _, Render, Role, ScrollEvent, StatefulInteractiveElement as _,
    Styled as _, Subscription, Task, UniformListScrollHandle, Window, actions, div,
    prelude::FluentBuilder as _, rems, uniform_list,
};
use tenon_model::{CommitId, Error, LogOrder, LogQuery, Operation, RefsSnapshot, RepoStatus};

use super::dialogs;
use super::repo::RepoHandle;
use super::theme::TenonColors;
use crate::commits::{self, CommitRefs};
use crate::graph::GraphRow;
use crate::graph_rows::{ListRows, RowRef};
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
        KeyBinding::new(crate::ui::primary!("f"), FocusSearch, context),
        KeyBinding::new(crate::ui::primary!("shift-c"), CopyCommitInfo, context),
    ]
}

/// Rows past the last visible one a reload of the same query reads before it replaces
/// the list, so the rows on screen stay where they are.
const PREFETCH: usize = 60;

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

    /// The commits listed: the rows around the ones in view of a graph the backend keeps
    /// ([`crate::graph_rows`]), or every row of a filtered log in compact form
    /// ([`crate::log_rows`]).
    rows: ListRows,
    /// The repository has a commit-graph file, so queries without filters use a graph the
    /// backend keeps ([`graph_walk`]) instead of a walk.
    commit_graph: bool,
    /// The state of a graph session's list besides its rows.
    graph_list: graph_walk::GraphList,
    /// The walk filling `rows` has more to read.
    has_more: bool,
    state: ListState,
    /// Bumped by every reload; results of older requests are dropped.
    revision: u64,
    /// The walk of the log that fills the list; see [`walk`].
    walk: walk::Walk,
    /// The list rows last drawn, so a reload knows how many are on screen and a graph
    /// which rows to fetch.
    visible: Range<usize>,
    /// The list's rows (with the uncommitted and footer rows) when it was last drawn.
    list_items: usize,
    /// A commit to scroll to once the log is read far enough to contain it (a click on an
    /// old branch or tag in the sidebar).
    pending_reveal: Option<CommitId>,
    /// Whether the skeleton rows show (the first load took longer than 150 ms).
    show_skeleton: bool,
    load_task: Option<Task<()>>,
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

    /// What the chips under the search box select, and what the loaded rows were read
    /// with.
    filters: filters::Filters,
    applied: filters::Filters,
    chip_open: Option<filters::Chip>,
    /// The chip a click outside its panel just closed, and when.
    chip_closed: Option<(filters::Chip, std::time::Instant)>,
    /// Where each chip (in `Chip::ALL`'s order) is in the window, so the open one's panel
    /// can be drawn at the view's root: inside the list pane it would be squeezed into it.
    chip_bounds: filters::ChipBounds,
    /// The hover card of the commit under the pointer.
    card: card::HoverCard,
    /// The Author panel's list, with a search box, and the File type and Path inputs.
    authors: Vec<tenon_model::AuthorCommits>,
    authors_task: Option<Task<()>>,
    author_strip: filters::AuthorStrip,
    author_search: Entity<InputState>,
    type_input: Entity<InputState>,
    path_input: Entity<InputState>,
    /// When the running reload started, and how long the last one took.
    load_started: Option<std::time::Instant>,
    took: Option<Duration>,

    selected: Option<Selected>,
    /// The selection before the current one: a right click selects the row it is on, and
    /// "Compare with" offers the commit selected before.
    previous: Option<Selected>,
    tab: DetailTab,
    details: Option<details::Details>,
    diff: Entity<gpui_kit::component::diff::DiffState>,
    /// The keyboard's line cursor in the diff.
    diff_keys: super::diff_view::DiffKeys,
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
impl EventEmitter<WalkChanged> for HistoryView {}

impl Focusable for HistoryView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl HistoryView {
    /// The panes F6 moves between, in order: the commit list, the search, the selected
    /// file's diff (when one shows).
    pub(super) fn pane_focuses(&self, cx: &App) -> Vec<FocusHandle> {
        let diff = (self.tab == DetailTab::Changes
            && self
                .details
                .as_ref()
                .is_some_and(|details| details.shows_text_diff()))
        .then(|| gpui_kit::Focusable::focus_handle(self.diff.read(cx), cx));
        [self.focus.clone(), self.search.focus_handle(cx)]
            .into_iter()
            .chain(diff)
            .collect()
    }
}

impl HistoryView {
    /// `commit_graph`: the repository has a commit-graph file (otherwise
    /// [`Self::commit_graph_written`] says when it has).
    pub(super) fn new(
        repo: RepoHandle,
        commit_graph: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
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
        let author_search =
            cx.new(|cx| InputState::new(window, cx).placeholder(fl!("history-author-placeholder")));
        let type_input =
            cx.new(|cx| InputState::new(window, cx).placeholder(fl!("history-type-placeholder")));
        let path_input =
            cx.new(|cx| InputState::new(window, cx).placeholder(fl!("history-path-placeholder")));
        let author_events = cx.subscribe_in(&author_search, window, |_, _, event, _, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        });
        let type_events = cx.subscribe_in(&type_input, window, |this, _, event, window, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                this.add_typed_file_type(window, cx);
            }
        });
        let path_events = cx.subscribe_in(&path_input, window, |this, _, event, _, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                this.apply_typed_path(cx);
            }
        });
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
            rows: ListRows::default(),
            commit_graph,
            graph_list: Default::default(),
            has_more: false,
            state: ListState::Loading,
            revision: 0,
            walk: Default::default(),
            visible: 0..0,
            list_items: 0,
            pending_reveal: None,
            show_skeleton: false,
            load_task: None,
            skeleton_task: None,
            refs: None,
            labels: Rc::default(),
            head_commit: None,
            uncommitted: 0,
            bisecting: false,
            search,
            query: None,
            search_task: None,
            filters: Default::default(),
            applied: Default::default(),
            chip_open: None,
            chip_closed: None,
            chip_bounds: Default::default(),
            card: Default::default(),
            authors: Vec::new(),
            authors_task: None,
            author_strip: Default::default(),
            author_search,
            type_input,
            path_input,
            load_started: None,
            took: None,
            selected: None,
            previous: None,
            order: log_order(cx),
            view: super::view_options(cx),
            tips: Default::default(),
            tab: DetailTab::Changes,
            details: None,
            diff,
            diff_keys: super::diff_view::DiffKeys::default(),
            diff_options: super::diff_settings::options(cx),
            _subscriptions: vec![
                search_events,
                author_events,
                type_events,
                path_events,
                cx.observe_global::<super::ViewState>(|this, cx| this.view_changed(cx)),
                cx.observe_global::<super::repo_view::BranchViews>(|this, cx| {
                    if this.effective_tips(cx) != this.tips {
                        this.reload(cx);
                    }
                }),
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
        // A graph the backend keeps follows the refs by itself.
        let follows = self.walk.graph;
        if (tips_changed && !follows) || self.branch_tips(cx) != self.tips {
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
        let row = self.rows.get(self.rows.position(id)?)?;
        let message = self.message_of(id)?;
        Some(commits::commit_info(&id.0, &row.signature(), &message))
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

    /// The log's starting points: the Branch chip's branch if there is one, otherwise the
    /// sidebar's filter.
    fn effective_tips(&self, cx: &App) -> (Vec<String>, Vec<String>) {
        match &self.filters.branch {
            Some(branch) => (vec![branch.clone()], Vec::new()),
            None => self.branch_tips(cx),
        }
    }

    /// The log query for `filters`; a log session reads it from the start to the end.
    fn make_query(
        &self,
        filters: &filters::Filters,
        search: Option<String>,
        tips: (Vec<String>, Vec<String>),
        cx: &App,
    ) -> LogQuery {
        LogQuery {
            offset: 0,
            limit: 0,
            path: filters.path.clone(),
            search,
            order: log_order(cx),
            only: tips.0,
            hidden: tips.1,
            first_parent: self.view.first_parent,
            reflog: self.view.lost_commits,
            authors: filters.authors.clone(),
            since: filters.time.since(now()),
            until: None,
            file_types: filters.file_types.clone(),
            search_in: filters.search_in,
        }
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
        if self.search_text(cx) != self.query || self.filters != self.applied {
            self.reload(cx);
        }
    }

    // Selection

    /// The number of list rows: the synthetic uncommitted row first, if shown.
    fn has_uncommitted_row(&self) -> bool {
        self.uncommitted > 0 && self.query.is_none() && !self.applied.narrows()
    }

    fn row_count(&self) -> usize {
        self.rows.len() + usize::from(self.has_uncommitted_row())
    }

    fn selected_index(&self) -> Option<usize> {
        let offset = usize::from(self.has_uncommitted_row());
        match self.selected.as_ref()? {
            Selected::Uncommitted => self.has_uncommitted_row().then_some(0),
            Selected::Commit(id) => self.rows.position(id).map(|ix| ix + offset),
        }
    }

    fn selection_at(&self, index: usize) -> Option<Selected> {
        let offset = usize::from(self.has_uncommitted_row());
        if index < offset {
            return Some(Selected::Uncommitted);
        }
        self.rows
            .get(index - offset)
            .map(|row| Selected::Commit(row.id()))
    }

    fn select(&mut self, selected: Selected, cx: &mut Context<Self>) {
        if self.selected.as_ref() == Some(&selected) {
            return;
        }
        self.previous = self.selected.replace(selected.clone());
        if let (Selected::Commit(id), Some(rows)) = (&selected, self.rows.graph_mut()) {
            rows.pin(id);
        }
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
        } else if self.rows.graph().is_some() {
            // Not fetched yet: selected once it is.
            let offset = usize::from(self.has_uncommitted_row());
            if let Some(row) = index.checked_sub(offset) {
                self.select_row(row, cx);
            }
        }
    }

    /// Selects a commit and scrolls it into the middle of the list. A commit further back
    /// than the loaded rows shows its details at once, and the list scrolls to it when the
    /// walk reaches it; one the log does not contain (a stash, a hidden branch) keeps only
    /// its details.
    pub(super) fn reveal(&mut self, id: CommitId, cx: &mut Context<Self>) {
        self.pending_reveal = None;
        if self.scroll_to_commit(&id, cx) {
            return;
        }
        self.select(Selected::Commit(id.clone()), cx);
        if self.walk.graph {
            self.reveal_in_graph(id, cx);
        } else if self.walking() {
            self.pending_reveal = Some(id);
        }
    }

    /// Selects `id` and centers it, if it is loaded.
    fn scroll_to_commit(&mut self, id: &CommitId, cx: &mut Context<Self>) -> bool {
        let offset = usize::from(self.has_uncommitted_row());
        let Some(ix) = self.rows.position(id) else {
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
        if self.scroll_to_commit(&id, cx) || !self.walking() {
            self.pending_reveal = None;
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
            let row = self.rows.get(self.rows.position(id)?)?;
            Some(row.summary().to_owned())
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

impl HistoryView {
    // Rendering

    fn render_rows(
        &mut self,
        range: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        self.visible = range.clone();
        // A graph's rows in view that are not fetched yet.
        self.fetch_rows(cx);
        let theme = cx.theme().clone();
        let metrics = GraphMetrics::new(window);
        let offset = usize::from(self.has_uncommitted_row());
        // The graph cells of the commits in view: for a log read here laid out again from
        // the copy of the layout before them.
        let first = range.start.saturating_sub(offset);
        let graph = self
            .rows
            .cells(first..range.end.saturating_sub(offset).max(first));
        let paint = RowPaint {
            colors: TenonColors::get(cx),
            checkout: self.checkout_ref(cx),
            metrics,
            graph_width: metrics.width(self.rows.max_lanes(), window),
            focused: self.focus.contains_focused(window, cx) || self.search_focused(window, cx),
            selected_ix: self.selected_index(),
            uncommitted: self.has_uncommitted_row(),
            // Rows found by a search show where the text matched.
            query: self.query.as_deref(),
            mark: theme.warning.opacity(0.35),
            theme,
        };
        let view = cx.entity();
        let count = self.row_count();
        range
            .map(|ix| {
                if ix >= count {
                    return self.render_footer(ix, cx);
                }
                let cell = ix
                    .checked_sub(offset)
                    .and_then(|row| graph.get(row.checked_sub(first)?))
                    .cloned()
                    .flatten();
                self.render_row(ix, cell, &paint, &view, cx)
            })
            .collect()
    }

    /// The row at list position `ix`: the uncommitted changes row, a commit, or an empty
    /// row for a commit that is not loaded yet.
    fn render_row(
        &self,
        ix: usize,
        cell: Option<GraphRow>,
        paint: &RowPaint<'_>,
        view: &Entity<Self>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = &paint.theme;
        let is_selected = paint.selected_ix == Some(ix);
        let fill = if is_selected {
            if paint.focused {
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

        if paint.uncommitted && ix == 0 {
            return self.render_uncommitted_row(base, behind, is_selected, paint, cx);
        }
        let row_ix = ix - usize::from(paint.uncommitted);
        let (Some(row), Some(cell)) = (self.rows.get(row_ix), cell) else {
            // A graph's row being fetched.
            return if self.walk.graph {
                base.px_2()
                    .gap_3()
                    .child(Skeleton::new().w_4().h_3())
                    .child(Skeleton::new().w(rems(14. + (ix % 3) as f32 * 8.)).h_3())
                    .child(div().flex_1())
                    .child(Skeleton::new().w(rems(6.)).h_3())
                    .into_any_element()
            } else {
                base.into_any_element()
            };
        };
        let id = row.id();
        let summary = row.summary();
        let is_head = self.head_commit.as_ref() == Some(&id);
        let dot = if is_head {
            DotStyle::Head
        } else if cell.is_merge {
            DotStyle::Merge
        } else {
            DotStyle::Normal
        };
        let labels = self.labels.get(&id).map(Vec::as_slice).unwrap_or_default();
        let click_id = id.clone();
        let menu_id = id.clone();
        let menu_view = view.clone();
        let right_click_id = id.clone();
        let move_id = id.clone();
        let leave_id = id.clone();
        let element = base
            .test_support()
            .on_mouse_move(cx.listener(move |this, event: &MouseMoveEvent, _, cx| {
                if event.pressed_button.is_none() {
                    this.card_pointer(&move_id, event.position, cx);
                }
            }))
            .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                if !*hovered {
                    this.card_left(&leave_id, cx);
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| this.card_dismiss(cx)),
            )
            .aria_label(summary.to_owned())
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
                    this.card_dismiss(cx);
                    this.focus.focus(window, cx);
                    this.select(Selected::Commit(right_click_id.clone()), cx);
                }),
            )
            .child(paint::graph_cell(
                cell,
                dot,
                paint.metrics,
                paint.graph_width,
                paint.colors,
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
                        paint.colors,
                        theme,
                        3,
                        &format!("row-{}", id.0),
                        Some(&paint.checkout),
                    ))
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .when(is_head, |this| this.font_medium())
                            .child(marked(summary, paint.query, paint.mark)),
                    ),
            )
            .child(author_cell(&row, paint, cx))
            .child(sha_cell(&row, paint))
            .child(date_cell(&id, &row, theme));
        div()
            .id(ElementId::from(("commit-menu", ix)))
            .w_full()
            .child(element)
            .context_menu(move |menu, window, cx| {
                let view = menu_view.clone();
                let id = menu_id.clone();
                menus::commit_menu(menu, id, window, cx, &view)
            })
            .into_any_element()
    }

    /// The row on top that stands for the uncommitted changes; a double click opens Local
    /// Changes, and the button says so.
    fn render_uncommitted_row(
        &self,
        base: gpui_kit::Stateful<gpui_kit::Div>,
        behind: gpui_kit::Hsla,
        is_selected: bool,
        paint: &RowPaint<'_>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = &paint.theme;
        let (column, color) = self
            .head_commit
            .as_ref()
            .and_then(|id| self.rows.position(id))
            .and_then(|ix| self.rows.cells(ix..ix + 1).pop().flatten())
            .map_or((0, 0), |row| (row.column, row.color));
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
        base.test_support()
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
                paint.metrics,
                paint.graph_width,
                paint.colors,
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
            .into_any_element()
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
            // A search that has not found anything yet: the banner says how far it is.
            ListState::Ready if self.row_count() == 0 && self.walking() => div().into_any_element(),
            ListState::Ready if self.row_count() == 0 => {
                if self.query.is_some() || self.applied.narrows() {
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
                // The footer row comes last.
                self.list_items = self.row_count() + usize::from(!self.rows.is_empty());
                super::scroll::with_scrollbar(
                    uniform_list(
                        "history-commits",
                        self.list_items,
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
        let chips = self.render_chips(cx);
        let author_strip = self.render_author_strip(cx);
        let chip_panel = self.render_open_panel(window, cx);
        let commit_card = self.render_card(window, cx);
        let result_line = self.render_result_line(cx);
        let banner = self.render_walk_banner(cx);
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
            .child(chips)
            .children(author_strip)
            .children(result_line)
            .children(banner)
            .child(
                div()
                    .id("history-list-area")
                    .flex_1()
                    .min_h_0()
                    .on_scroll(cx.listener(|this, _: &ScrollEvent, _, cx| this.card_reset(cx)))
                    .child(list),
            );
        // View > Hide commit details leaves the list alone, at full height.
        let body = if self.view.details_hidden {
            top.into_any_element()
        } else {
            let bottom = self.render_details(window, cx);
            v_resizable("history-split")
                .on_resize(super::pane_sizes::remember(
                    super::pane_sizes::Pane::HistoryList,
                ))
                .child(
                    resizable_panel()
                        .size(super::pane_sizes::size(
                            super::pane_sizes::Pane::HistoryList,
                            290.,
                            cx,
                        ))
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
            .children(chip_panel)
            .children(commit_card)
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

/// What every row of one render pass shares.
struct RowPaint<'a> {
    theme: Theme,
    colors: TenonColors,
    checkout: paint::CheckoutRef,
    metrics: GraphMetrics,
    graph_width: gpui_kit::Pixels,
    /// The list (or the search box) has the keyboard focus.
    focused: bool,
    selected_ix: Option<usize>,
    uncommitted: bool,
    /// The search text, to mark where it matched.
    query: Option<&'a str>,
    mark: gpui_kit::Hsla,
}

/// The author's avatar and name.
fn author_cell(row: &RowRef<'_>, paint: &RowPaint<'_>, cx: &mut App) -> gpui_kit::Div {
    let (name, email) = (row.author_name(), row.author_email());
    h_flex()
        .w(rems(10.))
        .flex_none()
        .pl_2()
        .gap_1p5()
        // Toned down, so the faces do not outshine the messages.
        .child(div().flex_none().opacity(0.8).child(super::avatars::avatar(
            name,
            email,
            super::theme::zoomed(18., cx),
            cx,
        )))
        .child(
            div()
                .min_w_0()
                .truncate()
                .text_color(paint.theme.muted_foreground)
                .child(marked(name, paint.query, paint.mark)),
        )
}

/// The short id.
fn sha_cell(row: &RowRef<'_>, paint: &RowPaint<'_>) -> gpui_kit::Div {
    let sha = row.short_id(7);
    // The search matches ids by their start only.
    let query = paint
        .query
        .filter(|query| sha.starts_with(&query.trim().to_lowercase()));
    div()
        .w(rems(4.5))
        .flex_none()
        .pl_2()
        .font_family(paint.theme.mono_font_family.clone())
        .text_xs()
        .text_color(paint.theme.muted_foreground)
        .child(marked(&sha, query, paint.mark))
}

/// The relative date, with the full date as a tooltip.
fn date_cell(id: &CommitId, row: &RowRef<'_>, theme: &Theme) -> impl IntoElement {
    let signature = row.signature();
    let short = commits::short_date(&signature, now());
    div()
        .id(ElementId::Name(format!("commit-date-{}", id.0).into()))
        .w(rems(8.5))
        .flex_none()
        .text_right()
        .text_color(theme.muted_foreground)
        .tooltip(move |window, cx| Tooltip::new(commits::format_date(&signature)).build(window, cx))
        .child(short)
}
