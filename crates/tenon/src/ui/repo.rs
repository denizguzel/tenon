//! A handle to one open repository, shared by the views that show it, and the helpers they
//! use to call the backend off the UI thread.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use gpui_kit::component::{WindowExt as _, notification::Notification};
use gpui_kit::{App, SharedString, Task, Window};
use tenon_backend::Backend;
use tenon_model::{ErrorKind, OpId, Operation, RepoId, Result};

use crate::i18n::fl;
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
        let backend = Arc::clone(&self.backend);
        let id = self.id;
        let done = text::operation_done(&operation);
        let result = cx
            .background_executor()
            .spawn(async move { backend.run(id, op, operation) });
        window.spawn(cx, async move |cx| match result.await {
            Ok(()) => {
                // Say so when nothing else in the window would show that it worked.
                if let Some(done) = done {
                    let _ = cx.update(|window, cx| {
                        window.push_notification(Notification::success(done), cx);
                    });
                }
                true
            }
            Err(error) => {
                if error.kind != ErrorKind::Cancelled {
                    tracing::warn!("operation failed: {error}");
                    let _ = cx.update(|window, cx| {
                        let note = Notification::error(text::error(&error))
                            .title(fl!("operation-failed"))
                            .autohide(false);
                        window.push_notification(note, cx);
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

/// Ids are unique per process, which makes them unique per backend connection too.
pub(super) fn next_op_id() -> OpId {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    OpId(NEXT.fetch_add(1, Ordering::Relaxed))
}
