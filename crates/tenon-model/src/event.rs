use serde::{Deserialize, Serialize};

use crate::{Error, RepoId, RepoStatus};

/// Something that happened in an open repository without being asked for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum RepoEvent {
    /// The status differs from the last one reported for this repository.
    StatusChanged {
        repo: RepoId,
        status: RepoStatus,
        timing: RefreshTiming,
    },
    /// A problem that does not close the repository, such as hitting the watch limit.
    Problem { repo: RepoId, error: Error },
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
