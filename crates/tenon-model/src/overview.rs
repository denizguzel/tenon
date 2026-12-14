//! What the Start page shows about a repository that is not open in a tab.

use serde::{Deserialize, Serialize};

use crate::{CommitSummary, Head, RemoteInfo, Signature, Upstream, WorktreeInfo};

/// A repository at a glance.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepoOverview {
    /// What is checked out; `None` only in an overview built by hand.
    pub head: Option<Head>,
    /// The checked-out branch's upstream and how far apart they are.
    pub upstream: Option<Upstream>,
    /// Files with changes in the worktree or the index.
    pub uncommitted: u32,
    /// Commits reachable from `HEAD`.
    pub commits: u64,
    /// Authors (with their time and zone) of the oldest root commit and of `HEAD`.
    pub first_commit: Option<Signature>,
    pub last_commit: Option<Signature>,
    pub remotes: Vec<RemoteInfo>,
    /// Local branches, the most recently committed first.
    pub branches: Vec<RefSummary>,
    /// Tags, the most recent commit first.
    pub tags: Vec<RefSummary>,
    /// The latest commits of `HEAD`, newest first (at most five).
    pub recent: Vec<CommitSummary>,
    /// Every worktree of the repository, the main one first, as git lists them.
    pub worktrees: Vec<WorktreeInfo>,
}

/// A branch or tag and the commit it points to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RefSummary {
    pub name: String,
    pub commit: CommitSummary,
}

/// Who committed how much, from the history of `HEAD`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepoStatistics {
    /// The most commits first.
    pub authors: Vec<AuthorCommits>,
    /// Commits per author and month, in month order.
    pub monthly: Vec<MonthlyCommits>,
}

/// One author (by email, ignoring case) and their number of commits.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthorCommits {
    pub name: String,
    pub email: String,
    pub commits: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MonthlyCommits {
    /// Months since January 1970 (UTC): `year * 12 + month - 1 - 1970 * 12`.
    pub month: i32,
    /// Index into [`RepoStatistics::authors`].
    pub author: u32,
    pub commits: u32,
}
