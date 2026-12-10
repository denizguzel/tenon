//! Refs, log and commit details give the same answers through a `LocalBackend` and through
//! a `RemoteBackend` talking to `serve` over in-memory pipes.

#![allow(clippy::unwrap_used)] // Test helpers may panic; that is how tests fail.
use std::path::Path;
use std::process::Command;

use tenon_backend::{Backend, LocalBackend, RemoteBackend, serve};
use tenon_model::{CommitId, ErrorKind, FileChange, Head, LogQuery};
use tenon_watch::WatchConfig;

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(["-c", "user.name=Test", "-c", "user.email=test@example.com"])
        .args([
            "-c",
            "init.defaultBranch=master",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .current_dir(dir)
        .output()
        .expect("git must be installed to run these tests");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap().trim().to_string()
}

/// Commits with a distinct, increasing time so that the log order is unambiguous.
fn commit(dir: &Path, args: &[&str], time: u32) {
    let date = format!("@{time} +0000");
    let out = Command::new("git")
        .args(["-c", "user.name=Test", "-c", "user.email=test@example.com"])
        .args(["-c", "commit.gpgsign=false", "commit", "-q"])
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
    let info = backend.open_repo(dir.path().to_str().unwrap()).unwrap();

    let refs = backend.refs(info.id).unwrap();
    assert_eq!(refs.head, Head::Branch("master".into()));
    let names: Vec<_> = refs.branches.iter().map(|b| b.name.as_str()).collect();
    assert_eq!(names, ["feature", "master"]);
    assert_eq!(refs.tags.len(), 1);
    assert_eq!(refs.tags[0].name, "v1");
    assert_eq!(refs.tags[0].message.as_deref(), Some("release"));
    let head = git(dir.path(), &["rev-parse", "HEAD"]);
    assert_eq!(refs.head_commit, Some(CommitId(head.clone())));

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

    // The Repository Manager's calls work by path, without opening.
    let path = dir.path().to_str().unwrap().to_owned();
    let overview = backend.overview(path.clone()).unwrap();
    assert!(overview.commits >= 2);
    assert_eq!(overview.tags[0].name, "v1");
    let stats = backend.statistics(path, None, None).unwrap();
    assert_eq!(stats.authors[0].name, "Test");
    assert!(backend.overview("/no/such/repository".into()).is_err());
}

#[test]
fn local_backend_history() {
    scenario(&LocalBackend::new(WatchConfig::default()));
}

#[test]
fn remote_backend_history_over_pipes() {
    let (client_rx, server_tx) = std::io::pipe().unwrap();
    let (server_rx, client_tx) = std::io::pipe().unwrap();
    let server = std::thread::spawn(move || {
        serve(
            &LocalBackend::new(WatchConfig::default()),
            server_rx,
            server_tx,
        )
    });
    let remote = RemoteBackend::connect(client_rx, client_tx).unwrap();
    scenario(&remote);
    drop(remote);
    server.join().unwrap().unwrap();
}
