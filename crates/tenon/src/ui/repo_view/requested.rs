//! Showing what a command line asked for: a commit in History, or the changes between
//! two commits (or a commit and the working tree). See `crate::handoff`.

use gpui_kit::component::WindowExt as _;
use gpui_kit::{Context, Window};
use tenon_model::CommitId;

use super::RepoView;
use crate::handoff::Show;
use crate::i18n::fl;
use crate::ui::compare::{self, CompareWith};
use crate::ui::repo::next_op_id;
use crate::ui::toast;

impl RepoView {
    pub(in crate::ui) fn show_requested(
        &mut self,
        show: Show,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let revisions: Vec<String> = match &show {
            Show::Commit(revision) => vec![revision.clone()],
            Show::Diff { from, to } => std::iter::once(from).chain(to).cloned().collect(),
        };
        // Names (branches, `HEAD~2`, short ids) become commits first; one git each,
        // since `rev-parse --verify` takes a single revision.
        let resolved = self.handle.call(cx, move |backend, repo| {
            revisions
                .into_iter()
                .map(|revision| {
                    // Never an option: requests also arrive from other processes.
                    if revision.starts_with('-') {
                        return Err(revision);
                    }
                    let args = ["rev-parse", "--verify", "--quiet"]
                        .map(str::to_owned)
                        .into_iter()
                        .chain([format!("{revision}^{{commit}}")])
                        .collect();
                    match backend.run_git(repo, next_op_id(), args) {
                        Ok(id) => Ok(CommitId(id.trim().to_owned())),
                        Err(_) => Err(revision),
                    }
                })
                .collect::<Result<Vec<_>, String>>()
                .map(Ok)
                .or_else(|unknown| Ok(Err(unknown)))
        });
        let handle = self.handle.clone();
        cx.spawn_in(window, async move |this, cx| {
            let Ok(resolved) = resolved.await else {
                return;
            };
            let _ = this.update_in(cx, |this, window, cx| {
                let mut ids = match resolved {
                    Ok(ids) => ids.into_iter(),
                    Err(revision) => {
                        window.push_notification(
                            toast::error(fl!("requested-unknown-revision", revision = revision)),
                            cx,
                        );
                        return;
                    }
                };
                let (Some(first), second) = (ids.next(), ids.next()) else {
                    return;
                };
                match (show, second) {
                    (Show::Commit(_), _) => this.reveal(first, cx),
                    (Show::Diff { .. }, Some(to)) => {
                        compare::open(handle, first, CompareWith::Commit(to), window, cx);
                    }
                    (Show::Diff { .. }, None) => {
                        compare::open(handle, first, CompareWith::WorkingTree, window, cx);
                    }
                }
            });
        })
        .detach();
    }
}
