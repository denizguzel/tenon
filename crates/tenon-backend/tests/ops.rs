//! Diffs and write operations through `LocalBackend` and through a `RemoteBackend` over
//! in-memory pipes.

#![allow(clippy::unwrap_used)] // Test helpers may panic; that is how tests fail.

mod common;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use tenon_backend::{Backend, LocalBackend};
use tenon_model::{
    CheckpointAction, DiffContent, DiffOptions, DiffTarget, ErrorKind, LineCounts, OpId, Operation,
    PatchTarget, RepoEvent,
};
use tenon_test_support::git;
use tenon_watch::WatchConfig;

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
            None,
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
            progress.push(p.step);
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

/// Adding, locking, moving, removing and pruning a linked worktree; the refs snapshot
/// lists it and the backend reports the change even though the watcher ignores
/// `.git/worktrees`.
fn worktrees(backend: &dyn Backend) {
    let dir = repo_with_one_commit();
    let events = backend.subscribe();
    let repo = backend.open_repo(dir.path().to_str().unwrap()).unwrap().id;
    let alone = backend.refs(repo).unwrap().worktrees;
    assert!(
        alone.len() == 1 && alone[0].is_main && alone[0].is_current,
        "{alone:?}"
    );

    let parent = tempfile::tempdir().unwrap();
    let linked = parent.path().join("feature tree");
    let linked_path = linked.to_str().unwrap().to_owned();
    backend
        .run(
            repo,
            OpId(30),
            Operation::AddWorktree {
                path: linked_path.clone(),
                branch: "feature".into(),
                create: true,
            },
        )
        .unwrap();
    assert!(linked.join("a.txt").exists());
    let refs = backend.refs(repo).unwrap();
    assert_eq!(refs.worktrees.len(), 2, "{:?}", refs.worktrees);
    let main = &refs.worktrees[0];
    assert!(main.is_main && main.is_current);
    assert_eq!(main.branch.as_deref(), Some("master"));
    let feature = &refs.worktrees[1];
    assert!(!feature.is_main && !feature.is_current && !feature.locked);
    assert_eq!(feature.branch.as_deref(), Some("feature"));
    assert_eq!(
        std::fs::canonicalize(&feature.path).unwrap(),
        std::fs::canonicalize(&linked).unwrap()
    );
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    loop {
        let remaining = deadline.saturating_duration_since(std::time::Instant::now());
        match events.recv_timeout(remaining) {
            Ok(RepoEvent::RefsChanged { refs, .. }) if refs.worktrees.len() == 2 => break,
            Ok(_) => {}
            Err(err) => panic!("no RefsChanged with the new worktree: {err}"),
        }
    }

    // Opened from the linked worktree, the same list marks that one as current.
    let other = backend.open_repo(&linked_path).unwrap().id;
    let seen = backend.refs(other).unwrap().worktrees;
    assert!(seen[1].is_current && !seen[0].is_current, "{seen:?}");
    backend.close_repo(other).unwrap();

    // The overview: both worktrees, with what changed in each.
    // Lines are counted in tracked files only.
    std::fs::write(linked.join("agent.txt"), "work in progress\n").unwrap();
    std::fs::write(linked.join("a.txt"), "changed\nmore\n").unwrap();
    let statuses = backend.worktrees(repo).unwrap();
    assert_eq!(statuses.len(), 2, "{statuses:?}");
    assert_eq!(statuses[0].uncommitted, Some(0));
    assert_eq!(statuses[0].lines, Some(LineCounts::default()));
    assert_eq!(statuses[1].uncommitted, Some(2));
    assert_eq!(
        statuses[1].lines,
        Some(LineCounts {
            added: 2,
            removed: 1
        })
    );
    assert_eq!(statuses[1].info.branch.as_deref(), Some("feature"));
    let last = statuses[1].last_commit.as_ref().expect("a commit");
    assert_eq!(last.summary, "init");
    std::fs::remove_file(linked.join("agent.txt")).unwrap();
    std::fs::write(linked.join("a.txt"), "hello\n").unwrap();

    // A locked worktree stays where it is until it is unlocked.
    let lock = Operation::LockWorktree {
        path: linked_path.clone(),
    };
    backend.run(repo, OpId(32), lock).unwrap();
    assert!(backend.refs(repo).unwrap().worktrees[1].locked);
    let moved = parent.path().join("moved tree");
    let moved_path = moved.to_str().unwrap().to_owned();
    let move_it = Operation::MoveWorktree {
        path: linked_path.clone(),
        new_path: moved_path.clone(),
    };
    assert!(backend.run(repo, OpId(33), move_it.clone()).is_err());
    assert!(linked.exists());
    let unlock = Operation::UnlockWorktree {
        path: linked_path.clone(),
    };
    backend.run(repo, OpId(34), unlock).unwrap();
    backend.run(repo, OpId(35), move_it).unwrap();
    assert!(!linked.exists() && moved.join("a.txt").exists());
    let refs = backend.refs(repo).unwrap();
    let feature = &refs.worktrees[1];
    assert!(!feature.locked && !feature.missing, "{feature:?}");
    assert_eq!(
        std::fs::canonicalize(&feature.path).unwrap(),
        std::fs::canonicalize(&moved).unwrap()
    );

    backend
        .run(
            repo,
            OpId(31),
            Operation::RemoveWorktree {
                path: moved_path,
                force: false,
            },
        )
        .unwrap();
    assert!(!moved.exists());
    assert_eq!(backend.refs(repo).unwrap().worktrees.len(), 1);

    // A worktree whose folder was deleted by hand is listed as missing until it is pruned.
    let gone = parent.path().join("gone");
    backend
        .run(
            repo,
            OpId(36),
            Operation::AddWorktree {
                path: gone.to_str().unwrap().to_owned(),
                branch: "short-lived".into(),
                create: true,
            },
        )
        .unwrap();
    std::fs::remove_dir_all(&gone).unwrap();
    let refs = backend.refs(repo).unwrap();
    assert_eq!(refs.worktrees.len(), 2, "{:?}", refs.worktrees);
    assert!(refs.worktrees[1].missing && !refs.worktrees[0].missing);
    backend
        .run(repo, OpId(37), Operation::PruneWorktrees)
        .unwrap();
    assert_eq!(backend.refs(repo).unwrap().worktrees.len(), 1);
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
    // `trim_end`: Git for Windows may check out with CRLF.
    assert_eq!(
        std::fs::read_to_string(dest.join("a.txt"))
            .unwrap()
            .trim_end(),
        "hello"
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

/// git-flow through the backend: set up, read back through `config`, start a feature.
fn flow(backend: &dyn Backend) {
    use tenon_model::{FlowConfig, FlowKind};
    let dir = repo_with_one_commit();
    let repo = backend.open_repo(dir.path().to_str().unwrap()).unwrap().id;
    let keys: Vec<String> = FlowConfig::KEYS.iter().map(|k| (*k).to_owned()).collect();
    let values = backend.config(repo, keys.clone()).unwrap();
    assert_eq!(FlowConfig::from_values(&values), None);
    let config = FlowConfig::defaults("master");
    backend
        .run(
            repo,
            OpId(40),
            Operation::FlowInit {
                config: config.clone(),
            },
        )
        .unwrap();
    let values = backend.config(repo, keys).unwrap();
    assert_eq!(FlowConfig::from_values(&values), Some(config));
    backend
        .run(
            repo,
            OpId(41),
            Operation::FlowStart {
                kind: FlowKind::Feature,
                name: "x".into(),
            },
        )
        .unwrap();
    assert_eq!(
        git_stdout(dir.path(), &["branch", "--show-current"]).trim_end(),
        "feature/x"
    );
    backend.close_repo(repo).unwrap();
}

fn fast_forward(backend: &dyn Backend) {
    let dir = repo_with_one_commit();
    let remote = tempfile::tempdir().unwrap();
    git(remote.path(), &["init", "-q", "--bare"]);
    let path = dir.path();
    git(
        path,
        &["remote", "add", "origin", remote.path().to_str().unwrap()],
    );
    git(path, &["push", "-q", "-u", "origin", "master"]);
    git(path, &["branch", "--track", "topic", "origin/master"]);
    std::fs::write(path.join("b.txt"), "b\n").unwrap();
    git(path, &["add", "."]);
    git(path, &["commit", "-q", "-m", "second"]);
    git(path, &["push", "-q", "origin", "master"]);
    let repo = backend.open_repo(path.to_str().unwrap()).unwrap().id;
    let operation = Operation::FastForward {
        branch: "topic".into(),
        upstream: "origin/master".into(),
    };
    backend.run(repo, OpId(50), operation).unwrap();
    assert_eq!(
        git_stdout(path, &["rev-parse", "topic"]),
        git_stdout(path, &["rev-parse", "master"])
    );
    backend.close_repo(repo).unwrap();
}

#[test]
fn ops_through_local_backend() {
    scenario(&LocalBackend::new(WatchConfig::default()));
    clone_and_init(&LocalBackend::new(WatchConfig::default()));
    config(&LocalBackend::new(WatchConfig::default()));
    worktrees(&LocalBackend::new(WatchConfig::default()));
    flow(&LocalBackend::new(WatchConfig::default()));
    fast_forward(&LocalBackend::new(WatchConfig::default()));
}

#[test]
fn ops_through_remote_backend() {
    let (remote, server) = common::remote_over_pipes();
    scenario(&remote);
    clone_and_init(&remote);
    config(&remote);
    worktrees(&remote);
    flow(&remote);
    fast_forward(&remote);
    drop(remote);
    server.join().unwrap().unwrap();
}

/// A checkpoint keeps the worktree's files, untracked ones included, without touching
/// the index, and a later snapshot differs from it by what changed since.
fn checkpoints(backend: &dyn Backend) {
    let dir = repo_with_one_commit();
    let dir = dir.path();
    let repo = backend.open_repo(dir.to_str().unwrap()).unwrap().id;
    let get = || backend.checkpoint(repo, CheckpointAction::Get).unwrap();
    assert_eq!(get(), None);
    let count = || backend.checkpoint_changes(repo).unwrap();
    assert_eq!(count(), None);

    std::fs::write(dir.join("a.txt"), "edited\n").unwrap();
    std::fs::write(dir.join("new.txt"), "new\n").unwrap();
    let saved = backend
        .checkpoint(repo, CheckpointAction::Set)
        .unwrap()
        .expect("a checkpoint");
    assert_eq!(get(), Some(saved.clone()));
    // Nothing was staged, the new file is still untracked and no index file is left.
    assert_eq!(git_stdout(dir, &["diff", "--cached", "--name-only"]), "");
    assert!(git_stdout(dir, &["status", "--porcelain"]).contains("?? new.txt"));
    let files = git_stdout(dir, &["ls-tree", "-r", "--name-only", &saved.commit.0]);
    assert!(files.contains("new.txt"), "{files}");
    let left: Vec<_> = std::fs::read_dir(dir.join(".git"))
        .unwrap()
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter(|name| name.starts_with("tenon-snapshot"))
        .collect();
    assert!(left.is_empty(), "{left:?}");

    // Nothing changed since: the same files.
    let same = backend.snapshot(repo).unwrap();
    let changed = |to: &str| git_stdout(dir, &["diff", "--name-only", &saved.commit.0, to]);
    assert_eq!(changed(&same.0), "");
    let objects = || git_stdout(dir, &["count-objects"]);
    let objects_before = objects();
    assert_eq!(count(), Some(0));
    assert_eq!(objects(), objects_before);

    std::fs::write(dir.join("new.txt"), "new\nmore\n").unwrap();
    std::fs::write(dir.join("later.txt"), "later\n").unwrap();
    let now = backend.snapshot(repo).unwrap();
    assert_eq!(
        changed(&now.0).lines().collect::<Vec<_>>(),
        ["later.txt", "new.txt"]
    );
    // Counting writes its snapshot elsewhere: no new loose objects, no files left.
    let objects_before = objects();
    std::fs::write(dir.join("a.txt"), "edited again\n").unwrap();
    std::fs::remove_file(dir.join("later.txt")).unwrap();
    assert_eq!(count(), Some(2), "a.txt and new.txt");
    assert_eq!(objects(), objects_before);
    let left: Vec<_> = std::fs::read_dir(dir.join(".git"))
        .unwrap()
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter(|name| name.starts_with("tenon-snapshot"))
        .collect();
    assert!(left.is_empty(), "{left:?}");

    assert_eq!(
        backend.checkpoint(repo, CheckpointAction::Clear).unwrap(),
        None
    );
    assert_eq!(get(), None);
}

#[test]
fn local_checkpoints() {
    checkpoints(&LocalBackend::new(WatchConfig::default()));
}

#[test]
fn remote_checkpoints() {
    let (remote, _server) = common::remote_over_pipes();
    checkpoints(&remote);
}
