use serde::{Deserialize, Serialize};

use crate::Head;

/// The equivalent of `git status` for one repository.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepoStatus {
    pub head: Head,
    /// Sorted by path, at most one entry per path.
    pub entries: Vec<StatusEntry>,
    /// A `git bisect` is in progress.
    pub bisecting: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatusEntry {
    /// Path relative to the repository root, separated by `/`.
    pub path: String,
    /// Change between `HEAD` and the index.
    pub staged: Option<FileChange>,
    /// Change between the index and the worktree.
    pub unstaged: Option<FileChange>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum FileChange {
    Added,
    Modified,
    Deleted,
    Renamed { from: String },
    Copied { from: String },
    TypeChange,
    Untracked,
    Conflicted(ConflictKind),
    IntentToAdd,
}

/// How the two sides of a merge disagree about a file, as in `git status`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ConflictKind {
    BothModified,
    BothAdded,
    BothDeleted,
    AddedByUs,
    AddedByThem,
    /// We deleted the file, they changed it.
    DeletedByUs,
    /// They deleted the file, we changed it.
    DeletedByThem,
}
