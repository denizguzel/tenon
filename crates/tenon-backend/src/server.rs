use std::io::{self, Read, Write};
use std::sync::{Arc, Mutex};

use tenon_model::Result;
use tenon_proto::{
    Call, ClientMessage, DebugCall, FrameReader, FrameWriter, PROTOCOL_VERSION, Reply,
    ServerMessage,
};

use crate::{Backend, LocalBackend};

/// Serves `backend` over a pair of byte streams until `input` ends.
///
/// Each call runs on its own thread, so a slow status in one repository does not hold up
/// calls for another. Returns once every call has been answered.
pub fn serve(
    backend: &LocalBackend,
    input: impl Read,
    output: impl Write + Send,
) -> io::Result<()> {
    let writer = Arc::new(Mutex::new(FrameWriter::new(output)));
    send(
        &writer,
        &ServerMessage::Hello {
            protocol: PROTOCOL_VERSION,
            agent_version: env!("CARGO_PKG_VERSION").into(),
        },
    )?;

    let (stop_tx, stop_rx) = flume::bounded::<()>(0);
    std::thread::scope(|scope| {
        let events = backend.subscribe();
        let event_writer = Arc::clone(&writer);
        scope.spawn(move || {
            loop {
                let event = flume::Selector::new()
                    .recv(&events, Result::ok)
                    .recv(&stop_rx, |_| None)
                    .wait();
                let Some(event) = event else { break };
                if send(&event_writer, &ServerMessage::Event(event)).is_err() {
                    break;
                }
            }
        });

        let mut reader = FrameReader::new(input);
        let result = loop {
            match reader.recv::<ClientMessage>() {
                Ok(Some(ClientMessage::Call { id, call })) => {
                    let writer = Arc::clone(&writer);
                    scope.spawn(move || {
                        let result = dispatch(backend, call);
                        if let Err(err) = send(&writer, &ServerMessage::Reply { id, result }) {
                            tracing::warn!("cannot send reply: {err}");
                        }
                    });
                }
                Ok(None) => break Ok(()),
                Err(err) => break Err(err),
            }
        };
        drop(stop_tx);
        result
    })
}

fn dispatch(backend: &LocalBackend, call: Call) -> Result<Reply> {
    match call {
        Call::OpenRepo { path } => backend.open_repo(&path).map(Reply::RepoOpened),
        Call::CloseRepo { repo } => backend.close_repo(repo).map(|()| Reply::Done),
        Call::Status { repo } => backend.status(repo).map(Reply::Status),
        Call::Refs { repo } => backend.refs(repo).map(Reply::Refs),
        Call::Log { repo, query } => backend.log(repo, query).map(Reply::Log),
        Call::RebaseCommits { repo, onto } => {
            backend.rebase_commits(repo, onto).map(Reply::Commits)
        }
        Call::CommitDetails { repo, id } => {
            backend.commit_details(repo, id).map(Reply::CommitDetails)
        }
        Call::Tree { repo, id, dir } => backend.tree(repo, id, dir).map(Reply::Tree),
        Call::FileAt { repo, id, path } => backend.file_at(repo, id, path).map(Reply::File),
        Call::Config { repo, keys } => backend.config(repo, keys).map(Reply::Config),
        Call::LocalConfig { repo } => backend.local_config(repo).map(Reply::Pairs),
        Call::WorktreeFile { repo, path } => backend.worktree_file(repo, path).map(Reply::File),
        Call::Blame { repo, path, rev } => backend.blame(repo, path, rev).map(Reply::Blame),
        Call::Diff {
            repo,
            op,
            target,
            options,
        } => backend.diff(repo, op, target, options).map(Reply::Diff),
        Call::DiffSides {
            repo,
            target,
            old_path,
        } => backend.diff_sides(repo, target, old_path).map(Reply::Sides),
        Call::Run {
            repo,
            op,
            operation,
        } => backend.run(repo, op, operation).map(|()| Reply::Done),
        Call::RunGit { repo, op, args } => backend.run_git(repo, op, args).map(Reply::Output),
        Call::Cancel { op } => backend.cancel(op).map(|()| Reply::Done),
        Call::CloneRepo {
            op,
            url,
            path,
            recursive,
        } => backend
            .clone_repo(op, url, path, recursive)
            .map(|()| Reply::Done),
        Call::InitRepo { path } => backend.init_repo(path).map(|()| Reply::Done),
        Call::Overview { path } => backend.overview(path).map(Reply::Overview),
        Call::Metrics { repo } => backend.metrics(repo).map(Reply::Metrics),
        Call::Checkpoint { repo, action } => {
            backend.checkpoint(repo, action).map(Reply::Checkpoint)
        }
        Call::Worktrees { repo } => backend.worktrees(repo).map(Reply::Worktrees),
        Call::Snapshot { repo } => backend.snapshot(repo).map(Reply::Snapshot),
        Call::CheckpointChanges { repo } => backend
            .checkpoint_changes(repo)
            .map(Reply::CheckpointChanges),
        Call::MergePreview { repo, rev } => {
            backend.merge_preview(repo, rev).map(Reply::MergePreview)
        }
        Call::RefDetails { repo } => backend.ref_details(repo).map(Reply::RefDetails),
        Call::CommitContext { repo, request } => backend
            .commit_context(repo, request)
            .map(Reply::CommitContext),
        Call::LogAuthors { repo } => backend.log_authors(repo).map(Reply::LogAuthors),
        Call::LogStart { repo, query } => backend.log_start(repo, query).map(Reply::LogSession),
        Call::LogNext {
            repo,
            session,
            limit,
        } => backend.log_next(repo, session, limit).map(Reply::LogChunk),
        Call::LogStop { repo, session } => backend.log_stop(repo, session).map(|()| Reply::Done),
        Call::LogCount { repo, query } => backend.log_count(repo, query).map(Reply::Count),
        Call::GraphOpen {
            repo,
            query,
            first_rows,
            drawn,
        } => backend
            .graph_open(repo, query, first_rows, drawn)
            .map(Reply::GraphOpened),
        Call::GraphRows {
            repo,
            session,
            start,
            end,
        } => backend
            .graph_rows(repo, session, start..end)
            .map(Reply::GraphRows),
        Call::GraphFind { repo, session, id } => backend
            .graph_find(repo, session, id)
            .map(Reply::GraphPosition),
        Call::GraphClose { repo, session } => {
            backend.graph_close(repo, session).map(|()| Reply::Done)
        }
        Call::Statistics { path, since, until } => backend
            .statistics(path, since, until)
            .map(Reply::Statistics),
        Call::GlobalConfig { keys } => backend.global_config(keys).map(Reply::Config),
        Call::SetGlobalConfig { key, value } => {
            backend.set_global_config(key, value).map(|()| Reply::Done)
        }
        Call::AnswerCredential { id, answer } => {
            backend.answer_credential(id, answer).map(|()| Reply::Done)
        }
        Call::Debug(DebugCall::WriteFile {
            repo,
            rel_path,
            contents,
        }) => backend
            .debug_write_file(repo, &rel_path, contents.as_deref())
            .map(|()| Reply::Done),
    }
}

fn send<W: Write>(writer: &Mutex<FrameWriter<W>>, msg: &ServerMessage) -> io::Result<()> {
    writer
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .send(msg)
}
