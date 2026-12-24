//! One open repository: toolbar, sidebar (views, branches, remotes, tags, stashes) and the
//! active view (Local Changes or All Commits). Keeps the repository's status and refs
//! current from the backend's events and hands them to the views.

use crate::ui::toast::ToastExt as _;
use std::collections::HashSet;
use std::rc::Rc;
use std::sync::Arc;

use crate::ui::icons::Ph;
use gpui_kit::component::{
    h_flex,
    input::{InputEvent, InputState},
    menu::PopupMenu,
    v_flex,
};
use gpui_kit::{
    App, AppContext as _, ClickEvent, Context, Entity, IntoElement, ParentElement as _, Pixels,
    Render, SharedString, Styled as _, Subscription, Task, Window, div,
    prelude::FluentBuilder as _,
};
use tenon_backend::{Backend, Router};
use tenon_kit::controls::ActionButton;
use tenon_kit::feedback::{Banner, Kind};
use tenon_kit::layout::{Split, SplitSize};
use tenon_kit::menu::{Menu, MenuItem};
use tenon_model::{
    CommitId, Error, ErrorKind, Head, LfsCommand, OpId, OpProgress, Operation, RefsSnapshot,
    RepoEvent, RepoInfo, RepoStatus, Result,
};

use super::branch_picker::BranchPicker;
use super::dialogs;
use super::flow;
use super::history::{HistoryView, ShowLocalChanges};
use super::local_changes::{LocalChangesView, PushCommitted};
use super::merge_dialog;
use super::references::ReferencesView;
use super::repo::{RepoHandle, next_op_id};
use super::sync_dialogs;
use crate::i18n::fl;
use crate::settings::BranchView;
use crate::text;

mod bisect;
mod bulk;
mod checkpoint;
mod menus;
mod palette_nav;
mod rail;
mod requested;
mod sidebar;
mod toolbar;
mod worktrees;

pub(super) use menus::{
    branch_menu, head_name, remote_branch_menu, stash_menu, tag_menu, worktree_menu,
};
pub(super) use sidebar::key_bindings;

/// A repository that has just been opened, before it gets a view.
pub(super) struct OpenedRepo {
    handle: RepoHandle,
    events: flume::Receiver<RepoEvent>,
    info: RepoInfo,
    status: RepoStatus,
    refs: Option<RefsSnapshot>,
}

impl OpenedRepo {
    /// Blocking: resolves the backend (possibly starting a WSL agent), opens the repository
    /// and reads its first status and refs.
    pub(super) fn open(router: &Router, path: &str) -> Result<Self> {
        let resolved = router.resolve(path)?;
        let backend = resolved.backend;
        // Subscribe before opening so that no change can slip between the two.
        let events = backend.subscribe();
        let info = backend.open_repo(&resolved.path)?;
        let status = match backend.status(info.id) {
            Ok(status) => status,
            Err(error) => {
                let _ = backend.close_repo(info.id);
                return Err(error);
            }
        };
        let refs = backend
            .refs(info.id)
            .inspect_err(|error| tracing::warn!("cannot read refs: {error}"))
            .ok();
        Ok(Self {
            handle: RepoHandle {
                backend,
                id: info.id,
                path: path.to_owned().into(),
                distro: resolved.distro.map(SharedString::from),
            },
            events,
            info,
            status,
            refs,
        })
    }

    pub(super) fn close_in_background(self) {
        close_in_background(Arc::clone(&self.handle.backend), &self.info);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Mode {
    LocalChanges,
    History,
    References,
}

/// Sidebar sections that can be collapsed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Section {
    Branches,
    Remotes,
    Tags,
    Stashes,
    Submodules,
    Worktrees,
}

/// What a repository view asks of the workspace.
pub(super) enum RepoViewEvent {
    /// Open this path (a submodule or worktree) in a tab.
    Open(String),
    /// Show this path (another worktree of the same repository) in this very tab.
    Switch(String),
}

impl gpui_kit::EventEmitter<RepoViewEvent> for RepoView {}

/// What the status bar shows for this repository.
pub(super) struct StatusLine {
    /// The environment's logo and name.
    pub(super) place: Ph,
    pub(super) location: SharedString,
    /// The branch, what to push and pull, the changes and the last fetch.
    pub(super) summary: crate::sync::SyncSummary,
    pub(super) watch_problem: Option<SharedString>,
    /// The error behind `watch_problem`, whose details a click on it shows.
    pub(super) problem: Option<Error>,
    /// While the repository is watched: how many changes have arrived, so the live dot
    /// blinks once for each.
    pub(super) live: Option<u64>,
    pub(super) progress: Option<SharedString>,
}

/// The sidebar's width in rem, shared by every repository tab; the workspace saves it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct SidebarWidth(pub(super) f32);

impl gpui_kit::Global for SidebarWidth {}

/// Pinned, filtered and hidden branches of every repository and the page it was left
/// on, by path as opened; the workspace saves them.
#[derive(Debug, Clone, Default)]
pub(super) struct BranchViews(pub(super) std::collections::BTreeMap<String, BranchView>);

impl gpui_kit::Global for BranchViews {}

pub(super) fn branch_view(path: &str, cx: &gpui_kit::App) -> BranchView {
    cx.try_global::<BranchViews>()
        .and_then(|views| views.0.get(path).cloned())
        .unwrap_or_default()
}

pub(super) fn update_branch_view(
    path: &str,
    cx: &mut gpui_kit::App,
    update: impl FnOnce(&mut BranchView),
) {
    let mut views = cx.try_global::<BranchViews>().cloned().unwrap_or_default();
    let view = views.0.entry(path.to_owned()).or_default();
    update(view);
    if view.is_empty() {
        views.0.remove(path);
    }
    cx.set_global(views);
}

/// A local branch being dragged in the sidebar; its ghost is the kit's `DragGhost`.
#[derive(Clone)]
struct DraggedBranch(String);

/// Where a dragged branch can land.
enum DropTarget {
    Branch(String),
    Remote(String),
}

/// The full ref name of a local branch.
pub(super) fn local_ref(name: &str) -> String {
    format!("refs/heads/{name}")
}

const SIDEBAR_MIN_REMS: f32 = 12.;
const SIDEBAR_MAX_REMS: f32 = 32.;

pub(super) fn sidebar_width(cx: &gpui_kit::App) -> f32 {
    cx.try_global::<SidebarWidth>()
        .map_or(16., |width| width.0)
        .clamp(SIDEBAR_MIN_REMS, SIDEBAR_MAX_REMS)
}

pub(super) struct RepoView {
    /// The sidebar's width while its edge is dragged; saved to [`SidebarWidth`] when it
    /// is let go.
    sidebar_dragged: Option<f32>,
    /// The menu shown where a branch was dropped (merge, rebase, push), with its dismiss
    /// subscription.
    drop_menu: Option<(
        gpui_kit::Point<gpui_kit::Pixels>,
        Entity<PopupMenu>,
        Subscription,
    )>,
    handle: RepoHandle,
    info: RepoInfo,
    status: RepoStatus,
    refs: Option<RefsSnapshot>,
    mode: Mode,
    local_changes: Entity<LocalChangesView>,
    history: Entity<HistoryView>,
    references: Entity<ReferencesView>,
    filter: Entity<InputState>,
    collapsed: Vec<Section>,
    /// Open branch folders (`feature/…`), by [`crate::ref_tree::TreeRow::Folder`] key.
    expanded_folders: HashSet<String>,
    /// Remotes whose branches are folded away in the sidebar.
    collapsed_remotes: HashSet<String>,
    /// The sidebar's keyboard cursor.
    sidebar_keys: sidebar::SidebarKeys,
    /// The long-running operation shown in the toolbar and status bar, if any.
    running: Option<Running>,
    /// "Commit and push" committed while a fetch or pull ran: push once that ends.
    push_queued: bool,
    /// The toolbar's branch picker while it is open.
    branch_picker: Option<Entity<BranchPicker>>,
    /// The latest problem reported while the repository was open.
    problem: Option<Error>,
    /// Changes reported by the watcher since the view opened.
    changes_seen: u64,
    /// When the last fetch (manual or automatic) started.
    last_fetch: Option<std::time::Instant>,
    /// When a fetch (or pull) last ran, for the status bar; unlike `last_fetch` not set
    /// when the tab opens.
    fetched: Option<std::time::SystemTime>,
    /// The git-flow settings, read when the repository opens and after changing them.
    flow: Option<tenon_model::FlowConfig>,
    /// The worktree's saved checkpoint, if any; see `checkpoint.rs`.
    checkpoint: Option<tenon_model::Checkpoint>,
    /// How many files changed since the checkpoint, for its button.
    checkpoint_changes: checkpoint::ChangeCount,
    /// The `git bisect run` in progress, if any; see `bisect.rs`.
    bisect_run: Option<OpId>,
    /// The command last given to `git bisect run`, offered again next time.
    bisect_command: String,
    /// The task shown while the backend writes a commit-graph for this repository.
    commit_graph_task: Option<super::tasks::TaskHandle>,
    /// The task shown while History reads a long log.
    history_task: Option<super::tasks::TaskHandle>,
    _events: Task<()>,
    _subscriptions: Vec<Subscription>,
}

struct Running {
    op: OpId,
    kind: RunningKind,
    progress: Option<OpProgress>,
    /// Its entry in the title bar's task list.
    task: super::tasks::TaskHandle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum RunningKind {
    Fetch,
    Pull,
    Push,
}

impl RepoView {
    pub(super) fn new(opened: OpenedRepo, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let OpenedRepo {
            handle,
            events,
            info,
            status,
            refs,
        } = opened;
        let events_task = cx.spawn_in(window, async move |this, cx| {
            while let Ok(event) = events.recv_async().await {
                if this
                    .update_in(cx, |this, window, cx| this.apply(event, window, cx))
                    .is_err()
                {
                    return; // The view is gone.
                }
            }
            let _ = this.update(cx, |this, cx| {
                this.problem = Some(Error::new(
                    ErrorKind::AgentDisconnected,
                    "event stream ended",
                ));
                cx.notify();
            });
        });

        let local_changes = cx.new(|cx| {
            let mut view = LocalChangesView::new(handle.clone(), window, cx);
            view.set_status(&status, cx);
            if let Some(refs) = &refs {
                view.set_refs(refs, cx);
            }
            view
        });
        let repo_view = cx.weak_entity();
        let history = cx.new(|cx| {
            let mut view = HistoryView::new(handle.clone(), !info.writing_commit_graph, window, cx);
            view.repo_view = repo_view.clone();
            view.set_status(&status, cx);
            if let Some(refs) = &refs {
                view.set_refs(refs, cx);
            }
            view
        });
        let references = cx.new(|cx| {
            let mut view = ReferencesView::new(handle.clone(), repo_view.clone(), window, cx);
            if let Some(refs) = &refs {
                view.set_refs(refs, cx);
            }
            view
        });
        let push_committed = cx.subscribe_in(
            &local_changes,
            window,
            |this, _, _: &PushCommitted, window, cx| {
                if this.running.is_some() {
                    this.push_queued = true;
                } else {
                    this.push_committed(window, cx);
                }
            },
        );
        let show_local = cx.subscribe(&history, |this, _, _: &ShowLocalChanges, cx| {
            this.set_mode(Mode::LocalChanges, cx);
        });
        let walk_changed =
            cx.subscribe(&history, |this, _, _: &super::history::WalkChanged, cx| {
                this.update_history_task(cx);
            });
        let filter =
            cx.new(|cx| InputState::new(window, cx).placeholder(fl!("sidebar-filter-placeholder")));
        let filter_changed = cx.subscribe(&filter, |_, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        });

        // The page the repository was left on. Development hook:
        // `TENON_START_MODE=history` opens All Commits first.
        let mode = if branch_view(&handle.path, cx).all_commits
            || std::env::var("TENON_START_MODE").is_ok_and(|mode| mode == "history")
        {
            Mode::History
        } else {
            Mode::LocalChanges
        };
        Self {
            sidebar_dragged: None,
            drop_menu: None,
            handle,
            info,
            status,
            refs,
            mode,
            local_changes,
            history,
            references,
            filter,
            // Tags pile up with every release; they start closed.
            collapsed: vec![Section::Tags],
            expanded_folders: HashSet::new(),
            collapsed_remotes: HashSet::new(),
            sidebar_keys: sidebar::SidebarKeys::new(cx),
            running: None,
            push_queued: false,
            branch_picker: None,
            problem: None,
            changes_seen: 0,
            last_fetch: Some(std::time::Instant::now()),
            fetched: None,
            flow: None,
            checkpoint: None,
            checkpoint_changes: Default::default(),
            bisect_run: None,
            bisect_command: String::new(),
            commit_graph_task: None,
            history_task: None,
            _events: events_task,
            _subscriptions: vec![filter_changed, push_committed, show_local, walk_changed],
        }
        .with_flow_loaded(cx)
        .with_checkpoint_loaded(cx)
        .with_commit_graph_task(cx)
    }

    /// Mirrors History's long log walk in the title bar's task list.
    fn update_history_task(&mut self, cx: &mut Context<Self>) {
        let Some(progress) = self.history.read(cx).walk_progress() else {
            if let Some(task) = self.history_task.take() {
                task.finish(cx);
            }
            return;
        };
        let task = match &self.history_task {
            Some(task) => task,
            None => {
                let title = if progress.filtered {
                    fl!("tasks-searching-history")
                } else {
                    fl!("tasks-reading-history")
                };
                let task = super::tasks::NewTask::new(title)
                    .icon(Ph::GitCommit)
                    .repo(super::tasks::TaskRepo::of(&self.handle))
                    .start(cx);
                self.history_task.insert(task)
            }
        };
        match progress.total {
            Some(total) => task.set_steps(progress.walked, total, cx),
            None => task.set_progress(super::tasks::TaskProgress::Unknown, cx),
        }
    }

    /// Lists the backend's commit-graph write as a task: until it is done, reading the
    /// history of a large repository is much slower.
    fn with_commit_graph_task(mut self, cx: &mut Context<Self>) -> Self {
        if self.info.writing_commit_graph {
            let task = super::tasks::NewTask::new(fl!("tasks-commit-graph"))
                .icon(Ph::Gauge)
                .repo(super::tasks::TaskRepo::of(&self.handle))
                .detail(fl!("tasks-commit-graph-detail"))
                .start(cx);
            self.commit_graph_task = Some(task);
        }
        self
    }

    fn with_flow_loaded(self, cx: &mut Context<Self>) -> Self {
        self.reload_flow(cx);
        self
    }

    fn reload_flow(&self, cx: &mut Context<Self>) {
        let task = flow::load(&self.handle, cx);
        cx.spawn(async move |this, cx| {
            let config = task.await;
            let _ = this.update(cx, |this, cx| {
                this.flow = config;
                cx.notify();
            });
        })
        .detach();
    }

    fn flow_context(&self, cx: &mut Context<Self>) -> flow::FlowContext {
        let branches = self
            .refs
            .as_ref()
            .map(|refs| refs.branches.as_slice())
            .unwrap_or_default();
        let head = match &self.status.head {
            Head::Branch(name) => Some(name.clone()),
            _ => None,
        };
        let default_main = ["main", "master"]
            .into_iter()
            .find(|name| branches.iter().any(|b| b.name == *name))
            .map(str::to_owned)
            .or_else(|| head.clone())
            .unwrap_or_else(|| "main".to_owned());
        let this = cx.entity().downgrade();
        flow::FlowContext {
            repo: self.handle.clone(),
            config: self.flow.clone(),
            head,
            default_main,
            on_changed: std::rc::Rc::new(move |cx| {
                let _ = this.update(cx, |this, cx| this.reload_flow(cx));
            }),
        }
    }

    /// Whether the working tree has uncommitted changes (the dot on the tab).
    pub(super) fn has_changes(&self) -> bool {
        !self.status.entries.is_empty()
    }

    /// What notifications leave free above the status bar: the commit box, so they do not
    /// cover Commit.
    pub(super) fn toast_floor(&self, cx: &App) -> Pixels {
        match self.mode {
            Mode::LocalChanges => self.local_changes.read(cx).commit_box_height(),
            _ => Pixels::ZERO,
        }
    }

    pub(super) fn set_mode(&mut self, mode: Mode, cx: &mut Context<Self>) {
        if self.mode == mode {
            return;
        }
        self.mode = mode;
        // Remembered, so the repository opens on this page next time.
        update_branch_view(&self.handle.path, cx, |view| {
            view.all_commits = mode == Mode::History;
        });
        self.references
            .update(cx, |view, cx| view.set_active(mode == Mode::References, cx));
        cx.notify();
    }

    /// Repository > Measure performance.
    pub(super) fn measure_performance(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        super::performance::open(self.handle.clone(), window, cx);
    }

    /// Shows another worktree of this repository in this tab (the References view's
    /// double click on a worktree).
    pub(in crate::ui) fn switch_to(&mut self, path: String, cx: &mut Context<Self>) {
        cx.emit(RepoViewEvent::Switch(path));
    }

    pub(super) fn handle(&self) -> RepoHandle {
        self.handle.clone()
    }

    /// Switches to History and shows a commit there, like a click on a ref in the
    /// sidebar. Commits outside the loaded log (stashes, old tags) still get their details.
    pub(in crate::ui) fn reveal(&mut self, id: CommitId, cx: &mut Context<Self>) {
        self.set_mode(Mode::History, cx);
        self.history
            .update(cx, |history, cx| history.reveal(id, cx));
    }

    pub(super) fn status_line(&self) -> StatusLine {
        let location = match &self.handle.distro {
            Some(distro) => fl!("location-wsl", distro = distro.as_ref()),
            None => {
                crate::i18n::fl_os!(
                    "location-windows",
                    "location-windows-macos",
                    "location-windows-linux"
                )
            }
        };
        let problem = self.info.watch_error.as_ref().or(self.problem.as_ref());
        let watch_problem = problem.map(|error| text::error(error).into());
        let problem = problem.cloned();
        let progress = self.running.as_ref().map(|running| {
            let action = match running.kind {
                RunningKind::Fetch => fl!("progress-fetching"),
                RunningKind::Pull => fl!("progress-pulling"),
                RunningKind::Push => fl!("progress-pushing"),
            };
            match running.progress.as_ref().and_then(|p| p.percent) {
                Some(percent) => fl!(
                    "progress-percent",
                    action = action,
                    percent = u32::from(percent)
                ),
                None => action,
            }
            .into()
        });
        let fetched_here = self.fetched.map(|time| {
            time.duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |elapsed| elapsed.as_secs() as i64)
        });
        let summary =
            crate::sync::summary(self.refs.as_ref(), self.status.entries.len(), fetched_here);
        StatusLine {
            place: if self.handle.distro.is_some() {
                Ph::FaLinux
            } else {
                super::icons::LOCAL_LOGO
            },
            location: location.into(),
            summary,
            live: watch_problem.is_none().then_some(self.changes_seen),
            watch_problem,
            problem,
            progress,
        }
    }

    /// A status read that went through ends a problem that only concerned one refresh
    /// (a failed status or refs read). What the watcher reports and a lost agent stay.
    fn clear_passing_problem(&mut self) {
        let lasting = self.problem.as_ref().is_some_and(|error| {
            matches!(
                error.kind,
                ErrorKind::WatchLimitReached { .. }
                    | ErrorKind::WatchUnavailable
                    | ErrorKind::AgentDisconnected
            )
        });
        if !lasting {
            self.problem = None;
        }
    }

    fn apply(&mut self, event: RepoEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            RepoEvent::StatusChanged { repo, status, .. } if repo == self.info.id => {
                self.clear_passing_problem();
                self.changes_seen += 1;
                self.local_changes
                    .update(cx, |view, cx| view.set_status(&status, cx));
                self.history
                    .update(cx, |view, cx| view.set_status(&status, cx));
                self.status = status;
                self.count_checkpoint_changes(cx);
                cx.notify();
            }
            RepoEvent::FilesChanged { repo } if repo == self.info.id => {
                self.clear_passing_problem();
                self.local_changes
                    .update(cx, |view, cx| view.files_changed(cx));
                self.changes_seen += 1;
                self.count_checkpoint_changes(cx);
                cx.notify();
            }
            RepoEvent::RefsChanged { repo, refs } if repo == self.info.id => {
                self.changes_seen += 1;
                self.local_changes
                    .update(cx, |view, cx| view.set_refs(&refs, cx));
                self.history.update(cx, |view, cx| view.set_refs(&refs, cx));
                self.references
                    .update(cx, |view, cx| view.set_refs(&refs, cx));
                if let Some(picker) = &self.branch_picker {
                    picker.update(cx, |picker, cx| picker.set_refs(refs.clone(), cx));
                }
                let old_head = self.refs.as_ref().map(|old| &old.head);
                if old_head != Some(&refs.head)
                    && let Head::Branch(name) = &refs.head
                {
                    // Show the checked-out branch even when it is inside a folder.
                    self.expanded_folders
                        .extend(crate::ref_tree::folder_keys("branch", name));
                }
                self.sidebar_keys.selection.retain_existing(&refs);
                self.refs = Some(refs);
                cx.notify();
            }
            RepoEvent::Progress(progress) if progress.repo == self.info.id => {
                if let Some(running) = &mut self.running
                    && running.op == progress.op
                {
                    running.task.set_progress(
                        progress
                            .percent
                            .map_or(super::tasks::TaskProgress::Unknown, |percent| {
                                super::tasks::TaskProgress::Fraction(f32::from(percent) / 100.)
                            }),
                        cx,
                    );
                    running
                        .task
                        .set_detail(Some(progress.phase.clone().into()), cx);
                    running.progress = Some(progress);
                    cx.notify();
                }
            }
            RepoEvent::CredentialRequested(request) if request.repo == self.info.id => {
                let handle = self.handle.clone();
                let id = request.id;
                dialogs::credential(window, cx, &request, move |answer, cx| {
                    handle.answer_credential(id, answer, cx);
                });
            }
            RepoEvent::Problem { repo, error } if repo == self.info.id => {
                self.problem = Some(error);
                cx.notify();
            }
            RepoEvent::CommitGraphDone { repo, written } if repo == self.info.id => {
                if let Some(task) = self.commit_graph_task.take() {
                    task.finish(cx);
                }
                self.history.update(cx, |history, cx| {
                    history.commit_graph_written(written, cx);
                });
            }
            RepoEvent::GraphChanged(change) if change.repo == self.info.id => {
                self.history
                    .update(cx, |history, cx| history.graph_changed(change, cx));
            }
            RepoEvent::GraphFailed(failure) if failure.repo == self.info.id => {
                self.history
                    .update(cx, |history, cx| history.graph_failed(failure, cx));
            }
            _ => {}
        }
    }

    /// Opens the Pull dialog to pick the remote branch, rebase and autostash for one pull.
    fn pull_with_options(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.running.is_some() {
            return;
        }
        if let Some(refs) = self.refs.clone() {
            sync_dialogs::open_pull(cx.entity(), &refs, window, cx);
        }
    }

    /// Fetches, pulls or pushes at once (asking only when there is nothing to go by);
    /// clicking the button again while it runs cancels.
    fn run_remote(&mut self, kind: RunningKind, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(running) = &self.running {
            if running.kind == kind {
                self.handle.cancel(running.op, cx);
            }
            return;
        }
        let Some(refs) = self.refs.clone() else {
            return;
        };
        let view = cx.entity();
        if refs.remotes.is_empty() {
            let toast = super::toast::warning(fl!("sync-no-remote"))
                .key("sync-no-remote")
                .action(fl!("menu-remote-add"), move |window, cx| {
                    view.update(cx, |this, cx| this.add_remote(window, cx));
                });
            window.push_toast(toast, cx);
            return;
        }
        match kind {
            RunningKind::Fetch => {
                let operation = Operation::Fetch {
                    remote: None,
                    prune: true,
                };
                self.start_remote(kind, operation, window, cx);
            }
            // Started here, not through `view`: this view is being updated already.
            RunningKind::Pull => match sync_dialogs::direct_pull(&refs, cx) {
                Some(operation) => self.start_remote(kind, operation, window, cx),
                None => sync_dialogs::open_pull(view, &refs, window, cx),
            },
            RunningKind::Push => self.push_from(&refs, window, cx),
        }
    }

    /// Pushes the current branch as `refs` have it, or opens the Push dialog when there is
    /// nothing to go by.
    fn push_from(&mut self, refs: &RefsSnapshot, window: &mut Window, cx: &mut Context<Self>) {
        match crate::sync::direct_push(refs) {
            Some(operation) => self.start_push(operation, window, cx),
            None => sync_dialogs::open_push(cx.entity(), refs, &[], None, window, cx),
        }
    }

    /// Pushes after Commit and push. The refs are read again first: the ones here can be
    /// from before the commit, and an amended commit needs a forced push.
    fn push_committed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let refs = self.handle.call(cx, |backend, repo| backend.refs(repo));
        cx.spawn_in(window, async move |this, cx| {
            let refs = refs.await;
            let _ = this.update_in(cx, |this, window, cx| match refs {
                _ if this.running.is_some() => this.push_queued = true,
                Ok(refs) if !refs.remotes.is_empty() => this.push_from(&refs, window, cx),
                // Says what is missing, or tries with the refs at hand.
                _ => this.push(window, cx),
            });
        })
        .detach();
    }

    /// Runs `push`, asking first when it forces a branch a team usually shares.
    fn start_push(&mut self, push: Operation, window: &mut Window, cx: &mut Context<Self>) {
        let Some(branch) = crate::sync::forces_shared_branch(&push) else {
            self.start_remote(RunningKind::Push, push, window, cx);
            return;
        };
        let description = fl!("push-force-shared", branch = branch);
        let view = cx.entity();
        dialogs::confirm(
            window,
            cx,
            fl!("push-force"),
            description,
            fl!("push-force"),
            true,
            move |window, cx| {
                let push = push.clone();
                view.update(cx, |this, cx| {
                    this.start_remote(RunningKind::Push, push, window, cx)
                });
            },
        );
    }

    /// Pushes local branch `name`, whose history was rewritten, over its upstream.
    fn force_push_branch(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        let push = self
            .refs
            .as_ref()
            .and_then(|refs| crate::sync::force_push(refs, name));
        if let Some(push) = push {
            self.start_push(push, window, cx);
        }
    }

    /// Deletes local branch `name`. When its commits are kept elsewhere (merged into HEAD,
    /// or all on its upstream) it goes at once; otherwise a confirmation asks first. Either
    /// way the notification offers Undo, which makes it again at the same commit.
    pub(super) fn delete_branch(
        &mut self,
        name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(branch) = self
            .refs
            .as_ref()
            .and_then(|refs| refs.branches.iter().find(|branch| branch.name == name))
            .cloned()
        else {
            return;
        };
        let handle = self.handle.clone();
        let on_upstream = branch
            .upstream
            .as_ref()
            .is_some_and(|upstream| upstream.ahead == Some(0));
        let args = ["branch", "--merged", "HEAD", "--format=%(refname:short)"]
            .map(str::to_owned)
            .to_vec();
        let op = super::repo::next_op_id();
        let merged = handle.call(cx, move |backend, repo| backend.run_git(repo, op, args));
        window
            .spawn(cx, async move |cx| {
                let merged = on_upstream
                    || merged
                        .await
                        .is_ok_and(|list| list.lines().any(|line| line.trim() == branch.name));
                let _ = cx.update(|window, cx| {
                    if merged {
                        delete_with_undo(handle, branch, window, cx);
                        return;
                    }
                    let name = branch.name.clone();
                    dialogs::confirm(
                        window,
                        cx,
                        fl!("branch-delete-title"),
                        fl!("branch-delete-description", name = name.as_str()),
                        fl!("branch-delete-ok"),
                        true,
                        move |window, cx| {
                            delete_with_undo(handle.clone(), branch.clone(), window, cx)
                        },
                    );
                });
            })
            .detach();
    }

    /// The Push dialog: other branches, another remote, tags or a forced push.
    pub(super) fn push_with_options(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.running.is_some() {
            return;
        }
        if let Some(refs) = self.refs.clone() {
            sync_dialogs::open_push(cx.entity(), &refs, &[], None, window, cx);
        }
    }

    /// Runs a Git LFS command; downloads and uploads show progress on the Fetch, Pull and
    /// Push buttons. An empty push remote means the current branch's, else `origin` or the
    /// first one.
    pub(super) fn run_lfs(
        &mut self,
        command: LfsCommand,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let command = match command {
            LfsCommand::Push { remote } if remote.is_empty() => {
                let Some(remote) = self.default_remote() else {
                    return;
                };
                LfsCommand::Push { remote }
            }
            command => command,
        };
        let kind = match command {
            LfsCommand::Fetch => Some(RunningKind::Fetch),
            LfsCommand::Pull => Some(RunningKind::Pull),
            LfsCommand::Push { .. } => Some(RunningKind::Push),
            _ => None,
        };
        let operation = Operation::Lfs(command);
        match kind {
            Some(kind) => self.start_remote(kind, operation, window, cx),
            None => self.handle.run(operation, window, cx).detach(),
        }
    }

    /// The repository's page on its hosting service, from the default remote.
    pub(super) fn web_url(&self, cx: &gpui_kit::App) -> Option<String> {
        let name = self.default_remote()?;
        let remote = self
            .refs
            .as_ref()?
            .remotes
            .iter()
            .find(|r| r.name == name)?;
        crate::hosting::repo_url(remote.fetch_url.as_deref()?, super::host_services(cx))
    }

    /// The remote of the current branch's upstream, else `origin`, else the first remote.
    fn default_remote(&self) -> Option<String> {
        let refs = self.refs.as_ref()?;
        let upstream = refs
            .branches
            .iter()
            .find(|branch| branch.is_head)
            .and_then(|branch| branch.upstream.as_ref())
            .and_then(|upstream| {
                refs.remotes
                    .iter()
                    .map(|remote| remote.name.as_str())
                    .filter(|remote| upstream.name.starts_with(&format!("{remote}/")))
                    .max_by_key(|remote| remote.len())
            });
        upstream
            .or_else(|| {
                refs.remotes
                    .iter()
                    .map(|r| r.name.as_str())
                    .find(|r| *r == "origin")
            })
            .or_else(|| refs.remotes.first().map(|r| r.name.as_str()))
            .map(str::to_owned)
    }

    /// Runs fetch, pull or push with progress on its toolbar button; the button and the
    /// counts show it ended, so only a failure gets a notification.
    pub(super) fn start_remote(
        &mut self,
        kind: RunningKind,
        operation: Operation,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.running.is_some() {
            return;
        }
        let op = next_op_id();
        if kind != RunningKind::Push {
            self.last_fetch = Some(std::time::Instant::now());
            self.fetched = Some(std::time::SystemTime::now());
        }
        let (title, icon) = match kind {
            RunningKind::Fetch => (fl!("tasks-fetching"), Ph::ArrowClockwise),
            RunningKind::Pull => (fl!("tasks-pulling"), Ph::ArrowLineDown),
            RunningKind::Push => (fl!("tasks-pushing"), Ph::ArrowLineUp),
        };
        let handle = self.handle.clone();
        let task = super::tasks::NewTask::new(title)
            .icon(icon)
            .repo(super::tasks::TaskRepo::of(&self.handle))
            .cancel(move |_, cx| handle.cancel(op, cx))
            .start(cx);
        self.running = Some(Running {
            op,
            kind,
            progress: None,
            task,
        });
        // What a rejected push offers instead of Pull when the user rewrote the branch.
        let force = self
            .refs
            .as_ref()
            .and_then(|refs| crate::sync::force_rewritten(refs, &operation))
            .map(|push| {
                let view = cx.weak_entity();
                Rc::new(move |window: &mut Window, cx: &mut App| {
                    let push = push.clone();
                    let _ = view.update(cx, |this, cx| this.start_push(push, window, cx));
                }) as super::repo::ForcePush
            });
        let task = self.handle.run_quietly(op, operation, force, window, cx);
        cx.spawn_in(window, async move |this, cx| {
            task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                if this.running.as_ref().is_some_and(|r| r.op == op)
                    && let Some(running) = this.running.take()
                {
                    running.task.finish(cx);
                    cx.notify();
                }
                if std::mem::take(&mut this.push_queued) {
                    this.push_committed(window, cx);
                }
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn fetch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.run_remote(RunningKind::Fetch, window, cx);
    }

    pub(super) fn pull(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.run_remote(RunningKind::Pull, window, cx);
    }

    pub(super) fn push(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.run_remote(RunningKind::Push, window, cx);
    }

    /// Pushes the local `branches`, checked out or not, to `remote` or where they go by
    /// default; the Push dialog only says why when there is nowhere to push.
    fn push_branches(
        &mut self,
        branches: Vec<String>,
        remote: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.running.is_some() {
            return;
        }
        let Some(refs) = self.refs.clone() else {
            return;
        };
        match crate::sync::push_branches(&refs, &branches, remote.as_deref()) {
            Some(operation) => self.start_remote(RunningKind::Push, operation, window, cx),
            None => {
                sync_dialogs::open_push(
                    cx.entity(),
                    &refs,
                    &branches,
                    remote.as_deref(),
                    window,
                    cx,
                );
            }
        }
    }

    /// A branch from the sidebar was dropped on another branch or a remote: offers what
    /// can be done with the two, in a menu where it was let go.
    fn branch_dropped(
        &mut self,
        dragged: &str,
        target: DropTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let head = head_name(self.refs.as_ref());
        let view = cx.entity();
        let item = |label: String, operation: Operation| {
            let view = view.clone();
            MenuItem::new(label).on_click(move |_, window, cx| {
                view.update(cx, |this, cx| this.run(operation.clone(), window, cx));
            })
        };
        let mut menu = Menu::new();
        match target {
            DropTarget::Branch(target) if target == dragged => {}
            DropTarget::Branch(target) => {
                // Merging and rebasing always move the checked-out branch.
                let (other, current) = if target == head {
                    (dragged.to_owned(), target)
                } else if dragged == head {
                    (target, dragged.to_owned())
                } else {
                    return;
                };
                let merge_view = view.clone();
                let merged = other.clone();
                menu = menu.item(
                    MenuItem::new(fl!(
                        "menu-merge-into-head",
                        name = other.as_str(),
                        head = current.as_str()
                    ))
                    .on_click(move |_, window, cx| {
                        let this = merge_view.read(cx);
                        let (repo, refs) = (this.handle.clone(), this.refs.clone());
                        merge_dialog::open(repo, refs, Some(merged.clone()), None, window, cx);
                    }),
                );
                menu = menu.item(item(
                    fl!(
                        "menu-rebase-onto",
                        head = current.as_str(),
                        name = other.as_str()
                    ),
                    Operation::Rebase {
                        onto: other.clone(),
                    },
                ));
                let commit = self
                    .refs
                    .as_ref()
                    .and_then(|refs| refs.branches.iter().find(|b| b.name == other))
                    .map(|b| b.target.clone());
                if let Some(commit) = commit {
                    let label = fl!(
                        "menu-interactive-rebase-onto",
                        head = current.as_str(),
                        name = other.as_str()
                    );
                    let view = view.clone();
                    menu = menu.item(MenuItem::new(label).on_click(move |_, window, cx| {
                        let repo = view.read(cx).handle.clone();
                        super::rebase::open(repo, commit.clone(), window, cx);
                    }));
                }
            }
            DropTarget::Remote(remote) => {
                let (view, branch) = (view.clone(), dragged.to_owned());
                let label = fl!("menu-branch-push", remote = remote.as_str());
                menu = menu.item(MenuItem::new(label).on_click(move |_, window, cx| {
                    view.update(cx, |this, cx| {
                        this.push_branches(vec![branch.clone()], Some(remote.clone()), window, cx)
                    });
                }));
            }
        }
        if menu.is_empty() {
            return;
        }
        let menu = PopupMenu::build(window, cx, move |popup, window, cx| {
            menu.build(popup, window, cx)
        });
        gpui_kit::Focusable::focus_handle(&menu, cx).focus(window, cx);
        let subscription = cx.subscribe_in(
            &menu,
            window,
            |this, _, _: &gpui_kit::DismissEvent, _, cx| {
                this.drop_menu = None;
                cx.notify();
            },
        );
        self.drop_menu = Some((window.mouse_position(), menu, subscription));
        cx.notify();
    }

    /// Fetches quietly if the last fetch is older than `interval` and nothing else runs.
    /// Failures (e.g. no network) are only logged.
    pub(super) fn auto_fetch(&mut self, interval: std::time::Duration, cx: &mut Context<Self>) {
        let due = self
            .last_fetch
            .is_none_or(|last| last.elapsed() >= interval);
        let has_remote = self
            .refs
            .as_ref()
            .is_some_and(|refs| !refs.remotes.is_empty());
        if !due || !has_remote || self.running.is_some() {
            return;
        }
        // Each remote on its own, leaving out the ones set to fetch only by hand.
        let manual = branch_view(&self.handle.path, cx).manual_fetch;
        let remotes: Vec<String> = self
            .refs
            .as_ref()
            .map(|refs| refs.remotes.iter().map(|remote| remote.name.clone()))
            .into_iter()
            .flatten()
            .filter(|name| !manual.contains(name))
            .collect();
        if remotes.is_empty() {
            return;
        }
        self.last_fetch = Some(std::time::Instant::now());
        self.fetched = Some(std::time::SystemTime::now());
        let task = self.handle.call(cx, move |backend, id| {
            for remote in remotes {
                let operation = Operation::Fetch {
                    remote: Some(remote.clone()),
                    prune: true,
                };
                if let Err(error) = backend.run(id, next_op_id(), operation) {
                    tracing::info!("automatic fetch of {remote} failed: {error}");
                }
            }
            Ok(())
        });
        cx.spawn(async move |_, _| {
            let _: Result<()> = task.await;
        })
        .detach();
    }

    pub(super) fn add_submodule(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        super::submodules::open_add(cx.entity(), window, cx);
    }

    /// Initializes and checks out the submodules at `paths` (all when empty), recursively.
    pub(super) fn update_submodules(
        &mut self,
        paths: Vec<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let operation = Operation::SubmoduleUpdate {
            init: true,
            recursive: true,
            paths,
        };
        self.run(operation, window, cx);
    }

    pub(super) fn sync_submodules(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.run(Operation::SubmoduleSync, window, cx);
    }

    pub(super) fn run(&self, operation: Operation, window: &mut Window, cx: &mut Context<Self>) {
        self.handle.run(operation, window, cx).detach();
    }

    fn add_remote(&self, window: &mut Window, cx: &mut Context<Self>) {
        let view = cx.entity();
        dialogs::prompt_fields(
            window,
            cx,
            fl!("remote-add-title"),
            vec![
                (fl!("remote-name"), String::new()),
                (fl!("remote-url"), String::new()),
            ],
            fl!("remote-add-ok"),
            move |values, window, cx| {
                if let [name, url] = values.as_slice() {
                    let operation = Operation::AddRemote {
                        name: name.clone(),
                        url: url.clone(),
                    };
                    view.update(cx, |this, cx| this.run(operation, window, cx));
                }
            },
        );
    }

    /// Asks where to check `branch` out in a new worktree; without a branch, also asks for
    /// the name of a new one, started at `HEAD`.
    fn add_worktree(&self, branch: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        let view = cx.entity();
        let workdir = self.info.workdir.trim_end_matches(['/', '\\']).to_owned();
        let beside = move |name: &str| format!("{workdir}-{}", name.replace(['/', '\\'], "-"));
        let run = move |path: String,
                        branch: String,
                        create: bool,
                        window: &mut Window,
                        cx: &mut gpui_kit::App| {
            let operation = Operation::AddWorktree {
                path,
                branch,
                create,
            };
            view.update(cx, |this, cx| this.run(operation, window, cx));
        };
        match branch {
            Some(branch) => dialogs::prompt(
                window,
                cx,
                fl!("worktree-add-title"),
                Some(fl!("worktree-add-description", branch = branch.as_str())),
                beside(&branch),
                fl!("worktree-add-ok"),
                move |path, window, cx| run(path, branch.clone(), false, window, cx),
            ),
            None => dialogs::prompt_fields(
                window,
                cx,
                fl!("worktree-new-title"),
                vec![
                    (fl!("worktree-branch"), String::new()),
                    (fl!("worktree-path"), beside("worktree")),
                ],
                fl!("worktree-add-ok"),
                move |values, window, cx| {
                    if let [branch, path] = values.as_slice() {
                        run(path.clone(), branch_name(branch), true, window, cx);
                    }
                },
            ),
        }
    }

    pub(super) fn new_branch(
        &self,
        start: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        super::branch_dialog::open(self.handle.clone(), self.refs.as_ref(), start, window, cx);
    }

    pub(super) fn stash(&self, window: &mut Window, cx: &mut Context<Self>) {
        super::local_changes::stash_files(self.handle.clone(), Vec::new(), window, cx);
    }

    pub(super) fn stash_with_message(&self, window: &mut Window, cx: &mut Context<Self>) {
        super::local_changes::stash_files_with_message(self.handle.clone(), Vec::new(), window, cx);
    }

    /// Runs a custom command in this repository and shows what it printed.
    pub(super) fn run_custom(
        &mut self,
        command: &crate::custom::CustomCommand,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let branch = match self.refs.as_ref().map(|refs| &refs.head) {
            Some(Head::Branch(name)) => Some(name.clone()),
            _ => None,
        };
        let head = self
            .refs
            .as_ref()
            .and_then(|refs| refs.head_commit.as_ref())
            .map(|id| id.0.clone());
        let Some(args) =
            crate::custom::arguments(&command.command, branch.as_deref(), head.as_deref())
                .filter(|args| !args.is_empty())
        else {
            window.push_toast(
                super::toast::error(fl!("custom-command-invalid")).title(command.name.clone()),
                cx,
            );
            return;
        };
        let name = command.name.clone();
        let title = format!("git {}", command.command);
        let op = next_op_id();
        let task = self
            .handle
            .call(cx, move |backend, id| backend.run_git(id, op, args));
        cx.spawn_in(window, async move |_, cx| {
            let result = task.await;
            let _ = cx.update(|window, cx| match result {
                Ok(output) => dialogs::output(window, cx, name, title, output),
                Err(error) if error.kind == ErrorKind::Cancelled => {}
                Err(error) => {
                    window.push_toast(super::toast::error(text::error(&error)).title(name), cx)
                }
            });
        })
        .detach();
    }

    pub(super) fn open_in_explorer(&self, window: &mut Window, cx: &mut gpui_kit::App) {
        let path: &str = self.handle.path.as_ref();
        super::launch(&mut crate::os::open_path(path), window, cx);
    }

    pub(super) fn open_terminal(&self, window: &mut Window, cx: &mut gpui_kit::App) {
        open_terminal_at(&self.handle.path, window, cx);
    }

    /// Opens the repository in a code editor; a WSL repository through the editor's WSL
    /// remote, so it runs its tools inside the distribution.
    fn open_in_editor(
        &self,
        launcher: &std::path::Path,
        window: &mut Window,
        cx: &mut gpui_kit::App,
    ) {
        let path: &str = self.handle.path.as_ref();
        let location = tenon_backend::locate(path);
        let wsl = match &location {
            tenon_backend::Location::Wsl { distro, path } => Some((distro.as_str(), path.as_str())),
            tenon_backend::Location::Local(_) => None,
        };
        let mut command = crate::editors::command(launcher, wsl, std::path::Path::new(path));
        // The Windows launchers are batch files; without this a console window flashes up.
        crate::os::hide_console(&mut command);
        super::launch(&mut command, window, cx);
    }

    /// Runs the git-flow dialog the menu bar asked for.
    pub(super) fn flow_request(
        &self,
        request: flow::Request,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let context = self.flow_context(cx);
        flow::request(context, request, window, cx);
    }

    /// The new tag dialog for the checked-out commit.
    pub(super) fn new_tag(&self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(refs) = self.refs.as_ref() else {
            return;
        };
        let Some(head) = refs.head_commit.clone() else {
            return;
        };
        let remote = refs
            .remotes
            .iter()
            .find(|remote| remote.name == "origin")
            .or_else(|| refs.remotes.first())
            .map(|remote| remote.name.clone());
        let short = head.short(7).to_owned();
        super::tag_dialog::open(self.handle.clone(), head.0, short, remote, window, cx);
    }

    /// Moves the keyboard focus to the next pane (F6) or the previous one (Shift+F6): the
    /// sidebar (its filter, or its rows when they have the focus), then the active view's
    /// panes.
    pub(super) fn focus_pane(
        &mut self,
        forward: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut panes = Vec::new();
        let sidebar = !super::view_options(cx).sidebar_hidden;
        if sidebar {
            panes.push(gpui_kit::Focusable::focus_handle(&self.filter, cx));
        }
        panes.extend(match self.mode {
            Mode::LocalChanges => self.local_changes.read(cx).pane_focuses(cx),
            Mode::History => self.history.read(cx).pane_focuses(cx),
            Mode::References => self.references.read(cx).pane_focuses(cx),
        });
        if panes.is_empty() {
            return;
        }
        // A pane may lie inside another (History's diff inside its commit list's focus):
        // the focused pane itself counts first, then the innermost that holds the focus.
        let current = panes
            .iter()
            .position(|pane| pane.is_focused(window))
            .or_else(|| (sidebar && self.sidebar_keys.focus().is_focused(window)).then_some(0))
            .or_else(|| {
                panes
                    .iter()
                    .rposition(|pane| pane.contains_focused(window, cx))
            });
        let next = match (current, forward) {
            (Some(ix), true) => (ix + 1) % panes.len(),
            (Some(ix), false) => (ix + panes.len() - 1) % panes.len(),
            (None, true) => 0,
            (None, false) => panes.len() - 1,
        };
        panes[next].focus(window, cx);
    }

    /// Shows All Commits with the checked-out commit selected (View > Show HEAD).
    pub(super) fn show_head(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.set_mode(Mode::History, cx);
        self.history
            .update(cx, |history, cx| history.show_head(window, cx));
    }

    pub(super) fn new_worktree(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.add_worktree(None, window, cx);
    }

    /// Runs a bisect step on `commit` (the checked-out one when `None`); see [`run_bisect`].
    pub(super) fn bisect(
        &self,
        step: crate::bisect::Step,
        commit: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let history = self.history.downgrade();
        run_bisect(
            self.handle.clone(),
            self.status.bisecting,
            history,
            step,
            commit,
            window,
            cx,
        );
    }

    /// The band over the active view while a bisect runs: mark the checked-out commit
    /// good, bad or skip it, let a command decide, or stop. While a command decides, only
    /// cancelling it is offered.
    fn render_bisect_band(&self, cx: &mut Context<Self>) -> gpui_kit::AnyElement {
        use crate::bisect::Step;
        if self.bisect_run.is_some() {
            return self.render_bisect_run_band(cx).into_any_element();
        }
        let step_button = |id: &'static str, label: String, step: Step| {
            ActionButton::outline(id, label)
                .small()
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.bisect(step, None, window, cx)
                }))
        };
        Banner::new("bisect-band", Kind::Warning, fl!("bisect-band"))
            .icon(Ph::BugBeetle)
            .action(step_button("bisect-good", fl!("bisect-good"), Step::Good))
            .action(step_button("bisect-bad", fl!("bisect-bad"), Step::Bad))
            .action(step_button("bisect-skip", fl!("bisect-skip"), Step::Skip))
            .action(
                ActionButton::outline("bisect-run", fl!("bisect-run"))
                    .small()
                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.ask_bisect_run(window, cx)
                    })),
            )
            .action(
                ActionButton::ghost("bisect-reset", fl!("bisect-reset"))
                    .small()
                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.bisect(crate::bisect::Step::Reset, None, window, cx)
                    })),
            )
            .into_any_element()
    }

    /// The current branch's upstream, how far it is ahead and behind, and whether its
    /// history was rewritten since it was pushed, for the header.
    fn head_sync(&self) -> (Option<String>, u32, u32, bool) {
        let head = self
            .refs
            .as_ref()
            .and_then(|refs| refs.branches.iter().find(|branch| branch.is_head));
        let upstream = head.and_then(|b| b.upstream.as_ref());
        (
            upstream.map(|u| u.name.clone()),
            upstream.and_then(|u| u.ahead).unwrap_or(0),
            upstream.and_then(|u| u.behind).unwrap_or(0),
            upstream.is_some_and(|u| u.rewritten.is_some()),
        )
    }
}

impl Drop for RepoView {
    fn drop(&mut self) {
        close_in_background(Arc::clone(&self.handle.backend), &self.info);
    }
}

/// Deletes `branch` and says so with an Undo that makes it again where it pointed.
fn delete_with_undo(
    handle: RepoHandle,
    branch: tenon_model::BranchInfo,
    window: &mut Window,
    cx: &mut gpui_kit::App,
) {
    let operation = Operation::DeleteBranch {
        name: branch.name.clone(),
        force: true,
    };
    let task = handle.run(operation, window, cx);
    window
        .spawn(cx, async move |cx| {
            if !task.await {
                return;
            }
            let _ = cx.update(|window, cx| {
                let toast =
                    super::toast::success(fl!("branch-deleted", name = branch.name.as_str()))
                        .action(fl!("toast-undo"), move |window, cx| {
                            let operation = Operation::CreateBranch {
                                name: branch.name.clone(),
                                start: Some(branch.target.to_string()),
                                checkout: false,
                            };
                            handle.run(operation, window, cx).detach();
                        });
                window.push_toast(toast, cx);
            });
        })
        .detach();
}

/// Closing waits for an in-flight refresh, so keep it off the UI thread.
fn close_in_background(backend: Arc<dyn Backend>, info: &RepoInfo) {
    let id = info.id;
    std::thread::spawn(move || {
        if let Err(error) = backend.close_repo(id) {
            tracing::warn!("closing {id} failed: {error}");
        }
    });
}

impl Render for RepoView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let content = match self.mode {
            Mode::LocalChanges => self.local_changes.clone().into_any_element(),
            Mode::History => self.history.clone().into_any_element(),
            Mode::References => self.references.clone().into_any_element(),
        };
        let width = self.sidebar_dragged.unwrap_or_else(|| sidebar_width(cx));
        // The edge was let go: remember the width once, not on every step of the drag.
        if !cx.has_active_drag()
            && let Some(width) = self.sidebar_dragged.take()
        {
            cx.defer(move |cx| cx.set_global(SidebarWidth(width)));
        }
        let hidden = super::view_options(cx).sidebar_hidden;
        let body = if hidden {
            content
        } else {
            let content = v_flex()
                .size_full()
                .min_h_0()
                .when(self.status.bisecting, |this| {
                    this.child(self.render_bisect_band(cx))
                })
                .child(div().flex_1().min_h_0().child(content))
                .into_any_element();
            let sidebar = self.render_sidebar(window, cx).into_any_element();
            let view = cx.weak_entity();
            Split::horizontal("repo-sidebar", sidebar, content)
                .size(SplitSize::Rems(width))
                .min_first(SIDEBAR_MIN_REMS)
                .max_first(SIDEBAR_MAX_REMS)
                // As before the kit: the content keeps no width of its own.
                .min_second(0.)
                .on_resize(move |size, _, cx| {
                    if let SplitSize::Rems(width) = size {
                        let _ = view.update(cx, |this, cx| {
                            this.sidebar_dragged = Some(width);
                            cx.notify();
                        });
                    }
                })
                .into_any_element()
        };
        let worktree_band = self.render_worktree_band(cx);
        let rail = self.render_rail(cx);
        v_flex()
            .size_full()
            .min_h_0()
            .children(worktree_band)
            .when(hidden && self.status.bisecting, |this| {
                this.child(self.render_bisect_band(cx))
            })
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .children(rail)
                    .child(div().flex_1().min_w_0().h_full().child(body)),
            )
            .when_some(self.drop_menu.as_ref(), |this, (position, menu, _)| {
                this.child(
                    gpui_kit::deferred(
                        tenon_kit::menu::Floating::at(*position).child(menu.clone()),
                    )
                    .with_priority(1),
                )
            })
    }
}

/// Runs a bisect step on `commit` (the checked-out one when `None`) and says where the
/// bisect stands; once git names the first bad commit, History selects it.
pub(super) fn run_bisect(
    handle: RepoHandle,
    bisecting: bool,
    history: gpui_kit::WeakEntity<HistoryView>,
    step: crate::bisect::Step,
    commit: Option<String>,
    window: &mut Window,
    cx: &mut gpui_kit::App,
) {
    use crate::bisect::{Outcome, Step};
    if step != Step::Start && !bisecting {
        window.push_toast(super::toast::warning(fl!("bisect-not-running")), cx);
        return;
    }
    let args = crate::bisect::arguments(step, commit.as_deref());
    let op = next_op_id();
    let task = handle.call(cx, move |backend, id| backend.run_git(id, op, args));
    window
        .spawn(cx, async move |cx| {
            let result = task.await;
            let _ = cx.update(|window, cx| {
                let output = match result {
                    Ok(output) => output,
                    Err(error) => {
                        window.push_toast(super::toast::failure(&error), cx);
                        return;
                    }
                };
                let toast = match (step, crate::bisect::outcome(&output)) {
                    (Step::Reset, _) => super::toast::success(fl!("bisect-stopped")),
                    (Step::Start, _) => super::toast::success(fl!("bisect-started")),
                    (_, Outcome::Waiting) => super::toast::success(fl!("bisect-waiting")),
                    (_, Outcome::Testing { revisions, steps }) => super::toast::success(fl!(
                        "bisect-testing",
                        revisions = revisions,
                        steps = steps
                    )),
                    (_, Outcome::Found { commit, subject }) => {
                        bisect_found(&history, commit, subject, cx)
                    }
                };
                window.push_toast(toast, cx);
            });
        })
        .detach();
}

/// Selects the first bad commit in History and says which it is.
fn bisect_found(
    history: &gpui_kit::WeakEntity<HistoryView>,
    commit: String,
    subject: String,
    cx: &mut gpui_kit::App,
) -> super::toast::Toast {
    let short = commit.get(..7).unwrap_or(&commit).to_owned();
    let _ = history.update(cx, |history, cx| {
        history.reveal(CommitId(commit.clone()), cx);
    });
    super::toast::success(fl!("bisect-found", commit = short, subject = subject))
        .title(fl!("bisect-found-title"))
}

/// The last component of a path, for tab titles.
/// Opens a terminal in the repository at `path`: Windows Terminal with a shell of its WSL
/// distribution for a WSL path, the platform's terminal otherwise.
pub(super) fn open_terminal_at(path: &str, window: &mut Window, cx: &mut gpui_kit::App) {
    let mut command = match tenon_backend::locate(path) {
        tenon_backend::Location::Wsl { distro, path } => {
            let mut command = std::process::Command::new("wt.exe");
            command.args(["wsl.exe", "-d", &distro, "--cd", &path]);
            command
        }
        tenon_backend::Location::Local(_) => crate::os::terminal_at(path),
    };
    super::launch(&mut command, window, cx);
}

pub(super) fn repo_title(path: &str) -> String {
    path.trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .next()
        .filter(|name| !name.is_empty())
        .unwrap_or(path)
        .to_owned()
}

/// Spaces in branch names become dashes.
pub(super) fn branch_name(name: &str) -> String {
    name.trim().replace(char::is_whitespace, "-")
}

/// The Linux path of a `\\wsl.localhost\<distro>\...` path.
pub(super) fn linux_path(path: &str) -> Option<String> {
    match tenon_backend::locate(path) {
        tenon_backend::Location::Wsl { path, .. } => Some(path),
        tenon_backend::Location::Local(_) => None,
    }
}
