use serde::{Deserialize, Serialize};

use crate::CommitId;

/// Which two versions of a file to compare.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum DiffTarget {
    /// Index to worktree. An untracked file shows as entirely added.
    Unstaged { path: String },
    /// `HEAD` to index (to the empty tree on an unborn branch).
    Staged { path: String },
    /// First parent (or the empty tree) to the commit.
    Commit { id: CommitId, path: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiffOptions {
    /// Unchanged lines around each change.
    pub context_lines: u32,
    pub ignore_whitespace: bool,
}

impl Default for DiffOptions {
    fn default() -> Self {
        Self {
            context_lines: 3,
            ignore_whitespace: false,
        }
    }
}

/// Both sides of a change as raw bytes, for previewing files that are not text (images).
/// A side is `None` when the file does not exist there or is larger than the preview limit.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiffSides {
    pub old: Option<Vec<u8>>,
    pub new: Option<Vec<u8>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileDiff {
    /// Path after the change.
    pub path: String,
    /// Path before the change, if it was renamed or copied.
    pub old_path: Option<String>,
    pub content: DiffContent,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum DiffContent {
    /// A git-style unified diff of this one file (`diff --git` header, `---`/`+++` lines,
    /// hunks), suitable for `git apply` and for gpui-kit's `DiffFile::parse`.
    Text {
        patch: String,
    },
    Binary,
    /// Too large to show as text; sizes in bytes.
    TooLarge {
        old_size: u64,
        new_size: u64,
    },
    /// Both sides are identical (e.g. a mode-only change shows here with no hunks).
    Unchanged,
}
