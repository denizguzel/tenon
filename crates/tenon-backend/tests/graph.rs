//! History's graph sessions give today's log, find commits, follow the refs and survive in
//! the cache folder, through a `LocalBackend` and through a `RemoteBackend` talking to
//! `serve` over in-memory pipes.

#![allow(clippy::unwrap_used)] // Test helpers may panic; that is how tests fail.

mod common;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

use tenon_backend::{Backend, LocalBackend, graph_handles};
use tenon_model::{
    CommitId, GraphChange, GraphOpened, GraphSessionId, LogQuery, RepoEvent, RepoId,
};
use tenon_test_support::git_trimmed as git;
use tenon_watch::WatchConfig;

fn commit_at(dir: &Path, message: &str, time: u32) {
    std::fs::write(dir.join("file.txt"), format!("{message}\n")).unwrap();
    git(dir, &["add", "."]);
    let date = format!("@{time} +0000");
    let out = Command::new("git")
        .args(["-c", "user.name=Test", "-c", "user.email=test@example.com"])
        .args(["-c", "commit.gpgsign=false", "commit", "-q", "-m", message])
        .env("GIT_COMMITTER_DATE", &date)
        .env("GIT_AUTHOR_DATE", &date)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn merge_at(dir: &Path, branch: &str, time: u32) {
    let date = format!("@{time} +0000");
    let out = Command::new("git")
        .args(["-c", "user.name=Test", "-c", "user.email=test@example.com"])
        .args(["-c", "commit.gpgsign=false", "merge", "-q", "--no-ff"])
        .args(["-s", "ours", "-m", &format!("merge {branch}"), branch])
        .env("GIT_COMMITTER_DATE", &date)
        .env("GIT_AUTHOR_DATE", &date)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// Two branches merged back and forth, a tag and a branch left open: 20 commits.
fn repo_with_merges() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path();
    git(p, &["init", "-q", "-b", "master"]);
    let mut time = 1_000;
    let mut next = || {
        time += 10;
        time
    };
    for round in 0..4 {
        commit_at(p, &format!("main {round}"), next());
        git(p, &["checkout", "-q", "-b", &format!("topic{round}")]);
        commit_at(p, &format!("topic {round} a"), next());
        commit_at(p, &format!("topic {round} b"), next());
        git(p, &["checkout", "-q", "master"]);
        commit_at(p, &format!("main {round} again"), next());
        if round < 3 {
            merge_at(p, &format!("topic{round}"), next());
        }
    }
    git(p, &["tag", "v1", "master~2"]);
    commit_at(p, "last", next());
    dir
}

/// Waits for the next `GraphChanged` of `session` (events of other sessions are skipped).
fn next_change(events: &flume::Receiver<RepoEvent>, session: GraphSessionId) -> GraphChange {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        match events.recv_timeout(left).expect("no GraphChanged event") {
            RepoEvent::GraphChanged(change) if change.session == session => return change,
            RepoEvent::GraphFailed(failure) if failure.session == session => {
                panic!("the graph failed: {}", failure.error)
            }
            _ => {}
        }
    }
}

/// Opens the graph and waits until it is complete.
fn open_complete(
    backend: &dyn Backend,
    events: &flume::Receiver<RepoEvent>,
    repo: RepoId,
    first_rows: u32,
) -> (GraphOpened, u64) {
    let opened = backend
        .graph_open(repo, LogQuery::default(), first_rows, 32)
        .unwrap();
    let version = match opened.shape {
        Some(_) => opened.version,
        None => next_change(events, opened.session).version,
    };
    (opened, version)
}

fn scenario(backend: &dyn Backend) {
    let dir = repo_with_merges();
    let p = dir.path();
    let events = backend.subscribe();
    let info = backend.open_repo(p.to_str().unwrap()).unwrap();
    let repo = info.id;

    // Opened before the commit-graph file exists: built from the objects.
    let (opened, version) = open_complete(backend, &events, repo, 5);
    let session = opened.session;
    assert_eq!(opened.rows.len(), 5);

    // Today's log, every commit, in the same order with the same parents and subjects.
    let log = backend
        .log(
            repo,
            LogQuery {
                limit: 1000,
                ..LogQuery::default()
            },
        )
        .unwrap()
        .commits;
    assert_eq!(log.len(), 20);
    let rows = backend.graph_rows(repo, session, 0..1000).unwrap();
    // The commit-graph write may have rebuilt it meanwhile.
    assert!(rows.version >= version);
    assert_eq!(rows.shape.unwrap().len, 20);
    assert!(rows.shape.unwrap().max_lanes >= 2);
    let commits: Vec<_> = rows.rows.iter().map(|row| row.commit.clone()).collect();
    assert_eq!(commits, log);
    assert_eq!(opened.rows, rows.rows[..5]);
    assert!(rows.rows.iter().any(|row| row.cell.is_merge));
    // A window in the middle is the same rows.
    let middle = backend.graph_rows(repo, session, 7..12).unwrap();
    assert_eq!(middle.start, 7);
    assert_eq!(middle.rows, rows.rows[7..12]);

    // Finding commits.
    for (row, commit) in log.iter().enumerate() {
        let found = backend
            .graph_find(repo, session, commit.id.clone())
            .unwrap();
        assert_eq!(found.row, Some(row as u64));
    }
    let missing = CommitId("0123456789abcdef0123456789abcdef01234567".into());
    assert_eq!(
        backend.graph_find(repo, session, missing).unwrap().row,
        None
    );

    // The commit-graph file written in the background rebuilds the graph: same rows.
    let deadline = Instant::now() + Duration::from_secs(20);
    while !p.join(".git/objects/info/commit-graph").exists() {
        assert!(Instant::now() < deadline, "no commit-graph written");
        std::thread::sleep(Duration::from_millis(20));
    }

    // A new commit on top: the graph follows the refs and says so.
    let before = backend.graph_rows(repo, session, 0..1000).unwrap();
    commit_at(p, "newest", 9_000);
    let change = loop {
        let change = next_change(&events, session);
        if change.shape.len == 21 {
            break change;
        }
    };
    assert!(change.version > before.version);
    assert_eq!(change.first_changed, 0);
    let after = backend.graph_rows(repo, session, 0..1000).unwrap();
    assert_eq!(after.version, change.version);
    assert_eq!(after.rows[0].commit.summary, "newest");
    let head = git(p, &["rev-parse", "HEAD"]);
    assert_eq!(after.rows[0].commit.id.0, head);
    let log = backend
        .log(
            repo,
            LogQuery {
                limit: 1000,
                ..LogQuery::default()
            },
        )
        .unwrap()
        .commits;
    let commits: Vec<_> = after.rows.iter().map(|row| row.commit.clone()).collect();
    assert_eq!(commits, log);

    // A branch deleted: its own commits go, from the row of its first one.
    git(p, &["branch", "-D", "topic3"]);
    let change = loop {
        let change = next_change(&events, session);
        if change.shape.len == 19 {
            break change;
        }
    };
    assert!(change.first_changed > 0, "the newest commits stay");

    // Filtered queries are not the graph's.
    let filtered = LogQuery {
        search: Some("main".into()),
        ..LogQuery::default()
    };
    assert!(!graph_handles(&filtered));
    assert!(graph_handles(&LogQuery::default()));
    assert!(backend.graph_open(repo, filtered, 5, 32).is_err());

    // A closed session is gone.
    backend.graph_close(repo, session).unwrap();
    assert!(backend.graph_rows(repo, session, 0..10).is_err());
    backend.graph_close(repo, session).unwrap();
    backend.close_repo(repo).unwrap();
}

#[test]
fn local_backend_graph() {
    scenario(&LocalBackend::new(WatchConfig::default()));
}

#[test]
fn remote_backend_graph_over_pipes() {
    let (remote, server) = common::remote_over_pipes();
    scenario(&remote);
    drop(remote);
    server.join().unwrap().unwrap();
}

#[test]
fn graphs_are_saved_in_the_cache_folder_and_read_back() {
    let dir = repo_with_merges();
    let p = dir.path();
    git(p, &["commit-graph", "write", "--reachable"]);
    let cache = tempfile::tempdir().unwrap();
    let backend = LocalBackend::new(WatchConfig::default());
    backend.set_graph_cache(Some(cache.path().join("graph")));
    let events = backend.subscribe();
    let repo = backend.open_repo(p.to_str().unwrap()).unwrap().id;

    let (opened, _) = open_complete(&backend, &events, repo, 8);
    let rows = backend.graph_rows(repo, opened.session, 0..100).unwrap();
    // Closing saves the graph next to nothing in the repository.
    backend.graph_close(repo, opened.session).unwrap();
    let deadline = Instant::now() + Duration::from_secs(20);
    let saved = loop {
        let files: Vec<_> = std::fs::read_dir(cache.path().join("graph"))
            .map(|dir| dir.flatten().map(|entry| entry.path()).collect())
            .unwrap_or_default();
        if files
            .iter()
            .any(|f| f.extension().is_some_and(|e| e == "bin"))
            && files
                .iter()
                .any(|f| f.extension().is_some_and(|e| e == "head"))
        {
            break files;
        }
        assert!(Instant::now() < deadline, "the graph was not saved");
        std::thread::sleep(Duration::from_millis(20));
    };
    assert_eq!(saved.len(), 2, "{saved:?}");
    let status = git(p, &["status", "--porcelain", "--ignored"]);
    assert!(status.is_empty(), "{status}");

    // Opened again: the first rows come from the saved copy, the rest from the file.
    let again = backend
        .graph_open(repo, LogQuery::default(), 8, 32)
        .unwrap();
    assert_eq!(again.rows, rows.rows[..8]);
    let all = backend.graph_rows(repo, again.session, 0..100).unwrap();
    assert_eq!(all.rows, rows.rows);

    // A commit made while it was closed shows on the next open.
    backend.graph_close(repo, again.session).unwrap();
    commit_at(p, "while closed", 9_000);
    let third = backend
        .graph_open(repo, LogQuery::default(), 8, 32)
        .unwrap();
    assert_eq!(third.rows[0].commit.summary, "while closed");
    let all = backend.graph_rows(repo, third.session, 0..100).unwrap();
    assert_eq!(all.rows.len(), rows.rows.len() + 1);
}
