//! The [`Backend`] trait and its implementations.
//!
//! The UI talks to every repository through a [`Backend`], so Windows and WSL repositories
//! take the same code path:
//!
//! - [`LocalBackend`] reads repositories in-process and watches them for changes.
//! - [`RemoteBackend`] forwards to a `tenon-agent` process over its stdin/stdout.
//! - [`serve`] exposes a [`LocalBackend`] over a byte stream; `tenon-agent` is a thin
//!   wrapper around it.
//! - [`Router`] picks the right backend for a path, starting (and if needed installing)
//!   the agent of a WSL distribution on first use.

pub mod askpass;
mod broadcast;
mod graph_session;
mod local;
mod location;
mod log_session;
mod remote;
mod router;
mod server;
mod wsl;

pub use graph_session::graph_handles;
pub use local::LocalBackend;
pub use location::{Location, locate};
pub use remote::{AgentCommand, RemoteBackend};
pub use router::{AgentLauncher, Resolved, Router};
pub use server::serve;
/// Reads the login shell's environment for git processes (the agent, and the macOS app,
/// which Finder starts without the shell's `PATH` or `SSH_AUTH_SOCK`).
pub use tenon_git::resolve_login_environment;
pub use wsl::{BundledAgent, WslLauncher};

/// The git command lines an operation runs, to show before it runs.
pub mod git_commands {
    pub use tenon_git::{command_lines, command_text};
}

/// The rules [`Backend::commit_context`] follows (never-send list, lockfiles, generated
/// files, limits, issue keys, conventions), for the UI to list them.
pub mod commit_context_rules {
    pub use tenon_git::context_rules::*;
}

/// Choosing and checking the git program that Windows repositories use.
pub mod git_program {
    pub use tenon_git::{Detection, GitVersion, MIN_VERSION, detect, set_program, version_of};
}

use tenon_model::{
    AuthorCommits, Blame, Checkpoint, CheckpointAction, CommitContext, CommitContextRequest,
    CommitDetails, CommitId, CommitSummary, ConfigValue, DiffOptions, DiffSides, DiffTarget,
    FileContent, FileDiff, GraphOpened, GraphPosition, GraphRows, GraphSessionId, LogChunk,
    LogPage, LogQuery, LogSessionId, MergePreview, OpId, Operation, RefDetails, RefsSnapshot,
    RepoEvent, RepoId, RepoInfo, RepoMetrics, RepoOverview, RepoStatistics, RepoStatus, Result,
    TreeEntry, WorktreeStatus,
};

/// Access to git repositories, wherever they live.
///
/// Methods block until the result is available; call them off the UI thread.
pub trait Backend: Send + Sync + std::fmt::Debug {
    /// Opens the repository containing `path` and starts watching it. `path` uses the
    /// backend's own path syntax.
    fn open_repo(&self, path: &str) -> Result<RepoInfo>;

    /// Stops watching the repository and forgets its id.
    fn close_repo(&self, repo: RepoId) -> Result<()>;

    /// Computes the current status.
    fn status(&self, repo: RepoId) -> Result<RepoStatus>;

    /// Branches, remotes, tags, stashes and the operation in progress.
    fn refs(&self, repo: RepoId) -> Result<RefsSnapshot>;

    /// A page of the commit log; see [`LogPage`].
    fn log(&self, repo: RepoId, query: LogQuery) -> Result<LogPage>;

    /// Starts walking the log of `query` (its offset and limit aside) in the background;
    /// [`Backend::log_next`] takes its commits chunk by chunk, without walking again from
    /// the start for each.
    fn log_start(&self, repo: RepoId, query: LogQuery) -> Result<LogSessionId>;

    /// The next commits of a log session: up to `limit`, or fewer when the filters keep
    /// few and some time has passed, so the caller can show how far the walk is. The last
    /// chunk says it is done.
    fn log_next(&self, repo: RepoId, session: LogSessionId, limit: u32) -> Result<LogChunk>;

    /// Ends a log session before its walk is over.
    fn log_stop(&self, repo: RepoId, session: LogSessionId) -> Result<()>;

    /// How many commits the walk of `query` goes through, filters aside.
    fn log_count(&self, repo: RepoId, query: LogQuery) -> Result<u64>;

    /// Opens History's graph of `query`, which must not filter ([`graph_handles`]): every
    /// commit the log lists with its lane layout, built and kept up to date where the
    /// repository is, so the window asks only for the rows it shows. Returns the first
    /// `first_rows` rows as soon as they are known (milliseconds even on the Linux
    /// kernel); the whole graph follows on a thread, then [`RepoEvent::GraphChanged`] says
    /// so, and again whenever the refs change it. Cells hold the lines that touch the
    /// first `drawn` columns. End it with [`Backend::graph_close`].
    fn graph_open(
        &self,
        repo: RepoId,
        query: LogQuery,
        first_rows: u32,
        drawn: u32,
    ) -> Result<GraphOpened>;

    /// Rows `rows` of a graph (clamped to its rows), waiting for it to be built.
    fn graph_rows(
        &self,
        repo: RepoId,
        session: GraphSessionId,
        rows: std::ops::Range<u64>,
    ) -> Result<GraphRows>;

    /// The row of commit `id` in a graph, waiting for it to be built.
    fn graph_find(
        &self,
        repo: RepoId,
        session: GraphSessionId,
        id: CommitId,
    ) -> Result<GraphPosition>;

    /// Ends a graph session. Succeeds if it is no longer open.
    fn graph_close(&self, repo: RepoId, session: GraphSessionId) -> Result<()>;

    fn commit_details(&self, repo: RepoId, id: CommitId) -> Result<CommitDetails>;

    /// The commits an interactive rebase onto `onto` would rewrite, oldest first.
    fn rebase_commits(&self, repo: RepoId, onto: Option<CommitId>) -> Result<Vec<CommitSummary>>;

    /// Entries of directory `dir` (empty for the root) in the tree of commit `id`.
    fn tree(&self, repo: RepoId, id: CommitId, dir: String) -> Result<Vec<TreeEntry>>;

    /// The effective and repository-local values of git config `keys`.
    fn config(&self, repo: RepoId, keys: Vec<String>) -> Result<Vec<ConfigValue>>;

    /// Every `(key, value)` of the repository's own config, in file order.
    fn local_config(&self, repo: RepoId) -> Result<Vec<(String, String)>>;

    /// Contents of `path` in the worktree.
    fn worktree_file(&self, repo: RepoId, path: String) -> Result<FileContent>;

    /// Contents of `path` in commit `id`.
    fn file_at(&self, repo: RepoId, id: CommitId, path: String) -> Result<FileContent>;

    /// Blame of `path` at commit `rev`, or in the worktree if `None`.
    fn blame(&self, repo: RepoId, path: String, rev: Option<CommitId>) -> Result<Blame>;

    /// The diff of one file. With an `op`, [`Self::cancel`] stops it.
    fn diff(
        &self,
        repo: RepoId,
        op: Option<OpId>,
        target: DiffTarget,
        options: DiffOptions,
    ) -> Result<FileDiff>;

    /// Both sides of `target` as bytes, for previewing images; `old_path` is where a
    /// renamed file was before.
    fn diff_sides(
        &self,
        repo: RepoId,
        target: DiffTarget,
        old_path: Option<String>,
    ) -> Result<DiffSides>;

    /// Runs a write operation. Progress arrives as [`RepoEvent::Progress`] events carrying
    /// `op`; [`Backend::cancel`] with the same id stops it.
    fn run(&self, repo: RepoId, op: OpId, operation: Operation) -> Result<()>;

    /// Runs `git <args>` (a user-defined command) and returns its output. Progress, cancel
    /// and credential prompts work as for [`Backend::run`].
    fn run_git(&self, repo: RepoId, op: OpId, args: Vec<String>) -> Result<String>;

    /// Cancels a running operation. Succeeds if it is no longer running.
    fn cancel(&self, op: OpId) -> Result<()>;

    /// Clones `url` into `path` (backend path syntax), which must not exist or be empty.
    /// Progress and credential requests carry `op` and [`RepoId::NONE`]; cancel with
    /// [`Backend::cancel`]. Open the result with [`Backend::open_repo`].
    fn clone_repo(&self, op: OpId, url: String, path: String, recursive: bool) -> Result<()>;

    /// Creates a new repository in `path`, creating the directory if needed.
    fn init_repo(&self, path: String) -> Result<()>;

    /// How big an open repository is and how it is watched, for the performance check.
    fn metrics(&self, repo: RepoId) -> Result<RepoMetrics>;

    /// Writes `contents` to `rel_path` (a plain relative path) in the worktree, or deletes
    /// the file if `None`, on this backend's side of any pipe: the performance check
    /// times how long such a change takes to come back as a status event.
    fn write_probe_file(
        &self,
        repo: RepoId,
        rel_path: String,
        contents: Option<Vec<u8>>,
    ) -> Result<()>;

    /// Reads, saves or clears the worktree's checkpoint and returns the one saved
    /// afterwards: its files at some moment, to see later what changed since.
    fn checkpoint(&self, repo: RepoId, action: CheckpointAction) -> Result<Option<Checkpoint>>;

    /// The worktree's files as they are now (untracked ones included) as a commit on no
    /// branch, to diff a checkpoint against.
    fn snapshot(&self, repo: RepoId) -> Result<CommitId>;

    /// How many files differ between the checkpoint and the worktree as it is now
    /// (untracked ones included), or `None` without a checkpoint. Leaves nothing behind,
    /// so it can be asked after every change.
    fn checkpoint_changes(&self, repo: RepoId) -> Result<Option<u32>>;

    /// What merging `rev` into `HEAD` would do: the commits and files it brings and the
    /// files that would conflict. Changes nothing in the repository.
    fn merge_preview(&self, repo: RepoId, rev: String) -> Result<MergePreview>;

    /// What a language model gets to write the message of the commit the staged changes
    /// would make (or of `HEAD` amended with them, with `request.amend`): the files with
    /// their line counts, the budgeted diff with left-out files and masked secrets listed,
    /// the branch and its issue key, recent messages and their convention, and the
    /// repository's instruction files. Built next to the files (in the agent for WSL
    /// repositories); reads only staged content. Nothing staged gives a context without
    /// files, not an error.
    fn commit_context(&self, repo: RepoId, request: CommitContextRequest) -> Result<CommitContext>;

    /// The authors of the commits [`Backend::log`] lists without filters, with their
    /// commit counts, the most commits first.
    fn log_authors(&self, repo: RepoId) -> Result<Vec<AuthorCommits>>;

    /// The last commit of every branch, tag, stash and worktree, and the local branches
    /// that are merged into `HEAD` and can be deleted.
    fn ref_details(&self, repo: RepoId) -> Result<RefDetails>;

    /// Every worktree of the repository with its changes, upstream and checked-out
    /// commit, read fresh on each call.
    fn worktrees(&self, repo: RepoId) -> Result<Vec<WorktreeStatus>>;

    /// A summary of the repository at `path` for the Start page, read without
    /// opening (and watching) it.
    fn overview(&self, path: String) -> Result<RepoOverview>;

    /// Commits by author and month in the history of `HEAD` of the repository at `path`,
    /// authored between `since` and `until` (Unix seconds, inclusive).
    fn statistics(
        &self,
        path: String,
        since: Option<i64>,
        until: Option<i64>,
    ) -> Result<RepoStatistics>;

    /// The user's global git config values of `keys` (as `effective`), on this backend's
    /// side: Windows' `~/.gitconfig` for the local backend, the distribution's for an agent.
    fn global_config(&self, keys: Vec<String>) -> Result<Vec<ConfigValue>>;

    /// Sets `key` in the user's global git config; `None` removes it.
    fn set_global_config(&self, key: String, value: Option<String>) -> Result<()>;

    /// Answers a [`RepoEvent::CredentialRequested`]; `None` declines, which makes the
    /// operation fail. Succeeds if the request is no longer pending.
    fn answer_credential(&self, id: u64, answer: Option<String>) -> Result<()>;

    /// A new, independent stream of the events of every repository opened through this
    /// backend, starting now. The stream ends when the backend can no longer deliver events,
    /// e.g. because the agent process exited.
    fn subscribe(&self) -> flume::Receiver<RepoEvent>;
}
