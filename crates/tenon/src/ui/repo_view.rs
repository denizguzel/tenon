//! One open repository: toolbar, sidebar (views, branches, remotes, tags, stashes) and the
//! active view (Local Changes or All Commits). Keeps the repository's status and refs
//! current from the backend's events and hands them to the views.

use std::collections::HashSet;
use std::sync::Arc;

use crate::ui::icons::Ph;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Selectable as _, Sizable as _, StyledExt as _, WindowExt as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    input::{Input, InputEvent, InputState},
    menu::{ContextMenuExt as _, DropdownMenu as _, PopupMenu, PopupMenuItem},
    scroll::ScrollableElement as _,
    tooltip::Tooltip,
    v_flex,
};
use gpui_kit::{
    AnyElement, AppContext as _, ClickEvent, Context, ElementId, Entity, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, Subscription, Task, Window, div, prelude::FluentBuilder as _, rems,
};
use tenon_backend::{Backend, Router};
use tenon_model::{
    CommitId, Error, ErrorKind, FileChange, Head, LfsCommand, OpId, OpProgress, Operation,
    RefsSnapshot, RemoteInfo, RepoEvent, RepoInfo, RepoState, RepoStatus, Result, WorktreeInfo,
};

use super::dialogs;
use super::flow;
use super::history::{HistoryView, ShowLocalChanges};
use super::local_changes::LocalChangesView;
use super::repo::{RepoHandle, next_op_id};
use super::sync_dialogs;
use crate::i18n::fl;
use crate::ref_tree::TreeRow;
use crate::settings::{BranchMark, BranchView};
use crate::text;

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
}

impl gpui_kit::EventEmitter<RepoViewEvent> for RepoView {}

/// What the status bar shows for this repository.
pub(super) struct StatusLine {
    /// The environment's logo and name.
    pub(super) place: Ph,
    pub(super) location: SharedString,
    /// "Last fetch: 3 minutes ago", once a fetch ran.
    pub(super) fetched: Option<SharedString>,
    pub(super) watch_problem: Option<SharedString>,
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

/// A local branch being dragged in the sidebar.
#[derive(Clone)]
struct DraggedBranch(String);

/// The dragged row's ghost: the row itself, translucent in the accent color,
/// held where it was grabbed (GPUI draws the preview at the pointer less the grab offset)
/// and nudged a little down and right, as if lifted.
struct DragPreview {
    name: SharedString,
    icon: Ph,
    /// The row's width, so the ghost has the row's shape.
    width: gpui_kit::Pixels,
}

impl Render for DragPreview {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        div().pl(gpui_kit::px(6.)).pt(gpui_kit::px(4.)).child(
            h_flex()
                .w(self.width)
                .h_6()
                .px_2()
                .gap_1p5()
                .rounded(theme.radius)
                .bg(theme.primary.opacity(0.55))
                .text_sm()
                .font_medium()
                .text_color(theme.primary_foreground.opacity(0.85))
                .child(Icon::new(self.icon).size_3p5())
                .child(div().min_w_0().truncate().child(self.name.clone())),
        )
    }
}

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
    filter: Entity<InputState>,
    collapsed: Vec<Section>,
    /// Open branch folders (`feature/…`), by [`crate::ref_tree::TreeRow::Folder`] key.
    expanded_folders: HashSet<String>,
    /// Remotes whose branches are folded away in the sidebar.
    collapsed_remotes: HashSet<String>,
    /// The long-running operation shown in the toolbar and status bar, if any.
    running: Option<Running>,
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
    _events: Task<()>,
    _subscriptions: Vec<Subscription>,
}

struct Running {
    op: OpId,
    kind: RunningKind,
    progress: Option<OpProgress>,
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
            let mut view = HistoryView::new(handle.clone(), window, cx);
            view.repo_view = repo_view;
            view.set_status(&status, cx);
            if let Some(refs) = &refs {
                view.set_refs(refs, cx);
            }
            view
        });
        let show_local = cx.subscribe(&history, |this, _, _: &ShowLocalChanges, cx| {
            this.set_mode(Mode::LocalChanges, cx);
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
            filter,
            collapsed: Vec::new(),
            expanded_folders: HashSet::new(),
            collapsed_remotes: HashSet::new(),
            running: None,
            problem: None,
            changes_seen: 0,
            last_fetch: Some(std::time::Instant::now()),
            fetched: None,
            flow: None,
            _events: events_task,
            _subscriptions: vec![filter_changed, show_local],
        }
        .with_flow_loaded(cx)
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

    pub(super) fn set_mode(&mut self, mode: Mode, cx: &mut Context<Self>) {
        if self.mode == mode {
            return;
        }
        self.mode = mode;
        // Remembered, so the repository opens on this page next time.
        update_branch_view(&self.handle.path, cx, |view| {
            view.all_commits = mode == Mode::History;
        });
        cx.notify();
    }

    /// Repository > Measure performance.
    pub(super) fn measure_performance(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        super::performance::open(self.handle.clone(), window, cx);
    }

    pub(super) fn handle(&self) -> RepoHandle {
        self.handle.clone()
    }

    /// Switches to History and shows a commit there, like a click on a ref in the
    /// sidebar. Commits outside the loaded log (stashes, old tags) still get their details.
    fn reveal(&mut self, id: CommitId, cx: &mut Context<Self>) {
        self.set_mode(Mode::History, cx);
        self.history
            .update(cx, |history, cx| history.reveal(id, cx));
    }

    pub(super) fn status_line(&self) -> StatusLine {
        let location = match &self.handle.distro {
            Some(distro) => fl!("location-wsl", distro = distro.as_ref()),
            None => fl!("location-windows"),
        };
        let watch_problem = self
            .info
            .watch_error
            .as_ref()
            .or(self.problem.as_ref())
            .map(|error| text::error(error).into());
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
        let fetched = self.fetched.map(|time| {
            let time = time
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |elapsed| elapsed.as_secs() as i64);
            fl!("status-fetched", age = super::start::age_text(time)).into()
        });
        StatusLine {
            place: if self.handle.distro.is_some() {
                Ph::LinuxLogo
            } else {
                Ph::WindowsLogo
            },
            location: location.into(),
            fetched,
            live: watch_problem.is_none().then_some(self.changes_seen),
            watch_problem,
            progress,
        }
    }

    fn apply(&mut self, event: RepoEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            RepoEvent::StatusChanged { repo, status, .. } if repo == self.info.id => {
                self.changes_seen += 1;
                self.local_changes
                    .update(cx, |view, cx| view.set_status(&status, cx));
                self.history
                    .update(cx, |view, cx| view.set_status(&status, cx));
                self.status = status;
                cx.notify();
            }
            RepoEvent::FilesChanged { repo } if repo == self.info.id => {
                self.local_changes
                    .update(cx, |view, cx| view.files_changed(cx));
                self.changes_seen += 1;
                cx.notify();
            }
            RepoEvent::RefsChanged { repo, refs } if repo == self.info.id => {
                self.changes_seen += 1;
                self.local_changes
                    .update(cx, |view, cx| view.set_refs(&refs, cx));
                self.history.update(cx, |view, cx| view.set_refs(&refs, cx));
                let old_head = self.refs.as_ref().map(|old| &old.head);
                if old_head != Some(&refs.head)
                    && let Head::Branch(name) = &refs.head
                {
                    // Show the checked-out branch even when it is inside a folder.
                    self.expanded_folders
                        .extend(crate::ref_tree::folder_keys("branch", name));
                }
                self.refs = Some(refs);
                cx.notify();
            }
            RepoEvent::Progress(progress) if progress.repo == self.info.id => {
                if let Some(running) = &mut self.running
                    && running.op == progress.op
                {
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

    /// Fetches, pulls, or asks how to push; clicking the button again while it runs
    /// cancels.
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
            RunningKind::Push => sync_dialogs::open_push(view, &refs, None, None, window, cx),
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

    /// Runs fetch, pull or push with progress on its toolbar button.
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
        self.running = Some(Running {
            op,
            kind,
            progress: None,
        });
        let task = self.handle.run_with_id(op, operation, window, cx);
        cx.spawn(async move |this, cx| {
            task.await;
            let _ = this.update(cx, |this, cx| {
                if this.running.as_ref().is_some_and(|r| r.op == op) {
                    this.running = None;
                    cx.notify();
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

    /// Asks where to push local branch `branch`, checked out or not.
    fn push_branch(
        &mut self,
        branch: String,
        remote: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.running.is_some() {
            return;
        }
        if let Some(refs) = self.refs.clone() {
            sync_dialogs::open_push(
                cx.entity(),
                &refs,
                Some(&branch),
                remote.as_deref(),
                window,
                cx,
            );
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
            PopupMenuItem::new(label).on_click(move |_, window, cx| {
                view.update(cx, |this, cx| this.run(operation.clone(), window, cx));
            })
        };
        let mut items = Vec::new();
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
                items.push(item(
                    fl!(
                        "menu-merge-into-head",
                        name = other.as_str(),
                        head = current.as_str()
                    ),
                    Operation::Merge {
                        rev: other.clone(),
                        no_ff: false,
                        squash: false,
                    },
                ));
                items.push(item(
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
                    items.push(PopupMenuItem::new(label).on_click(move |_, window, cx| {
                        let repo = view.read(cx).handle.clone();
                        super::rebase::open(repo, commit.clone(), window, cx);
                    }));
                }
            }
            DropTarget::Remote(remote) => {
                let (view, branch) = (view.clone(), dragged.to_owned());
                let label = fl!("menu-branch-push", remote = remote.as_str());
                items.push(PopupMenuItem::new(label).on_click(move |_, window, cx| {
                    view.update(cx, |this, cx| {
                        this.push_branch(branch.clone(), Some(remote.clone()), window, cx)
                    });
                }));
            }
        }
        if items.is_empty() {
            return;
        }
        let menu = PopupMenu::build(window, cx, |menu, _, _| {
            items.into_iter().fold(menu, |menu, item| menu.item(item))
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
        let handle = self.handle.clone();
        dialogs::prompt(
            window,
            cx,
            fl!("stash-title"),
            None,
            String::new(),
            fl!("stash-ok"),
            move |message, window, cx| {
                let operation = Operation::StashSave {
                    message: Some(message),
                    include_untracked: true,
                    staged_only: false,
                    paths: Vec::new(),
                };
                handle.run(operation, window, cx).detach();
            },
        );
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
            window.push_notification(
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
                Err(error) => window
                    .push_notification(super::toast::error(text::error(&error)).title(name), cx),
            });
        })
        .detach();
    }

    pub(super) fn open_settings(&self, window: &mut Window, cx: &mut Context<Self>) {
        super::repo_settings::open(self.handle.clone(), window, cx);
    }

    pub(super) fn open_in_explorer(&self, window: &mut Window, cx: &mut gpui_kit::App) {
        let path: &str = self.handle.path.as_ref();
        super::launch(
            std::process::Command::new("explorer.exe").arg(path),
            window,
            cx,
        );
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
        let mut command = std::process::Command::new(launcher);
        command.args(crate::editors::arguments(wsl, std::path::Path::new(path)));
        {
            // The launchers are batch files; without this a console window flashes up.
            use std::os::windows::process::CommandExt as _;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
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
    /// sidebar's filter, then the active view's panes.
    pub(super) fn focus_pane(
        &mut self,
        forward: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut panes = Vec::new();
        if !super::view_options(cx).sidebar_hidden {
            panes.push(gpui_kit::Focusable::focus_handle(&self.filter, cx));
        }
        panes.extend(match self.mode {
            Mode::LocalChanges => self.local_changes.read(cx).pane_focuses(cx),
            Mode::History => self.history.read(cx).pane_focuses(cx),
        });
        if panes.is_empty() {
            return;
        }
        let current = panes
            .iter()
            .position(|pane| pane.contains_focused(window, cx));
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
    /// good, bad or skip it, or stop.
    fn render_bisect_band(&self, cx: &mut Context<Self>) -> impl IntoElement {
        use crate::bisect::Step;
        let theme = cx.theme().clone();
        let step_button = |id: &'static str, label: String, step: Step| {
            Button::new(id)
                .small()
                .outline()
                .label(label)
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.bisect(step, None, window, cx)
                }))
        };
        h_flex()
            .flex_none()
            .h_9()
            .px_3()
            .gap_2()
            .border_b_1()
            .border_color(theme.border)
            .bg(theme.warning.opacity(0.08))
            .text_sm()
            .child(Icon::new(Ph::BugBeetle).size_4().text_color(theme.warning))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(fl!("bisect-band")),
            )
            .child(step_button("bisect-good", fl!("bisect-good"), Step::Good))
            .child(step_button("bisect-bad", fl!("bisect-bad"), Step::Bad))
            .child(step_button("bisect-skip", fl!("bisect-skip"), Step::Skip))
            .child(
                Button::new("bisect-reset")
                    .small()
                    .ghost()
                    .label(fl!("bisect-reset"))
                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.bisect(crate::bisect::Step::Reset, None, window, cx)
                    })),
            )
    }

    /// The current branch's upstream and how far it is ahead and behind, for the header
    /// and the branch card.
    fn head_sync(&self) -> (Option<String>, u32, u32) {
        let head = self
            .refs
            .as_ref()
            .and_then(|refs| refs.branches.iter().find(|branch| branch.is_head));
        let upstream = head.and_then(|b| b.upstream.as_ref());
        (
            upstream.map(|u| u.name.clone()),
            upstream.and_then(|u| u.ahead).unwrap_or(0),
            upstream.and_then(|u| u.behind).unwrap_or(0),
        )
    }

    /// Sync: pulls when the branch is behind, pushes when it is ahead, fetches otherwise.
    /// While a fetch, pull or push runs, the click cancels it.
    fn sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(running) = &self.running {
            let kind = running.kind;
            self.run_remote(kind, window, cx);
            return;
        }
        let (_, ahead, behind) = self.head_sync();
        let kind = if behind > 0 {
            RunningKind::Pull
        } else if ahead > 0 {
            RunningKind::Push
        } else {
            RunningKind::Fetch
        };
        self.run_remote(kind, window, cx);
    }

    /// The header above the active view: Sync with its menu on the left, the view
    /// switcher in the middle, and the repository's places on the right. The workspace
    /// draws it under the tabs for the active repository.
    pub(super) fn render_toolbar(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let (_, ahead, behind) = self.head_sync();
        let running = self.running.as_ref().map(|r| r.kind);
        let view = cx.entity();
        let changes = self.status.entries.len();
        let has_changes = changes > 0;

        // The button names what a click does: pull when behind, push when ahead, fetch
        // otherwise (or what is running, which a click cancels).
        let action = running.unwrap_or(if behind > 0 {
            RunningKind::Pull
        } else if ahead > 0 {
            RunningKind::Push
        } else {
            RunningKind::Fetch
        });
        let (action_icon, action_label, action_count) = match action {
            RunningKind::Pull => (Ph::ArrowLineDown, fl!("header-pull"), behind),
            RunningKind::Push => (Ph::ArrowLineUp, fl!("header-push"), ahead),
            _ => (Ph::ArrowsClockwise, fl!("header-fetch"), 0),
        };
        let sync_icon = if running.is_some() {
            gpui_kit::component::spinner::Spinner::new()
                .small()
                .into_any_element()
        } else {
            Icon::new(action_icon).small().into_any_element()
        };
        // Not `loading(busy)`: a loading button ignores clicks, and the click cancels.
        let sync = Button::new("sync")
            .ghost()
            .small()
            .accessibility_label(action_label.clone())
            .child(
                h_flex()
                    .min_w(rems(4.5))
                    .gap_1p5()
                    .child(sync_icon)
                    .child(action_label)
                    .when(action_count > 0, |this| {
                        this.child(
                            div()
                                .font_medium()
                                .text_color(theme.foreground)
                                .child(action_count.to_string()),
                        )
                    }),
            )
            .tooltip(if running.is_some() {
                fl!("toolbar-cancel-tooltip")
            } else {
                fl!("header-sync-tooltip")
            })
            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.sync(window, cx)));
        let sync_menu = Button::new("sync-menu")
            .ghost()
            .small()
            .icon(Icon::new(Ph::CaretDown))
            .accessibility_label(fl!("header-sync-menu"))
            .tooltip(fl!("header-sync-menu"))
            .dropdown_menu(move |menu, _, _| {
                let item =
                    |icon: Ph, label: String, count: Option<(Ph, u32)>, kind: RunningKind| {
                        let view = view.clone();
                        PopupMenuItem::element(move |_, cx| {
                            let muted = cx.theme().muted_foreground;
                            h_flex()
                                .w_full()
                                .gap_2()
                                .child(Icon::new(icon).size_3p5().text_color(muted))
                                .child(div().flex_1().child(label.clone()))
                                .children(count.filter(|(_, n)| *n > 0).map(|(arrow, n)| {
                                    h_flex()
                                        .gap_0p5()
                                        .text_xs()
                                        .text_color(muted)
                                        .child(Icon::new(arrow).size_3())
                                        .child(n.to_string())
                                }))
                        })
                        .disabled(running.is_some() && running != Some(kind))
                        .on_click(move |_, window, cx| {
                            view.update(cx, |this, cx| this.run_remote(kind, window, cx));
                        })
                    };
                let stash_view = view.clone();
                let options_view = view.clone();
                menu.min_w(gpui_kit::px(220.))
                    .item(item(
                        Ph::ArrowsClockwise,
                        fl!("menu-fetch"),
                        None,
                        RunningKind::Fetch,
                    ))
                    .item(item(
                        Ph::ArrowLineDown,
                        fl!("menu-pull"),
                        Some((Ph::ArrowDown, behind)),
                        RunningKind::Pull,
                    ))
                    .item(
                        PopupMenuItem::element(move |_, cx| {
                            let muted = cx.theme().muted_foreground;
                            h_flex()
                                .gap_2()
                                .child(
                                    Icon::new(Ph::SlidersHorizontal)
                                        .size_3p5()
                                        .text_color(muted),
                                )
                                .child(fl!("menu-pull-options"))
                        })
                        .disabled(running.is_some())
                        .on_click(move |_, window, cx| {
                            options_view.update(cx, |this, cx| this.pull_with_options(window, cx));
                        }),
                    )
                    .item(item(
                        Ph::ArrowLineUp,
                        fl!("menu-push"),
                        Some((Ph::ArrowUp, ahead)),
                        RunningKind::Push,
                    ))
                    .separator()
                    .item(
                        PopupMenuItem::element(move |_, cx| {
                            let muted = cx.theme().muted_foreground;
                            h_flex()
                                .gap_2()
                                .child(Icon::new(Ph::Archive).size_3p5().text_color(muted))
                                .child(fl!("menu-stash"))
                        })
                        .disabled(!has_changes)
                        .on_click(move |_, window, cx| {
                            stash_view.update(cx, |this, cx| this.stash(window, cx));
                        }),
                    )
            });
        // Sync and its menu as one split button.
        let sync_group = h_flex()
            .h_6()
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.border)
            .overflow_hidden()
            .child(sync)
            .child(div().w_px().h_full().bg(theme.border))
            .child(sync_menu);

        let segment = |id: &'static str, label: String, badge: Option<usize>, mode: Mode| {
            let selected = self.mode == mode;
            h_flex()
                .id(id)
                .role(Role::Tab)
                .aria_label(label.clone())
                .aria_selected(selected)
                .h_full()
                .px_3()
                .gap_1p5()
                .rounded(theme.radius)
                .text_sm()
                .cursor_pointer()
                .when(selected, |this| {
                    this.bg(theme.background)
                        .shadow_xs()
                        .font_medium()
                        .text_color(theme.foreground)
                })
                .when(!selected, |this| {
                    this.text_color(theme.muted_foreground)
                        .hover(|this| this.text_color(theme.foreground))
                })
                .child(label)
                .children(badge.map(|n| {
                    div()
                        .px_1p5()
                        .rounded_full()
                        .text_xs()
                        .bg(if selected { theme.primary } else { theme.muted })
                        .text_color(if selected {
                            theme.primary_foreground
                        } else {
                            theme.muted_foreground
                        })
                        .child(n.to_string())
                }))
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.set_mode(mode, cx)))
        };
        let switcher = h_flex()
            .h(rems(1.875))
            .p_0p5()
            .gap_0p5()
            .rounded(theme.radius)
            .bg(theme.muted)
            .child(segment(
                "view-changes",
                fl!("sidebar-local-changes"),
                has_changes.then_some(changes),
                Mode::LocalChanges,
            ))
            .child(segment(
                "view-history",
                fl!("sidebar-all-commits"),
                None,
                Mode::History,
            ));

        let place = |id: &'static str, icon: Ph, tooltip: String| {
            Button::new(id)
                .ghost()
                .small()
                .icon(Icon::new(icon))
                .accessibility_label(tooltip.clone())
                .tooltip(tooltip)
        };
        let divider = || div().w_px().h_full().bg(theme.border);
        let sidebar_hidden = super::view_options(cx).sidebar_hidden;
        let sidebar_toggle = Button::new("toggle-sidebar")
            .ghost()
            .small()
            .icon(Icon::new(Ph::SidebarSimple))
            .selected(!sidebar_hidden)
            .accessibility_label(if sidebar_hidden {
                fl!("header-show-sidebar")
            } else {
                fl!("header-hide-sidebar")
            })
            .tooltip_with_action(
                if sidebar_hidden {
                    fl!("header-show-sidebar")
                } else {
                    fl!("header-hide-sidebar")
                },
                &super::app_menu::ToggleSidebar,
                Some("Workspace"),
            )
            .on_click(|_, _, cx| {
                super::update_view_options(cx, |view| view.sidebar_hidden = !view.sidebar_hidden)
            });
        let editors = crate::editors::installed();
        let open_view = cx.entity();
        let open_in = Button::new("open-in")
            .ghost()
            .small()
            .child(
                h_flex()
                    .gap_1()
                    .child(Icon::new(Ph::AppWindow).small())
                    .child(fl!("header-open-in"))
                    .child(Icon::new(Ph::CaretDown).size_3()),
            )
            .accessibility_label(fl!("header-open-in"))
            .tooltip(fl!("header-open-in-tooltip"))
            .dropdown_menu(move |menu, _, _| {
                let item = |icon: Ph, label: String| {
                    PopupMenuItem::element(move |_, cx| {
                        let muted = cx.theme().muted_foreground;
                        h_flex()
                            .gap_2()
                            .child(Icon::new(icon).size_3p5().text_color(muted))
                            .child(label.clone())
                    })
                };
                let (explorer, terminal) = (open_view.clone(), open_view.clone());
                let mut menu = menu
                    .min_w(gpui_kit::px(220.))
                    .item(
                        item(Ph::FolderOpen, fl!("menu-open-explorer"))
                            .action(Box::new(super::app_menu::OpenInExplorer))
                            .on_click(move |_, window, cx| {
                                explorer.update(cx, |this, cx| this.open_in_explorer(window, cx))
                            }),
                    )
                    .item(
                        item(Ph::TerminalWindow, fl!("header-open-terminal"))
                            .action(Box::new(super::app_menu::OpenInConsole))
                            .on_click(move |_, window, cx| {
                                terminal.update(cx, |this, cx| this.open_terminal(window, cx))
                            }),
                    );
                if !editors.is_empty() {
                    menu = menu.separator();
                }
                for (editor, launcher) in &editors {
                    let (view, launcher) = (open_view.clone(), launcher.clone());
                    menu = menu.item(item(Ph::Code, editor.name.to_owned()).on_click(
                        move |_, window, cx| {
                            view.update(cx, |this, cx| this.open_in_editor(&launcher, window, cx))
                        },
                    ));
                }
                menu
            });
        h_flex()
            .flex_none()
            .h(rems(2.25))
            .px_2()
            .gap_1()
            .border_b_1()
            .border_color(theme.border)
            .child(
                h_flex()
                    .flex_1()
                    .gap_1()
                    .child(sidebar_toggle)
                    .child(sync_group),
            )
            .child(switcher)
            .child(
                h_flex().flex_1().justify_end().child(
                    h_flex()
                        .h_6()
                        .rounded(theme.radius)
                        .border_1()
                        .border_color(theme.border)
                        .overflow_hidden()
                        .child(open_in)
                        .child(divider())
                        .child(
                            place("repo-settings", Ph::Wrench, fl!("repo-settings-title"))
                                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                                    this.open_settings(window, cx)
                                })),
                        ),
                ),
            )
    }

    /// The card at the top of the sidebar: the current branch, its upstream and how far
    /// apart they are. A click opens the branch menu: switch, create, git-flow.
    fn render_branch_card(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let (upstream, ahead, behind) = self.head_sync();
        let (icon, name): (Ph, SharedString) = match &self.status.head {
            Head::Branch(name) | Head::Unborn(name) => (Ph::GitBranch, name.clone().into()),
            Head::Detached(id) => (
                Ph::GitCommit,
                fl!("head-detached-short", commit = id.get(..8).unwrap_or(id)).into(),
            ),
        };
        let current = match &self.status.head {
            Head::Branch(name) | Head::Unborn(name) => Some(name.clone()),
            Head::Detached(_) => None,
        };
        let branches: Vec<String> = self
            .refs
            .as_ref()
            .map(|refs| refs.branches.iter().map(|b| b.name.clone()).collect())
            .unwrap_or_default();
        let flow = self.flow_context(cx);
        let view = cx.entity();
        let chip = |icon: Ph, n: u32, color| sync_chip(icon, n, color, &theme);
        let card = Button::new("branch-card")
            .accessibility_label(name.clone())
            .ghost()
            .mx_2()
            .mt_2()
            .mb_1()
            .h(rems(3.25))
            .px_2p5()
            .rounded(theme.radius_lg)
            .border_1()
            .border_color(theme.border)
            .bg(theme.background)
            .child(
                h_flex()
                    .w_full()
                    .gap_2()
                    .child(
                        div()
                            .flex_none()
                            .size_7()
                            .rounded(theme.radius)
                            .bg(theme.primary.opacity(0.15))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(Icon::new(icon).size_4().text_color(theme.primary)),
                    )
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(div().text_sm().font_semibold().truncate().child(name))
                            .child(
                                h_flex()
                                    .gap_1()
                                    .text_xs()
                                    .text_color(theme.muted_foreground)
                                    .child(div().min_w_0().truncate().child(
                                        upstream.unwrap_or_else(|| fl!("branch-card-no-upstream")),
                                    ))
                                    .when(ahead > 0, |this| {
                                        this.child(chip(Ph::ArrowUp, ahead, theme.success))
                                    })
                                    .when(behind > 0, |this| {
                                        this.child(chip(Ph::ArrowDown, behind, theme.warning))
                                    }),
                            ),
                    )
                    .child(
                        Icon::new(Ph::CaretUpDown)
                            .size_4()
                            .text_color(theme.muted_foreground),
                    ),
            );
        // The menu is as wide as the card: the sidebar less the card's margins.
        let card_rems = sidebar_width(cx) - 1.;
        card.dropdown_menu(move |menu, window, cx| {
            let width = window.rem_size() * card_rems;
            let mut menu = menu
                .max_h(window.rem_size() * 20.)
                .scrollable(true)
                .min_w(width)
                .max_w(width)
                .label(fl!("branch-card-switch"));
            for branch in &branches {
                let (view, target) = (view.clone(), branch.clone());
                let is_current = current.as_deref() == Some(branch.as_str());
                menu = menu.item(
                    PopupMenuItem::new(branch.clone())
                        .checked(is_current)
                        .on_click(move |_, window, cx| {
                            if !is_current {
                                view.update(cx, |this, cx| {
                                    this.run(
                                        Operation::Checkout {
                                            target: target.clone(),
                                        },
                                        window,
                                        cx,
                                    )
                                });
                            }
                        }),
                );
            }
            let new_view = view.clone();
            let flow = flow.clone();
            menu.separator()
                .item(PopupMenuItem::new(fl!("menu-bar-new-branch")).on_click(
                    move |_, window, cx| {
                        new_view.update(cx, |this, cx| this.new_branch(None, window, cx));
                    },
                ))
                .submenu(fl!("toolbar-git-flow"), window, cx, move |menu, _, _| {
                    flow::menu(menu, &flow)
                })
        })
    }

    fn render_sidebar(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let filter = self.filter.read(cx).value().to_lowercase();
        let matches = |name: &str| filter.is_empty() || name.to_lowercase().contains(&filter);

        let mut list = v_flex().w_full().pb_2();

        if let Some(refs) = self.refs.clone() {
            if refs.state != RepoState::Clean {
                list = list.child(self.render_state_banner(refs.state, cx));
            }

            let branches: Vec<_> = refs.branches.iter().filter(|b| matches(&b.name)).collect();
            let header_view = cx.entity();
            list = list.child(
                div()
                    .child(self.section_header(
                        Section::Branches,
                        fl!("sidebar-branches"),
                        branches.len(),
                        cx,
                    ))
                    .context_menu(move |menu, _, _| branches_header_menu(menu, &header_view)),
            );
            if !self.collapsed.contains(&Section::Branches) {
                // Pinned branches come first, by their full name, outside the folders.
                let marks = branch_view(&self.handle.path, cx);
                let (pinned, rest): (Vec<_>, Vec<_>) = branches
                    .iter()
                    .copied()
                    .partition(|b| marks.has(BranchMark::Pinned, &local_ref(&b.name)));
                let tree = crate::ref_tree::rows(
                    &rest,
                    |b| b.name.as_str(),
                    "branch",
                    1,
                    !filter.is_empty(),
                    |key| self.expanded_folders.contains(key),
                );
                for branch in &pinned {
                    list = list.child(self.branch_row(branch, branch.name.clone(), 1, &marks, cx));
                }
                for tree_row in tree {
                    let (branch, label, depth) = match tree_row {
                        TreeRow::Folder {
                            key,
                            name,
                            depth,
                            expanded,
                            count,
                        } => {
                            list =
                                list.child(self.folder_row(key, name, depth, expanded, count, cx));
                            continue;
                        }
                        TreeRow::Item { item, label, depth } => (item, label, depth),
                    };
                    list = list.child(self.branch_row(branch, label.to_owned(), depth, &marks, cx));
                }
            }

            let header_view = cx.entity();
            list = list.child(
                div()
                    .child(self.section_header(
                        Section::Remotes,
                        fl!("sidebar-remotes"),
                        refs.remotes.len(),
                        cx,
                    ))
                    .context_menu(move |menu, _, _| {
                        let view = header_view.clone();
                        menu.item(PopupMenuItem::new(fl!("menu-remote-add")).on_click(
                            move |_, window, cx| {
                                view.update(cx, |this, cx| this.add_remote(window, cx));
                            },
                        ))
                    }),
            );
            if !self.collapsed.contains(&Section::Remotes) {
                for remote in &refs.remotes {
                    let target = remote.name.clone();
                    let remote_branches: Vec<_> = refs
                        .remote_branches
                        .iter()
                        .filter(|b| b.remote == remote.name)
                        .filter(|b| matches(&format!("{}/{}", b.remote, b.name)))
                        .collect();
                    // A filter shows the matches even in a collapsed remote, as in folders.
                    let expanded =
                        !filter.is_empty() || !self.collapsed_remotes.contains(&remote.name);
                    let toggle = remote.name.clone();
                    let row = self
                        .ref_row(
                            ElementId::Name(format!("remote-{}", remote.name).into()),
                            Ph::Cloud,
                            remote.name.clone(),
                            remote_branches.len().to_string(),
                            false,
                            1,
                            cx,
                        )
                        .role(Role::TreeItem)
                        .aria_expanded(expanded)
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            if !this.collapsed_remotes.remove(&toggle) {
                                this.collapsed_remotes.insert(toggle.clone());
                            }
                            cx.notify();
                        }))
                        .drag_over::<DraggedBranch>(|style, _, _, cx| {
                            style.bg(cx.theme().drop_target)
                        })
                        .on_drop(cx.listener(move |this, drag: &DraggedBranch, window, cx| {
                            this.branch_dropped(
                                &drag.0,
                                DropTarget::Remote(target.clone()),
                                window,
                                cx,
                            )
                        }));
                    let view = cx.entity();
                    let menu_remote = remote.clone();
                    list = list.child(div().child(row).context_menu(move |menu, _, cx| {
                        remote_menu(menu, &view, &menu_remote, cx)
                    }));
                    if !expanded {
                        continue;
                    }
                    let tree = crate::ref_tree::rows(
                        &remote_branches,
                        |b| b.name.as_str(),
                        &format!("remote-{}", remote.name),
                        2,
                        !filter.is_empty(),
                        |key| self.expanded_folders.contains(key),
                    );
                    for tree_row in tree {
                        let (branch, label, depth) = match tree_row {
                            TreeRow::Folder {
                                key,
                                name,
                                depth,
                                expanded,
                                count,
                            } => {
                                list = list
                                    .child(self.folder_row(key, name, depth, expanded, count, cx));
                                continue;
                            }
                            TreeRow::Item { item, label, depth } => (item, label, depth),
                        };
                        let full = format!("{}/{}", branch.remote, branch.name);
                        let target = full.clone();
                        let commit = branch.target.clone();
                        let menu_remote = branch.remote.clone();
                        let menu_branch = branch.name.clone();
                        let row = self
                            .ref_row(
                                ElementId::Name(format!("remote-branch-{full}").into()),
                                Ph::GitBranch,
                                label.to_owned(),
                                String::new(),
                                false,
                                depth,
                                cx,
                            )
                            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                                if event.click_count() == 1 {
                                    this.reveal(commit.clone(), cx);
                                } else {
                                    this.run(
                                        Operation::Checkout {
                                            target: target.clone(),
                                        },
                                        window,
                                        cx,
                                    );
                                }
                            }));
                        let view = cx.entity();
                        list = list.child(div().child(row).context_menu(move |menu, _, cx| {
                            remote_branch_menu(menu, &view, &menu_remote, &menu_branch, cx)
                        }));
                    }
                }
            }

            let tags: Vec<_> = refs.tags.iter().filter(|t| matches(&t.name)).collect();
            list =
                list.child(self.section_header(Section::Tags, fl!("sidebar-tags"), tags.len(), cx));
            if !self.collapsed.contains(&Section::Tags) {
                for tag in tags {
                    let menu_name = tag.name.clone();
                    let commit = tag.target.clone();
                    let row = self
                        .ref_row(
                            ElementId::Name(format!("tag-{}", tag.name).into()),
                            Ph::Tag,
                            tag.name.clone(),
                            String::new(),
                            false,
                            1,
                            cx,
                        )
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.reveal(commit.clone(), cx);
                        }));
                    let view = cx.entity();
                    let remotes: Vec<String> =
                        refs.remotes.iter().map(|r| r.name.clone()).collect();
                    list = list.child(div().child(row).context_menu(move |menu, _, _| {
                        tag_menu(menu, &view, &menu_name, &remotes)
                    }));
                }
            }

            list = list.child(self.section_header(
                Section::Stashes,
                fl!("sidebar-stashes"),
                refs.stashes.len(),
                cx,
            ));
            if !self.collapsed.contains(&Section::Stashes) {
                for stash in &refs.stashes {
                    let index = stash.index;
                    let commit = stash.id.clone();
                    let row = self
                        .ref_row(
                            ElementId::Name(format!("stash-{}", stash.id).into()),
                            Ph::Archive,
                            stash.message.clone(),
                            String::new(),
                            false,
                            1,
                            cx,
                        )
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.reveal(commit.clone(), cx);
                        }));
                    let view = cx.entity();
                    list = list.child(
                        div()
                            .child(row)
                            .context_menu(move |menu, _, _| stash_menu(menu, &view, index)),
                    );
                }
            }

            // The section only exists in repositories with submodules.
            let submodules: Vec<_> = refs
                .submodules
                .iter()
                .filter(|s| matches(&s.path))
                .collect();
            if !refs.submodules.is_empty() {
                let header_view = cx.entity();
                list = list.child(
                    div()
                        .child(self.section_header(
                            Section::Submodules,
                            fl!("sidebar-submodules"),
                            submodules.len(),
                            cx,
                        ))
                        .context_menu(move |menu, _, _| submodules_menu(menu, &header_view)),
                );
            }
            if !self.collapsed.contains(&Section::Submodules) {
                for submodule in submodules {
                    let suffix = if submodule.checked_out.is_none() {
                        fl!("submodule-not-initialized")
                    } else if submodule.is_modified() {
                        fl!("submodule-modified")
                    } else {
                        String::new()
                    };
                    let path = submodule_path(&self.handle.path, &submodule.path);
                    let open_path = path.clone();
                    let row = self
                        .ref_row(
                            ElementId::Name(format!("submodule-{}", submodule.path).into()),
                            Ph::Package,
                            submodule.path.clone(),
                            suffix,
                            false,
                            1,
                            cx,
                        )
                        .on_click(cx.listener(move |_, event: &ClickEvent, _, cx| {
                            if event.click_count() == 2 {
                                cx.emit(RepoViewEvent::Open(open_path.clone()));
                            }
                        }));
                    let view = cx.entity();
                    let relative = submodule.path.clone();
                    list = list.child(div().child(row).context_menu(move |menu, _, _| {
                        submodule_menu(menu, &view, &path, &relative)
                    }));
                }
            }

            // Only once there is more than the main worktree, so most repositories never
            // see the section; "New worktree…" lives in the branch menus too.
            if refs.worktrees.len() > 1 {
                let worktrees: Vec<_> = refs
                    .worktrees
                    .iter()
                    .filter(|w| matches(&w.path) || w.branch.as_deref().is_some_and(matches))
                    .collect();
                let header_view = cx.entity();
                list = list.child(
                    div()
                        .child(self.section_header(
                            Section::Worktrees,
                            fl!("sidebar-worktrees"),
                            worktrees.len(),
                            cx,
                        ))
                        .context_menu(move |menu, _, _| branches_header_menu(menu, &header_view)),
                );
                if !self.collapsed.contains(&Section::Worktrees) {
                    for worktree in worktrees {
                        let name = worktree
                            .path
                            .rsplit(['/', '\\'])
                            .find(|part| !part.is_empty())
                            .unwrap_or(&worktree.path)
                            .to_owned();
                        let suffix = match (&worktree.branch, &worktree.head) {
                            (Some(branch), _) => branch.clone(),
                            (None, Some(head)) => head.short(7).to_owned(),
                            (None, None) => String::new(),
                        };
                        let ui_path = crate::paths::from_backend(
                            self.handle.distro.as_deref(),
                            &worktree.path,
                        );
                        let open_path = ui_path.clone();
                        let is_current = worktree.is_current;
                        let row = self
                            .ref_row(
                                ElementId::Name(format!("worktree-{}", worktree.path).into()),
                                if is_current {
                                    Ph::Check
                                } else if worktree.locked {
                                    Ph::FolderLock
                                } else {
                                    Ph::FolderNotch
                                },
                                name,
                                suffix,
                                is_current,
                                1,
                                cx,
                            )
                            .on_click(cx.listener(move |_, event: &ClickEvent, _, cx| {
                                if event.click_count() == 2 && !is_current {
                                    cx.emit(RepoViewEvent::Open(open_path.clone()));
                                }
                            }));
                        let view = cx.entity();
                        let menu_worktree = (*worktree).clone();
                        list = list.child(div().child(row).context_menu(move |menu, _, _| {
                            worktree_menu(menu, &view, &menu_worktree, &ui_path)
                        }));
                    }
                }
            }
        }

        let card = self.render_branch_card(cx);
        // The split's divider draws the right edge.
        v_flex()
            .size_full()
            .bg(theme.sidebar)
            .text_color(theme.sidebar_foreground)
            .child(card)
            .child(
                div().flex_none().px_2().py_1().child(
                    Input::new(&self.filter).small().cleanable(true).prefix(
                        Icon::new(Ph::MagnifyingGlass)
                            .size_3p5()
                            .text_color(theme.muted_foreground),
                    ),
                ),
            )
            .child(
                div()
                    .id("sidebar-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scrollbar()
                    .child(list),
            )
    }

    fn section_header(
        &self,
        section: Section,
        title: String,
        count: usize,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme().clone();
        let collapsed = self.collapsed.contains(&section);
        let empty = count == 0;
        h_flex()
            .id(ElementId::Name(format!("section-{section:?}").into()))
            .mt_2()
            .mx_1()
            .h_6()
            .px_1()
            .gap_1()
            .text_xs()
            .font_medium()
            .text_color(theme.muted_foreground)
            // An empty section has nothing to open: no caret (its slot stays) and a quieter
            // title.
            .when(empty, |this| this.opacity(0.6))
            .child(div().flex_none().size_3p5().when(!empty, |this| {
                this.child(
                    Icon::new(if collapsed {
                        Ph::CaretRight
                    } else {
                        Ph::CaretDown
                    })
                    .size_3p5(),
                )
            }))
            .child(div().flex_1().child(title))
            .when(
                count > 0 && super::diff_settings::get(cx).sidebar_counts,
                |this| this.child(count.to_string()),
            )
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                if let Some(ix) = this.collapsed.iter().position(|s| *s == section) {
                    this.collapsed.remove(ix);
                } else {
                    this.collapsed.push(section);
                }
                cx.notify();
            }))
    }

    /// A branch folder; a click opens or closes it.
    fn folder_row(
        &self,
        key: String,
        name: &str,
        depth: usize,
        expanded: bool,
        count: usize,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        self.ref_row(
            ElementId::Name(format!("folder-{key}").into()),
            if expanded { Ph::FolderOpen } else { Ph::Folder },
            name.to_owned(),
            count.to_string(),
            false,
            depth,
            cx,
        )
        .role(Role::TreeItem)
        .aria_expanded(expanded)
        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
            if !this.expanded_folders.remove(&key) {
                this.expanded_folders.insert(key.clone());
            }
            cx.notify();
        }))
    }

    /// A local branch in the sidebar, with its marks (pinned, filtered, hidden) and menu.
    fn branch_row(
        &self,
        branch: &tenon_model::BranchInfo,
        label: String,
        depth: usize,
        marks: &BranchView,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let name = branch.name.clone();
        // How far the branch is from its upstream, as the branch card's chips; the current
        // branch shows it on the card already.
        let counts = branch
            .upstream
            .as_ref()
            .filter(|_| !branch.is_head)
            .map(|upstream| {
                [
                    (Ph::ArrowUp, upstream.ahead.unwrap_or(0), theme.success),
                    (Ph::ArrowDown, upstream.behind.unwrap_or(0), theme.warning),
                ]
            })
            .into_iter()
            .flatten()
            .filter(|(_, n, _)| *n > 0)
            .map(|(icon, n, color)| sync_chip(icon, n, color, &theme));
        let icon = if branch.is_head {
            Ph::Check
        } else {
            Ph::GitBranch
        };
        let full = local_ref(&name);
        let shown: Vec<Ph> = [
            (BranchMark::Pinned, Ph::PushPin),
            (BranchMark::Filtered, Ph::Funnel),
            (BranchMark::Hidden, Ph::EyeSlash),
        ]
        .into_iter()
        .filter(|(mark, _)| marks.has(*mark, &full))
        .map(|(_, icon)| icon)
        .collect();
        let is_head = branch.is_head;
        let commit = branch.target.clone();
        let menu_name = name.clone();
        let row = self
            .ref_row(
                ElementId::Name(format!("branch-{name}").into()),
                icon,
                label,
                String::new(),
                is_head,
                depth,
                cx,
            )
            .children(counts)
            .children(shown.into_iter().map(|icon| {
                Icon::new(icon)
                    .size_3()
                    .flex_none()
                    .text_color(theme.muted_foreground)
            }))
            .on_drag(DraggedBranch(name.clone()), move |drag, _, window, cx| {
                // The sidebar's width less the row's margins.
                let width = gpui_kit::rems(sidebar_width(cx)).to_pixels(window.rem_size())
                    - gpui_kit::px(8.);
                cx.new(|_| DragPreview {
                    name: drag.0.clone().into(),
                    icon,
                    width,
                })
            })
            .drag_over::<DraggedBranch>(|style, _, _, cx| style.bg(cx.theme().drop_target))
            .on_drop(cx.listener({
                let target = name.clone();
                move |this, drag: &DraggedBranch, window, cx| {
                    this.branch_dropped(&drag.0, DropTarget::Branch(target.clone()), window, cx)
                }
            }))
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                if event.click_count() == 1 {
                    this.reveal(commit.clone(), cx);
                } else if !is_head {
                    this.run(
                        Operation::Checkout {
                            target: name.clone(),
                        },
                        window,
                        cx,
                    );
                }
            }));
        let view = cx.entity();
        div()
            .child(row)
            .context_menu(move |menu, window, cx| {
                branch_menu(menu, &view, &menu_name, is_head, window, cx)
            })
            .into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn ref_row(
        &self,
        id: ElementId,
        icon: Ph,
        label: String,
        suffix: String,
        emphasized: bool,
        depth: usize,
        cx: &mut Context<Self>,
    ) -> gpui_kit::Stateful<gpui_kit::Div> {
        let theme = cx.theme().clone();
        // Only names too long for the sidebar get a tooltip; a short one would just cover
        // the rows below.
        let tooltip: Option<SharedString> =
            (label.chars().count() + 2 * depth > 30).then(|| label.clone().into());
        h_flex()
            .id(id)
            .role(Role::ListItem)
            .aria_label(label.clone())
            .mx_1()
            .h_6()
            .pr_2()
            .pl_1()
            .gap_1p5()
            .rounded(theme.radius)
            .text_sm()
            .hover(|this| this.bg(theme.list_hover))
            .when(emphasized, |this| this.font_medium())
            // One `w_4` column per level below the first, with a guide line, as in the file
            // trees.
            .child(super::local_changes::indent_guides(
                depth.saturating_sub(1),
                theme.border,
            ))
            .child(Icon::new(icon).size_3p5().text_color(if emphasized {
                theme.primary
            } else {
                theme.muted_foreground
            }))
            .child(div().flex_1().min_w_0().truncate().child(label))
            .when(!suffix.is_empty(), |this| {
                // At most half the row, so a long suffix (a worktree's branch) never
                // squeezes the name away.
                this.child(
                    div()
                        .flex_shrink(1.)
                        .min_w_0()
                        .max_w_1_2()
                        .truncate()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(suffix),
                )
            })
            .when_some(tooltip, |this, tooltip| {
                this.tooltip(move |window, cx| Tooltip::new(tooltip.clone()).build(window, cx))
            })
    }

    fn render_state_banner(&self, state: RepoState, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let label = match state {
            RepoState::Merging => fl!("state-merging"),
            RepoState::Rebasing => fl!("state-rebasing"),
            RepoState::CherryPicking => fl!("state-cherry-picking"),
            RepoState::Reverting => fl!("state-reverting"),
            RepoState::Bisecting => fl!("state-bisecting"),
            RepoState::ApplyingPatches => fl!("state-applying-patches"),
            RepoState::Clean => return div().into_any_element(),
        };
        let can_continue = !matches!(state, RepoState::Bisecting);
        // What to do next: resolve conflicts, or (a rebase stopped without any) amend the
        // commit it stopped at.
        let conflicted = self.status.entries.iter().any(|entry| {
            matches!(entry.unstaged, Some(FileChange::Conflicted(_)))
                || matches!(entry.staged, Some(FileChange::Conflicted(_)))
        });
        let hint = if conflicted {
            Some(fl!("state-hint-conflicts"))
        } else if state == RepoState::Rebasing {
            self.refs
                .as_ref()
                .and_then(|refs| refs.head_commit.as_ref())
                .map(|id| fl!("state-hint-rebase-stopped", commit = id.short(7)))
        } else {
            None
        };
        v_flex()
            .m_2()
            .p_2()
            .gap_2()
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.warning)
            .text_sm()
            .child(
                h_flex()
                    .gap_1p5()
                    .child(Icon::new(Ph::Warning).size_4().text_color(theme.warning))
                    .child(label),
            )
            .children(hint.map(|hint| {
                div()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(hint)
            }))
            .child(
                h_flex()
                    .gap_1()
                    .when(can_continue, |this| {
                        this.child(
                            Button::new("state-continue")
                                .xsmall()
                                .outline()
                                .label(fl!("state-continue"))
                                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                                    this.run(Operation::Continue, window, cx)
                                })),
                        )
                    })
                    .child(
                        Button::new("state-abort")
                            .xsmall()
                            .ghost()
                            .label(fl!("state-abort"))
                            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                                this.run(Operation::Abort, window, cx)
                            })),
                    ),
            )
            .into_any_element()
    }
}

/// The first row of a branch's menu: its name and the Pin, Filter and Hide toggles,
/// which leave the menu open.
fn branch_marks_item(path: String, reference: &str, name: &str) -> PopupMenuItem {
    let (reference, name) = (reference.to_owned(), SharedString::from(name.to_owned()));
    let label = name.to_string();
    PopupMenuItem::element(move |_, cx| {
        let theme = cx.theme().clone();
        let marks = branch_view(&path, cx);
        let toggle = |id: &'static str, mark: BranchMark, icon: Ph, off_icon: Ph, tip: String| {
            let on = marks.has(mark, &reference);
            let (path, reference) = (path.clone(), reference.clone());
            Button::new(id)
                .xsmall()
                .ghost()
                .icon(if on { icon } else { off_icon })
                .selected(on)
                .accessibility_label(tip.clone())
                .tooltip(tip)
                .on_click(move |_, window, cx| {
                    cx.stop_propagation();
                    update_branch_view(&path, cx, |view| view.toggle(mark, &reference));
                    window.refresh();
                })
        };
        h_flex()
            .w_full()
            .min_w(rems(14.))
            .gap_1()
            .child(
                Icon::new(Ph::GitBranch)
                    .size_3p5()
                    .text_color(theme.muted_foreground),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .font_medium()
                    .child(name.clone()),
            )
            .child(toggle(
                "mark-pinned",
                BranchMark::Pinned,
                Ph::PushPin,
                Ph::PushPin,
                fl!("branch-mark-pinned"),
            ))
            .child(toggle(
                "mark-filtered",
                BranchMark::Filtered,
                Ph::Funnel,
                Ph::Funnel,
                fl!("branch-mark-filtered"),
            ))
            .child(toggle(
                "mark-hidden",
                BranchMark::Hidden,
                Ph::EyeSlash,
                Ph::Eye,
                fl!("branch-mark-hidden"),
            ))
    })
    .accessibility_label(label)
}

pub(super) fn branch_menu(
    menu: PopupMenu,
    view: &Entity<RepoView>,
    name: &str,
    is_head: bool,
    window: &mut Window,
    cx: &mut gpui_kit::Context<PopupMenu>,
) -> PopupMenu {
    let item = |label: String, operation: Operation| {
        let view = view.clone();
        PopupMenuItem::new(label).on_click(move |_, window, cx| {
            view.update(cx, |this, cx| this.run(operation.clone(), window, cx));
        })
    };
    let head = head_name(view.read(cx).refs.as_ref());
    let new_from = {
        let view = view.clone();
        let start = name.to_owned();
        PopupMenuItem::new(fl!("menu-new-branch")).on_click(move |_, window, cx| {
            view.update(cx, |this, cx| {
                this.new_branch(Some(start.clone()), window, cx)
            });
        })
    };
    let rename = {
        let view = view.clone();
        let from = name.to_owned();
        PopupMenuItem::new(fl!("menu-rename")).on_click(move |_, window, cx| {
            let handle = view.read(cx).handle.clone();
            let from = from.clone();
            dialogs::prompt(
                window,
                cx,
                fl!("branch-rename-title"),
                None,
                from.clone(),
                fl!("branch-rename-ok"),
                move |to, window, cx| {
                    let to = branch_name(&to);
                    let operation = Operation::RenameBranch {
                        from: from.clone(),
                        to: to.clone(),
                    };
                    let task = handle.run(operation, window, cx);
                    let (path, from) = (handle.path.to_string(), from.clone());
                    cx.spawn(async move |cx| {
                        if task.await {
                            cx.update(|cx| {
                                update_branch_view(&path, cx, |view| {
                                    view.rename(&local_ref(&from), &local_ref(&to))
                                })
                            });
                        }
                    })
                    .detach();
                },
            );
        })
    };
    let new_worktree = {
        let view = view.clone();
        let branch = name.to_owned();
        PopupMenuItem::new(fl!("menu-branch-worktree"))
            .disabled(is_head)
            .on_click(move |_, window, cx| {
                view.update(cx, |this, cx| {
                    this.add_worktree(Some(branch.clone()), window, cx)
                });
            })
    };
    // Upstream: the remote branches to pick from, and the current one.
    let (upstream, remote_branches, fast_forward) = {
        let refs = view.read(cx).refs.as_ref();
        let tracked = refs
            .and_then(|refs| refs.branches.iter().find(|branch| branch.name == name))
            .and_then(|branch| branch.upstream.as_ref());
        let upstream = tracked.map(|upstream| upstream.name.clone());
        // Only behind its upstream, and not checked out: can move forward without a checkout.
        let fast_forward = tracked
            .filter(|upstream| {
                !is_head && upstream.ahead == Some(0) && upstream.behind.is_some_and(|n| n > 0)
            })
            .map(|upstream| upstream.name.clone());
        let remote_branches: Vec<String> = refs
            .map(|refs| {
                refs.remote_branches
                    .iter()
                    .filter(|branch| branch.name != "HEAD")
                    .map(|branch| format!("{}/{}", branch.remote, branch.name))
                    .collect()
            })
            .unwrap_or_default();
        (upstream, remote_branches, fast_forward)
    };
    let fast_forward = fast_forward.map(|target| {
        item(
            fl!("menu-branch-fast-forward", upstream = target.as_str()),
            Operation::FastForward {
                branch: name.to_owned(),
                upstream: target.clone(),
            },
        )
    });
    // Where Push sends the branch, and the page that opens a pull request from it.
    let (push_remote, pull_request) = {
        let refs = view.read(cx).refs.as_ref();
        let target = refs.and_then(|refs| crate::sync::push_default_for(refs, name));
        let url = target.as_ref().and_then(|target| {
            let remote = refs?
                .remotes
                .iter()
                .find(|remote| remote.name == target.target.remote)?;
            crate::hosting::pull_request_url(
                remote.fetch_url.as_deref()?,
                &target.target.branch,
                super::host_services(cx),
            )
        });
        (target.map(|target| target.target.remote), url)
    };
    let pull = is_head.then(|| {
        let view = view.clone();
        PopupMenuItem::new(fl!("menu-branch-pull")).on_click(move |_, window, cx| {
            view.update(cx, |this, cx| this.pull(window, cx));
        })
    });
    let push = push_remote.map(|remote| {
        let view = view.clone();
        let branch = name.to_owned();
        PopupMenuItem::new(fl!("menu-branch-push", remote = remote.as_str())).on_click(
            move |_, window, cx| {
                view.update(cx, |this, cx| {
                    this.push_branch(branch.clone(), None, window, cx)
                });
            },
        )
    });
    let pull_request = pull_request.map(|url| {
        PopupMenuItem::new(fl!("menu-branch-pull-request"))
            .on_click(move |_, _, cx| cx.open_url(&url))
    });
    let interactive = {
        let view = view.clone();
        let target = view
            .read(cx)
            .refs
            .as_ref()
            .and_then(|refs| refs.branches.iter().find(|branch| branch.name == name))
            .map(|branch| branch.target.clone());
        PopupMenuItem::new(fl!(
            "menu-interactive-rebase-onto",
            head = head.as_str(),
            name = name
        ))
        .disabled(target.is_none())
        .on_click(move |_, window, cx| {
            if let Some(target) = target.clone() {
                let repo = view.read(cx).handle.clone();
                super::rebase::open(repo, target, window, cx);
            }
        })
    };
    let tracking = {
        let (view, branch) = (view.clone(), name.to_owned());
        move |sub: PopupMenu, _: &mut Window, _: &mut gpui_kit::Context<PopupMenu>| {
            let set = |label: String, target: Option<String>| {
                let view = view.clone();
                let operation = Operation::SetUpstream {
                    branch: branch.clone(),
                    upstream: target,
                };
                PopupMenuItem::new(label).on_click(move |_, window, cx| {
                    view.update(cx, |this, cx| this.run(operation.clone(), window, cx));
                })
            };
            let sub = remote_branches.iter().fold(sub, |sub, remote| {
                sub.item(
                    set(remote.clone(), Some(remote.clone()))
                        .checked(upstream.as_deref() == Some(remote.as_str())),
                )
            });
            sub.separator()
                .item(set(fl!("menu-branch-untrack"), None).disabled(upstream.is_none()))
        }
    };
    // Switch to it, sync it, combine it with the current branch, manage it.
    let mut menu = menu
        .item(branch_marks_item(
            view.read(cx).handle.path.to_string(),
            &local_ref(name),
            name,
        ))
        .separator();
    if !is_head {
        menu = menu
            .item(item(
                fl!("menu-checkout"),
                Operation::Checkout {
                    target: name.to_owned(),
                },
            ))
            .item(new_worktree)
            .separator();
    }
    let syncing = fast_forward.is_some() || pull.is_some() || push.is_some();
    menu = menu
        .when_some(fast_forward, |menu, item| menu.item(item))
        .when_some(pull, |menu, item| menu.item(item))
        .when_some(push, |menu, item| menu.item(item))
        .when_some(pull_request, |menu, item| menu.item(item))
        .when(syncing, |menu| menu.separator());
    if !is_head {
        menu = menu
            .item(item(
                fl!("menu-merge-into-head", name = name, head = head.as_str()),
                Operation::Merge {
                    rev: name.to_owned(),
                    no_ff: false,
                    squash: false,
                },
            ))
            .item(item(
                fl!("menu-rebase-onto", head = head.as_str(), name = name),
                Operation::Rebase {
                    onto: name.to_owned(),
                },
            ))
            .item(interactive)
            .separator();
    }
    menu = menu
        .item(new_from)
        .item(rename)
        .submenu(fl!("menu-branch-track"), window, cx, tracking)
        .item(copy_name(name));
    if !is_head {
        let view = view.clone();
        let name = name.to_owned();
        menu = menu
            .separator()
            .item(PopupMenuItem::new(fl!("menu-delete")).danger().on_click(
                move |_, window, cx| {
                    let handle = view.read(cx).handle.clone();
                    let name = name.clone();
                    dialogs::confirm(
                        window,
                        cx,
                        fl!("branch-delete-title"),
                        fl!("branch-delete-description", name = name.as_str()),
                        fl!("branch-delete-ok"),
                        true,
                        move |window, cx| {
                            let operation = Operation::DeleteBranch {
                                name: name.clone(),
                                force: true,
                            };
                            handle.run(operation, window, cx).detach();
                        },
                    );
                },
            ));
    }
    menu
}

pub(super) fn remote_branch_menu(
    menu: PopupMenu,
    view: &Entity<RepoView>,
    remote: &str,
    branch: &str,
    cx: &gpui_kit::App,
) -> PopupMenu {
    let full = format!("{remote}/{branch}");
    let run = |label: String, operation: Operation| {
        let view = view.clone();
        PopupMenuItem::new(label).on_click(move |_, window, cx| {
            view.update(cx, |this, cx| this.run(operation.clone(), window, cx));
        })
    };
    let delete = {
        let view = view.clone();
        let (remote, branch) = (remote.to_owned(), branch.to_owned());
        let full = full.clone();
        PopupMenuItem::new(fl!("menu-delete"))
            .danger()
            .on_click(move |_, window, cx| {
                let handle = view.read(cx).handle.clone();
                let (remote, branch) = (remote.clone(), branch.clone());
                dialogs::confirm(
                    window,
                    cx,
                    fl!("branch-delete-title"),
                    fl!("branch-delete-remote-description", name = full.as_str()),
                    fl!("branch-delete-ok"),
                    true,
                    move |window, cx| {
                        let operation = Operation::DeleteRemoteBranch {
                            remote: remote.clone(),
                            name: branch.clone(),
                        };
                        handle.run(operation, window, cx).detach();
                    },
                );
            })
    };
    // git makes a local branch tracking the remote one when it does not exist yet.
    let worktree = {
        let view = view.clone();
        let branch = branch.to_owned();
        PopupMenuItem::new(fl!("menu-branch-worktree")).on_click(move |_, window, cx| {
            view.update(cx, |this, cx| {
                this.add_worktree(Some(branch.clone()), window, cx)
            });
        })
    };
    let head = head_name(view.read(cx).refs.as_ref());
    menu.item(run(
        fl!("menu-checkout"),
        Operation::Checkout {
            target: full.clone(),
        },
    ))
    .item(worktree)
    .item(run(
        fl!(
            "menu-merge-into-head",
            name = full.as_str(),
            head = head.as_str()
        ),
        Operation::Merge {
            rev: full.clone(),
            no_ff: false,
            squash: false,
        },
    ))
    .item(run(
        fl!(
            "menu-rebase-onto",
            head = head.as_str(),
            name = full.as_str()
        ),
        Operation::Rebase { onto: full.clone() },
    ))
    .item(copy_name(&full))
    .separator()
    .item(delete)
}

/// The checked-out branch's name for menu items that change it; `HEAD` when detached.
pub(super) fn head_name(refs: Option<&RefsSnapshot>) -> String {
    match refs.map(|refs| &refs.head) {
        Some(Head::Branch(name) | Head::Unborn(name)) => name.clone(),
        _ => "HEAD".to_owned(),
    }
}

/// "Copy name" for a branch, remote branch or tag.
fn copy_name(name: &str) -> PopupMenuItem {
    let name = name.to_owned();
    PopupMenuItem::new(fl!("menu-copy-name")).on_click(move |_, window, cx| {
        super::copy_to_clipboard(name.clone(), window, cx);
    })
}

pub(super) fn tag_menu(
    menu: PopupMenu,
    view: &Entity<RepoView>,
    name: &str,
    remotes: &[String],
) -> PopupMenu {
    let mut menu = menu;
    for remote in remotes {
        let view = view.clone();
        let operation = Operation::PushTag {
            remote: remote.clone(),
            name: name.to_owned(),
        };
        menu = menu.item(
            PopupMenuItem::new(fl!("menu-push-tag", remote = remote.as_str())).on_click(
                move |_, window, cx| {
                    view.update(cx, |this, cx| this.run(operation.clone(), window, cx));
                },
            ),
        );
    }
    let view = view.clone();
    let operation = Operation::DeleteTag {
        name: name.to_owned(),
    };
    menu.item(copy_name(name)).separator().item(
        PopupMenuItem::new(fl!("menu-delete"))
            .danger()
            .on_click(move |_, window, cx| {
                view.update(cx, |this, cx| this.run(operation.clone(), window, cx));
            }),
    )
}

fn stash_menu(menu: PopupMenu, view: &Entity<RepoView>, index: u32) -> PopupMenu {
    let item = |label: String, operation: Operation| {
        let view = view.clone();
        PopupMenuItem::new(label).on_click(move |_, window, cx| {
            view.update(cx, |this, cx| this.run(operation.clone(), window, cx));
        })
    };
    menu.item(item(
        fl!("menu-stash-apply"),
        Operation::StashApply { index, pop: false },
    ))
    .item(item(
        fl!("menu-stash-pop"),
        Operation::StashApply { index, pop: true },
    ))
    .separator()
    .item(item(fl!("menu-stash-drop"), Operation::StashDrop { index }).danger())
}

fn remote_menu(
    menu: PopupMenu,
    view: &Entity<RepoView>,
    remote: &RemoteInfo,
    cx: &gpui_kit::App,
) -> PopupMenu {
    let fetch_view = view.clone();
    let fetch_name = remote.name.clone();
    let remove_view = view.clone();
    let remove_name = remote.name.clone();
    let url = remote.fetch_url.clone();
    let edit = {
        let view = view.clone();
        let name = remote.name.clone();
        let url = remote.fetch_url.clone().unwrap_or_default();
        PopupMenuItem::new(fl!("menu-remote-edit")).on_click(move |_, window, cx| {
            let view = view.clone();
            let old_name = name.clone();
            dialogs::prompt_fields(
                window,
                cx,
                fl!("remote-edit-title"),
                vec![
                    (fl!("remote-name"), name.clone()),
                    (fl!("remote-url"), url.clone()),
                ],
                fl!("remote-edit-ok"),
                move |values, window, cx| {
                    if let [new_name, url] = values.as_slice() {
                        let operation = Operation::EditRemote {
                            name: old_name.clone(),
                            new_name: new_name.clone(),
                            url: url.clone(),
                        };
                        view.update(cx, |this, cx| this.run(operation, window, cx));
                    }
                },
            );
        })
    };
    let web = remote
        .fetch_url
        .as_deref()
        .and_then(|url| crate::hosting::repo_url(url, super::host_services(cx)));
    let add = {
        let view = view.clone();
        PopupMenuItem::new(fl!("menu-remote-add")).on_click(move |_, window, cx| {
            view.update(cx, |this, cx| this.add_remote(window, cx));
        })
    };
    let automatic = {
        let path = view.read(cx).handle.path.to_string();
        let name = remote.name.clone();
        let on = !branch_view(&path, cx).manual_fetch.contains(&name);
        PopupMenuItem::new(fl!("menu-remote-auto-fetch"))
            .checked(on)
            .on_click(move |_, _, cx| {
                let name = name.clone();
                update_branch_view(&path, cx, move |view| {
                    if on {
                        view.manual_fetch.push(name);
                    } else {
                        view.manual_fetch.retain(|remote| *remote != name);
                    }
                });
            })
    };
    // Fetch, change, open on the host, then the address.
    menu.item(
        PopupMenuItem::new(fl!("menu-fetch")).on_click(move |_, window, cx| {
            let operation = Operation::Fetch {
                remote: Some(fetch_name.clone()),
                prune: true,
            };
            fetch_view.update(cx, |this, cx| this.run(operation, window, cx));
        }),
    )
    .item(automatic)
    .separator()
    .item(edit)
    .item(
        PopupMenuItem::new(fl!("menu-delete"))
            .danger()
            .on_click(move |_, window, cx| {
                let view = remove_view.clone();
                let name = remove_name.clone();
                dialogs::confirm(
                    window,
                    cx,
                    fl!("remote-remove-title"),
                    fl!("remote-remove-description", remote = name.clone()),
                    fl!("remote-remove-ok"),
                    true,
                    move |window, cx| {
                        let operation = Operation::RemoveRemote { name: name.clone() };
                        view.update(cx, |this, cx| this.run(operation, window, cx));
                    },
                );
            }),
    )
    .separator()
    .when_some(web, |menu, web| {
        menu.item(
            PopupMenuItem::new(fl!("menu-commit-open-in-browser"))
                .on_click(move |_, _, cx| cx.open_url(&web)),
        )
    })
    .item(add)
    .when_some(url, |menu, url| {
        menu.separator()
            .item(
                PopupMenuItem::new(fl!("menu-remote-copy-url")).on_click(move |_, window, cx| {
                    super::copy_to_clipboard(url.clone(), window, cx);
                }),
            )
    })
}

/// A submodule's menu: open it in a tab, update just it, copy its path, remove it.
fn submodule_menu(
    menu: PopupMenu,
    view: &Entity<RepoView>,
    path: &str,
    relative: &str,
) -> PopupMenu {
    let open = {
        let (view, path) = (view.clone(), path.to_owned());
        PopupMenuItem::new(fl!("menu-submodule-open")).on_click(move |_, _, cx| {
            view.update(cx, |_, cx| cx.emit(RepoViewEvent::Open(path.clone())));
        })
    };
    let update = {
        let (view, relative) = (view.clone(), relative.to_owned());
        PopupMenuItem::new(fl!("menu-submodule-update")).on_click(move |_, window, cx| {
            view.update(cx, |this, cx| {
                this.update_submodules(vec![relative.clone()], window, cx)
            });
        })
    };
    let copy = {
        let path = path.to_owned();
        PopupMenuItem::new(fl!("changes-menu-copy-path")).on_click(move |_, window, cx| {
            super::copy_to_clipboard(path.clone(), window, cx);
        })
    };
    let remove = {
        let (view, relative) = (view.clone(), relative.to_owned());
        PopupMenuItem::new(fl!("menu-submodule-remove"))
            .danger()
            .on_click(move |_, window, cx| {
                let (view, relative) = (view.clone(), relative.clone());
                dialogs::confirm(
                    window,
                    cx,
                    fl!("submodule-remove-title"),
                    fl!("submodule-remove-description", path = relative.as_str()),
                    fl!("submodule-remove-ok"),
                    true,
                    move |window, cx| {
                        let operation = Operation::SubmoduleRemove {
                            path: relative.clone(),
                        };
                        view.update(cx, |this, cx| this.run(operation, window, cx));
                    },
                );
            })
    };
    menu.item(open)
        .item(update)
        .item(copy)
        .separator()
        .item(remove)
}

/// The Submodules header's menu (also under Repository > Submodules).
fn submodules_menu(menu: PopupMenu, view: &Entity<RepoView>) -> PopupMenu {
    let add = {
        let view = view.clone();
        PopupMenuItem::new(fl!("menu-submodule-add")).on_click(move |_, window, cx| {
            view.update(cx, |this, cx| this.add_submodule(window, cx));
        })
    };
    let update = {
        let view = view.clone();
        PopupMenuItem::new(fl!("menu-submodules-update")).on_click(move |_, window, cx| {
            view.update(cx, |this, cx| {
                this.update_submodules(Vec::new(), window, cx)
            });
        })
    };
    let sync = {
        let view = view.clone();
        PopupMenuItem::new(fl!("menu-submodules-sync")).on_click(move |_, window, cx| {
            view.update(cx, |this, cx| this.sync_submodules(window, cx));
        })
    };
    menu.item(add).separator().item(update).item(sync)
}

fn branches_header_menu(menu: PopupMenu, view: &Entity<RepoView>) -> PopupMenu {
    let new_branch = view.clone();
    let new_worktree = view.clone();
    menu.item(
        PopupMenuItem::new(fl!("menu-new-branch")).on_click(move |_, window, cx| {
            new_branch.update(cx, |this, cx| this.new_branch(None, window, cx));
        }),
    )
    .item(
        PopupMenuItem::new(fl!("menu-new-worktree")).on_click(move |_, window, cx| {
            new_worktree.update(cx, |this, cx| this.add_worktree(None, window, cx));
        }),
    )
}

fn worktree_menu(
    menu: PopupMenu,
    view: &Entity<RepoView>,
    worktree: &WorktreeInfo,
    ui_path: &str,
) -> PopupMenu {
    let open_view = view.clone();
    let open_path = ui_path.to_owned();
    let remove_view = view.clone();
    let remove_path = worktree.path.clone();
    menu.item(
        PopupMenuItem::new(fl!("menu-worktree-open"))
            .disabled(worktree.is_current)
            .on_click(move |_, _, cx| {
                open_view.update(cx, |_, cx| cx.emit(RepoViewEvent::Open(open_path.clone())));
            }),
    )
    .separator()
    .item(
        PopupMenuItem::new(fl!("menu-worktree-remove"))
            .danger()
            .disabled(worktree.is_main || worktree.is_current)
            .on_click(move |_, window, cx| {
                let handle = remove_view.read(cx).handle.clone();
                let path = remove_path.clone();
                dialogs::confirm(
                    window,
                    cx,
                    fl!("worktree-remove-title"),
                    fl!("worktree-remove-description", path = path.as_str()),
                    fl!("worktree-remove-ok"),
                    true,
                    move |window, cx| {
                        let operation = Operation::RemoveWorktree {
                            path: path.clone(),
                            force: false,
                        };
                        handle.run(operation, window, cx).detach();
                    },
                );
            }),
    )
}

/// The path of submodule `relative` (with `/`) inside the repository at `repo`, in the
/// syntax of `repo`.
fn submodule_path(repo: &str, relative: &str) -> String {
    if repo.contains('\\') {
        crate::paths::join(repo, &relative.replace('/', "\\"))
    } else {
        crate::paths::join(repo, relative)
    }
}

impl Drop for RepoView {
    fn drop(&mut self) {
        close_in_background(Arc::clone(&self.handle.backend), &self.info);
    }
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
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let content = match self.mode {
            Mode::LocalChanges => self.local_changes.clone().into_any_element(),
            Mode::History => self.history.clone().into_any_element(),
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
            let sidebar = self.render_sidebar(cx).into_any_element();
            super::split::horizontal(
                super::split::Horizontal {
                    id: "repo-sidebar",
                    width,
                    min_rems: SIDEBAR_MIN_REMS,
                    max_rems: SIDEBAR_MAX_REMS,
                },
                sidebar,
                content,
                |this: &mut Self, width| this.sidebar_dragged = Some(width),
                cx,
            )
            .into_any_element()
        };
        v_flex()
            .size_full()
            .min_h_0()
            .when(hidden && self.status.bisecting, |this| {
                this.child(self.render_bisect_band(cx))
            })
            .child(div().flex_1().min_h_0().child(body))
            .when_some(self.drop_menu.as_ref(), |this, (position, menu, _)| {
                this.child(
                    gpui_kit::deferred(
                        gpui_kit::anchored()
                            .position(*position)
                            .snap_to_window_with_margin(gpui_kit::px(8.))
                            .child(menu.clone()),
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
        window.push_notification(super::toast::warning(fl!("bisect-not-running")), cx);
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
                        window.push_notification(super::toast::failure(&error), cx);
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
                        let short = commit.get(..7).unwrap_or(&commit).to_owned();
                        let _ = history.update(cx, |history, cx| {
                            history.reveal(CommitId(commit.clone()), cx);
                        });
                        super::toast::success(fl!(
                            "bisect-found",
                            commit = short,
                            subject = subject
                        ))
                        .title(fl!("bisect-found-title"))
                    }
                };
                window.push_notification(toast, cx);
            });
        })
        .detach();
}

/// The last component of a path, for tab titles.
/// Opens Windows Terminal in the repository at `path`: a shell of its WSL distribution
/// for a WSL path, the default profile otherwise.
pub(super) fn open_terminal_at(path: &str, window: &mut Window, cx: &mut gpui_kit::App) {
    let mut command = std::process::Command::new("wt.exe");
    match tenon_backend::locate(path) {
        tenon_backend::Location::Wsl { distro, path } => {
            command.args(["wsl.exe", "-d", &distro, "--cd", &path]);
        }
        tenon_backend::Location::Local(_) => {
            command.args(["-d", path]);
        }
    }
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

/// How far a branch is from its upstream in one direction: an arrow and a count on a quiet
/// chip, in `success` (ahead) or `warning` (behind).
pub(super) fn sync_chip(
    icon: Ph,
    n: u32,
    color: gpui_kit::Hsla,
    theme: &gpui_kit::component::theme::Theme,
) -> impl IntoElement {
    h_flex()
        .flex_none()
        .gap_0p5()
        .px_1()
        .rounded(theme.radius)
        .bg(theme.muted)
        .text_xs()
        .text_color(color)
        .child(Icon::new(icon).size_3())
        .child(n.to_string())
}
