use serde::{Deserialize, Serialize};

use crate::CommitId;

/// A saved picture of a worktree (its files as they were, untracked ones included), to
/// see later what changed since: what somebody else, such as a coding agent, did while
/// nobody was looking. Each worktree has its own.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Checkpoint {
    /// A commit holding the worktree's files; on no branch.
    pub commit: CommitId,
    /// When it was saved, in seconds since the Unix epoch.
    pub time: i64,
}

/// What to do with a worktree's checkpoint.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CheckpointAction {
    /// Only read it.
    Get,
    /// Save the worktree as it is now, replacing an earlier checkpoint.
    Set,
    Clear,
}
