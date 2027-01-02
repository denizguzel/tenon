use std::collections::HashMap;
use std::ffi::OsString;
use std::io::{Read, Write};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use tenon_model::{
    AuthorCommits, Blame, Checkpoint, CheckpointAction, CommitContext, CommitContextRequest,
    CommitDetails, CommitId, CommitSummary, ConfigValue, DiffOptions, DiffSides, DiffTarget, Error,
    ErrorKind, FileContent, FileDiff, GraphOpened, GraphPosition, GraphRows, GraphSessionId,
    LogChunk, LogPage, LogQuery, LogSessionId, MergePreview, OpId, Operation, RefDetails,
    RefsSnapshot, RepoEvent, RepoId, RepoInfo, RepoMetrics, RepoOverview, RepoStatistics,
    RepoStatus, Result, TreeEntry, WorktreeStatus,
};
use tenon_proto::{
    Call, CallId, ClientMessage, DebugCall, FrameReader, FrameWriter, PROTOCOL_VERSION, Reply,
    ServerMessage,
};

use crate::Backend;
use crate::broadcast::Broadcast;

/// How to start a `tenon-agent` process.
#[derive(Debug, Clone)]
pub struct AgentCommand {
    pub program: OsString,
    pub args: Vec<OsString>,
}

impl AgentCommand {
    /// Runs the agent binary at `path` directly.
    pub fn local(path: impl Into<OsString>) -> Self {
        Self {
            program: path.into(),
            args: Vec::new(),
        }
    }

    /// Runs the agent inside a WSL distribution. `agent_path` is a Linux path.
    /// `--exec` skips the login shell, which keeps startup fast and the pipe clean.
    pub fn wsl(distro: &str, agent_path: &str) -> Self {
        Self::wsl_args(distro, &[agent_path])
    }

    /// Runs `script` with `/bin/sh` inside a WSL distribution, still without a login shell.
    pub fn wsl_shell(distro: &str, script: &str) -> Self {
        Self::wsl_args(distro, &["/bin/sh", "-c", script])
    }

    /// A `Command` for this agent that opens no console window on Windows.
    pub(crate) fn to_command(&self) -> Command {
        let mut cmd = Command::new(&self.program);
        cmd.args(&self.args);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        cmd
    }

    fn wsl_args(distro: &str, command: &[&str]) -> Self {
        let mut args: Vec<OsString> = ["-d", distro, "--exec"].map(OsString::from).to_vec();
        args.extend(command.iter().map(OsString::from));
        Self {
            program: "wsl.exe".into(),
            args,
        }
    }
}

type Writer = FrameWriter<Box<dyn Write + Send>>;
type PendingCalls = HashMap<CallId, flume::Sender<Result<Reply>>>;

/// Talks to a `tenon-agent` over a pair of byte streams.
pub struct RemoteBackend {
    writer: Mutex<Option<Writer>>,
    /// `None` once the connection is gone; no new calls can be registered after that.
    pending: Arc<Mutex<Option<PendingCalls>>>,
    next_call: AtomicU64,
    events: Arc<Broadcast<RepoEvent>>,
    agent_version: String,
    reader: Option<JoinHandle<()>>,
    child: Option<Child>,
}

impl std::fmt::Debug for RemoteBackend {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RemoteBackend")
            .field("agent_version", &self.agent_version)
            .field("pid", &self.child.as_ref().map(Child::id))
            .finish_non_exhaustive()
    }
}

impl RemoteBackend {
    /// Starts the agent process and connects to it. Its stderr is inherited for logging.
    pub fn spawn(command: &AgentCommand) -> Result<Self> {
        let mut child = command
            .to_command()
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .map_err(|err| {
                Error::new(
                    ErrorKind::AgentDisconnected,
                    format!("cannot start {:?}: {err}", command.program),
                )
            })?;
        let (Some(stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
            return Err(Error::internal("agent stdio was not piped"));
        };
        let mut backend = Self::connect(stdout, stdin)?;
        backend.child = Some(child);
        Ok(backend)
    }

    /// Connects over existing streams. Blocks until the agent's `Hello` arrives.
    pub fn connect(
        input: impl Read + Send + 'static,
        output: impl Write + Send + 'static,
    ) -> Result<Self> {
        let mut reader = FrameReader::new(input);
        let agent_version = match reader.recv::<ServerMessage>() {
            Ok(Some(ServerMessage::Hello {
                protocol,
                agent_version,
            })) => {
                if protocol != PROTOCOL_VERSION {
                    return Err(Error::new(
                        ErrorKind::ProtocolMismatch {
                            ours: PROTOCOL_VERSION,
                            theirs: protocol,
                        },
                        format!("agent {agent_version} speaks protocol {protocol}"),
                    ));
                }
                agent_version
            }
            Ok(Some(other)) => {
                return Err(Error::internal(format!("expected Hello, got {other:?}")));
            }
            Ok(None) => return Err(disconnected("agent exited before saying hello")),
            Err(err) => return Err(disconnected(err)),
        };

        let pending = Arc::new(Mutex::new(Some(PendingCalls::new())));
        let events = Arc::new(Broadcast::new());
        let reader = {
            let pending = Arc::clone(&pending);
            let events = Arc::clone(&events);
            std::thread::Builder::new()
                .name("tenon-remote-reader".into())
                .spawn(move || read_loop(reader, &pending, &events))
                .map_err(Error::internal)?
        };
        let output: Box<dyn Write + Send> = Box::new(output);
        Ok(Self {
            writer: Mutex::new(Some(FrameWriter::new(output))),
            pending,
            next_call: AtomicU64::new(1),
            events,
            agent_version,
            reader: Some(reader),
            child: None,
        })
    }

    pub fn agent_version(&self) -> &str {
        &self.agent_version
    }

    /// `false` once the agent has gone away; every call fails from then on.
    pub fn is_connected(&self) -> bool {
        lock(&self.pending).is_some()
    }

    /// See [`crate::LocalBackend::debug_write_file`].
    pub fn debug_write_file(
        &self,
        repo: RepoId,
        rel_path: &str,
        contents: Option<Vec<u8>>,
    ) -> Result<()> {
        let call = DebugCall::WriteFile {
            repo,
            rel_path: rel_path.into(),
            contents,
        };
        match self.call(Call::Debug(call))? {
            Reply::Done => Ok(()),
            other => Err(unexpected(&other)),
        }
    }

    fn call(&self, call: Call) -> Result<Reply> {
        let id = CallId(self.next_call.fetch_add(1, Ordering::Relaxed));
        let (reply_tx, reply_rx) = flume::bounded(1);
        match lock(&self.pending).as_mut() {
            Some(pending) => pending.insert(id, reply_tx),
            None => return Err(disconnected("connection closed")),
        };
        let sent = match lock(&self.writer).as_mut() {
            Some(writer) => writer
                .send(&ClientMessage::Call { id, call })
                .map_err(disconnected),
            None => Err(disconnected("connection closed")),
        };
        if let Err(err) = sent {
            if let Some(pending) = lock(&self.pending).as_mut() {
                pending.remove(&id);
            }
            return Err(err);
        }
        // The reader thread drops every pending sender when the connection ends.
        reply_rx
            .recv()
            .map_err(|_| disconnected("agent exited before replying"))?
    }
}

impl Backend for RemoteBackend {
    fn open_repo(&self, path: &str) -> Result<RepoInfo> {
        match self.call(Call::OpenRepo { path: path.into() })? {
            Reply::RepoOpened(info) => Ok(info),
            other => Err(unexpected(&other)),
        }
    }

    fn close_repo(&self, repo: RepoId) -> Result<()> {
        match self.call(Call::CloseRepo { repo })? {
            Reply::Done => Ok(()),
            other => Err(unexpected(&other)),
        }
    }

    fn status(&self, repo: RepoId) -> Result<RepoStatus> {
        match self.call(Call::Status { repo })? {
            Reply::Status(status) => Ok(status),
            other => Err(unexpected(&other)),
        }
    }

    fn refs(&self, repo: RepoId) -> Result<RefsSnapshot> {
        match self.call(Call::Refs { repo })? {
            Reply::Refs(refs) => Ok(refs),
            other => Err(unexpected(&other)),
        }
    }

    fn log(&self, repo: RepoId, query: LogQuery) -> Result<LogPage> {
        match self.call(Call::Log { repo, query })? {
            Reply::Log(page) => Ok(page),
            other => Err(unexpected(&other)),
        }
    }

    fn graph_open(
        &self,
        repo: RepoId,
        query: LogQuery,
        first_rows: u32,
        drawn: u32,
    ) -> Result<GraphOpened> {
        match self.call(Call::GraphOpen {
            repo,
            query,
            first_rows,
            drawn,
        })? {
            Reply::GraphOpened(opened) => Ok(opened),
            other => Err(unexpected(&other)),
        }
    }

    fn graph_rows(
        &self,
        repo: RepoId,
        session: GraphSessionId,
        rows: std::ops::Range<u64>,
    ) -> Result<GraphRows> {
        match self.call(Call::GraphRows {
            repo,
            session,
            start: rows.start,
            end: rows.end,
        })? {
            Reply::GraphRows(rows) => Ok(rows),
            other => Err(unexpected(&other)),
        }
    }

    fn graph_find(
        &self,
        repo: RepoId,
        session: GraphSessionId,
        id: CommitId,
    ) -> Result<GraphPosition> {
        match self.call(Call::GraphFind { repo, session, id })? {
            Reply::GraphPosition(position) => Ok(position),
            other => Err(unexpected(&other)),
        }
    }

    fn graph_close(&self, repo: RepoId, session: GraphSessionId) -> Result<()> {
        match self.call(Call::GraphClose { repo, session })? {
            Reply::Done => Ok(()),
            other => Err(unexpected(&other)),
        }
    }

    fn rebase_commits(&self, repo: RepoId, onto: Option<CommitId>) -> Result<Vec<CommitSummary>> {
        match self.call(Call::RebaseCommits { repo, onto })? {
            Reply::Commits(commits) => Ok(commits),
            other => Err(unexpected(&other)),
        }
    }

    fn commit_details(&self, repo: RepoId, id: CommitId) -> Result<CommitDetails> {
        match self.call(Call::CommitDetails { repo, id })? {
            Reply::CommitDetails(details) => Ok(details),
            other => Err(unexpected(&other)),
        }
    }

    fn tree(&self, repo: RepoId, id: CommitId, dir: String) -> Result<Vec<TreeEntry>> {
        match self.call(Call::Tree { repo, id, dir })? {
            Reply::Tree(entries) => Ok(entries),
            other => Err(unexpected(&other)),
        }
    }

    fn config(&self, repo: RepoId, keys: Vec<String>) -> Result<Vec<ConfigValue>> {
        match self.call(Call::Config { repo, keys })? {
            Reply::Config(values) => Ok(values),
            other => Err(unexpected(&other)),
        }
    }

    fn local_config(&self, repo: RepoId) -> Result<Vec<(String, String)>> {
        match self.call(Call::LocalConfig { repo })? {
            Reply::Pairs(pairs) => Ok(pairs),
            other => Err(unexpected(&other)),
        }
    }

    fn worktree_file(&self, repo: RepoId, path: String) -> Result<FileContent> {
        match self.call(Call::WorktreeFile { repo, path })? {
            Reply::File(file) => Ok(file),
            other => Err(unexpected(&other)),
        }
    }

    fn file_at(&self, repo: RepoId, id: CommitId, path: String) -> Result<FileContent> {
        match self.call(Call::FileAt { repo, id, path })? {
            Reply::File(content) => Ok(content),
            other => Err(unexpected(&other)),
        }
    }

    fn blame(&self, repo: RepoId, path: String, rev: Option<CommitId>) -> Result<Blame> {
        match self.call(Call::Blame { repo, path, rev })? {
            Reply::Blame(blame) => Ok(blame),
            other => Err(unexpected(&other)),
        }
    }

    fn diff(
        &self,
        repo: RepoId,
        op: Option<OpId>,
        target: DiffTarget,
        options: DiffOptions,
    ) -> Result<FileDiff> {
        match self.call(Call::Diff {
            repo,
            op,
            target,
            options,
        })? {
            Reply::Diff(diff) => Ok(diff),
            other => Err(unexpected(&other)),
        }
    }

    fn diff_sides(
        &self,
        repo: RepoId,
        target: DiffTarget,
        old_path: Option<String>,
    ) -> Result<DiffSides> {
        match self.call(Call::DiffSides {
            repo,
            target,
            old_path,
        })? {
            Reply::Sides(sides) => Ok(sides),
            other => Err(unexpected(&other)),
        }
    }

    fn run(&self, repo: RepoId, op: OpId, operation: Operation) -> Result<()> {
        match self.call(Call::Run {
            repo,
            op,
            operation,
        })? {
            Reply::Done => Ok(()),
            other => Err(unexpected(&other)),
        }
    }

    fn run_git(&self, repo: RepoId, op: OpId, args: Vec<String>) -> Result<String> {
        match self.call(Call::RunGit { repo, op, args })? {
            Reply::Output(output) => Ok(output),
            other => Err(unexpected(&other)),
        }
    }

    fn cancel(&self, op: OpId) -> Result<()> {
        match self.call(Call::Cancel { op })? {
            Reply::Done => Ok(()),
            other => Err(unexpected(&other)),
        }
    }

    fn clone_repo(&self, op: OpId, url: String, path: String, recursive: bool) -> Result<()> {
        match self.call(Call::CloneRepo {
            op,
            url,
            path,
            recursive,
        })? {
            Reply::Done => Ok(()),
            other => Err(unexpected(&other)),
        }
    }

    fn global_config(&self, keys: Vec<String>) -> Result<Vec<ConfigValue>> {
        match self.call(Call::GlobalConfig { keys })? {
            Reply::Config(values) => Ok(values),
            other => Err(unexpected(&other)),
        }
    }

    fn set_global_config(&self, key: String, value: Option<String>) -> Result<()> {
        match self.call(Call::SetGlobalConfig { key, value })? {
            Reply::Done => Ok(()),
            other => Err(unexpected(&other)),
        }
    }

    fn init_repo(&self, path: String) -> Result<()> {
        match self.call(Call::InitRepo { path })? {
            Reply::Done => Ok(()),
            other => Err(unexpected(&other)),
        }
    }

    fn metrics(&self, repo: RepoId) -> Result<RepoMetrics> {
        match self.call(Call::Metrics { repo })? {
            Reply::Metrics(metrics) => Ok(metrics),
            other => Err(unexpected(&other)),
        }
    }

    fn write_probe_file(
        &self,
        repo: RepoId,
        rel_path: String,
        contents: Option<Vec<u8>>,
    ) -> Result<()> {
        self.debug_write_file(repo, &rel_path, contents)
    }

    fn checkpoint(&self, repo: RepoId, action: CheckpointAction) -> Result<Option<Checkpoint>> {
        match self.call(Call::Checkpoint { repo, action })? {
            Reply::Checkpoint(checkpoint) => Ok(checkpoint),
            other => Err(unexpected(&other)),
        }
    }

    fn snapshot(&self, repo: RepoId) -> Result<CommitId> {
        match self.call(Call::Snapshot { repo })? {
            Reply::Snapshot(commit) => Ok(commit),
            other => Err(unexpected(&other)),
        }
    }

    fn checkpoint_changes(&self, repo: RepoId) -> Result<Option<u32>> {
        match self.call(Call::CheckpointChanges { repo })? {
            Reply::CheckpointChanges(count) => Ok(count),
            other => Err(unexpected(&other)),
        }
    }

    fn merge_preview(&self, repo: RepoId, rev: String) -> Result<MergePreview> {
        match self.call(Call::MergePreview { repo, rev })? {
            Reply::MergePreview(preview) => Ok(preview),
            other => Err(unexpected(&other)),
        }
    }

    fn commit_context(&self, repo: RepoId, request: CommitContextRequest) -> Result<CommitContext> {
        match self.call(Call::CommitContext { repo, request })? {
            Reply::CommitContext(context) => Ok(context),
            other => Err(unexpected(&other)),
        }
    }

    fn ref_details(&self, repo: RepoId) -> Result<RefDetails> {
        match self.call(Call::RefDetails { repo })? {
            Reply::RefDetails(details) => Ok(details),
            other => Err(unexpected(&other)),
        }
    }

    fn log_start(&self, repo: RepoId, query: LogQuery) -> Result<LogSessionId> {
        match self.call(Call::LogStart { repo, query })? {
            Reply::LogSession(session) => Ok(session),
            other => Err(unexpected(&other)),
        }
    }

    fn log_next(&self, repo: RepoId, session: LogSessionId, limit: u32) -> Result<LogChunk> {
        match self.call(Call::LogNext {
            repo,
            session,
            limit,
        })? {
            Reply::LogChunk(chunk) => Ok(chunk),
            other => Err(unexpected(&other)),
        }
    }

    fn log_stop(&self, repo: RepoId, session: LogSessionId) -> Result<()> {
        match self.call(Call::LogStop { repo, session })? {
            Reply::Done => Ok(()),
            other => Err(unexpected(&other)),
        }
    }

    fn log_count(&self, repo: RepoId, query: LogQuery) -> Result<u64> {
        match self.call(Call::LogCount { repo, query })? {
            Reply::Count(count) => Ok(count),
            other => Err(unexpected(&other)),
        }
    }

    fn log_authors(&self, repo: RepoId) -> Result<Vec<AuthorCommits>> {
        match self.call(Call::LogAuthors { repo })? {
            Reply::LogAuthors(authors) => Ok(authors),
            other => Err(unexpected(&other)),
        }
    }

    fn worktrees(&self, repo: RepoId) -> Result<Vec<WorktreeStatus>> {
        match self.call(Call::Worktrees { repo })? {
            Reply::Worktrees(worktrees) => Ok(worktrees),
            other => Err(unexpected(&other)),
        }
    }

    fn overview(&self, path: String) -> Result<RepoOverview> {
        match self.call(Call::Overview { path })? {
            Reply::Overview(overview) => Ok(overview),
            other => Err(unexpected(&other)),
        }
    }

    fn statistics(
        &self,
        path: String,
        since: Option<i64>,
        until: Option<i64>,
    ) -> Result<RepoStatistics> {
        match self.call(Call::Statistics { path, since, until })? {
            Reply::Statistics(statistics) => Ok(statistics),
            other => Err(unexpected(&other)),
        }
    }

    fn answer_credential(&self, id: u64, answer: Option<String>) -> Result<()> {
        match self.call(Call::AnswerCredential { id, answer })? {
            Reply::Done => Ok(()),
            other => Err(unexpected(&other)),
        }
    }

    fn subscribe(&self) -> flume::Receiver<RepoEvent> {
        self.events.subscribe()
    }
}

impl Drop for RemoteBackend {
    fn drop(&mut self) {
        // Closing our end of the pipe tells the agent to exit.
        drop(lock(&self.writer).take());
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        if let Some(reader) = self.reader.take() {
            let _ = reader.join();
        }
    }
}

fn read_loop(
    mut reader: FrameReader<impl Read>,
    pending: &Mutex<Option<PendingCalls>>,
    events: &Broadcast<RepoEvent>,
) {
    loop {
        match reader.recv::<ServerMessage>() {
            Ok(Some(ServerMessage::Reply { id, result })) => {
                let reply_tx = lock(pending)
                    .as_mut()
                    .and_then(|pending| pending.remove(&id));
                match reply_tx {
                    Some(reply_tx) => {
                        let _ = reply_tx.send(result);
                    }
                    None => tracing::warn!("reply for unknown call {id:?}"),
                }
            }
            Ok(Some(ServerMessage::Event(event))) => events.send(&event),
            Ok(Some(ServerMessage::Hello { .. })) => tracing::warn!("unexpected second Hello"),
            Ok(None) => {
                tracing::info!("agent closed the connection");
                break;
            }
            Err(err) => {
                tracing::error!("reading from agent failed: {err}");
                break;
            }
        }
    }
    // Fail all waiting calls, refuse new ones and end every event stream.
    lock(pending).take();
    events.close();
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn disconnected(detail: impl std::fmt::Display) -> Error {
    Error::new(ErrorKind::AgentDisconnected, detail.to_string())
}

fn unexpected(reply: &Reply) -> Error {
    Error::internal(format!("unexpected reply: {reply:?}"))
}
