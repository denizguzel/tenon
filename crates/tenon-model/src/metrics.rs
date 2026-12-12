//! Facts about a repository's size and how it is watched, for the performance check.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepoMetrics {
    /// Entries in the index.
    pub tracked_files: u64,
    /// Commits reachable from `HEAD`; 0 before the first commit.
    pub commits: u64,
    /// From `git count-objects -v`: objects stored one file each, and their size.
    pub loose_objects: u64,
    pub loose_size_kib: u64,
    /// Objects in pack files, the number of packs and their size.
    pub packed_objects: u64,
    pub packs: u64,
    pub pack_size_kib: u64,
    /// Files in the object store that git cannot use.
    pub garbage: u64,
    /// Directories watched one by one (inotify); `None` where one recursive watch covers
    /// the worktree, or the repository is not watched.
    pub watched_dirs: Option<u64>,
    /// The most directories that can be watched (`fs.inotify.max_user_watches`), where
    /// that limit applies.
    pub watch_limit: Option<u64>,
    /// Where the repository is read: `linux`, `windows` or `macos`.
    pub os: String,
}
