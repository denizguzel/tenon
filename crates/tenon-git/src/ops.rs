use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use tenon_model::{Error, Operation, Result};

use crate::GitRepo;

/// Lets another thread cancel a running [`GitRepo::run`]. Cheap to clone.
#[derive(Debug, Clone, Default)]
pub struct CancelToken(Arc<AtomicBool>);

impl CancelToken {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

/// Progress reported by git: its phase label and, if known, a percentage.
pub type ProgressFn<'a> = dyn FnMut(&str, Option<u8>) + 'a;

impl GitRepo {
    /// Runs `operation` with the git CLI in the worktree. Blocks until git exits;
    /// `cancel` kills it.
    pub fn run(
        &self,
        operation: &Operation,
        cancel: &CancelToken,
        progress: &mut ProgressFn<'_>,
    ) -> Result<()> {
        let _ = (operation, cancel, progress);
        Err(Error::internal("run: not implemented yet"))
    }
}
