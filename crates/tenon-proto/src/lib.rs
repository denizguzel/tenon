//! Wire protocol between the Tenon UI and `tenon-agent`.
//!
//! The client sends [`ClientMessage`]s, the server answers with [`ServerMessage`]s. Every
//! call gets exactly one reply carrying the same [`CallId`]; events arrive unsolicited.
//! The server sends [`ServerMessage::Hello`] first, before anything else.

mod frame;

pub use frame::{FrameReader, FrameWriter, MAX_FRAME_LEN};

use serde::{Deserialize, Serialize};
use tenon_model::{
    AuthorCommits, Blame, Checkpoint, CheckpointAction, CommitContext, CommitContextRequest,
    CommitDetails, CommitId, CommitSummary, ConfigValue, DiffOptions, DiffSides, DiffTarget, Error,
    FileContent, FileDiff, GraphOpened, GraphPosition, GraphRows, GraphSessionId, LogChunk,
    LogPage, LogQuery, LogSessionId, MergePreview, OpId, Operation, RefDetails, RefsSnapshot,
    RepoEvent, RepoId, RepoInfo, RepoMetrics, RepoOverview, RepoStatistics, RepoStatus, TreeEntry,
    WorktreeStatus,
};

/// Bump it on every incompatible change to the types in this crate or in `tenon-model`.
pub const PROTOCOL_VERSION: u32 = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CallId(pub u64);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClientMessage {
    Call { id: CallId, call: Call },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ServerMessage {
    Hello {
        protocol: u32,
        agent_version: String,
    },
    Reply {
        id: CallId,
        result: Result<Reply, Error>,
    },
    Event(RepoEvent),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Call {
    OpenRepo {
        path: String,
    },
    CloseRepo {
        repo: RepoId,
    },
    Status {
        repo: RepoId,
    },
    Refs {
        repo: RepoId,
    },
    Log {
        repo: RepoId,
        query: LogQuery,
    },
    CommitDetails {
        repo: RepoId,
        id: CommitId,
    },
    Tree {
        repo: RepoId,
        id: CommitId,
        dir: String,
    },
    Config {
        repo: RepoId,
        keys: Vec<String>,
    },
    LocalConfig {
        repo: RepoId,
    },
    WorktreeFile {
        repo: RepoId,
        path: String,
    },
    FileAt {
        repo: RepoId,
        id: CommitId,
        path: String,
    },
    Blame {
        repo: RepoId,
        path: String,
        rev: Option<CommitId>,
    },
    Diff {
        repo: RepoId,
        /// What [`Call::Cancel`] stops it by.
        op: Option<OpId>,
        target: DiffTarget,
        options: DiffOptions,
    },
    DiffSides {
        repo: RepoId,
        target: DiffTarget,
        old_path: Option<String>,
    },
    Run {
        repo: RepoId,
        op: OpId,
        operation: Operation,
    },
    RunGit {
        repo: RepoId,
        op: OpId,
        args: Vec<String>,
    },
    Cancel {
        op: OpId,
    },
    RebaseCommits {
        repo: RepoId,
        onto: Option<CommitId>,
    },
    CloneRepo {
        op: OpId,
        url: String,
        path: String,
        recursive: bool,
    },
    InitRepo {
        path: String,
    },
    /// Sizes and watch facts of an open repository.
    Metrics {
        repo: RepoId,
    },
    /// Reads, saves or clears the worktree's checkpoint.
    Checkpoint {
        repo: RepoId,
        action: CheckpointAction,
    },
    /// Every worktree of the repository and how it stands.
    Worktrees {
        repo: RepoId,
    },
    /// The worktree as it is now, as a commit on no branch.
    Snapshot {
        repo: RepoId,
    },
    /// [`Backend::overview`] of the repository at `path`, without opening it.
    Overview {
        path: String,
    },
    Statistics {
        path: String,
        since: Option<i64>,
        until: Option<i64>,
    },
    /// The user's global git config, outside any repository.
    GlobalConfig {
        keys: Vec<String>,
    },
    SetGlobalConfig {
        key: String,
        value: Option<String>,
    },
    AnswerCredential {
        id: u64,
        answer: Option<String>,
    },
    Debug(DebugCall),
    /// How many files differ between the checkpoint and the worktree now.
    CheckpointChanges {
        repo: RepoId,
    },
    /// What merging `rev` into `HEAD` would do.
    MergePreview {
        repo: RepoId,
        rev: String,
    },
    /// The authors of the commits the log lists, with their commit counts.
    LogAuthors {
        repo: RepoId,
    },
    LogStart {
        repo: RepoId,
        query: LogQuery,
    },
    LogNext {
        repo: RepoId,
        session: LogSessionId,
        limit: u32,
    },
    LogStop {
        repo: RepoId,
        session: LogSessionId,
    },
    LogCount {
        repo: RepoId,
        query: LogQuery,
    },
    /// The commits behind the References view's rows and the branches to clean up.
    RefDetails {
        repo: RepoId,
    },
    /// What a language model gets to write a commit message.
    CommitContext {
        repo: RepoId,
        request: CommitContextRequest,
    },
    /// History's graph of an unfiltered query, kept by the agent.
    GraphOpen {
        repo: RepoId,
        query: LogQuery,
        first_rows: u32,
        drawn: u32,
    },
    GraphRows {
        repo: RepoId,
        session: GraphSessionId,
        start: u64,
        end: u64,
    },
    GraphFind {
        repo: RepoId,
        session: GraphSessionId,
        id: CommitId,
    },
    GraphClose {
        repo: RepoId,
        session: GraphSessionId,
    },
}

/// Calls that exist for tooling such as `tenon-probe`, not for the UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum DebugCall {
    /// Writes `contents` to a file in the worktree, or deletes it if `None`. Lets a client
    /// on the other side of the pipe trigger a file change locally on the agent's side.
    WriteFile {
        repo: RepoId,
        rel_path: String,
        contents: Option<Vec<u8>>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Reply {
    RepoOpened(RepoInfo),
    Status(RepoStatus),
    Refs(RefsSnapshot),
    Log(LogPage),
    Commits(Vec<CommitSummary>),
    Config(Vec<ConfigValue>),
    /// Key and value pairs, in order.
    Pairs(Vec<(String, String)>),
    /// What a command printed.
    Output(String),
    CommitDetails(CommitDetails),
    Tree(Vec<TreeEntry>),
    File(FileContent),
    Blame(Blame),
    Diff(FileDiff),
    Sides(DiffSides),
    Overview(RepoOverview),
    Statistics(RepoStatistics),
    Metrics(RepoMetrics),
    Checkpoint(Option<Checkpoint>),
    Snapshot(CommitId),
    Worktrees(Vec<WorktreeStatus>),
    Done,
    CheckpointChanges(Option<u32>),
    MergePreview(MergePreview),
    LogAuthors(Vec<AuthorCommits>),
    LogSession(LogSessionId),
    LogChunk(LogChunk),
    Count(u64),
    RefDetails(RefDetails),
    CommitContext(CommitContext),
    GraphOpened(GraphOpened),
    GraphRows(GraphRows),
    GraphPosition(GraphPosition),
}
