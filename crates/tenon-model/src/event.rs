use serde::{Deserialize, Serialize};

use crate::{
    CredentialRequest, Error, GraphChange, GraphFailure, OpProgress, RefsSnapshot, RepoId,
    RepoStatus,
};

/// Something that happened in an open repository without being asked for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum RepoEvent {
    /// The status differs from the last one reported for this repository.
    StatusChanged {
        repo: RepoId,
        status: RepoStatus,
        timing: RefreshTiming,
    },
    /// Files changed but the status stayed the same (e.g. an already modified file was
    /// edited again); views of file contents such as an open diff should reload.
    FilesChanged { repo: RepoId },
    /// Branches, tags, stashes, `HEAD` or the operation in progress changed.
    RefsChanged { repo: RepoId, refs: RefsSnapshot },
    /// Progress of a running operation.
    Progress(OpProgress),
    /// A running operation waits for an answer to git's question.
    CredentialRequested(CredentialRequest),
    /// The background commit-graph write announced by `RepoInfo::writing_commit_graph`
    /// ended; `written` is false when it failed (the history still works, only slower).
    CommitGraphDone { repo: RepoId, written: bool },
    /// A problem that does not close the repository, such as hitting the watch limit.
    Problem { repo: RepoId, error: Error },
    /// A graph opened with `Backend::graph_open` was built, or changed with the refs.
    GraphChanged(GraphChange),
    /// A graph opened with `Backend::graph_open` could not be built or updated.
    GraphFailed(GraphFailure),
}

/// How long a refresh took, for diagnostics and latency measurements.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RefreshTiming {
    /// From the first file system event of the batch until the new status was ready,
    /// including debounce.
    pub since_first_event_us: u64,
    /// Time spent computing the status itself.
    pub compute_us: u64,
}
