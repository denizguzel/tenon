//! Domain types shared by every Tenon crate.
//!
//! These types carry data, never user-facing text. Turning them into localized strings is
//! the UI's job, so nothing here should contain prose meant for the user.

mod ai;
mod checkpoint;
mod diff;
mod error;
mod event;
mod flow;
mod graph;
mod history;
mod merge;
mod metrics;
mod ops;
mod overview;
mod refs;
mod repo;
mod status;

pub use ai::{
    AiFailure, AiProvider, CommitContext, CommitContextRequest, ContextChange, ContextFile,
    Convention, LeftOut, MaskedSecret, MaskedSource, RepoInstruction, SecretKind,
};
pub use checkpoint::{Checkpoint, CheckpointAction};
pub use diff::{DiffContent, DiffOptions, DiffSides, DiffTarget, FileDiff};
pub use error::{BisectRunStop, Error, ErrorKind, GitFailure};
pub use event::{RefreshTiming, RepoEvent};
pub use flow::{FlowConfig, FlowKind};
pub use graph::{
    GraphAnchor, GraphCell, GraphChange, GraphFailure, GraphListRow, GraphOpened, GraphPosition,
    GraphRows, GraphSegment, GraphSessionId, GraphShape,
};
pub use history::{
    Blame, BlameHunk, ChangedFile, CommitDetails, CommitId, CommitSummary, FileContent, LogChunk,
    LogOrder, LogPage, LogQuery, LogSearchIn, LogSessionId, Signature, TreeEntry, TreeEntryKind,
};
pub use merge::{MergeMode, MergePreview, MergeRelation};
pub use metrics::RepoMetrics;
pub use ops::{
    ConflictResolution, CredentialRequest, LfsCommand, OpId, OpProgress, Operation, PatchTarget,
    ProgressStep, PushBranch, RebaseAction, RebaseStep, ResetMode, Transfer,
};
pub use overview::{AuthorCommits, MonthlyCommits, RefSummary, RepoOverview, RepoStatistics};
pub use refs::{
    BranchInfo, LineCounts, RefDetails, RefsSnapshot, RemoteBranchInfo, RemoteInfo, RepoState,
    StashInfo, SubmoduleInfo, TagInfo, Upstream, WorktreeInfo, WorktreeStatus,
};
pub use repo::{ConfigValue, Head, RepoId, RepoInfo};
pub use status::{ConflictKind, FileChange, RepoStatus, StatusEntry};

/// Result type used across Tenon's library crates.
pub type Result<T, E = Error> = std::result::Result<T, E>;
