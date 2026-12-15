//! Reading the log into the list: one walk per query, streamed chunk by chunk through a
//! backend log session (`Backend::log_start` and `log_next`), with `log_count` for how far
//! it is. The newest commits show at once; the rest arrives in the background while the
//! "Reading history" banner on top of the list and the footer row at its end say how far
//! the walk is.
//!
//! Chunks are turned into compact rows ([`crate::log_rows`]) on a background thread, so
//! the window's thread only appends them.
//!
//! Queries without filters do not walk here: the backend keeps their whole graph and the
//! list fetches the rows it shows ([`super::graph_walk`]), once the repository has a
//! commit-graph file (without one, the walk shows the newest commits sooner).

use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _, StyledExt as _, button::Button, h_flex,
    progress::Progress, v_flex,
};
use gpui_kit::{
    AnyElement, Context, ElementId, InteractiveElement as _, IntoElement, ParentElement as _,
    SharedString, Styled as _, Task, div,
};
use tenon_backend::Backend;
use tenon_model::{Error, GraphSessionId, LogSessionId, RepoId};

use super::{HistoryView, ListState, Selected, filters, log_order};
use crate::graph_rows::ListRows;
use crate::i18n::fl;
use crate::log_rows::{Chunk, Ingest, LogRows};
use crate::ui::icons::Ph;

/// Commits in the first chunk of a new query.
const FIRST: usize = 300;
/// Commits per chunk after the first, while the list is short and once it is long.
const NEXT_SMALL: u32 = 5_000;
const NEXT_LARGE: u32 = 20_000;
/// How long a walk runs before the banner shows, so a short one does not flash it.
const BANNER_DELAY: Duration = Duration::from_millis(400);
/// How long the first chunk may take before the skeleton rows show.
const SKELETON_DELAY: Duration = Duration::from_millis(150);

/// How far a walk of the log is, for the title bar's task indicator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::ui) struct WalkProgress {
    /// Commits gone through so far, listed or not.
    pub(in crate::ui) walked: u64,
    /// Commits the walk goes through in all, once counted.
    pub(in crate::ui) total: Option<u64>,
    /// Rows in the list.
    pub(in crate::ui) loaded: usize,
    /// The list holds the matches of a search or filter, not the whole history.
    pub(in crate::ui) filtered: bool,
}

impl WalkProgress {
    /// Percent done, below 100 until the walk is over; `None` before the count is known.
    pub(in crate::ui) fn percent(&self) -> Option<u8> {
        let total = self.total.filter(|total| *total > 0)?;
        Some((self.walked.saturating_mul(100) / total).min(99) as u8)
    }
}

/// Emitted when a walk starts, advances or ends; [`HistoryView::walk_progress`] says
/// where it is.
pub(in crate::ui) struct WalkChanged;

/// The backend's session of the current walk, shared with the thread that starts it: a
/// session that starts after its walk was replaced (or the view closed) is stopped there,
/// so none is left open.
#[derive(Debug, Default)]
pub(super) struct Session {
    /// The revision of the current walk; `u64::MAX` once the view is gone.
    pub(super) revision: u64,
    id: Option<LogSessionId>,
    /// The graph session behind the list, for queries without filters.
    pub(super) graph: Option<GraphSessionId>,
}

pub(super) type SharedSession = Arc<Mutex<Session>>;

pub(super) fn lock(session: &SharedSession) -> std::sync::MutexGuard<'_, Session> {
    session.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The walk that fills (or refills) the list.
#[derive(Default)]
pub(super) struct Walk {
    /// The backend's session while the walk runs.
    pub(super) session: SharedSession,
    /// The list shows a graph the backend keeps ([`super::graph_walk`]), not a walk.
    pub(super) graph: bool,
    walked: u64,
    total: Option<u64>,
    pub(super) done: bool,
    /// The rows are matches of a search or filter.
    filtered: bool,
    /// The banner shows (the walk has run for [`BANNER_DELAY`]).
    banner: bool,
    /// Rows of this walk not shown yet: a reload of the same query keeps the old rows
    /// until it has read as many as were on screen, so the list does not jump.
    next_rows: Option<LogRows>,
    /// How many rows `next_rows` needs before it replaces the shown ones.
    keep_until: usize,
    /// What the walk reads, applied to the view once its rows show.
    pub(super) search: Option<String>,
    pub(super) filters: filters::Filters,
    count_task: Option<Task<()>>,
    banner_task: Option<Task<()>>,
}

impl Walk {
    /// The state of a list that shows a graph the backend keeps: no walk, done once the
    /// whole graph is known.
    pub(super) fn for_graph(
        session: SharedSession,
        search: Option<String>,
        filters: filters::Filters,
    ) -> Self {
        Self {
            session,
            graph: true,
            search,
            filters,
            ..Self::default()
        }
    }
}

impl HistoryView {
    /// Reads the log from the start for the current search, filters and options. A new
    /// query starts with an empty list; the same query keeps the rows on screen until as
    /// many have been read again.
    pub(super) fn reload(&mut self, cx: &mut Context<Self>) {
        self.order = log_order(cx);
        self.revision += 1;
        let revision = self.revision;
        self.stop_walk();
        let session = Arc::clone(&self.walk.session);
        lock(&session).revision = revision;
        let search = self.search_text(cx);
        let filters = self.filters.clone();
        let same = filters == self.applied && search == self.query && !self.rows.is_empty();
        let keep_until = if same {
            (self.visible.end + super::PREFETCH)
                .max(FIRST)
                .min(self.rows.len())
        } else {
            self.took = None;
            0
        };
        self.tips = self.effective_tips(cx);
        self.load_started = Some(Instant::now());
        let query = self.make_query(&filters, search.clone(), self.tips.clone(), cx);
        let flat = search.is_some() || filters.skips_commits();
        if !flat && self.commit_graph && tenon_backend::graph_handles(&query) {
            self.open_graph(revision, query, search, filters, cx);
            return;
        }
        self.walk = Walk {
            session: Arc::clone(&session),
            filtered: flat,
            next_rows: Some(LogRows::new(flat)),
            keep_until,
            search,
            filters,
            ..Walk::default()
        };
        self.has_more = true;
        self.start_skeleton(revision, cx);
        self.walk.banner_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(BANNER_DELAY).await;
            let _ = this.update(cx, |this, cx| {
                if this.revision == revision && !this.walk.done {
                    this.walk.banner = true;
                    cx.emit(WalkChanged);
                    cx.notify();
                }
            });
        }));

        let (backend, repo) = (Arc::clone(&self.repo.backend), self.repo.id);
        let count_query = query.clone();
        let counter = Arc::clone(&backend);
        let count = cx
            .background_executor()
            .spawn(async move { counter.log_count(repo, count_query) });
        self.walk.count_task = Some(cx.spawn(async move |this, cx| {
            let total = count.await;
            let _ = this.update(cx, |this, cx| {
                if this.revision != revision {
                    return;
                }
                match total {
                    Ok(total) => {
                        this.walk.total = Some(total);
                        if !this.walk.filtered {
                            let rows = usize::try_from(total).unwrap_or(usize::MAX);
                            match (this.walk.next_rows.as_mut(), &mut this.rows) {
                                (Some(next), _) => next.reserve_total(rows),
                                (None, ListRows::Log(shown)) => shown.reserve_total(rows),
                                (None, ListRows::Graph(_)) => {}
                            }
                        }
                        cx.emit(WalkChanged);
                        cx.notify();
                    }
                    Err(error) => tracing::warn!("counting the history failed: {error}"),
                }
            });
        }));

        let first = keep_until.max(FIRST);
        self.load_task = Some(cx.spawn(async move |this, cx| {
            let executor = cx.background_executor().clone();
            let starter = Arc::clone(&backend);
            let started = executor
                .spawn(async move {
                    let id = starter.log_start(repo, query)?;
                    let mut shared = lock(&session);
                    if shared.revision == revision {
                        shared.id = Some(id);
                        Ok(Some(id))
                    } else {
                        // Replaced meanwhile.
                        stop_session(starter, repo, id);
                        Ok(None)
                    }
                })
                .await;
            let session = match started {
                Ok(Some(session)) => session,
                Ok(None) => return,
                Err(error) => {
                    let _ = this.update(cx, |this, cx| this.walk_failed(revision, error, cx));
                    return;
                }
            };
            let next = |limit: u32| {
                let backend = Arc::clone(&backend);
                executor.spawn(async move { backend.log_next(repo, session, limit) })
            };
            let mut ingest = Ingest::new(flat);
            let mut loaded = 0usize;
            let mut pending = Some(next(u32::try_from(first).unwrap_or(u32::MAX)));
            while let Some(request) = pending.take() {
                let chunk = match request.await {
                    Ok(chunk) => chunk,
                    Err(error) => {
                        let _ = this.update(cx, |this, cx| this.walk_failed(revision, error, cx));
                        return;
                    }
                };
                // The walk goes on while this chunk is turned into rows.
                if !chunk.done {
                    let limit = if loaded < NEXT_LARGE as usize {
                        NEXT_SMALL
                    } else {
                        NEXT_LARGE
                    };
                    pending = Some(next(limit));
                }
                let (walked, done) = (chunk.walked, chunk.done);
                let commits = chunk.commits;
                let (back, rows) = executor
                    .spawn(async move {
                        let rows = ingest.chunk(commits);
                        (ingest, rows)
                    })
                    .await;
                ingest = back;
                loaded += rows.len();
                let current = this
                    .update(cx, |this, cx| {
                        this.walk_chunk(revision, rows, walked, done, cx)
                    })
                    .unwrap_or(false);
                if !current {
                    return;
                }
            }
        }));
        cx.emit(WalkChanged);
    }

    /// Shows the skeleton rows if the list is empty and walk `revision` has nothing to show
    /// after [`SKELETON_DELAY`].
    pub(super) fn start_skeleton(&mut self, revision: u64, cx: &mut Context<Self>) {
        if self.rows.is_empty() && !self.show_skeleton {
            self.skeleton_task = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(SKELETON_DELAY).await;
                let _ = this.update(cx, |this, cx| {
                    if this.revision == revision && matches!(this.state, ListState::Loading) {
                        this.show_skeleton = true;
                        cx.notify();
                    }
                });
            }));
        }
    }

    /// Ends the running walk's session and the graph session, if any.
    fn stop_walk(&mut self) {
        let (walk, graph) = {
            let mut shared = lock(&self.walk.session);
            (shared.id.take(), shared.graph.take())
        };
        if let Some(id) = walk {
            stop_session(Arc::clone(&self.repo.backend), self.repo.id, id);
        }
        if let Some(id) = graph {
            super::graph_walk::close_graph(Arc::clone(&self.repo.backend), self.repo.id, id);
        }
    }

    /// The walk's session is over (its last chunk came, or it failed).
    fn session_over(&mut self) {
        lock(&self.walk.session).id = None;
    }

    /// The next chunk of walk `revision` arrived; returns whether the walk is still the
    /// current one.
    fn walk_chunk(
        &mut self,
        revision: u64,
        chunk: Chunk,
        walked: u64,
        done: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.revision != revision {
            return false;
        }
        self.walk.walked = walked;
        if done {
            self.walk.done = true;
            self.session_over();
            self.walk.banner = false;
            self.walk.banner_task = None;
            self.has_more = false;
            self.took = self.load_started.take().map(|start| start.elapsed());
        }
        match self.walk.next_rows.as_mut() {
            Some(next) => {
                next.extend(chunk);
                // A new query shows its first chunk (even an empty one, with the banner);
                // the same query waits until as many rows as were on screen are back.
                if next.len() >= self.walk.keep_until || done {
                    self.show_new_rows(cx);
                }
            }
            None => {
                let start = self.rows.len();
                if let ListRows::Log(rows) = &mut self.rows {
                    rows.extend(chunk);
                }
                self.on_chunk(start..self.rows.len(), cx);
                // A search whose first chunk found nothing selects its first match.
                if start == 0
                    && self.selected.is_none()
                    && let Some(first) = self.rows.get(0)
                {
                    self.select(Selected::Commit(first.id()), cx);
                }
            }
        }
        if self.walk.next_rows.is_none() {
            self.continue_reveal(cx);
        }
        if done && let ListRows::Log(rows) = &self.rows {
            tracing::info!(
                "read the history of {}: {} commits in {:?}, rows take about {} MB",
                self.repo_name(),
                rows.len(),
                self.took.unwrap_or_default(),
                rows.heap_size() / 1_000_000,
            );
        }
        cx.emit(WalkChanged);
        cx.notify();
        true
    }

    /// Replaces the shown rows with the new walk's, keeping the selection where it can.
    fn show_new_rows(&mut self, cx: &mut Context<Self>) {
        let Some(rows) = self.walk.next_rows.take() else {
            return;
        };
        self.skeleton_task = None;
        self.show_skeleton = false;
        // Where the selected commit was, in case a rewrite (rebase, amend) replaced it.
        let listed = |rows: &ListRows, selected: &Option<Selected>| match selected {
            Some(Selected::Commit(id)) => rows.position(id),
            _ => None,
        };
        let old_index = listed(&self.rows, &self.selected);
        let previous_listed = listed(&self.rows, &self.previous).is_some();
        self.rows = ListRows::Log(rows);
        self.query = self.walk.search.clone();
        self.applied = self.walk.filters.clone();
        self.state = ListState::Ready;
        if let Some(total) = self.walk.total.filter(|_| !self.walk.filtered)
            && let ListRows::Log(rows) = &mut self.rows
        {
            rows.reserve_total(usize::try_from(total).unwrap_or(usize::MAX));
        }
        self.on_chunk(0..self.rows.len(), cx);
        if previous_listed && listed(&self.rows, &self.previous).is_none() {
            self.previous = None;
        }
        if let Some(index) = old_index
            && listed(&self.rows, &self.selected).is_none()
            && self.pending_reveal.is_none()
        {
            // Gone from the list: select what took its place, which after a reword or
            // edit is the rewritten commit.
            self.selected = None;
            if let Some(row) = self.rows.get(index.min(self.rows.len().saturating_sub(1))) {
                self.select(Selected::Commit(row.id()), cx);
                self.previous = None;
            }
        }
        if self.selected.is_none()
            && let Some(first) = self.rows.get(0)
        {
            self.select(Selected::Commit(first.id()), cx);
        }
    }

    /// Rows `range` were just added to the list; a range starting at 0 means the list was
    /// replaced (a new walk). Every commit the list holds passes through here exactly once
    /// per walk, so tallies over the loaded commits (such as authors, through
    /// `self.rows.get(ix)`'s `author_number` into `self.rows.authors()`) belong here.
    fn on_chunk(&mut self, range: std::ops::Range<usize>, cx: &mut Context<Self>) {
        let _ = (range, cx);
    }

    pub(super) fn walk_failed(&mut self, revision: u64, error: Error, cx: &mut Context<Self>) {
        if self.revision != revision {
            return;
        }
        self.session_over();
        self.walk.done = true;
        self.walk.banner = false;
        self.has_more = false;
        self.skeleton_task = None;
        self.show_skeleton = false;
        if self.walk.graph {
            tracing::warn!("reading the history's graph failed: {error}");
            self.state = ListState::Failed(error);
        } else if self.walk.next_rows.is_some() {
            tracing::warn!("reading the history failed: {error}");
            self.walk.next_rows = None;
            self.state = ListState::Failed(error);
        } else {
            // The rows read so far stay.
            tracing::warn!("reading more of the history failed: {error}");
        }
        cx.emit(WalkChanged);
        cx.notify();
    }

    /// How far the running walk is; `None` when none runs, or while it has run too
    /// briefly to show (the banner shows from then on too). Changes come with
    /// [`WalkChanged`] events (and `cx.notify()`).
    pub(in crate::ui) fn walk_progress(&self) -> Option<WalkProgress> {
        (self.walk.banner && !self.walk.done).then(|| WalkProgress {
            walked: self.walk.walked,
            total: self.walk.total,
            loaded: self
                .walk
                .next_rows
                .as_ref()
                .map_or(self.rows.len(), LogRows::len),
            filtered: self.walk.filtered,
        })
    }

    /// The repository's name, for the title bar's task indicator.
    pub(in crate::ui) fn repo_name(&self) -> SharedString {
        crate::ui::repo_view::repo_title(&self.repo.path).into()
    }

    /// The backend's commit-graph write ended (`written`: with a file). History without
    /// filters moves to the graph the backend keeps; a walk that is still running starts
    /// over, much faster than the one that started without the file.
    pub(in crate::ui) fn commit_graph_written(&mut self, written: bool, cx: &mut Context<Self>) {
        if !written {
            return;
        }
        self.commit_graph = true;
        if !self.walk.done || (!self.walk.graph && !self.walk.filtered) {
            self.reload(cx);
        }
    }

    /// The walk has more to read (the footer says so).
    pub(super) fn walking(&self) -> bool {
        !self.walk.done
    }

    // Rendering

    /// The "Reading history" banner on top of the list while a long walk runs.
    pub(super) fn render_walk_banner(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.walk.banner || self.walk.done {
            return None;
        }
        let progress = self.walk_progress()?;
        let theme = cx.theme().clone();
        let n = number;
        let line = match (progress.filtered, progress.total) {
            (false, Some(total)) => fl!(
                "history-walk-newest",
                loaded = n(progress.loaded as u64),
                total = n(total)
            ),
            (false, None) => fl!(
                "history-walk-newest-uncounted",
                loaded = n(progress.loaded as u64)
            ),
            (true, Some(total)) => fl!(
                "history-walk-matches",
                count = progress.loaded,
                matches = n(progress.loaded as u64),
                walked = n(progress.walked),
                total = n(total)
            ),
            (true, None) => fl!(
                "history-walk-matches-uncounted",
                count = progress.loaded,
                matches = n(progress.loaded as u64),
                walked = n(progress.walked)
            ),
        };
        let title = if progress.filtered {
            fl!("history-walk-title-search")
        } else {
            fl!("history-walk-title")
        };
        let percent = progress.percent();
        Some(
            h_flex()
                .id("history-walk-banner")
                .flex_none()
                .px_3()
                .py_2()
                .gap_3()
                .items_center()
                .border_b_1()
                .border_color(theme.border)
                .bg(theme.muted.opacity(0.45))
                .child(
                    Icon::new(Ph::ClockCounterClockwise)
                        .size_4()
                        .text_color(theme.muted_foreground),
                )
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .gap_1()
                        .child(
                            h_flex()
                                .gap_2()
                                .items_center()
                                .child(div().flex_none().text_sm().font_medium().child(title))
                                .child(
                                    div()
                                        .min_w_0()
                                        .truncate()
                                        .text_xs()
                                        .text_color(theme.muted_foreground)
                                        .child(line),
                                ),
                        )
                        .child(
                            h_flex()
                                .gap_2()
                                .items_center()
                                .child(
                                    div().flex_1().child(
                                        Progress::new("history-walk-progress")
                                            .xsmall()
                                            .loading(percent.is_none())
                                            .value(f32::from(percent.unwrap_or(0))),
                                    ),
                                )
                                .children(percent.map(|percent| {
                                    div()
                                        .flex_none()
                                        .w(gpui_kit::rems(2.5))
                                        .text_right()
                                        .text_xs()
                                        .text_color(theme.muted_foreground)
                                        .child(fl!("history-walk-percent", percent = percent))
                                })),
                        ),
                )
                .child(
                    Button::new("history-walk-tasks")
                        .outline()
                        .xsmall()
                        .label(fl!("history-walk-view-tasks"))
                        .on_click(|_, window, cx| crate::ui::tasks::show(window, cx)),
                )
                .into_any_element(),
        )
    }

    /// The row after the last commit: how many are loaded and whether more are coming.
    pub(super) fn render_footer(&self, ix: usize, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let count = self.rows.len();
        let shown = number(count as u64);
        let text = match (self.walking(), self.walk.filtered) {
            (true, false) => fl!("history-footer-walking", count = count, shown = shown),
            (true, true) => fl!("history-footer-searching", count = count, shown = shown),
            (false, false) => fl!("history-footer-done", count = count, shown = shown),
            (false, true) => fl!("history-footer-matches", count = count, shown = shown),
        };
        h_flex()
            .id(ElementId::from(("history-footer", ix)))
            .w_full()
            .h_7()
            .justify_center()
            .items_center()
            .text_xs()
            .text_color(theme.muted_foreground)
            .child(text)
            .into_any_element()
    }
}

/// `value` with its digits grouped in thousands, the separator as the language writes it.
pub(super) fn number(value: u64) -> String {
    crate::commits::group_digits(value, &fl!("number-group-separator"))
}

/// Ends log session `session` without waiting for it.
fn stop_session(backend: Arc<dyn Backend>, repo: RepoId, session: LogSessionId) {
    let spawned = std::thread::Builder::new()
        .name("tenon-log-stop".into())
        .spawn(move || {
            if let Err(error) = backend.log_stop(repo, session) {
                tracing::debug!("stopping a log session failed: {error}");
            }
        });
    if let Err(error) = spawned {
        tracing::warn!("could not stop a log session: {error}");
    }
}

impl Drop for HistoryView {
    fn drop(&mut self) {
        // A session still starting stops itself.
        lock(&self.walk.session).revision = u64::MAX;
        self.stop_walk();
    }
}
