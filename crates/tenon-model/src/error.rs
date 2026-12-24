use serde::{Deserialize, Serialize};

use crate::{AiFailure, AiProvider};

/// An error that can cross the process boundary and be shown to the user.
///
/// `kind` is what the UI localizes. `detail` is English diagnostic text for logs and for a
/// "details" view; it is never the primary message shown to the user.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, thiserror::Error)]
#[error("{kind:?}: {detail}")]
pub struct Error {
    pub kind: ErrorKind,
    pub detail: String,
}

impl Error {
    pub fn new(kind: ErrorKind, detail: impl Into<String>) -> Self {
        Self {
            kind,
            detail: detail.into(),
        }
    }

    /// Wraps an error that has no specific kind, keeping its full cause chain as the detail.
    pub fn internal(err: impl std::fmt::Display) -> Self {
        Self::new(ErrorKind::Internal, format!("{err:#}"))
    }
}

/// Every failure the user may need to understand. Add a variant (and its translations)
/// instead of putting prose into `Error::detail`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ErrorKind {
    /// The path does not exist (a folder that was moved, renamed or deleted).
    PathNotFound { path: String },
    /// The path is not inside a git repository.
    NotARepository { path: String },
    /// The repository has no worktree.
    BareRepository { path: String },
    /// No open repository has this id.
    UnknownRepo,
    /// The kernel refused to add more file watches (`fs.inotify.max_user_watches`).
    /// Changes in some directories will not be noticed until the limit is raised.
    WatchLimitReached { limit: Option<u64> },
    /// The file system does not deliver change notifications for this repository, so it is
    /// not updated live.
    WatchUnavailable,
    /// The agent for a WSL distribution could not be installed or started.
    AgentStartFailed { distro: String },
    /// The agent speaks a different protocol version than the UI.
    ProtocolMismatch { ours: u32, theirs: u32 },
    /// The agent process exited or its pipe broke.
    AgentDisconnected,
    /// A git command failed. `message` is git's own error output (not localized by us);
    /// `reason` is what it means, when git said something we recognize.
    GitFailed {
        command: String,
        message: String,
        reason: GitFailure,
    },
    /// The git executable was not found.
    GitNotFound,
    /// The operation was cancelled by the user.
    Cancelled,
    /// The commit, ref or path does not exist.
    NotFound { what: String },
    /// Anything without a more specific kind. See `Error::detail`.
    Internal,
    /// `git bisect run` stopped without naming the first bad commit. The bisect stays on.
    BisectRunStopped { reason: BisectRunStop },
    /// A request to a language model (commit messages and other AI features) failed.
    /// Cancelling one is [`ErrorKind::Cancelled`].
    Ai {
        provider: AiProvider,
        failure: AiFailure,
    },
}

/// Why `git bisect run` stopped before it found the first bad commit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum BisectRunStop {
    /// No bisect is in progress, or it lacks a good or a bad commit to start from.
    NotReady,
    /// Only skipped commits are left to test; the first bad commit is one of `candidates`
    /// (full commit ids).
    OnlySkipped { candidates: Vec<String> },
    /// The command exited with `code`, which git does not read as good, bad or skip (128
    /// or more, or 127 on a commit already known to be good: usually a command that
    /// cannot be found).
    CommandFailed { code: i32 },
}

/// Why a git command failed, as far as its output tells. The UI explains each and says
/// what to do; `Other` shows git's own words.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum GitFailure {
    /// Uncommitted changes to tracked files would be overwritten. `files` when git named
    /// them.
    LocalChanges { files: Vec<String> },
    /// Untracked files would be overwritten or removed.
    UntrackedFiles { files: Vec<String> },
    /// The operation stopped with conflicts in `files`, to be resolved and continued.
    Conflicts { files: Vec<String> },
    /// Conflicts from earlier are still unresolved.
    Unresolved,
    /// A merge, rebase, cherry-pick or revert is already under way.
    InProgress,
    /// There is nothing to commit.
    NothingToCommit,
    /// The remote has commits the local branch lacks (push rejected).
    Rejected,
    /// The remote branch is not where a forced push expected it (`--force-with-lease`).
    RemoteMoved,
    /// Local and remote branches have both moved on; pull needs merge or rebase.
    Diverged,
    /// The branch has no upstream to pull from or push to.
    NoUpstream,
    /// The server refused the credentials or the SSH key.
    Authentication,
    /// The remote repository does not exist or cannot be read.
    RemoteNotFound,
    /// The server could not be reached.
    Network,
    /// A branch or tag with this name already exists.
    AlreadyExists { name: String },
    /// The branch has commits no other branch has (delete without force).
    NotFullyMerged { branch: String },
    /// A merge commit was picked or reverted without choosing a parent.
    MergeCommit,
    /// Another git process holds the repository's lock (`index.lock`).
    Locked,
    /// Nothing we recognize.
    #[default]
    Other,
}
