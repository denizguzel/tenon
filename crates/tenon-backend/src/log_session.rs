//! Log sessions: one walk of the log kept open on a thread of its own, handing its commits
//! over chunk by chunk ([`crate::Backend::log_start`] and [`crate::Backend::log_next`]), so
//! a long history is read once instead of from the start for every page.

use std::time::{Duration, Instant};

use tenon_git::{GitRepo, LogStep};
use tenon_model::{Error, LogChunk, LogQuery, Result};

/// A request for the next chunk of a session.
#[derive(Debug)]
pub(crate) struct NextChunk {
    limit: u32,
    reply: flume::Sender<Result<LogChunk>>,
}

/// How long a request waits for `limit` matches before it gets what there is, so a
/// filter that keeps few commits still shows its progress.
const PATIENCE: Duration = Duration::from_millis(200);

/// Starts the walk of `query` on its own thread. It waits for the first request before it
/// starts, and ends when the walk is over or the sender of the requests is dropped.
pub(crate) fn spawn(git: GitRepo, query: LogQuery) -> Result<flume::Sender<NextChunk>> {
    let (requests_tx, requests) = flume::unbounded::<NextChunk>();
    std::thread::Builder::new()
        .name("tenon-log".into())
        .spawn(move || run(&git, &query, &requests))
        .map_err(Error::internal)?;
    Ok(requests_tx)
}

fn run(git: &GitRepo, query: &LogQuery, requests: &flume::Receiver<NextChunk>) {
    let Ok(mut request) = requests.recv() else {
        return;
    };
    let mut chunk = LogChunk::default();
    let mut walked = 0u64;
    let mut asked = Instant::now();
    let mut stopped = false;
    let result = git.log_walk(query, 0, |step| {
        walked += 1;
        if let LogStep::Match { summary, path } = step {
            chunk.commits.push(summary);
            chunk.paths.extend(path);
        }
        let full = chunk.commits.len() >= request.limit as usize;
        let waited = walked.is_multiple_of(256) && asked.elapsed() >= PATIENCE;
        if full || waited {
            let mut out = std::mem::take(&mut chunk);
            out.walked = walked;
            let _ = request.reply.send(Ok(out));
            match requests.recv() {
                Ok(next) => {
                    request = next;
                    asked = Instant::now();
                }
                Err(_) => {
                    stopped = true;
                    return false;
                }
            }
        }
        true
    });
    if stopped {
        return;
    }
    let _ = request.reply.send(result.map(|()| LogChunk {
        walked,
        done: true,
        ..chunk
    }));
}

/// Asks session `requests` for its next chunk and waits for it. A session whose walk is
/// over (its thread gone) answers with an empty, done chunk.
pub(crate) fn next(requests: &flume::Sender<NextChunk>, limit: u32) -> Result<LogChunk> {
    let over = || LogChunk {
        done: true,
        ..LogChunk::default()
    };
    let (reply, answer) = flume::bounded(1);
    if requests.send(NextChunk { limit, reply }).is_err() {
        return Ok(over());
    }
    answer.recv().unwrap_or_else(|_| Ok(over()))
}
