//! Opening repositories in tabs: the open and folder dialogs, retrying and initializing a failed
//! tab, the Start page, cloning and scanning the source folders.

use crate::ui::toast::ToastExt as _;
use std::sync::Arc;

use gpui_kit::{AppContext as _, Context, PathPromptOptions, Task, Window};
use tenon_backend::Backend;
use tenon_model::{Error, ErrorKind, OpId, RepoEvent, RepoId};

use crate::i18n::fl;
use crate::text;
use crate::ui::clone::CloneRequest;
use crate::ui::icons::Ph;
use crate::ui::repo::next_op_id;
use crate::ui::repo_view::{OpenedRepo, RepoView, RepoViewEvent, repo_title};
use crate::ui::start::{StartEvent, StartView};
use crate::ui::tasks::{self, TaskProgress};
use crate::ui::{clone, dialogs};

use super::{Cloning, Tab, TabState, Workspace};

impl Workspace {
    /// Opens `path` in a new tab (or switches to it if it is already open). Opening runs
    /// off the UI thread; starting a WSL agent can take a moment.
    pub(super) fn open(&mut self, path: String, activate: bool, cx: &mut Context<Self>) {
        let path = path.trim().to_owned();
        if path.is_empty() {
            return;
        }
        // Whoever opens a repository needs no welcome.
        self.welcome = None;
        self.settings.welcomed = true;
        if let Some(ix) = self.tabs.iter().position(|tab| tab.path == path) {
            if activate {
                self.active = ix;
                cx.notify();
            }
            return;
        }
        let key = self.next_key;
        self.next_key += 1;
        let task = self.start_opening(key, path.clone(), cx);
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
        self.arrange_groups(cx);
        self.settings.remember(&path);
        self.save(cx);
        self.refresh_start_pages(cx);
        cx.notify();
    }

    /// Does what a command line asked for (`tenon REPO --commit REV`, `--diff A..B`),
    /// whether it started this window or was handed over by another process.
    pub(in crate::ui) fn handoff(
        &mut self,
        request: crate::handoff::Request,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(path) = request.path else {
            return;
        };
        self.open(path, true, cx);
        let Some(show) = request.show else {
            return;
        };
        let Some(tab) = self.tabs.get(self.active) else {
            return;
        };
        match &tab.state {
            TabState::Open(view) => {
                view.update(cx, |repo, cx| repo.show_requested(show, window, cx));
            }
            // Shown once the repository is open; see `opened`.
            TabState::Opening => self.pending_show = Some((tab.key, show)),
            _ => {}
        }
    }

    /// Opens `path` in the background for the tab `key`.
    pub(super) fn start_opening(
        &mut self,
        key: u64,
        path: String,
        cx: &mut Context<Self>,
    ) -> Task<()> {
        let router = Arc::clone(&self.router);
        cx.spawn(async move |this, cx| {
            let opened = cx
                .background_spawn(async move { OpenedRepo::open(&router, &path) })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.opened(key, opened, window, cx);
            });
        })
    }

    /// The path of the tab `key`.
    pub(super) fn tab_path(&self, key: u64) -> Option<String> {
        let tab = self.tabs.iter().find(|tab| tab.key == key)?;
        Some(tab.path.clone())
    }

    /// Shows `path` (another worktree of the tab's repository) in the tab `key` instead
    /// of what it shows now, like switching branches: one tab per repository. If another
    /// tab already shows `path`, that one comes forward instead.
    pub(super) fn switch_tab(&mut self, key: u64, path: String, cx: &mut Context<Self>) {
        if let Some(ix) = self.tabs.iter().position(|tab| tab.path == path) {
            self.active = ix;
            cx.notify();
            return;
        }
        // The tab keeps showing its repository until the other one is open, so a worktree
        // that cannot be opened (its folder gone since the list was read) loses nothing.
        let router = Arc::clone(&self.router);
        cx.spawn(async move |this, cx| {
            let open_path = path.clone();
            let opened = cx
                .background_spawn(async move { OpenedRepo::open(&router, &open_path) })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.switched(key, path, opened, window, cx);
            });
        })
        .detach();
    }

    /// Shows `path` in the tab `key` once [`Self::switch_tab`] opened it, or says why it
    /// could not.
    fn switched(
        &mut self,
        key: u64,
        path: String,
        opened: tenon_model::Result<OpenedRepo>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let opened = match opened {
            Ok(opened) => opened,
            Err(error) => {
                window.push_toast(
                    crate::ui::toast::error(text::error(&error))
                        .title(fl!("worktree-switch-failed")),
                    cx,
                );
                return;
            }
        };
        let Some(tab) = self.tabs.iter_mut().find(|tab| tab.key == key) else {
            opened.close_in_background();
            return;
        };
        tab.title = repo_title(&path).into();
        tab.path = path.clone();
        // The view it showed closes its repository as it goes.
        tab._task = Task::ready(());
        self.opened(key, Ok(opened), window, cx);
        self.arrange_groups(cx);
        self.settings.remember(&path);
        self.save(cx);
        self.refresh_start_pages(cx);
        cx.notify();
    }

    /// Opens a tab's repository again after it failed to open.
    pub(super) fn retry_opening(&mut self, key: u64, cx: &mut Context<Self>) {
        let Some(path) = self.tab_path(key) else {
            return;
        };
        let task = self.start_opening(key, path, cx);
        if let Some(tab) = self.tabs.iter_mut().find(|tab| tab.key == key) {
            tab.state = TabState::Opening;
            tab._task = task;
        }
        cx.notify();
    }

    /// Creates a repository in the folder of the tab `key`, which is not one yet, then
    /// opens it there.
    pub(super) fn init_in_tab(&mut self, key: u64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.tab_path(key) else {
            return;
        };
        let router = Arc::clone(&self.router);
        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_spawn(async move {
                    let resolved = router.resolve(&path)?;
                    resolved.backend.init_repo(resolved.path)
                })
                .await;
            let _ = this.update_in(cx, |this, window, cx| match result {
                Ok(()) => this.retry_opening(key, cx),
                Err(error) => window.push_toast(
                    crate::ui::toast::error(text::error(&error)).title(fl!("init-failed")),
                    cx,
                ),
            });
        })
        .detach();
    }

    /// Closes the tab `key` and takes its path off the recent list, for a folder that
    /// is gone.
    pub(super) fn forget_tab(&mut self, key: u64, cx: &mut Context<Self>) {
        let Some(ix) = self.tabs.iter().position(|tab| tab.key == key) else {
            return;
        };
        let path = self.tabs[ix].path.clone();
        self.settings.recent.retain(|recent| *recent != path);
        self.close(ix, cx);
        self.closed.retain(|closed| *closed != path);
        self.refresh_start_pages(cx);
    }

    /// Opens the Start page, or switches to it if a tab shows it already.
    pub(super) fn open_start_page(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(ix) = self
            .tabs
            .iter()
            .position(|tab| matches!(tab.state, TabState::Start(_)))
        {
            self.activate(ix, cx);
            self.rescan(cx);
            return;
        }
        let (router, recent) = (Arc::clone(&self.router), self.settings.recent.clone());
        let folders = self.found.clone();
        let start = cx.new(|cx| StartView::new(router, recent, folders, window, cx));
        let key = self.next_key;
        self.next_key += 1;
        cx.subscribe_in(
            &start,
            window,
            move |this, _, event: &StartEvent, window, cx| match event {
                StartEvent::Open(path) => this.open_from_start_page(key, path.clone(), cx),
                StartEvent::PickFolder => this.pick_repository(window, cx),
                StartEvent::Clone => this.ask_to_clone(window, cx),
                StartEvent::Init => this.ask_to_init(window, cx),
                StartEvent::Forget(path) => {
                    this.settings.recent.retain(|recent| recent != path);
                    this.save(cx);
                    this.refresh_start_pages(cx);
                }
                StartEvent::ForgetMissing(paths) => this.forget_missing(paths, window, cx),
                StartEvent::Rescan => this.rescan_and_report(window, cx),
            },
        )
        .detach();
        self.tabs.push(Tab {
            key,
            path: String::new(),
            title: fl!("start-title").into(),
            state: TabState::Start(start),
            _task: Task::ready(()),
        });
        self.active = self.tabs.len() - 1;
        self.save(cx);
        self.rescan(cx);
        cx.notify();
    }

    /// Takes repositories that were not found off the recent list. A disk or distribution
    /// may only be away for now, so the notification offers Undo.
    fn forget_missing(&mut self, paths: &[String], window: &mut Window, cx: &mut Context<Self>) {
        let before = self.settings.recent.clone();
        self.settings
            .recent
            .retain(|recent| !paths.contains(recent));
        self.save(cx);
        self.refresh_start_pages(cx);
        let workspace = cx.weak_entity();
        let toast = crate::ui::toast::success(fl!("start-missing-forgotten", count = paths.len()))
            .action(fl!("toast-undo"), move |_, cx| {
                let _ = workspace.update(cx, |this, cx| {
                    // What was opened since stays on top.
                    let mut recent = std::mem::take(&mut this.settings.recent);
                    recent.retain(|path| !before.contains(path));
                    recent.extend(before.iter().cloned());
                    this.settings.recent = recent;
                    this.save(cx);
                    this.refresh_start_pages(cx);
                });
            });
        window.push_toast(toast, cx);
    }

    /// Opens `path` in place of the Start page tab `key`; switches to its tab
    /// instead if it is open already.
    pub(super) fn open_from_start_page(&mut self, key: u64, path: String, cx: &mut Context<Self>) {
        let path = path.trim().to_owned();
        let existing = self.tabs.iter().any(|tab| tab.path == path);
        self.open(path.clone(), true, cx);
        if existing {
            return;
        }
        // `open` may have moved the new tab into its group, and the Start page's tab with
        // it: both are looked up again rather than taken from the strip's end.
        let (Some(start), Some(opened)) = (
            self.tabs.iter().position(|tab| tab.key == key),
            self.tabs.iter().position(|tab| tab.path == path),
        ) else {
            return;
        };
        // The repository takes the Start page's place, unless its group put it elsewhere.
        let tab = self.tabs.remove(opened);
        let start = if opened < start { start - 1 } else { start };
        let grouped = super::tabs::tab_group(&tab.path, cx).is_some();
        if grouped {
            self.tabs.remove(start);
            let ix = if start < opened { opened - 1 } else { opened };
            self.tabs.insert(ix, tab);
            self.active = ix;
        } else {
            self.tabs[start] = tab;
            self.active = start;
        }
        self.arrange_groups(cx);
        if let Some(ix) = self.tabs.iter().position(|tab| tab.path == path) {
            self.active = ix;
        }
        self.save(cx);
        cx.notify();
    }

    /// Looks through the source folders again, off the UI thread (folders on WSL can be
    /// slow over 9P), and shows the result in The command palette and the Start page.
    pub(super) fn rescan(&mut self, cx: &mut Context<Self>) {
        let folders = self.settings.source_folders.clone();
        self.set_start_pages_scanning(true, cx);
        cx.spawn(async move |this, cx| {
            let found = cx
                .background_spawn(async move { scan_folders(folders) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.found = found;
                this.set_start_pages_scanning(false, cx);
                this.refresh_start_pages(cx);
            });
        })
        .detach();
    }

    /// "Rescan repositories" from the Start page: like [`Self::rescan`], then says what it
    /// found, or that there are no source folders to look in.
    pub(super) fn rescan_and_report(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings.source_folders.is_empty() {
            window.push_toast(
                crate::ui::toast::warning(fl!("start-rescan-no-folders")),
                cx,
            );
            return;
        }
        let folders = self.settings.source_folders.clone();
        self.set_start_pages_scanning(true, cx);
        cx.spawn_in(window, async move |this, cx| {
            let found = cx
                .background_spawn(async move { scan_folders(folders) })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                let count: usize = found.iter().map(|(_, repos)| repos.len()).sum();
                this.found = found;
                this.set_start_pages_scanning(false, cx);
                this.refresh_start_pages(cx);
                window.push_toast(
                    crate::ui::toast::success(fl!("start-rescan-done", count = count)),
                    cx,
                );
            });
        })
        .detach();
    }

    pub(super) fn set_start_pages_scanning(&mut self, scanning: bool, cx: &mut Context<Self>) {
        for tab in &self.tabs {
            if let TabState::Start(start) = &tab.state {
                start.update(cx, |start, cx| start.set_scanning(scanning, cx));
            }
        }
    }

    /// Shows the current recent list and source folders in the Start page tabs.
    /// Tells the Start page which repositories are open in tabs ("In a tab").
    pub(super) fn publish_open_repos(&self, cx: &mut Context<Self>) {
        let open = self
            .tabs
            .iter()
            .filter(|tab| !tab.path.is_empty())
            .map(|tab| tab.path.clone())
            .collect();
        crate::ui::start::set_open_repos(open, cx);
    }

    pub(super) fn refresh_start_pages(&mut self, cx: &mut Context<Self>) {
        self.publish_open_repos(cx);
        for tab in &self.tabs {
            if let TabState::Start(start) = &tab.state {
                let (recent, folders) = (self.settings.recent.clone(), self.found.clone());
                start.update(cx, |start, cx| start.set_lists(recent, folders, cx));
            }
        }
    }

    /// Shows the result of opening the repository of tab `key`.
    pub(super) fn opened(
        &mut self,
        key: u64,
        opened: tenon_model::Result<OpenedRepo>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(tab) = self.tabs.iter_mut().find(|tab| tab.key == key) else {
            if let Ok(stale) = opened {
                stale.close_in_background();
            }
            return;
        };
        tab.state = match opened {
            Ok(opened) => {
                let view = cx.new(|cx| RepoView::new(opened, window, cx));
                cx.observe(&view, |_, _, cx| cx.notify()).detach();
                cx.subscribe(
                    &view,
                    move |this, _, event: &RepoViewEvent, cx| match event {
                        RepoViewEvent::Open(path) => this.open(path.clone(), true, cx),
                        RepoViewEvent::Switch(path) => this.switch_tab(key, path.clone(), cx),
                    },
                )
                .detach();
                // What a command line asked to see in this repository once it is open.
                if let Some((_, show)) = self.pending_show.take_if(|(tab, _)| *tab == key) {
                    view.update(cx, |repo, cx| repo.show_requested(show, window, cx));
                }
                TabState::Open(view)
            }
            Err(error) => TabState::Failed(error),
        };
        cx.notify();
    }

    pub(super) fn ask_to_clone(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let folder = self
            .settings
            .clone_folder
            .clone()
            .or_else(|| self.settings.source_folders.first().cloned())
            .unwrap_or_default();
        clone::open(cx.weak_entity(), folder, window, cx);
    }

    /// Clones into a new tab that shows the progress, then opens the repository there.
    pub(in crate::ui) fn clone_repository(
        &mut self,
        request: CloneRequest,
        folder: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.settings.clone_folder = Some(folder);
        let key = self.next_key;
        self.next_key += 1;
        let op = next_op_id();
        let router = Arc::clone(&self.router);
        let CloneRequest {
            url,
            path,
            recursive,
        } = request;
        let task_path = path.clone();
        let task = cx.spawn_in(window, async move |this, cx| {
            let resolve_path = task_path.clone();
            let resolve_router = Arc::clone(&router);
            let resolved = cx
                .background_spawn(async move { resolve_router.resolve(&resolve_path) })
                .await;
            let resolved = match resolved {
                Ok(resolved) => resolved,
                Err(error) => {
                    let _ = this.update(cx, |this, cx| this.set_failed(key, error, cx));
                    return;
                }
            };
            let backend = Arc::clone(&resolved.backend);
            let _ = this.update_in(cx, |this, window, cx| {
                let events = this.watch_clone(key, op, Arc::clone(&backend), window, cx);
                let cancel = Arc::clone(&backend);
                let task = tasks::NewTask::new(fl!("tasks-cloning"))
                    .icon(Ph::DownloadSimple)
                    .repo(tasks::TaskRepo::new(task_path.clone()))
                    .cancel(move |_, cx| {
                        let backend = Arc::clone(&cancel);
                        cx.background_executor()
                            .spawn(async move { backend.cancel(op) })
                            .detach();
                    })
                    .start(cx);
                if let Some(tab) = this.tabs.iter_mut().find(|tab| tab.key == key) {
                    tab.state = TabState::Cloning(Cloning {
                        op,
                        backend: Arc::clone(&backend),
                        progress: None,
                        task,
                        _events: events,
                    });
                    cx.notify();
                }
            });
            let target = resolved.path.clone();
            let result = cx
                .background_spawn(async move { backend.clone_repo(op, url, target, recursive) })
                .await;
            match result {
                Ok(()) => {
                    let _ = this.update(cx, |this, cx| {
                        if let Some(tab) = this.tabs.iter_mut().find(|tab| tab.key == key) {
                            tab.state = TabState::Opening;
                            cx.notify();
                        }
                    });
                    let opened = cx
                        .background_spawn(async move { OpenedRepo::open(&router, &task_path) })
                        .await;
                    let _ = this.update_in(cx, |this, window, cx| {
                        this.opened(key, opened, window, cx);
                    });
                }
                Err(error) if error.kind == ErrorKind::Cancelled => {
                    let _ = this.update(cx, |this, cx| {
                        if let Some(ix) = this.tabs.iter().position(|tab| tab.key == key) {
                            this.tabs.remove(ix);
                            this.active = this.active.min(this.tabs.len().saturating_sub(1));
                            this.save(cx);
                            cx.notify();
                        }
                    });
                }
                Err(error) => {
                    let _ = this.update(cx, |this, cx| this.set_failed(key, error, cx));
                }
            }
        });
        self.tabs.push(Tab {
            key,
            title: repo_title(&path).into(),
            path: path.clone(),
            state: TabState::Opening,
            _task: task,
        });
        self.active = self.tabs.len() - 1;
        self.settings.remember(&path);
        self.save(cx);
        self.refresh_start_pages(cx);
        cx.notify();
    }

    /// Follows the events of clone `op`: progress for the tab, questions in dialogs.
    pub(super) fn watch_clone(
        &mut self,
        key: u64,
        op: OpId,
        backend: Arc<dyn Backend>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<()> {
        let events = backend.subscribe();
        cx.spawn_in(window, async move |this, cx| {
            while let Ok(event) = events.recv_async().await {
                let alive = this.update_in(cx, |this, window, cx| match event {
                    RepoEvent::Progress(progress)
                        if progress.op == op && progress.repo == RepoId::NONE =>
                    {
                        if let Some(TabState::Cloning(cloning)) = this
                            .tabs
                            .iter_mut()
                            .find(|tab| tab.key == key)
                            .map(|tab| &mut tab.state)
                        {
                            cloning.task.set_progress(
                                progress.percent.map_or(TaskProgress::Unknown, |percent| {
                                    TaskProgress::Fraction(f32::from(percent) / 100.)
                                }),
                                cx,
                            );
                            cloning
                                .task
                                .set_detail(Some(progress.phase.clone().into()), cx);
                            cloning.progress = Some(progress);
                            cx.notify();
                        }
                    }
                    RepoEvent::CredentialRequested(request)
                        if request.op == op && request.repo == RepoId::NONE =>
                    {
                        let backend = Arc::clone(&backend);
                        let id = request.id;
                        dialogs::credential(window, cx, &request, move |answer, cx| {
                            let backend = Arc::clone(&backend);
                            cx.background_executor()
                                .spawn(async move { backend.answer_credential(id, answer) })
                                .detach();
                        });
                    }
                    _ => {}
                });
                if alive.is_err() {
                    return;
                }
            }
        })
    }

    pub(super) fn cancel_clone(&mut self, cx: &mut Context<Self>) {
        if let Some(TabState::Cloning(cloning)) = self.tabs.get(self.active).map(|tab| &tab.state) {
            let backend = Arc::clone(&cloning.backend);
            let op = cloning.op;
            cx.background_executor()
                .spawn(async move { backend.cancel(op) })
                .detach();
        }
    }

    pub(super) fn set_failed(&mut self, key: u64, error: Error, cx: &mut Context<Self>) {
        if let Some(tab) = self.tabs.iter_mut().find(|tab| tab.key == key) {
            tab.state = TabState::Failed(error);
            cx.notify();
        }
    }

    /// Asks for a folder, creates a repository there and opens it.
    pub(super) fn ask_to_init(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(fl!("init-title").into()),
        });
        let router = Arc::clone(&self.router);
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = picked.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            let path = path.display().to_string();
            let init_path = path.clone();
            let result = cx
                .background_spawn(async move {
                    let resolved = router.resolve(&init_path)?;
                    resolved.backend.init_repo(resolved.path)
                })
                .await;
            let _ = this.update_in(cx, |this, window, cx| match result {
                Ok(()) => this.open(path, true, cx),
                Err(error) => {
                    window.push_toast(
                        crate::ui::toast::error(text::error(&error)).title(fl!("init-failed")),
                        cx,
                    );
                }
            });
        })
        .detach();
    }

    /// Asks for a repository folder with the system's folder dialog.
    pub(super) fn pick_repository(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(fl!("open-button").into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            match picked.await {
                Ok(Ok(Some(paths))) => {
                    if let Some(path) = paths.into_iter().next() {
                        let _ = this.update(cx, |this, cx| {
                            this.open(path.display().to_string(), true, cx);
                        });
                    }
                }
                Ok(Ok(None)) => {}
                // No system dialog: ask for the path as text.
                _ => {
                    let _ = this.update_in(cx, |this, window, cx| {
                        this.ask_for_repository(String::new(), window, cx);
                    });
                }
            }
        })
        .detach();
    }

    /// Asks for a repository path as text (any path, including `\\wsl.localhost\...`), when
    /// there is no system folder dialog.
    pub(super) fn ask_for_repository(
        &mut self,
        initial: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let this = cx.entity();
        dialogs::prompt(
            window,
            cx,
            fl!("open-dialog-title"),
            Some(crate::i18n::fl_os!(
                "open-dialog-description",
                "open-dialog-description-macos",
                "open-dialog-description-linux"
            )),
            initial,
            fl!("open-button"),
            move |path, _, cx| {
                this.update(cx, |this, cx| this.open(path, true, cx));
            },
        );
    }
}

/// The repositories inside each of `folders`, a few levels deep.
fn scan_folders(folders: Vec<String>) -> Vec<(String, Vec<String>)> {
    folders
        .into_iter()
        .map(|folder| {
            let repos = crate::repo_scan::scan(&folder, crate::repo_scan::DEPTH);
            (folder, repos)
        })
        .collect()
}
