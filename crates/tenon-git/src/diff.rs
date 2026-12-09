use tenon_model::{DiffOptions, DiffTarget, Error, FileDiff, Result};

use crate::GitRepo;

impl GitRepo {
    pub fn diff(&self, target: &DiffTarget, options: &DiffOptions) -> Result<FileDiff> {
        let _ = (target, options);
        Err(Error::internal("diff: not implemented yet"))
    }
}
