//! The list of a query without filters: the backend keeps the whole graph
//! (`Backend::graph_open`) and the list holds only the rows around the ones in view
//! ([`crate::graph_rows`]), fetched on a background thread as it scrolls. The first rows
//! come with the answer to `graph_open` (milliseconds even on the Linux kernel); the
//! backend says when the whole graph is known and whenever it changes with the refs
//! (`RepoEvent::GraphChanged`), and the list then fetches the changed rows in view.

use std::ops::Range;
use std::sync::Arc;
use std::time::Instant;

use gpui_kit::Context;
use tenon_backend::Backend;
use tenon_model::{CommitId, GraphChange, GraphSessionId, LogQuery, RepoId};

use super::walk::{Walk, lock};
use super::{HistoryView, ListState, Selected, filters};
use crate::graph_rows::{BLOCK, Change, Fetch, GraphRows, ListRows, Row};

/// Lines of the columns the list can draw (as the log walk's rows keep them).
const DRAWN: u32 = 32;
/// Graph changes kept while `graph_open` has not answered yet.
const EARLY_CHANGES: usize = 16;

/// What the list of a graph session keeps besides its rows.
#[derive(Default)]
pub(super) struct GraphList {
    /// The session the shown rows come from, once its `graph_open` answered.
    session: Option<GraphSessionId>,
    /// Changes of a session whose `graph_open` had not answered yet.
    early: Vec<GraphChange>,
    /// A row picked by the keyboard that was not fetched yet; selected once it is.
    select_row: Option<usize>,
    /// The selected commit's row before the last change, for when it is gone after it.
    selected_row: Option<usize>,
}

impl HistoryView {
    /// Opens the graph of `query` in the backend; the rows on screen stay until its first
    /// rows are back.
    pub(super) fn open_graph(
        &mut self,
        revision: u64,
        query: LogQuery,
        search: Option<String>,
        filters: filters::Filters,
        cx: &mut Context<Self>,
    ) {
        let session = Arc::clone(&self.walk.session);
        self.walk = Walk::for_graph(Arc::clone(&session), search, filters);
        self.graph_list = GraphList::default();
        self.has_more = true;
        self.start_skeleton(revision, cx);
        let (backend, repo) = (Arc::clone(&self.repo.backend), self.repo.id);
        let started = Instant::now();
        self.load_task = Some(cx.spawn(async move |this, cx| {
            let opened = cx
                .background_executor()
                .spawn(async move {
                    let opened = backend.graph_open(repo, query, BLOCK as u32, DRAWN)?;
                    let mut shared = lock(&session);
                    if shared.revision == revision {
                        shared.graph = Some(opened.session);
                        Ok(Some(opened))
                    } else {
                        // Replaced meanwhile.
                        drop(shared);
                        close_graph(backend, repo, opened.session);
                        Ok(None)
                    }
                })
                .await;
            let _ = this.update(cx, |this, cx| match opened {
                Ok(Some(opened)) => {
                    tracing::info!(
                        "{}: first {} rows of the history in {:?}",
                        this.repo_name(),
                        opened.rows.len(),
                        started.elapsed()
                    );
                    this.graph_opened(revision, opened, cx);
                }
                Ok(None) => {}
                Err(error) => this.walk_failed(revision, error, cx),
            });
        }));
        cx.emit(super::WalkChanged);
    }

    /// The first rows of the graph of walk `revision` are back.
    fn graph_opened(
        &mut self,
        revision: u64,
        opened: tenon_model::GraphOpened,
        cx: &mut Context<Self>,
    ) {
        if self.revision != revision {
            return;
        }
        self.skeleton_task = None;
        self.show_skeleton = false;
        let old_index = match &self.selected {
            Some(Selected::Commit(id)) => self.rows.position(id),
            _ => None,
        };
        let rows = opened.rows.into_iter().map(Row::from_model).collect();
        let shape = opened
            .shape
            .map(|shape| (to_usize(shape.len), shape.max_lanes as usize));
        let store = GraphRows::opened(opened.version, rows, shape);
        let complete = store.complete();
        self.rows = ListRows::Graph(store);
        self.graph_list.session = Some(opened.session);
        self.query = self.walk.search.clone();
        self.applied = self.walk.filters.clone();
        self.state = ListState::Ready;
        if complete {
            self.graph_complete(self.rows.len());
        }
        let mut early = std::mem::take(&mut self.graph_list.early);
        early.retain(|change| change.session == opened.session);
        early.sort_by_key(|change| change.version);
        for change in early {
            self.apply_graph_change(change, cx);
        }
        self.keep_selection(old_index, cx);
        if let Some(id) = self.pending_reveal.take() {
            self.reveal(id, cx);
        }
        self.fetch_rows(cx);
        cx.emit(super::WalkChanged);
        cx.notify();
    }

    /// The whole graph is known (`len` rows): the walk is over.
    fn graph_complete(&mut self, len: usize) {
        if self.walk.done {
            return;
        }
        self.walk.done = true;
        self.has_more = false;
        self.took = self.load_started.take().map(|start| start.elapsed());
        tracing::info!(
            "{}: whole history graph of {} commits in {:?}",
            self.repo_name(),
            len,
            self.took.unwrap_or_default()
        );
    }

    /// A graph of this repository changed (`RepoEvent::GraphChanged`).
    pub(in crate::ui) fn graph_changed(&mut self, change: GraphChange, cx: &mut Context<Self>) {
        if !self.walk.graph {
            return;
        }
        if self.graph_list.session != Some(change.session) {
            // `graph_open` may not have answered yet.
            if self.graph_list.session.is_none() && self.graph_list.early.len() < EARLY_CHANGES {
                self.graph_list.early.push(change);
            }
            return;
        }
        self.apply_graph_change(change, cx);
        cx.emit(super::WalkChanged);
        cx.notify();
    }

    /// A graph of this repository could not be built (`RepoEvent::GraphFailed`): the
    /// first rows stay, the list says it failed if it has none.
    pub(in crate::ui) fn graph_failed(
        &mut self,
        failure: tenon_model::GraphFailure,
        cx: &mut Context<Self>,
    ) {
        if !self.walk.graph || self.graph_list.session != Some(failure.session) {
            return;
        }
        if self.rows.is_empty() {
            self.walk_failed(self.revision, failure.error, cx);
        } else {
            tracing::warn!("building the history's graph failed: {}", failure.error);
            self.walk.done = true;
            self.has_more = false;
            cx.emit(super::WalkChanged);
            cx.notify();
        }
    }

    fn apply_graph_change(&mut self, change: GraphChange, cx: &mut Context<Self>) {
        let top = self.visible_rows().start;
        if let Some(Selected::Commit(id)) = &self.selected {
            self.graph_list.selected_row = self.rows.position(id);
        }
        let Some(store) = self.rows.graph_mut() else {
            return;
        };
        let version = change.version;
        let len = to_usize(change.shape.len);
        let anchor = store.change(
            Change {
                version,
                len,
                max_lanes: change.shape.max_lanes as usize,
                first_changed: to_usize(change.first_changed),
            },
            top,
        );
        if let Some(anchor) = anchor {
            self.find_anchor(version, anchor, cx);
        }
        self.graph_complete(len);
        self.fetch_rows(cx);
        self.try_commit(cx);
    }

    /// Asks where the commit on top of the view is in graph `version`.
    fn find_anchor(&mut self, version: u64, id: CommitId, cx: &mut Context<Self>) {
        let Some((backend, repo, session)) = self.graph_target() else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let found = cx
                .background_executor()
                .spawn(async move { backend.graph_find(repo, session, id) })
                .await;
            let _ = this.update(cx, |this, cx| {
                let Some(store) = this.rows.graph_mut() else {
                    return;
                };
                match found {
                    Ok(position) => {
                        store.anchor_found(position.version, position.row.map(to_usize));
                    }
                    Err(error) => {
                        tracing::debug!("finding the commit on top failed: {error}");
                        store.anchor_found(version, None);
                    }
                }
                this.fetch_rows(cx);
                this.try_commit(cx);
            });
        })
        .detach();
    }

    /// Takes over a graph change once the rows in view are back, keeping the commit on top
    /// of the view where it was.
    fn try_commit(&mut self, cx: &mut Context<Self>) {
        let visible = self.visible_rows();
        let Some(store) = self.rows.graph_mut() else {
            return;
        };
        let Some(shift) = store.try_commit(visible) else {
            return;
        };
        self.committed(shift, cx);
    }

    /// A change was taken over; the commit on top of the view moved by `shift` rows.
    fn committed(&mut self, shift: isize, cx: &mut Context<Self>) {
        if shift != 0 {
            self.scroll_by_rows(shift);
        }
        self.follow_selection(cx);
        self.fetch_rows(cx);
        cx.notify();
    }

    /// Moves the list by `rows` rows, so the commits in view stay where they are drawn.
    fn scroll_by_rows(&self, rows: isize) {
        let state = self.scroll.0.borrow();
        let Some(size) = state.last_item_size else {
            return;
        };
        let items = self.list_items.max(1);
        let row = size.contents.height / items as f32;
        let base = state.base_handle.clone();
        drop(state);
        let mut offset = base.offset();
        offset.y -= row * rows as f32;
        base.set_offset(offset);
    }

    /// After a change: the selected commit keeps its selection where it moved; a commit
    /// that is gone (amended, rebased) gives way to the one now in its row.
    fn follow_selection(&mut self, cx: &mut Context<Self>) {
        let Some(Selected::Commit(id)) = self.selected.clone() else {
            return;
        };
        if self.rows.position(&id).is_some() {
            return;
        }
        let Some((backend, repo, session)) = self.graph_target() else {
            return;
        };
        let old_row = self.graph_list.selected_row;
        cx.spawn(async move |this, cx| {
            let wanted = id.clone();
            let found = cx
                .background_executor()
                .spawn(async move { backend.graph_find(repo, session, wanted) })
                .await;
            let _ = this.update(cx, |this, cx| {
                let Ok(position) = found else { return };
                if this.selected.as_ref() != Some(&Selected::Commit(id.clone())) {
                    return;
                }
                match position.row.map(to_usize) {
                    Some(row) => {
                        if let Some(store) = this.rows.graph_mut() {
                            store.remember(position.version, id, row);
                        }
                    }
                    None => {
                        this.selected = None;
                        let row = old_row.unwrap_or(0);
                        this.select_row(row.min(this.rows.len().saturating_sub(1)), cx);
                        this.previous = None;
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// After new rows replaced the list: keeps the selection, or selects the first row.
    fn keep_selection(&mut self, old_index: Option<usize>, cx: &mut Context<Self>) {
        match self.selected.clone() {
            Some(Selected::Commit(id)) if self.rows.position(&id).is_none() => {
                self.graph_list.selected_row = old_index;
                self.follow_selection(cx);
            }
            Some(_) => {}
            None => {
                if let Some(first) = self.rows.get(0) {
                    self.select(Selected::Commit(first.id()), cx);
                }
            }
        }
    }

    /// Selects row `row` of the graph (without the uncommitted row), fetching it first if
    /// needed.
    pub(super) fn select_row(&mut self, row: usize, cx: &mut Context<Self>) {
        let offset = usize::from(self.has_uncommitted_row());
        if let Some(id) = self.rows.get(row).map(|row| row.id()) {
            self.graph_list.select_row = None;
            self.select(Selected::Commit(id), cx);
        } else if row < self.rows.len() {
            self.graph_list.select_row = Some(row);
        }
        self.scroll
            .scroll_to_item(row + offset, gpui_kit::ScrollStrategy::Nearest);
        cx.notify();
    }

    /// A commit that is not among the fetched rows: asks the backend for its row, then
    /// scrolls there. One the graph does not show keeps only its details.
    pub(super) fn reveal_in_graph(&mut self, id: CommitId, cx: &mut Context<Self>) {
        let Some((backend, repo, session)) = self.graph_target() else {
            // The graph is still opening; tried again when it is open.
            self.pending_reveal = Some(id);
            return;
        };
        cx.spawn(async move |this, cx| {
            let wanted = id.clone();
            let found = cx
                .background_executor()
                .spawn(async move { backend.graph_find(repo, session, wanted) })
                .await;
            let _ = this.update(cx, |this, cx| {
                let Ok(position) = found else { return };
                let Some(row) = position.row.map(to_usize) else {
                    return;
                };
                if this.selected.as_ref() != Some(&Selected::Commit(id.clone())) {
                    return;
                }
                if let Some(store) = this.rows.graph_mut() {
                    store.remember(position.version, id, row);
                }
                let offset = usize::from(this.has_uncommitted_row());
                this.scroll
                    .scroll_to_item(row + offset, gpui_kit::ScrollStrategy::Center);
                cx.notify();
            });
        })
        .detach();
    }

    /// The rows in view, without the uncommitted row.
    fn visible_rows(&self) -> Range<usize> {
        let offset = usize::from(self.has_uncommitted_row());
        self.visible.start.saturating_sub(offset)..self.visible.end.saturating_sub(offset)
    }

    /// The backend, repository and graph session the shown rows come from.
    fn graph_target(&self) -> Option<(Arc<dyn Backend>, RepoId, GraphSessionId)> {
        let session = self.graph_list.session?;
        Some((Arc::clone(&self.repo.backend), self.repo.id, session))
    }

    /// Fetches the rows in view (and around them) the list does not hold yet.
    pub(super) fn fetch_rows(&mut self, cx: &mut Context<Self>) {
        let visible = self.visible_rows();
        let Some((backend, repo, session)) = self.graph_target() else {
            return;
        };
        let Some(store) = self.rows.graph_mut() else {
            return;
        };
        let fetches = store.wanted(visible);
        let revision = self.revision;
        for fetch in fetches {
            let backend = Arc::clone(&backend);
            cx.spawn(async move |this, cx| {
                let range = fetch.rows.start as u64..fetch.rows.end as u64;
                let rows = cx
                    .background_executor()
                    .spawn(async move { backend.graph_rows(repo, session, range) })
                    .await;
                let _ = this.update(cx, |this, cx| this.rows_arrived(revision, fetch, rows, cx));
            })
            .detach();
        }
    }

    fn rows_arrived(
        &mut self,
        revision: u64,
        fetch: Fetch,
        rows: tenon_model::Result<tenon_model::GraphRows>,
        cx: &mut Context<Self>,
    ) {
        if self.revision != revision {
            return;
        }
        let Some(store) = self.rows.graph_mut() else {
            return;
        };
        match rows {
            Ok(rows) => {
                let start = to_usize(rows.start);
                let version = rows.version;
                store.insert(
                    version,
                    start,
                    rows.rows.into_iter().map(Row::from_model).collect(),
                );
                if store.changing() {
                    self.try_commit(cx);
                }
            }
            Err(error) => {
                tracing::warn!("fetching history rows failed: {error}");
                if let Some(shift) = store.failed(&fetch) {
                    self.committed(shift, cx);
                }
            }
        }
        if let Some(row) = self.graph_list.select_row
            && let Some(id) = self.rows.get(row).map(|row| row.id())
        {
            self.graph_list.select_row = None;
            self.select(Selected::Commit(id), cx);
        }
        cx.notify();
    }
}

/// Ends graph session `session` without waiting for it.
pub(super) fn close_graph(backend: Arc<dyn Backend>, repo: RepoId, session: GraphSessionId) {
    let spawned = std::thread::Builder::new()
        .name("tenon-graph-close".into())
        .spawn(move || {
            if let Err(error) = backend.graph_close(repo, session) {
                tracing::debug!("closing a graph session failed: {error}");
            }
        });
    if let Err(error) = spawned {
        tracing::warn!("could not close a graph session: {error}");
    }
}

fn to_usize(value: u64) -> usize {
    usize::try_from(value).unwrap_or(usize::MAX)
}
