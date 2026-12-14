use serde::{Deserialize, Serialize};

/// How `git merge` brings the other commits in.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MergeMode {
    /// Fast-forwards when the current branch has nothing of its own, makes a merge
    /// commit otherwise (git's default).
    #[default]
    FastForward,
    /// Always makes a merge commit (`--no-ff`).
    MergeCommit,
    /// Only fast-forwards, and fails when that is not possible (`--ff-only`).
    FastForwardOnly,
    /// Puts the other side's changes into the index and the worktree as one change,
    /// without a merge (`--squash`).
    Squash,
}

/// Where the current branch stands against what it would merge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MergeRelation {
    /// Everything there is already in `HEAD`: merging does nothing.
    UpToDate,
    /// `HEAD` has nothing of its own, so the branch can just move forward.
    FastForward,
    /// Both sides have commits of their own; merging makes a merge commit.
    Diverged,
    /// The two histories share no commit.
    Unrelated,
}

/// What merging a revision into `HEAD` would do, worked out without touching the
/// worktree, the index or any ref.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MergePreview {
    pub relation: MergeRelation,
    /// Commits it would bring in (`HEAD..rev`).
    pub commits: u32,
    /// Files the other side changed since the two sides parted.
    pub files: u32,
    /// Files that would conflict, from `git merge-tree`; `None` when that cannot be told
    /// (git before 2.38, which has no `merge-tree --write-tree`).
    pub conflicts: Option<Vec<String>>,
    /// The message git writes for this merge commit (`git fmt-merge-msg`).
    pub message: String,
}
