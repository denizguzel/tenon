use serde::{Deserialize, Serialize};

use crate::{CommitId, CommitSummary, Head, RefSummary};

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
    /// Sorted by path.
    pub submodules: Vec<SubmoduleInfo>,
    /// The main worktree first (absent when bare), then the linked ones.
    pub worktrees: Vec<WorktreeInfo>,
    pub state: RepoState,
    /// When the repository was last fetched, in seconds since the Unix epoch: the
    /// modification time of `FETCH_HEAD`. `None` if it never was.
    #[serde(default)]
    pub last_fetch: Option<i64>,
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
    /// The upstream's commit when the local branch once had it and its history was
    /// rewritten since (rebase, amend, squash): a forced push over it loses nothing the
    /// local branch never had. `None` when nothing was rewritten or the upstream has
    /// commits from elsewhere.
    pub rewritten: Option<CommitId>,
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
    /// Whether a remote has a tag of this name, as last seen after a fetch or push;
    /// `None` when no remote has been asked yet.
    pub on_remote: Option<bool>,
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubmoduleInfo {
    pub name: String,
    /// Relative to the superproject's worktree, with `/` separators.
    pub path: String,
    pub url: Option<String>,
    /// The commit the superproject's index records for the submodule.
    pub recorded: Option<CommitId>,
    /// The commit checked out in the submodule; `None` if it is not initialized.
    pub checked_out: Option<CommitId>,
}

impl SubmoduleInfo {
    /// Initialized and at a different commit than the superproject records.
    pub fn is_modified(&self) -> bool {
        self.checked_out.is_some() && self.checked_out != self.recorded
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorktreeInfo {
    /// Absolute path, in the backend's syntax.
    pub path: String,
    /// The checked-out branch; `None` when detached or unreadable.
    pub branch: Option<String>,
    pub head: Option<CommitId>,
    pub is_main: bool,
    /// The worktree this snapshot was read from.
    pub is_current: bool,
    /// `git worktree lock`: git will not move, remove or prune it.
    pub locked: bool,
    /// Its folder is gone (deleted by hand, or on a drive that is not there);
    /// `git worktree prune` forgets such worktrees unless they are locked.
    pub missing: bool,
}

/// A worktree and how it stands, for the Worktrees overview: several worktrees at a
/// glance while work goes on in them (coding agents, each in its own worktree).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorktreeStatus {
    pub info: WorktreeInfo,
    /// Files with changes in the worktree or its index; `None` if it cannot be read
    /// (its folder is missing).
    pub uncommitted: Option<u32>,
    /// Lines added and removed by the uncommitted changes to tracked files (untracked
    /// files are not counted); `None` if they cannot be read.
    pub lines: Option<LineCounts>,
    /// The checked-out branch's upstream and how far apart they are.
    pub upstream: Option<Upstream>,
    /// The commit checked out there.
    pub last_commit: Option<CommitSummary>,
}

/// Lines added and removed by some changes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LineCounts {
    pub added: u32,
    pub removed: u32,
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

/// The commits behind the References view's rows, and what can be cleaned up. Read next to
/// a [`RefsSnapshot`]; the names match its entries.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RefDetails {
    /// Local branches by short name.
    pub branches: Vec<RefSummary>,
    /// Remote branches by short name with the remote, e.g. `origin/main`.
    pub remote_branches: Vec<RefSummary>,
    pub tags: Vec<RefSummary>,
    /// Stashes as `stash@{n}`; the commit is the stash's own.
    pub stashes: Vec<RefSummary>,
    /// Worktrees by path; the commit is the one checked out there.
    pub worktrees: Vec<RefSummary>,
    /// Local branches that `git branch -d` would delete: merged into `HEAD` and behind it,
    /// and neither checked out in a worktree nor the default branch.
    pub merged_branches: Vec<String>,
}
