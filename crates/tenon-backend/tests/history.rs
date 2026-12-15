//! Refs, log and commit details give the same answers through a `LocalBackend` and through
//! a `RemoteBackend` talking to `serve` over in-memory pipes.

#![allow(clippy::unwrap_used)] // Test helpers may panic; that is how tests fail.

mod common;
use std::path::Path;
use std::process::Command;

use tenon_backend::{Backend, LocalBackend};
use tenon_model::{CommitId, ErrorKind, FileChange, Head, LogQuery, RepoEvent};
use tenon_test_support::git_trimmed as git;
use tenon_watch::WatchConfig;

/// Commits with a distinct, increasing time so that the log order is unambiguous.
fn commit(dir: &Path, args: &[&str], time: u32) {
    let date = format!("@{time} +0000");
    let out = Command::new("git")
        .args(["-c", "user.name=Test", "-c", "user.email=test@example.com"])
        .args(["-c", "commit.gpgsign=false", "-c", "maintenance.auto=false"])
        .args(["-c", "gc.auto=0", "commit", "-q"])
        .args(args)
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

fn repo_with_history() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path();
    git(p, &["init", "-q"]);
    std::fs::write(p.join("a.txt"), "one\ntwo\nthree\n").unwrap();
    git(p, &["add", "."]);
    commit(p, &["-m", "first"], 1000);
    git(p, &["tag", "-a", "-m", "release", "v1"]);
    git(p, &["checkout", "-q", "-b", "feature"]);
    std::fs::write(p.join("b.txt"), "b\n").unwrap();
    git(p, &["add", "."]);
    commit(p, &["-m", "add b"], 2000);
    git(p, &["checkout", "-q", "master"]);
    std::fs::write(p.join("a.txt"), "one\n2\nthree\n").unwrap();
    commit(p, &["-a", "-m", "change a"], 3000);
    dir
}

fn scenario(backend: &dyn Backend) {
    let dir = repo_with_history();
    let events = backend.subscribe();
    let info = backend.open_repo(dir.path().to_str().unwrap()).unwrap();

    // A fresh repository has no commit-graph; the backend writes one and says so.
    assert!(info.writing_commit_graph);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    loop {
        let left = deadline.saturating_duration_since(std::time::Instant::now());
        match events.recv_timeout(left).expect("no CommitGraphDone event") {
            RepoEvent::CommitGraphDone { repo, written } if repo == info.id => {
                assert!(written);
                break;
            }
            _ => {}
        }
    }
    assert!(dir.path().join(".git/objects/info/commit-graph").exists());

    step("commit-graph written");
    let refs = backend.refs(info.id).unwrap();
    assert_eq!(refs.head, Head::Branch("master".into()));
    let names: Vec<_> = refs.branches.iter().map(|b| b.name.as_str()).collect();
    assert_eq!(names, ["feature", "master"]);
    assert_eq!(refs.tags.len(), 1);
    assert_eq!(refs.tags[0].name, "v1");
    assert_eq!(refs.tags[0].message.as_deref(), Some("release"));
    let head = git(dir.path(), &["rev-parse", "HEAD"]);
    assert_eq!(refs.head_commit, Some(CommitId(head.clone())));

    step("refs");
    let page = backend
        .log(
            info.id,
            LogQuery {
                limit: 2,
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(page.commits.len(), 2);
    assert!(page.has_more);
    assert_eq!(page.commits[0].id.0, head);
    let all = backend
        .log(
            info.id,
            LogQuery {
                limit: 100,
                ..Default::default()
            },
        )
        .unwrap();
    let summaries: Vec<_> = all.commits.iter().map(|c| c.summary.as_str()).collect();
    assert_eq!(summaries.len(), 3);
    assert!(summaries.contains(&"add b") && summaries.contains(&"first"));
    assert!(!all.has_more);

    step("log pages");
    // A log session hands over the same commits chunk by chunk, then says it is done.
    let session = backend.log_start(info.id, LogQuery::default()).unwrap();
    let first = backend.log_next(info.id, session, 2).unwrap();
    assert_eq!(first.commits.len(), 2);
    assert!(!first.done);
    let rest = backend.log_next(info.id, session, 100).unwrap();
    assert!(rest.done);
    assert_eq!(rest.walked, 3);
    let streamed: Vec<_> = first
        .commits
        .iter()
        .chain(&rest.commits)
        .map(|c| c.id.clone())
        .collect();
    let paged: Vec<_> = all.commits.iter().map(|c| c.id.clone()).collect();
    assert_eq!(streamed, paged);
    assert!(backend.log_next(info.id, session, 100).unwrap().done);
    assert_eq!(backend.log_count(info.id, LogQuery::default()).unwrap(), 3);
    // A stopped session is over.
    let stopped = backend.log_start(info.id, LogQuery::default()).unwrap();
    backend.log_stop(info.id, stopped).unwrap();
    let after = backend.log_next(info.id, stopped, 100).unwrap();
    assert!(after.done && after.commits.is_empty());

    step("log sessions");
    let by_path = backend
        .log(
            info.id,
            LogQuery {
                limit: 100,
                path: Some("b.txt".into()),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(by_path.commits.len(), 1);
    assert_eq!(by_path.commits[0].summary, "add b");

    step("path filter");
    // The new filters and the authors list cross the wire too.
    let diff_hit = backend
        .log(
            info.id,
            LogQuery {
                limit: 100,
                search: Some("two".into()),
                search_in: tenon_model::LogSearchIn::Diff,
                file_types: vec!["TXT".into()],
                authors: vec!["test@example.com".into()],
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(diff_hit.commits.len(), 2); // adds "two", then rewrites it
    step("diff search");
    let authors = backend.log_authors(info.id).unwrap();
    assert_eq!(authors.len(), 1);
    assert_eq!(
        (authors[0].email.as_str(), authors[0].commits),
        ("test@example.com", 3)
    );

    step("authors");
    let details = backend
        .commit_details(info.id, CommitId(head.clone()))
        .unwrap();
    assert_eq!(details.message, "change a");
    assert_eq!(details.parents.len(), 1);
    assert_eq!(details.files.len(), 1);
    assert_eq!(details.files[0].path, "a.txt");
    assert_eq!(details.files[0].change, FileChange::Modified);

    let err = backend
        .commit_details(
            info.id,
            CommitId("0123456789abcdef0123456789abcdef01234567".into()),
        )
        .unwrap_err();
    assert!(matches!(err.kind, ErrorKind::NotFound { .. }), "{err}");

    step("commit details");
    // The Start page's calls work by path, without opening.
    let path = dir.path().to_str().unwrap().to_owned();
    let overview = backend.overview(path.clone()).unwrap();
    assert!(overview.commits >= 2);
    assert_eq!(overview.tags[0].name, "v1");
    step("overview");
    let stats = backend.statistics(path, None, None).unwrap();
    assert_eq!(stats.authors[0].name, "Test");
    assert!(backend.overview("/no/such/repository".into()).is_err());
    step("statistics");
}

/// The last step a scenario finished.
static LAST_STEP: std::sync::Mutex<&str> = std::sync::Mutex::new("start");

/// Marks how far a scenario got; a run that hangs shows its last step.
fn step(name: &'static str) {
    eprintln!("[{:?}] done: {name}", std::time::SystemTime::now());
    *LAST_STEP.lock().unwrap() = name;
}

/// Ends the process with the last step if the test is still running after `limit`, so a
/// hang fails with its output instead of being killed by the test runner.
fn watchdog(limit: std::time::Duration) {
    std::thread::spawn(move || {
        std::thread::sleep(limit);
        eprintln!(
            "still running after {limit:?}; last step done: {}",
            LAST_STEP.lock().unwrap()
        );
        std::process::exit(101);
    });
}

#[test]
fn local_backend_history() {
    watchdog(std::time::Duration::from_secs(120));
    let backend = LocalBackend::new(WatchConfig::default());
    scenario(&backend);
    drop(backend);
    step("backend dropped");
}

#[test]
fn remote_backend_history_over_pipes() {
    let (remote, server) = common::remote_over_pipes();
    scenario(&remote);
    drop(remote);
    server.join().unwrap().unwrap();
}

/// Times a log session on a big repository: `TENON_BIG_REPO=/path cargo test --release -p
/// tenon-backend --test history big_repo_log_session -- --ignored --nocapture`.
#[test]
#[ignore = "needs a big repository in TENON_BIG_REPO"]
fn big_repo_log_session() {
    let Ok(path) = std::env::var("TENON_BIG_REPO") else {
        return;
    };
    let backend = LocalBackend::new(WatchConfig::default());
    let info = backend.open_repo(&path).unwrap();
    let start = std::time::Instant::now();
    let total = backend.log_count(info.id, LogQuery::default()).unwrap();
    println!("count {total} in {:?}", start.elapsed());
    let start = std::time::Instant::now();
    let session = backend.log_start(info.id, LogQuery::default()).unwrap();
    let mut loaded = 0;
    let mut first = true;
    loop {
        let chunk = backend
            .log_next(info.id, session, if first { 300 } else { 20_000 })
            .unwrap();
        loaded += chunk.commits.len();
        if first {
            println!(
                "first chunk of {} in {:?}",
                chunk.commits.len(),
                start.elapsed()
            );
            first = false;
        }
        if chunk.done {
            break;
        }
    }
    println!("{loaded} commits in {:?}", start.elapsed());
}
