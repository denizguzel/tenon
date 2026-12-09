use serde::{Deserialize, Serialize};

use crate::{CommitId, Head};

/// Branches, remotes, tags and stashes of a repository, and what it is in the middle of.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RefsSnapshot {
    pub head: Head,
    /// The commit `HEAD` points to; `None` on an unborn branch.
    pub head_commit: Option<CommitId>,
    /// Sorted by name.
    pub branches: Vec<BranchInfo>,
    /// Sorted by remote name, then branch name. `<remote>/HEAD` is left out.
    pub remote_branches: Vec<RemoteBranchInfo>,
    /// Sorted by name.
    pub remotes: Vec<RemoteInfo>,
    /// Sorted by name.
    pub tags: Vec<TagInfo>,
    /// Newest first: `stash@{0}` is first.
    pub stashes: Vec<StashInfo>,
    pub state: RepoState,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BranchInfo {
    /// Short name, e.g. `feature/x`.
    pub name: String,
    pub target: CommitId,
    pub is_head: bool,
    pub upstream: Option<Upstream>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Upstream {
    /// Short name of the remote branch, e.g. `origin/main`.
    pub name: String,
    /// Commits on the local branch that the upstream does not have; `None` if the upstream
    /// branch does not exist (anymore).
    pub ahead: Option<u32>,
    pub behind: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteBranchInfo {
    pub remote: String,
    /// Branch name without the remote, e.g. `main` for `origin/main`.
    pub name: String,
    pub target: CommitId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteInfo {
    pub name: String,
    pub fetch_url: Option<String>,
    pub push_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TagInfo {
    pub name: String,
    /// The commit the tag points to, after peeling annotated tags.
    pub target: CommitId,
    /// The message of an annotated tag.
    pub message: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StashInfo {
    /// `n` in `stash@{n}`.
    pub index: u32,
    pub id: CommitId,
    pub message: String,
    /// Seconds since the Unix epoch.
    pub time: i64,
}

/// An operation in progress that needs the user to continue or abort it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum RepoState {
    #[default]
    Clean,
    Merging,
    Rebasing,
    CherryPicking,
    Reverting,
    Bisecting,
    ApplyingPatches,
}
