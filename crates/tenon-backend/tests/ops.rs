//! Diffs and write operations through `LocalBackend` and through a `RemoteBackend` over
//! in-memory pipes.

#![allow(clippy::unwrap_used)] // Test helpers may panic; that is how tests fail.
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use tenon_backend::{Backend, LocalBackend, RemoteBackend, serve};
use tenon_model::{
    DiffContent, DiffOptions, DiffTarget, ErrorKind, OpId, Operation, PatchTarget, RepoEvent,
};
use tenon_watch::WatchConfig;

fn git(dir: &Path, args: &[&str]) {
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
}

fn git_stdout(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn repo_with_one_commit() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    git(dir.path(), &["init", "-q"]);
    std::fs::write(dir.path().join("a.txt"), "hello\n").unwrap();
    git(dir.path(), &["add", "."]);
    git(dir.path(), &["commit", "-q", "-m", "init"]);
    dir
}

fn scenario(backend: &dyn Backend) {
    let dir = repo_with_one_commit();
    let events = backend.subscribe();
    let info = backend.open_repo(dir.path().to_str().unwrap()).unwrap();
    let repo = info.id;

    // Diff, then stage that very patch's content through ApplyPatch.
    std::fs::write(dir.path().join("a.txt"), "hello\nworld\n").unwrap();
    let diff = backend
        .diff(
            repo,
            DiffTarget::Unstaged {
                path: "a.txt".into(),
            },
            DiffOptions::default(),
        )
        .unwrap();
    let DiffContent::Text { patch } = diff.content else {
        panic!("expected text")
    };
    assert!(patch.contains("+world"), "{patch}");
    backend
        .run(
            repo,
            OpId(1),
            Operation::ApplyPatch {
                patch,
                target: PatchTarget::Index,
                reverse: false,
            },
        )
        .unwrap();
    assert_eq!(
        git_stdout(dir.path(), &["diff", "--cached", "--numstat"]).trim(),
        "1\t0\ta.txt"
    );

    backend
        .run(
            repo,
            OpId(2),
            Operation::Commit {
                message: "add world".into(),
                amend: false,
            },
        )
        .unwrap();
    assert_eq!(
        git_stdout(dir.path(), &["log", "-1", "--format=%s"]).trim(),
        "add world"
    );

    // A failing operation keeps its structured error across the wire.
    let err = backend
        .run(
            repo,
            OpId(3),
            Operation::Checkout {
                target: "no-such-thing".into(),
            },
        )
        .unwrap_err();
    assert!(
        matches!(err.kind, ErrorKind::GitFailed { ref command, .. } if command == "switch"),
        "{err}"
    );

    // A fetch from a local remote reports progress.
    let remote = tempfile::tempdir().unwrap();
    git(remote.path(), &["init", "-q", "--bare"]);
    git(
        dir.path(),
        &["remote", "add", "origin", remote.path().to_str().unwrap()],
    );
    git(dir.path(), &["push", "-q", "-u", "origin", "master"]);
    let other = tempfile::tempdir().unwrap();
    git(
        other.path(),
        &["clone", "-q", remote.path().to_str().unwrap(), "."],
    );
    for i in 0..30 {
        std::fs::write(other.path().join(format!("f{i}")), "x\n").unwrap();
    }
    git(other.path(), &["add", "."]);
    git(other.path(), &["commit", "-q", "-m", "many"]);
    git(other.path(), &["push", "-q"]);

    backend
        .run(
            repo,
            OpId(4),
            Operation::Fetch {
                remote: None,
                prune: false,
            },
        )
        .unwrap();
    let mut progress = Vec::new();
    while let Ok(event) = events.recv_timeout(Duration::from_millis(300)) {
        if let RepoEvent::Progress(p) = event {
            assert_eq!((p.repo, p.op), (repo, OpId(4)));
            progress.push(p.phase);
        }
    }
    assert!(
        !progress.is_empty(),
        "no progress event arrived for the fetch"
    );
}

/// Reading and writing the repository's own git config.
fn config(backend: &dyn Backend) {
    let dir = repo_with_one_commit();
    let repo = backend.open_repo(dir.path().to_str().unwrap()).unwrap().id;
    let keys = vec!["user.name".to_owned(), "tenon.test".to_owned()];
    let before = backend.config(repo, keys.clone()).unwrap();
    assert_eq!(before[1].effective, None);
    assert_eq!(before[1].local, None);

    let set = |key: &str, value: Option<&str>| {
        backend
            .run(
                repo,
                OpId(20),
                Operation::SetConfig {
                    key: key.into(),
                    value: value.map(str::to_owned),
                },
            )
            .unwrap();
    };
    set("user.name", Some("Local Name"));
    set("tenon.test", Some("a value with spaces"));
    let after = backend.config(repo, keys.clone()).unwrap();
    assert_eq!(after[0].local.as_deref(), Some("Local Name"));
    assert_eq!(after[0].effective.as_deref(), Some("Local Name"));
    assert_eq!(after[1].local.as_deref(), Some("a value with spaces"));

    // A custom command sees the value and returns git's output.
    let output = backend
        .run_git(
            repo,
            OpId(21),
            vec!["config".into(), "--get".into(), "tenon.test".into()],
        )
        .unwrap();
    assert_eq!(output, "a value with spaces\n");
    let err = backend
        .run_git(repo, OpId(22), vec!["no-such-command".into()])
        .unwrap_err();
    assert!(
        matches!(err.kind, tenon_model::ErrorKind::GitFailed { .. }),
        "{err:?}"
    );

    set("tenon.test", None);
    set("tenon.test", None); // Unsetting twice is fine.
    assert_eq!(backend.config(repo, keys).unwrap()[1].local, None);
    backend.close_repo(repo).unwrap();
}

/// Clone and init, which run outside any open repository.
fn clone_and_init(backend: &dyn Backend) {
    let source = repo_with_one_commit();
    let target = tempfile::tempdir().unwrap();
    let dest = target.path().join("nested").join("copy");
    backend
        .clone_repo(
            OpId(10),
            source.path().to_str().unwrap().to_owned(),
            dest.to_str().unwrap().to_owned(),
            false,
        )
        .unwrap();
    assert_eq!(
        std::fs::read_to_string(dest.join("a.txt")).unwrap(),
        "hello\n"
    );
    let info = backend.open_repo(dest.to_str().unwrap()).unwrap();
    backend.close_repo(info.id).unwrap();

    // Cloning into a non-empty directory fails with git's message.
    let err = backend
        .clone_repo(
            OpId(11),
            source.path().to_str().unwrap().to_owned(),
            dest.to_str().unwrap().to_owned(),
            false,
        )
        .unwrap_err();
    assert!(matches!(err.kind, ErrorKind::GitFailed { .. }), "{err:?}");

    let fresh = target.path().join("fresh");
    backend
        .init_repo(fresh.to_str().unwrap().to_owned())
        .unwrap();
    let info = backend.open_repo(fresh.to_str().unwrap()).unwrap();
    backend.close_repo(info.id).unwrap();
}

#[test]
fn ops_through_local_backend() {
    scenario(&LocalBackend::new(WatchConfig::default()));
    clone_and_init(&LocalBackend::new(WatchConfig::default()));
    config(&LocalBackend::new(WatchConfig::default()));
}

#[test]
fn ops_through_remote_backend() {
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
    clone_and_init(&remote);
    config(&remote);
    drop(remote);
    server.join().unwrap().unwrap();
}
