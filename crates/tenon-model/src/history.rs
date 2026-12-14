use serde::{Deserialize, Serialize};

use crate::FileChange;

/// A full object id in lowercase hex.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct CommitId(pub String);

impl CommitId {
    /// The first `len` hex digits, for display.
    pub fn short(&self, len: usize) -> &str {
        &self.0[..self.0.len().min(len)]
    }
}

impl std::fmt::Display for CommitId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// Author or committer of a commit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Signature {
    pub name: String,
    pub email: String,
    /// Seconds since the Unix epoch.
    pub time: i64,
    /// Offset from UTC of the signer's time zone, in seconds.
    pub offset: i32,
}

/// One row of the commit list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommitSummary {
    pub id: CommitId,
    /// In order: the first parent first.
    pub parents: Vec<CommitId>,
    pub author: Signature,
    /// The first line of the message.
    pub summary: String,
}

/// Everything the commit details pane shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommitDetails {
    pub id: CommitId,
    pub parents: Vec<CommitId>,
    pub author: Signature,
    pub committer: Signature,
    /// The full message, without trailing newlines.
    pub message: String,
    /// Files changed compared to the first parent (or to the empty tree for a root
    /// commit), sorted by path.
    pub files: Vec<ChangedFile>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChangedFile {
    /// Path after the change, relative to the repository root, separated by `/`.
    pub path: String,
    pub change: FileChange,
}

/// Which commits the log lists.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogQuery {
    /// Number of commits to skip from the start of the log.
    pub offset: u32,
    /// Maximum number of commits to return.
    pub limit: u32,
    /// Only commits that changed this path (file or directory), relative to the root.
    pub path: Option<String>,
    /// Only commits whose message, author name/email or id prefix contains this text
    /// (case-insensitive).
    pub search: Option<String>,
    pub order: LogOrder,
    /// Full ref names (`refs/heads/main`) the log starts from instead of every branch and
    /// tag (History's branch filter). Empty: all of them.
    #[serde(default)]
    pub only: Vec<String>,
    /// Full ref names left out of the starting points (hidden branches); their commits
    /// still show where other refs reach them.
    #[serde(default)]
    pub hidden: Vec<String>,
    /// Follows only the first parent of merges (`git log --first-parent`); the listed
    /// commits keep only that parent.
    #[serde(default)]
    pub first_parent: bool,
    /// Also starts from every commit the reflogs of HEAD and the branches still name,
    /// which shows commits no ref reaches any more ("lost" commits).
    #[serde(default)]
    pub reflog: bool,
    /// Only commits by these authors: each entry equals the author's email or name
    /// (case-insensitive). Empty: every author.
    #[serde(default)]
    pub authors: Vec<String>,
    /// Only commits authored at or after this time (seconds since the Unix epoch).
    #[serde(default)]
    pub since: Option<i64>,
    /// Only commits authored at or before this time (seconds since the Unix epoch).
    #[serde(default)]
    pub until: Option<i64>,
    /// Only commits that changed a file with one of these extensions (`rs`, without the
    /// dot, case-insensitive), compared to the first parent. Empty: any file.
    #[serde(default)]
    pub file_types: Vec<String>,
    /// What [`LogQuery::search`] looks at.
    #[serde(default)]
    pub search_in: LogSearchIn,
}

/// Where the log's search text must occur.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum LogSearchIn {
    /// The message, the author's name or email, or the start of the commit id.
    #[default]
    Message,
    /// The changes the commit makes (`git log -S`: commits after which the text occurs a
    /// different number of times in a file). Reads every commit's diff, so on a large
    /// history it takes seconds, not milliseconds.
    Diff,
}

/// How the log is sorted. Either way a commit comes before its parents.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum LogOrder {
    /// Newer commits first (`git log --date-order`).
    #[default]
    Date,
    /// Commits of a branch kept together (`git log --topo-order`).
    Topological,
}

/// A page of the log of all refs (branches, remote branches, tags, `HEAD`, stashes
/// excluded), newest first, in topological order: a commit always comes before its
/// parents, and otherwise by committer date (like `git log --all --date-order`).
/// A log read in the background, chunk by chunk; see `Backend::log_start`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct LogSessionId(pub u64);

/// The next commits of a log read in the background, in the order of [`LogPage`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogChunk {
    pub commits: Vec<CommitSummary>,
    /// With [`LogQuery::path`]: the path in each commit, parallel to `commits`.
    pub paths: Vec<String>,
    /// How many commits the walk has gone through so far, kept by the filters or not:
    /// with `Backend::log_count`, how far it is.
    pub walked: u64,
    /// The walk is over; no chunk follows.
    pub done: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogPage {
    pub commits: Vec<CommitSummary>,
    /// With [`LogQuery::path`]: the path in each commit, parallel to `commits`. A file's
    /// history follows renames, so older commits may name the file differently. Empty
    /// without a path.
    pub paths: Vec<String>,
    /// Whether more commits follow this page.
    pub has_more: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TreeEntryKind {
    Directory,
    File,
    Executable,
    Symlink,
    Submodule,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TreeEntry {
    /// File name only.
    pub name: String,
    /// Path relative to the repository root, separated by `/`.
    pub path: String,
    pub kind: TreeEntryKind,
}

/// The contents of a file, as far as the UI can show them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum FileContent {
    Text(String),
    Binary { size: u64 },
    TooLarge { size: u64 },
}

/// `git blame` of one file: every line of the file belongs to exactly one hunk.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Blame {
    pub lines: Vec<String>,
    /// Sorted by `start`, covering every line exactly once.
    pub hunks: Vec<BlameHunk>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlameHunk {
    /// First line of the hunk in the blamed file, 0-based.
    pub start: u32,
    pub len: u32,
    pub commit: CommitId,
    pub author: Signature,
    pub summary: String,
}
