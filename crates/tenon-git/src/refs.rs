use tenon_model::{Error, RefsSnapshot, Result};

use crate::GitRepo;

impl GitRepo {
    /// Branches, remote branches, remotes, tags, stashes and the operation in progress.
    pub fn refs(&self) -> Result<RefsSnapshot> {
        Err(Error::internal("refs: not implemented yet"))
    }
}
