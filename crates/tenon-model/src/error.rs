use serde::{Deserialize, Serialize};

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
    /// A git command failed. `message` is git's own error output (not localized by us).
    GitFailed { command: String, message: String },
    /// The git executable was not found.
    GitNotFound,
    /// The operation was cancelled by the user.
    Cancelled,
    /// The commit, ref or path does not exist.
    NotFound { what: String },
    /// Anything without a more specific kind. See `Error::detail`.
    Internal,
}
