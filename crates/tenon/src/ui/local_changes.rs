//! Placeholder; replaced by the real view.

use gpui_kit::{Context, IntoElement, Render, Window, div};
use tenon_model::{RefsSnapshot, RepoStatus};

use super::repo::RepoHandle;

pub(super) struct LocalChangesView {
    _repo: RepoHandle,
}

impl LocalChangesView {
    pub(super) fn new(repo: RepoHandle, _window: &mut Window, _cx: &mut Context<Self>) -> Self {
        Self { _repo: repo }
    }

    /// Called whenever the working tree status changes.
    pub(super) fn set_status(&mut self, _status: &RepoStatus, _cx: &mut Context<Self>) {}

    /// Called whenever branches, tags, stashes or HEAD change.
    pub(super) fn set_refs(&mut self, _refs: &RefsSnapshot, _cx: &mut Context<Self>) {}
}

impl Render for LocalChangesView {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}
