//! What the Command palette reads from a repository and where its entries lead.

use gpui_kit::{Context, Window};

use super::{Mode, RepoView};
use crate::ui::palette::{Nav, RepoContext};

impl RepoView {
    /// What the palette lists about this repository: its refs and the files with changes.
    pub(in crate::ui) fn palette_context(&self) -> RepoContext {
        RepoContext {
            handle: self.handle.clone(),
            refs: self.refs.clone(),
            files: self
                .status
                .entries
                .iter()
                .map(|entry| entry.path.clone())
                .collect(),
        }
    }

    /// Runs a palette entry that leads somewhere in this repository.
    pub(in crate::ui) fn palette_go(&mut self, nav: Nav, _: &mut Window, cx: &mut Context<Self>) {
        match nav {
            Nav::Commit(id) => self.reveal(id, cx),
            Nav::LocalChanges => self.set_mode(Mode::LocalChanges, cx),
        }
    }
}
