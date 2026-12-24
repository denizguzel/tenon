//! A handle to one open repository, shared by the views that show it, and the helpers they
//! use to call the backend off the UI thread.

use crate::ui::toast::ToastExt as _;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use gpui_kit::{App, SharedString, Task, Window};
use tenon_backend::Backend;
use tenon_model::{ErrorKind, OpId, Operation, RepoId, Result};

use crate::text;

/// Cheap to clone. Dropping it does not close the repository; [`super::repo_view::RepoView`]
/// owns that.
#[derive(Clone)]
pub(super) struct RepoHandle {
    pub(super) backend: Arc<dyn Backend>,
    pub(super) id: RepoId,
    /// The path the user opened, as typed.
    pub(super) path: SharedString,
    /// The WSL distribution serving the repository, if any.
    pub(super) distro: Option<SharedString>,
}

/// Runs the forced push a rejected push offers.
pub(super) type ForcePush = Rc<dyn Fn(&mut Window, &mut App)>;

impl RepoHandle {
    /// Runs a blocking backend call on a background thread.
    pub(super) fn call<T: Send + 'static>(
        &self,
        cx: &App,
        call: impl FnOnce(&dyn Backend, RepoId) -> Result<T> + Send + 'static,
    ) -> Task<Result<T>> {
        let backend = Arc::clone(&self.backend);
        let id = self.id;
        cx.background_executor()
            .spawn(async move { call(backend.as_ref(), id) })
    }

    /// Runs a write operation in the background. Failures other than cancellation are
    /// shown as a notification; the task resolves to whether it succeeded. The repository
    /// views update from the watcher's events, so callers rarely need the result.
    pub(super) fn run(&self, operation: Operation, window: &Window, cx: &App) -> Task<bool> {
        let op = next_op_id();
        self.run_with_id(op, operation, window, cx)
    }

    /// Like [`Self::run`] with a caller-chosen id, so the caller can cancel it or match its
    /// progress events.
    pub(super) fn run_with_id(
        &self,
        op: OpId,
        operation: Operation,
        window: &Window,
        cx: &App,
    ) -> Task<bool> {
        let done = text::operation_done(&operation);
        self.run_and_say(op, operation, done, None, window, cx)
    }

    /// Like [`Self::run_with_id`] without the notification on success, for operations
    /// whose button already shows them running and ending (Fetch, Pull and Push). A push
    /// rejected because the branch was rewritten offers `force`.
    pub(super) fn run_quietly(
        &self,
        op: OpId,
        operation: Operation,
        force: Option<ForcePush>,
        window: &Window,
        cx: &App,
    ) -> Task<bool> {
        self.run_and_say(op, operation, None, force, window, cx)
    }

    fn run_and_say(
        &self,
        op: OpId,
        operation: Operation,
        done: Option<String>,
        force: Option<ForcePush>,
        window: &Window,
        cx: &App,
    ) -> Task<bool> {
        let backend = Arc::clone(&self.backend);
        let id = self.id;
        let (repo, attempted) = (self.clone(), operation.clone());
        let result = cx
            .background_executor()
            .spawn(async move { backend.run(id, op, operation) });
        window.spawn(cx, async move |cx| match result.await {
            Ok(()) => {
                // Say so when nothing else in the window would show that it worked.
                if let Some(done) = done {
                    let _ = cx.update(|window, cx| {
                        window.push_toast(super::toast::success(done), cx);
                    });
                }
                true
            }
            Err(error) => {
                if error.kind != ErrorKind::Cancelled {
                    tracing::warn!("operation failed: {error}");
                    let _ = cx.update(|window, cx| {
                        let rejected = matches!(
                            &error.kind,
                            ErrorKind::GitFailed {
                                reason: tenon_model::GitFailure::Rejected,
                                ..
                            }
                        );
                        let toast = match force.filter(|_| rejected) {
                            Some(force) => super::toast::push_rewritten()
                                .action(crate::i18n::fl!("push-force"), move |window, cx| {
                                    force(window, cx)
                                }),
                            None => {
                                let toast = super::toast::failure(&error);
                                match recovery(&error, &attempted, repo) {
                                    Some((label, fix)) => toast.action(label, fix),
                                    None => toast,
                                }
                            }
                        };
                        window.push_toast(toast, cx);
                    });
                }
                false
            }
        })
    }

    /// Asks the backend to stop a running operation.
    pub(super) fn cancel(&self, op: OpId, cx: &App) {
        let backend = Arc::clone(&self.backend);
        cx.background_executor()
            .spawn(async move {
                if let Err(error) = backend.cancel(op) {
                    tracing::warn!("cancel failed: {error}");
                }
            })
            .detach();
    }

    /// Answers a credential request of git's; `None` declines.
    pub(super) fn answer_credential(&self, id: u64, answer: Option<String>, cx: &App) {
        let backend = Arc::clone(&self.backend);
        cx.background_executor()
            .spawn(async move {
                if let Err(error) = backend.answer_credential(id, answer) {
                    tracing::warn!("answering a credential request failed: {error}");
                }
            })
            .detach();
    }
}

/// What the failure notification offers to do about `error`, the button's label and
/// what it runs: Pull when a push was rejected, Fetch when a forced push found the remote
/// branch somewhere else, stashing the changes in the way and
/// switching when a checkout was refused because of them.
fn recovery(
    error: &tenon_model::Error,
    attempted: &Operation,
    repo: RepoHandle,
) -> Option<(String, impl Fn(&mut Window, &mut App) + 'static)> {
    use tenon_model::GitFailure;
    let ErrorKind::GitFailed { reason, .. } = &error.kind else {
        return None;
    };
    enum Fix {
        Pull,
        Fetch,
        StashAndSwitch(String),
    }
    let fix = match (reason, attempted) {
        (GitFailure::Rejected, Operation::Push { .. }) => Fix::Pull,
        (GitFailure::RemoteMoved, Operation::Push { .. }) => Fix::Fetch,
        (
            GitFailure::LocalChanges { .. } | GitFailure::UntrackedFiles { .. },
            Operation::Checkout { target },
        ) => Fix::StashAndSwitch(target.clone()),
        _ => return None,
    };
    let label = match &fix {
        Fix::Pull => crate::i18n::fl!("toast-pull"),
        Fix::Fetch => crate::i18n::fl!("header-fetch"),
        Fix::StashAndSwitch(_) => crate::i18n::fl!("toast-stash-and-switch"),
    };
    Some(
        (label, move |window: &mut Window, cx: &mut App| match &fix {
            Fix::Pull => window.dispatch_action(Box::new(super::app_menu::Pull), cx),
            Fix::Fetch => window.dispatch_action(Box::new(super::app_menu::Fetch), cx),
            // The changes stay in the stash, to be applied where they belong.
            Fix::StashAndSwitch(target) => {
                let stash = repo.run(
                    Operation::StashSave {
                        message: None,
                        include_untracked: true,
                        staged_only: false,
                        paths: Vec::new(),
                    },
                    window,
                    cx,
                );
                let (repo, target) = (repo.clone(), target.clone());
                window
                    .spawn(cx, async move |cx| {
                        if stash.await {
                            let _ = cx.update(|window, cx| {
                                repo.run(Operation::Checkout { target }, window, cx)
                                    .detach();
                            });
                        }
                    })
                    .detach();
            }
        }),
    )
}

/// Ids are unique per process, which makes them unique per backend connection too.
pub(super) fn next_op_id() -> OpId {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    OpId(NEXT.fetch_add(1, Ordering::Relaxed))
}
