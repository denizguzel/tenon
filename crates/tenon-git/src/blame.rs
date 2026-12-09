use tenon_model::{Blame, CommitId, Error, Result};

use crate::GitRepo;

impl GitRepo {
    /// Blames `path` as of commit `rev`, or of the worktree if `None`.
    pub fn blame(&self, path: &str, rev: Option<&CommitId>) -> Result<Blame> {
        let _ = (path, rev);
        Err(Error::internal("blame: not implemented yet"))
    }
}
