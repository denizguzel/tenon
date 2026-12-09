//! Patch files: save a commit as a patch (`git format-patch`) and apply a patch file to the
//! working tree (`git apply`). The UI reads and writes the files on the Windows side; the
//! backend only sees the patch text, so this works the same for WSL repositories.

use std::path::PathBuf;

use gpui_kit::component::{WindowExt as _, notification::Notification};
use gpui_kit::{App, PathPromptOptions, Window};
use tenon_model::{CommitId, ErrorKind, Operation, PatchTarget};

use super::repo::{RepoHandle, next_op_id};
use crate::i18n::fl;
use crate::text;

/// Where the save dialog starts.
fn start_directory() -> PathBuf {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .unwrap_or_default()
}

/// Asks where to save `id` as a patch and writes it there.
pub(super) fn save_commit(repo: RepoHandle, id: CommitId, window: &mut Window, cx: &mut App) {
    let suggested = format!("{}.patch", id.short(7));
    let picked = cx.prompt_for_new_path(&start_directory(), Some(&suggested));
    let op = next_op_id();
    let args = vec![
        "format-patch".to_owned(),
        "-1".to_owned(),
        "--stdout".to_owned(),
        id.0.clone(),
    ];
    let patch = repo.call(cx, move |backend, repo| backend.run_git(repo, op, args));
    window
        .spawn(cx, async move |cx| {
            let Ok(Ok(Some(path))) = picked.await else {
                return;
            };
            let result = patch.await;
            let written = match result {
                Ok(patch) => std::fs::write(&path, patch).map_err(|error| error.to_string()),
                Err(error) if error.kind == ErrorKind::Cancelled => return,
                Err(error) => Err(text::error(&error)),
            };
            let _ = cx.update(|window, cx| match written {
                Ok(()) => window
                    .push_notification(fl!("patch-saved", path = path.display().to_string()), cx),
                Err(message) => window.push_notification(
                    Notification::error(message).title(fl!("patch-save-failed")),
                    cx,
                ),
            });
        })
        .detach();
}

/// Asks for a patch file and applies it to the working tree.
pub(super) fn apply(repo: RepoHandle, window: &mut Window, cx: &mut App) {
    let picked = cx.prompt_for_paths(PathPromptOptions {
        files: true,
        directories: false,
        multiple: false,
        prompt: Some(fl!("patch-apply-title").into()),
    });
    window
        .spawn(cx, async move |cx| {
            let Ok(Ok(Some(paths))) = picked.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            let content = std::fs::read(&path)
                .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
                .map_err(|error| error.to_string());
            let _ = cx.update(|window, cx| match content {
                Ok(patch) => {
                    let operation = Operation::ApplyPatch {
                        patch,
                        target: PatchTarget::Worktree,
                        reverse: false,
                    };
                    repo.run(operation, window, cx).detach();
                }
                Err(message) => window.push_notification(
                    Notification::error(message).title(fl!("patch-apply-failed")),
                    cx,
                ),
            });
        })
        .detach();
}
