#![allow(clippy::unwrap_used)] // Test helpers may panic; that is how tests fail.

use std::path::Path;
use std::time::{Duration, Instant};

use tenon_git::{CancelToken, GitRepo};
use tenon_model::{
    BisectRunStop, CommitId, ErrorKind, GitFailure, MergeMode, Operation as Op, PushBranch,
    ResetMode, Result,
};
use tenon_test_support::*;

fn run(dir: &Path, op: Op) -> Result<()> {
    GitRepo::discover(dir)
        .unwrap()
        .run(&op, &CancelToken::default(), &mut |_| {})
}

fn ok(dir: &Path, op: Op) {
    run(dir, op).unwrap();
}

fn paths(list: &[&str]) -> Vec<String> {
    list.iter().map(|p| (*p).to_owned()).collect()
}

fn status(dir: &Path) -> String {
    git_out(dir, &["status", "--porcelain"])
}

fn repo_with_commit() -> tempfile::TempDir {
    let repo = init();
    write(repo.path(), "a.txt", "one\n");
    commit_all(repo.path(), "init");
    repo
}

/// A bare remote with the repo's history pushed to it as `origin`.
fn with_remote(repo: &Path) -> tempfile::TempDir {
    let remote = tempfile::tempdir().unwrap();
    git(remote.path(), &["init", "-q", "--bare"]);
    git(
        repo,
        &["remote", "add", "origin", remote.path().to_str().unwrap()],
    );
    git(repo, &["push", "-q", "-u", "origin", "master"]);
    remote
}

#[test]
fn stage_unstage_discard() {
    let repo = repo_with_commit();
    let dir = repo.path();

    // Unstage on an unborn branch uses `rm --cached`.
    let fresh = init();
    write(fresh.path(), "x.txt", "x\n");
    ok(
        fresh.path(),
        Op::Stage {
            paths: paths(&["x.txt"]),
        },
    );
    assert_eq!(status(fresh.path()), "A  x.txt\n");
    ok(
        fresh.path(),
        Op::Unstage {
            paths: paths(&["x.txt"]),
        },
    );
    assert_eq!(status(fresh.path()), "?? x.txt\n");

    write(dir, "a.txt", "changed\n");
    write(dir, "new.txt", "new\n");
    std::fs::remove_file(dir.join("a.txt")).unwrap();
    ok(
        dir,
        Op::Stage {
            paths: paths(&["a.txt", "new.txt"]),
        },
    );
    assert_eq!(status(dir), "D  a.txt\nA  new.txt\n");
    ok(
        dir,
        Op::Unstage {
            paths: paths(&["a.txt", "new.txt"]),
        },
    );
    assert_eq!(status(dir), " D a.txt\n?? new.txt\n");

    write(dir, "sub/untracked.txt", "u\n");
    ok(
        dir,
        Op::Discard {
            paths: paths(&["a.txt", "new.txt", "sub"]),
        },
    );
    assert_eq!(status(dir), "");
    assert_eq!(read(dir, "a.txt"), "one\n");
    assert!(!dir.join("new.txt").exists());
    assert!(!dir.join("sub").exists());
}

#[test]
fn commit_and_amend() {
    let repo = repo_with_commit();
    let dir = repo.path();
    write(dir, "b.txt", "b\n");
    ok(
        dir,
        Op::Stage {
            paths: paths(&["b.txt"]),
        },
    );
    ok(
        dir,
        Op::Commit {
            message: "add b\n\nbody line".into(),
            amend: false,
        },
    );
    assert_eq!(
        git_out(dir, &["log", "-1", "--format=%B"]).trim(),
        "add b\n\nbody line"
    );

    write(dir, "c.txt", "c\n");
    ok(
        dir,
        Op::Stage {
            paths: paths(&["c.txt"]),
        },
    );
    ok(
        dir,
        Op::Commit {
            message: String::new(),
            amend: true,
        },
    );
    assert_eq!(git_out(dir, &["log", "-1", "--format=%s"]).trim(), "add b");
    assert_eq!(git_out(dir, &["rev-list", "--count", "HEAD"]).trim(), "2");
    ok(
        dir,
        Op::Commit {
            message: "renamed".into(),
            amend: true,
        },
    );
    assert_eq!(
        git_out(dir, &["log", "-1", "--format=%s"]).trim(),
        "renamed"
    );

    // Nothing to commit is a structured failure carrying git's text.
    let err = run(
        dir,
        Op::Commit {
            message: "x".into(),
            amend: false,
        },
    )
    .unwrap_err();
    match err.kind {
        ErrorKind::GitFailed {
            command,
            message,
            reason,
        } => {
            assert_eq!(command, "commit");
            assert!(message.contains("nothing to commit"), "{message}");
            assert_eq!(reason, GitFailure::NothingToCommit);
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn branch_and_tag_operations() {
    let repo = repo_with_commit();
    let dir = repo.path();
    ok(
        dir,
        Op::CreateBranch {
            name: "feature".into(),
            start: None,
            checkout: false,
        },
    );
    ok(
        dir,
        Op::RenameBranch {
            from: "feature".into(),
            to: "topic".into(),
        },
    );
    ok(
        dir,
        Op::Checkout {
            target: "topic".into(),
        },
    );
    assert_eq!(git_out(dir, &["branch", "--show-current"]).trim(), "topic");
    ok(
        dir,
        Op::CreateBranch {
            name: "other".into(),
            start: Some("master".into()),
            checkout: true,
        },
    );
    assert_eq!(git_out(dir, &["branch", "--show-current"]).trim(), "other");
    ok(
        dir,
        Op::Checkout {
            target: "master".into(),
        },
    );
    ok(
        dir,
        Op::DeleteBranch {
            name: "other".into(),
            force: false,
        },
    );
    write(dir, "t.txt", "t\n");
    ok(
        dir,
        Op::Checkout {
            target: "topic".into(),
        },
    );
    ok(
        dir,
        Op::Stage {
            paths: paths(&["t.txt"]),
        },
    );
    ok(
        dir,
        Op::Commit {
            message: "unmerged".into(),
            amend: false,
        },
    );
    ok(
        dir,
        Op::Checkout {
            target: "master".into(),
        },
    );
    assert!(
        run(
            dir,
            Op::DeleteBranch {
                name: "topic".into(),
                force: false
            }
        )
        .is_err()
    );
    ok(
        dir,
        Op::DeleteBranch {
            name: "topic".into(),
            force: true,
        },
    );

    ok(
        dir,
        Op::CreateTag {
            name: "v1".into(),
            target: None,
            message: None,
        },
    );
    ok(
        dir,
        Op::CreateTag {
            name: "v2".into(),
            target: Some("HEAD".into()),
            message: Some("release".into()),
        },
    );
    assert_eq!(git_out(dir, &["cat-file", "-t", "v2"]).trim(), "tag");
    assert_eq!(git_out(dir, &["cat-file", "-t", "v1"]).trim(), "commit");
    ok(dir, Op::DeleteTag { name: "v1".into() });
    assert_eq!(git_out(dir, &["tag"]).trim(), "v2");

    let sha = git_out(dir, &["rev-parse", "HEAD"]).trim().to_owned();
    ok(
        dir,
        Op::Checkout {
            target: sha.clone(),
        },
    );
    assert_eq!(git_out(dir, &["rev-parse", "HEAD"]).trim(), sha);
    assert_eq!(git_out(dir, &["branch", "--show-current"]).trim(), "");
}

#[test]
fn checkout_remote_branch_and_remote_operations() {
    let repo = repo_with_commit();
    let dir = repo.path();
    let remote = with_remote(dir);
    git(dir, &["branch", "feature"]);
    git(dir, &["push", "-q", "origin", "feature"]);
    git(dir, &["branch", "-D", "feature"]);
    git(dir, &["fetch", "-q"]);

    // Remote branch: a tracking branch is created.
    ok(
        dir,
        Op::Checkout {
            target: "origin/feature".into(),
        },
    );
    assert_eq!(
        git_out(dir, &["branch", "--show-current"]).trim(),
        "feature"
    );
    assert_eq!(
        git_out(dir, &["rev-parse", "--abbrev-ref", "feature@{upstream}"]).trim(),
        "origin/feature"
    );
    // The local branch now exists: checking out the remote ref just switches to it.
    ok(
        dir,
        Op::Checkout {
            target: "master".into(),
        },
    );
    ok(
        dir,
        Op::Checkout {
            target: "origin/feature".into(),
        },
    );
    assert_eq!(
        git_out(dir, &["branch", "--show-current"]).trim(),
        "feature"
    );
    ok(
        dir,
        Op::Checkout {
            target: "master".into(),
        },
    );

    ok(
        dir,
        Op::SetUpstream {
            branch: "feature".into(),
            upstream: None,
        },
    );
    let upstream = ["for-each-ref", "--format=%(upstream)", "refs/heads/feature"];
    assert!(git_out(dir, &upstream).trim().is_empty());
    ok(
        dir,
        Op::SetUpstream {
            branch: "feature".into(),
            upstream: Some("origin/feature".into()),
        },
    );
    assert_eq!(
        git_out(dir, &upstream).trim(),
        "refs/remotes/origin/feature"
    );

    ok(
        dir,
        Op::DeleteRemoteBranch {
            remote: "origin".into(),
            name: "feature".into(),
        },
    );
    assert!(!git_out(remote.path(), &["branch", "--list", "feature"]).contains("feature"));

    ok(
        dir,
        Op::CreateTag {
            name: "v1".into(),
            target: None,
            message: None,
        },
    );
    ok(
        dir,
        Op::PushTag {
            remote: "origin".into(),
            name: "v1".into(),
        },
    );
    assert_eq!(git_out(remote.path(), &["tag"]).trim(), "v1");

    ok(
        dir,
        Op::AddRemote {
            name: "second".into(),
            url: remote.path().to_str().unwrap().into(),
        },
    );
    assert!(git_out(dir, &["remote"]).contains("second"));
    ok(
        dir,
        Op::EditRemote {
            name: "second".into(),
            new_name: "renamed".into(),
            url: "https://example.com/other.git".into(),
        },
    );
    assert_eq!(
        git_out(dir, &["remote", "get-url", "renamed"]),
        "https://example.com/other.git\n"
    );
    ok(
        dir,
        Op::RemoveRemote {
            name: "renamed".into(),
        },
    );
    assert!(!git_out(dir, &["remote"]).contains("renamed"));
}

#[test]
fn tags_know_whether_a_remote_has_them() {
    let repo = repo_with_commit();
    let dir = repo.path();
    let _remote = with_remote(dir);
    let on_remote = |name: &str| {
        GitRepo::discover(dir)
            .unwrap()
            .refs()
            .unwrap()
            .tags
            .into_iter()
            .find(|tag| tag.name == name)
            .unwrap()
            .on_remote
    };
    git(dir, &["tag", "v1"]);
    // No remote has been asked yet.
    assert_eq!(on_remote("v1"), None);
    ok(
        dir,
        Op::Fetch {
            remote: None,
            prune: false,
        },
    );
    assert_eq!(on_remote("v1"), Some(false));
    ok(
        dir,
        Op::PushTag {
            remote: "origin".into(),
            name: "v1".into(),
        },
    );
    assert_eq!(on_remote("v1"), Some(true));
    // Deleted on the remote by its full name; once more is no error, the tag is just gone.
    for _ in 0..2 {
        ok(
            dir,
            Op::DeleteRemoteBranch {
                remote: "origin".into(),
                name: "refs/tags/v1".into(),
            },
        );
        assert_eq!(on_remote("v1"), Some(false));
    }
    // A tag made after the last check is only local.
    git(dir, &["tag", "v2"]);
    assert_eq!(on_remote("v2"), Some(false));
    // A removed remote no longer counts.
    git(dir, &["remote", "remove", "origin"]);
    assert_eq!(on_remote("v1"), None);
}

#[test]
fn fetch_pull_push_against_a_local_remote() {
    let repo = repo_with_commit();
    let dir = repo.path();
    let remote = with_remote(dir);

    // A second clone pushes a commit; fetch brings it in.
    let other = tempfile::tempdir().unwrap();
    git(
        other.path(),
        &["clone", "-q", remote.path().to_str().unwrap(), "."],
    );
    write(other.path(), "other.txt", "o\n");
    commit_all(other.path(), "from other");
    git(other.path(), &["push", "-q"]);

    ok(
        dir,
        Op::Fetch {
            remote: Some("origin".into()),
            prune: true,
        },
    );
    assert_eq!(
        git_out(dir, &["rev-list", "--count", "origin/master"]).trim(),
        "2"
    );
    assert_eq!(git_out(dir, &["rev-list", "--count", "HEAD"]).trim(), "1");
    ok(
        dir,
        Op::Fetch {
            remote: None,
            prune: false,
        },
    );
    // Local changes survive a rebasing pull with autostash.
    write(dir, "a.txt", "dirty\n");
    ok(
        dir,
        Op::Pull {
            remote: Some("origin".into()),
            branch: Some("master".into()),
            rebase: true,
            autostash: true,
        },
    );
    assert_eq!(git_out(dir, &["rev-list", "--count", "HEAD"]).trim(), "2");
    assert_eq!(
        std::fs::read_to_string(dir.join("a.txt")).unwrap(),
        "dirty\n"
    );
    git(dir, &["checkout", "--", "a.txt"]);
    ok(
        dir,
        Op::Pull {
            remote: None,
            branch: None,
            rebase: false,
            autostash: false,
        },
    );

    write(dir, "mine.txt", "m\n");
    commit_all(dir, "mine");
    ok(
        dir,
        Op::Push {
            remote: None,
            branches: vec![],
            force_with_lease: false,
            tags: false,
        },
    );
    assert_eq!(
        git_out(remote.path(), &["rev-list", "--count", "master"]).trim(),
        "3"
    );

    ok(
        dir,
        Op::Push {
            remote: Some("origin".into()),
            branches: vec![PushBranch {
                local: "master".into(),
                remote_branch: "master".into(),
                track: true,
                lease: None,
            }],
            force_with_lease: true,
            tags: true,
        },
    );

    // Non-fast-forward push is a GitFailed with git's text.
    git(dir, &["reset", "-q", "--hard", "HEAD~1"]);
    write(dir, "diverged.txt", "d\n");
    commit_all(dir, "diverged");
    let err = run(
        dir,
        Op::Push {
            remote: None,
            branches: vec![],
            force_with_lease: false,
            tags: false,
        },
    )
    .unwrap_err();
    assert!(
        matches!(
            err.kind,
            ErrorKind::GitFailed { ref command, reason: GitFailure::Rejected, .. } if command == "push"
        ),
        "{err}"
    );
    ok(
        dir,
        Op::Push {
            remote: None,
            branches: vec![],
            force_with_lease: true,
            tags: false,
        },
    );
}

#[test]
fn merge_conflict_then_abort_and_continue() {
    let repo = repo_with_commit();
    let dir = repo.path();
    git(dir, &["checkout", "-q", "-b", "side"]);
    write(dir, "a.txt", "side\n");
    commit_all(dir, "side");
    git(dir, &["checkout", "-q", "master"]);
    write(dir, "a.txt", "master\n");
    commit_all(dir, "master");

    let err = run(
        dir,
        Op::Merge {
            rev: "side".into(),
            mode: MergeMode::FastForward,
            message: None,
            log: false,
            commit: true,
        },
    )
    .unwrap_err();
    assert!(
        matches!(
            &err.kind,
            ErrorKind::GitFailed { command, reason: GitFailure::Conflicts { files }, .. }
                if command == "merge" && files == &["a.txt".to_owned()]
        ),
        "{err:?}"
    );
    assert!(dir.join(".git/MERGE_HEAD").exists());
    ok(dir, Op::Abort);
    assert!(!dir.join(".git/MERGE_HEAD").exists());
    assert_eq!(status(dir), "");

    // Resolve and continue.
    run(
        dir,
        Op::Merge {
            rev: "side".into(),
            mode: MergeMode::FastForward,
            message: None,
            log: false,
            commit: true,
        },
    )
    .unwrap_err();
    write(dir, "a.txt", "resolved\n");
    ok(
        dir,
        Op::Stage {
            paths: paths(&["a.txt"]),
        },
    );
    ok(dir, Op::Continue);
    assert_eq!(
        git_out(dir, &["rev-list", "--parents", "-1", "HEAD"])
            .split(' ')
            .count(),
        3
    );

    // Without anything in progress, Continue/Abort say so.
    let err = run(dir, Op::Abort).unwrap_err();
    assert!(matches!(err.kind, ErrorKind::NotFound { .. }));
}

#[test]
fn rebase_cherry_pick_revert_reset() {
    let repo = repo_with_commit();
    let dir = repo.path();
    git(dir, &["checkout", "-q", "-b", "side"]);
    write(dir, "s.txt", "s\n");
    commit_all(dir, "side commit");
    let side = CommitId(git_out(dir, &["rev-parse", "HEAD"]).trim().to_owned());
    git(dir, &["checkout", "-q", "master"]);
    write(dir, "m.txt", "m\n");
    commit_all(dir, "master commit");

    ok(dir, Op::CherryPick { id: side.clone() });
    assert!(dir.join("s.txt").exists());
    ok(
        dir,
        Op::Revert {
            id: CommitId(git_out(dir, &["rev-parse", "HEAD"]).trim().to_owned()),
        },
    );
    assert!(!dir.join("s.txt").exists());
    ok(
        dir,
        Op::Reset {
            target: "HEAD~2".into(),
            mode: ResetMode::Soft,
        },
    );
    assert_eq!(
        git_out(dir, &["log", "-1", "--format=%s"]).trim(),
        "master commit"
    );
    ok(
        dir,
        Op::Reset {
            target: "HEAD~1".into(),
            mode: ResetMode::Hard,
        },
    );
    assert_eq!(git_out(dir, &["log", "-1", "--format=%s"]).trim(), "init");

    git(dir, &["checkout", "-q", "side"]);
    ok(
        dir,
        Op::Rebase {
            onto: "master".into(),
        },
    );
    assert_eq!(git_out(dir, &["rev-list", "--count", "HEAD"]).trim(), "2");

    // A conflicting rebase stops, and Continue finishes it.
    git(dir, &["checkout", "-q", "-b", "c1", "master"]);
    write(dir, "f.txt", "c1\n");
    commit_all(dir, "c1");
    git(dir, &["checkout", "-q", "-b", "c2", "master"]);
    write(dir, "f.txt", "c2\n");
    commit_all(dir, "c2");
    run(dir, Op::Rebase { onto: "c1".into() }).unwrap_err();
    ok(dir, Op::Abort);
    run(dir, Op::Rebase { onto: "c1".into() }).unwrap_err();
    write(dir, "f.txt", "both\n");
    ok(
        dir,
        Op::Stage {
            paths: paths(&["f.txt"]),
        },
    );
    ok(dir, Op::Continue);
    assert_eq!(git_out(dir, &["log", "-1", "--format=%s"]).trim(), "c2");
}

#[test]
fn stash_push_apply_pop_drop() {
    let repo = repo_with_commit();
    let dir = repo.path();
    write(dir, "a.txt", "changed\n");
    write(dir, "u.txt", "untracked\n");
    ok(
        dir,
        Op::StashSave {
            message: Some("wip".into()),
            include_untracked: true,
            staged_only: false,
            paths: Vec::new(),
        },
    );
    assert_eq!(status(dir), "");
    assert!(git_out(dir, &["stash", "list"]).contains("wip"));
    ok(
        dir,
        Op::StashApply {
            index: 0,
            pop: false,
        },
    );
    assert_eq!(read(dir, "a.txt"), "changed\n");
    assert!(dir.join("u.txt").exists());
    git(dir, &["reset", "-q", "--hard"]);
    git(dir, &["clean", "-fdq"]);
    ok(
        dir,
        Op::StashApply {
            index: 0,
            pop: true,
        },
    );
    assert_eq!(read(dir, "a.txt"), "changed\n");
    assert_eq!(git_out(dir, &["stash", "list"]), "");

    git(dir, &["reset", "-q", "--hard"]);
    git(dir, &["clean", "-fdq"]);
    write(dir, "a.txt", "again\n");
    ok(
        dir,
        Op::StashSave {
            message: None,
            include_untracked: false,
            staged_only: false,
            paths: Vec::new(),
        },
    );
    ok(dir, Op::StashDrop { index: 0 });
    assert_eq!(git_out(dir, &["stash", "list"]), "");

    // Only some files: the others keep their changes.
    write(dir, "a.txt", "keep\n");
    write(dir, "b [1].txt", "stash me\n");
    git(dir, &["add", "b [1].txt"]);
    ok(
        dir,
        Op::StashSave {
            message: Some("one file".into()),
            include_untracked: false,
            staged_only: false,
            paths: paths(&["b [1].txt"]),
        },
    );
    assert_eq!(read(dir, "a.txt"), "keep\n");
    assert!(!dir.join("b [1].txt").exists());
    assert!(git_out(dir, &["stash", "list"]).contains("one file"));
}

#[test]
fn submodule_update_init() {
    let sub = repo_with_commit();
    let repo = repo_with_commit();
    let dir = repo.path();
    git(
        dir,
        &[
            "submodule",
            "add",
            "-q",
            sub.path().to_str().unwrap(),
            "vendor",
        ],
    );
    commit_all(dir, "add submodule");
    // Deinitialized, but its git directory stays: update re-checks it out without cloning
    // (cloning over the `file` transport is refused by default).
    git(dir, &["submodule", "deinit", "-q", "-f", "vendor"]);
    assert!(!dir.join("vendor/a.txt").exists());
    ok(
        dir,
        Op::SubmoduleUpdate {
            init: true,
            recursive: true,
            paths: vec![],
        },
    );
    assert!(dir.join("vendor/a.txt").exists());
}

#[test]
fn submodule_add_update_one_sync_and_remove() {
    let lib = repo_with_commit();
    let other = repo_with_commit();
    let repo = repo_with_commit();
    let dir = repo.path();
    // Cloning over the `file` transport is refused by default, so the clone is made here
    // (the helper allows it) and the operation registers the repository found at the path.
    let url = lib.path().to_str().unwrap().to_owned();
    git(dir, &["clone", "-q", &url, "libs/lib"]);
    ok(
        dir,
        Op::SubmoduleAdd {
            url: url.clone(),
            path: "libs/lib".into(),
            branch: None,
        },
    );
    git(
        dir,
        &[
            "submodule",
            "add",
            "-q",
            other.path().to_str().unwrap(),
            "libs/other",
        ],
    );
    assert!(dir.join("libs/lib/a.txt").exists());
    let gitmodules = std::fs::read_to_string(dir.join(".gitmodules")).unwrap();
    assert!(gitmodules.contains("path = libs/lib"), "{gitmodules}");
    commit_all(dir, "add submodules");

    // Updating one leaves the other deinitialized.
    git(dir, &["submodule", "deinit", "-q", "-f", "--all"]);
    ok(
        dir,
        Op::SubmoduleUpdate {
            init: true,
            recursive: false,
            paths: paths(&["libs/lib"]),
        },
    );
    assert!(dir.join("libs/lib/a.txt").exists());
    assert!(!dir.join("libs/other/a.txt").exists());

    // Sync copies a changed URL from .gitmodules into the configuration.
    git(
        dir,
        &[
            "config",
            "-f",
            ".gitmodules",
            "submodule.libs/lib.url",
            "https://example.com/moved.git",
        ],
    );
    ok(dir, Op::SubmoduleSync);
    assert_eq!(
        git_out(dir, &["config", "submodule.libs/lib.url"]).trim(),
        "https://example.com/moved.git"
    );
    // git refuses to remove while .gitmodules has unstaged edits.
    commit_all(dir, "move lib");
    assert!(dir.join(".git/modules/libs/lib").exists());

    ok(
        dir,
        Op::SubmoduleRemove {
            path: "libs/lib".into(),
        },
    );
    assert!(!dir.join("libs/lib").exists());
    // Its repository goes too, so the same name can be added again without `--force`.
    assert!(!dir.join(".git/modules/libs/lib").exists());
    let gitmodules = std::fs::read_to_string(dir.join(".gitmodules")).unwrap();
    assert!(!gitmodules.contains("libs/lib\""), "{gitmodules}");
    assert!(gitmodules.contains("libs/other"), "{gitmodules}");
    let staged = status(dir);
    assert!(staged.contains("D  libs/lib"), "{staged}");

    // Options are not taken from the branch name.
    assert!(
        run(
            dir,
            Op::SubmoduleAdd {
                url,
                path: "x".into(),
                branch: Some("--evil".into()),
            },
        )
        .is_err()
    );
}

#[test]
fn missing_git_is_reported() {
    // Exercised through a failing command instead of removing git from PATH.
    let repo = repo_with_commit();
    let err = run(
        repo.path(),
        Op::Checkout {
            target: "does-not-exist".into(),
        },
    )
    .unwrap_err();
    assert!(
        matches!(err.kind, ErrorKind::GitFailed { ref command, .. } if command == "switch"),
        "{err}"
    );
    let err = run(
        repo.path(),
        Op::Checkout {
            target: "--evil".into(),
        },
    )
    .unwrap_err();
    assert_eq!(err.kind, ErrorKind::Internal);
}

#[test]
fn progress_is_reported_for_fetch() {
    let repo = repo_with_commit();
    let dir = repo.path();
    let remote = with_remote(dir);
    let other = tempfile::tempdir().unwrap();
    git(
        other.path(),
        &["clone", "-q", remote.path().to_str().unwrap(), "."],
    );
    for i in 0..30 {
        write(other.path(), &format!("f{i}.txt"), &format!("{i}\n"));
    }
    commit_all(other.path(), "many");
    git(other.path(), &["push", "-q"]);

    let mut seen = Vec::new();
    GitRepo::discover(dir)
        .unwrap()
        .run(
            &Op::Fetch {
                remote: None,
                prune: false,
            },
            &CancelToken::default(),
            &mut |step| seen.push(step),
        )
        .unwrap();
    eprintln!("progress: {seen:?}");
    assert!(
        !seen.is_empty(),
        "git printed no progress for a local fetch"
    );
    assert!(
        seen.iter()
            .all(|step| step.percent.is_some_and(|p| p <= 100))
    );
    // Said only for a pack that git keeps, which it would not do for so few objects.
    assert!(
        seen.iter().any(|step| step.phase == "Receiving objects"),
        "{seen:?}"
    );
}

#[test]
fn cancelling_kills_a_slow_push() {
    let repo = repo_with_commit();
    let dir = repo.path();
    let remote = with_remote(dir);
    let hook = remote.path().join("hooks/pre-receive");
    std::fs::create_dir_all(hook.parent().unwrap()).unwrap();
    // The hook runs in a grandchild of the git we start; it must die with it.
    let pid_file = remote.path().join("hook.pid");
    std::fs::write(
        &hook,
        format!(
            "#!/bin/sh\necho $$ > '{}'\nexec sleep 20\n",
            pid_file.display()
        ),
    )
    .unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    write(dir, "p.txt", "p\n");
    commit_all(dir, "to push");

    let cancel = CancelToken::default();
    let canceller = cancel.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(500));
        canceller.cancel();
    });
    let start = Instant::now();
    let err = GitRepo::discover(dir)
        .unwrap()
        .run(
            &Op::Push {
                remote: None,
                branches: vec![],
                force_with_lease: false,
                tags: false,
            },
            &cancel,
            &mut |_| {},
        )
        .unwrap_err();
    assert_eq!(err.kind, ErrorKind::Cancelled);
    assert!(
        start.elapsed() < Duration::from_secs(5),
        "{:?}",
        start.elapsed()
    );
    #[cfg(unix)]
    {
        let pid = std::fs::read_to_string(&pid_file).unwrap();
        let pid = pid.trim();
        let deadline = Instant::now() + Duration::from_secs(2);
        while std::path::Path::new(&format!("/proc/{pid}")).exists() {
            assert!(Instant::now() < deadline, "the hook (pid {pid}) survived");
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

#[test]
fn refs_list_submodules_and_notice_moved_ones() {
    let lib = init();
    write(lib.path(), "lib.txt", "lib\n");
    commit_all(lib.path(), "lib");
    let sup = init();
    write(sup.path(), "a.txt", "a\n");
    commit_all(sup.path(), "init");
    git(
        sup.path(),
        &[
            "submodule",
            "add",
            "-q",
            lib.path().to_str().unwrap(),
            "libs/lib",
        ],
    );
    commit_all(sup.path(), "add lib");

    let refs = GitRepo::discover(sup.path()).unwrap().refs().unwrap();
    let [submodule] = refs.submodules.as_slice() else {
        panic!("{:?}", refs.submodules);
    };
    assert_eq!(submodule.path, "libs/lib");
    assert_eq!(submodule.name, "libs/lib");
    assert!(submodule.url.is_some());
    assert!(submodule.recorded.is_some());
    assert_eq!(submodule.checked_out, submodule.recorded);
    assert!(!submodule.is_modified());

    let inner = sup.path().join("libs/lib");
    write(&inner, "more.txt", "more\n");
    commit_all(&inner, "more");
    let refs = GitRepo::discover(sup.path()).unwrap().refs().unwrap();
    assert!(refs.submodules[0].is_modified());

    // A repository without submodules has none.
    assert!(
        GitRepo::discover(lib.path())
            .unwrap()
            .refs()
            .unwrap()
            .submodules
            .is_empty()
    );
}

#[test]
fn interactive_rebase_rewords_squashes_reorders_and_drops() {
    use tenon_model::{RebaseAction, RebaseStep};
    let tmp = init();
    let dir = tmp.path();
    for name in ["a", "b", "c", "d", "e"] {
        write(dir, &format!("{name}.txt"), name);
        commit_all(dir, name);
    }
    let repo = GitRepo::discover(dir).unwrap();
    let onto = CommitId(git_out(dir, &["rev-parse", "HEAD~4"]).trim().to_owned());
    let commits = repo.rebase_commits(Some(&onto)).unwrap();
    let subjects: Vec<&str> = commits.iter().map(|c| c.summary.as_str()).collect();
    assert_eq!(subjects, ["b", "c", "d", "e"]);

    let step = |ix: usize, action: RebaseAction| RebaseStep {
        id: commits[ix].id.clone(),
        action,
    };
    ok(
        dir,
        Op::InteractiveRebase {
            onto: Some(onto),
            steps: vec![
                // e moves first, b gets a new message and c melds into it, d goes away.
                step(3, RebaseAction::Pick),
                step(
                    0,
                    RebaseAction::Reword {
                        message: "B, it's renamed\n\nwith a body".into(),
                    },
                ),
                step(1, RebaseAction::Fixup),
                step(2, RebaseAction::Drop),
            ],
        },
    );
    let log = git_out(dir, &["log", "--format=%s"]);
    assert_eq!(
        log.lines().collect::<Vec<_>>(),
        ["B, it's renamed", "e", "a"]
    );
    assert_eq!(
        git_out(dir, &["log", "-1", "--format=%b"]).trim(),
        "with a body"
    );
    assert!(!dir.join("d.txt").exists());
    assert!(dir.join("c.txt").exists());
    assert_eq!(
        GitRepo::discover(dir).unwrap().refs().unwrap().state,
        tenon_model::RepoState::Clean
    );
}

#[test]
fn interactive_rebase_stops_at_edit_and_continues() {
    use tenon_model::{RebaseAction, RebaseStep};
    let tmp = init();
    let dir = tmp.path();
    for name in ["a", "b", "c"] {
        write(dir, &format!("{name}.txt"), name);
        commit_all(dir, name);
    }
    let repo = GitRepo::discover(dir).unwrap();
    let onto = CommitId(git_out(dir, &["rev-parse", "HEAD~2"]).trim().to_owned());
    let commits = repo.rebase_commits(Some(&onto)).unwrap();
    ok(
        dir,
        Op::InteractiveRebase {
            onto: Some(onto),
            steps: vec![
                RebaseStep {
                    id: commits[0].id.clone(),
                    action: RebaseAction::Edit,
                },
                RebaseStep {
                    id: commits[1].id.clone(),
                    action: RebaseAction::Pick,
                },
            ],
        },
    );
    assert_eq!(
        GitRepo::discover(dir).unwrap().refs().unwrap().state,
        tenon_model::RepoState::Rebasing
    );
    ok(dir, Op::Continue);
    assert_eq!(
        GitRepo::discover(dir).unwrap().refs().unwrap().state,
        tenon_model::RepoState::Clean
    );
    assert_eq!(git_out(dir, &["log", "--format=%s"]).lines().count(), 3);
}

#[test]
fn interactive_rebase_from_the_root() {
    use tenon_model::{RebaseAction, RebaseStep};
    let tmp = init();
    let dir = tmp.path();
    for name in ["a", "b", "c"] {
        write(dir, &format!("{name}.txt"), name);
        commit_all(dir, name);
    }
    let commits = GitRepo::discover(dir)
        .unwrap()
        .rebase_commits(None)
        .unwrap();
    let subjects: Vec<&str> = commits.iter().map(|c| c.summary.as_str()).collect();
    assert_eq!(subjects, ["a", "b", "c"]);
    // b melds into the root commit under a message of its own, as a squash from the
    // commit menu does.
    ok(
        dir,
        Op::InteractiveRebase {
            onto: None,
            steps: vec![
                RebaseStep {
                    id: commits[0].id.clone(),
                    action: RebaseAction::Reword {
                        message: "a and b".into(),
                    },
                },
                RebaseStep {
                    id: commits[1].id.clone(),
                    action: RebaseAction::Fixup,
                },
                RebaseStep {
                    id: commits[2].id.clone(),
                    action: RebaseAction::Pick,
                },
            ],
        },
    );
    let log = git_out(dir, &["log", "--format=%s"]);
    assert_eq!(log.lines().collect::<Vec<_>>(), ["c", "a and b"]);
    assert!(dir.join("b.txt").exists());
}

/// A repository in the middle of a merge with conflicts in `a.txt` (both changed) and
/// `gone.txt` (deleted on the incoming branch, changed on ours).
fn conflicted_merge() -> tempfile::TempDir {
    let tmp = init();
    let dir = tmp.path();
    write(dir, "a.txt", "base\n");
    write(dir, "gone.txt", "base\n");
    commit_all(dir, "base");
    git(dir, &["checkout", "-q", "-b", "other"]);
    write(dir, "a.txt", "theirs\n");
    std::fs::remove_file(dir.join("gone.txt")).unwrap();
    commit_all(dir, "theirs");
    git(dir, &["checkout", "-q", "master"]);
    write(dir, "a.txt", "ours\n");
    write(dir, "gone.txt", "ours\n");
    commit_all(dir, "ours");
    let merge = std::process::Command::new("git")
        .args(["merge", "other"])
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(!merge.status.success(), "the merge must conflict");
    tmp
}

#[test]
fn resolving_conflicts_with_ours_theirs_or_content() {
    use tenon_model::{ConflictResolution, FileContent};

    // Ours keeps our text; theirs for a file they deleted removes it.
    let tmp = conflicted_merge();
    let dir = tmp.path();
    let repo = GitRepo::discover(dir).unwrap();
    let FileContent::Text(text) = repo.worktree_file("a.txt").unwrap() else {
        panic!("a.txt is text");
    };
    assert!(
        text.contains("<<<<<<<") && text.contains(">>>>>>>"),
        "{text}"
    );
    ok(
        dir,
        Op::ResolveConflict {
            path: "a.txt".into(),
            resolution: ConflictResolution::Ours,
        },
    );
    assert_eq!(read(dir, "a.txt"), "ours\n");
    ok(
        dir,
        Op::ResolveConflict {
            path: "gone.txt".into(),
            resolution: ConflictResolution::Theirs,
        },
    );
    assert!(!dir.join("gone.txt").exists());
    assert_eq!(git_out(dir, &["ls-files", "-u"]), "");

    // Theirs, and merged content.
    let tmp = conflicted_merge();
    let dir = tmp.path();
    ok(
        dir,
        Op::ResolveConflict {
            path: "a.txt".into(),
            resolution: ConflictResolution::Theirs,
        },
    );
    assert_eq!(read(dir, "a.txt"), "theirs\n");
    ok(
        dir,
        Op::ResolveConflict {
            path: "gone.txt".into(),
            resolution: ConflictResolution::Content("merged\n".into()),
        },
    );
    assert_eq!(read(dir, "gone.txt"), "merged\n");
    assert_eq!(git_out(dir, &["ls-files", "-u"]), "");
    assert_eq!(
        git_out(dir, &["diff", "--cached", "--name-only"])
            .lines()
            .count(),
        2
    );

    // Paths outside the worktree are refused.
    let repo = GitRepo::discover(dir).unwrap();
    assert!(repo.worktree_file("../outside").is_err());
    assert!(
        run(
            dir,
            Op::ResolveConflict {
                path: "../outside".into(),
                resolution: ConflictResolution::Content(String::new()),
            }
        )
        .is_err()
    );
}

#[test]
fn status_tells_conflict_kinds_apart() {
    use tenon_model::{ConflictKind, FileChange};
    let tmp = conflicted_merge();
    let status = GitRepo::discover(tmp.path()).unwrap().status().unwrap();
    let kind = |path: &str| {
        status
            .entries
            .iter()
            .find(|entry| entry.path == path)
            .and_then(|entry| entry.unstaged.clone())
    };
    assert_eq!(
        kind("a.txt"),
        Some(FileChange::Conflicted(ConflictKind::BothModified))
    );
    assert_eq!(
        kind("gone.txt"),
        Some(FileChange::Conflicted(ConflictKind::DeletedByThem))
    );
}

#[test]
fn ignoring_appends_to_the_root_gitignore_once() {
    let repo = repo_with_commit();
    let dir = repo.path();
    write(dir, "logs/app.log", "x\n");
    write(dir, ".gitignore", "target"); // no trailing newline
    let ignore = |pattern: &str| {
        GitRepo::discover(dir).unwrap().run(
            &Op::Ignore {
                pattern: pattern.into(),
            },
            &CancelToken::default(),
            &mut |_| {},
        )
    };
    ignore("*.log").unwrap();
    ignore("*.log").unwrap();
    assert_eq!(
        std::fs::read_to_string(dir.join(".gitignore")).unwrap(),
        "target\n*.log\n"
    );
    let status = git_out(dir, &["status", "--porcelain", "--untracked-files=all"]);
    assert!(!status.contains("app.log"), "{status}");
    assert!(ignore("a\nb").is_err());
    assert!(ignore("  ").is_err());
}

#[test]
fn git_flow_start_and_finish() {
    use tenon_model::{FlowConfig, FlowKind};
    let repo = repo_with_commit();
    let dir = repo.path();
    let git_repo = GitRepo::discover(dir).unwrap();
    assert_eq!(git_repo.flow_config().unwrap(), None);
    let err = run(
        dir,
        Op::FlowStart {
            kind: FlowKind::Feature,
            name: "x".into(),
        },
    )
    .unwrap_err();
    assert!(matches!(err.kind, ErrorKind::NotFound { .. }), "{err:?}");

    let mut config = FlowConfig::defaults("master");
    config.tag_prefix = "v".into();
    ok(
        dir,
        Op::FlowInit {
            config: config.clone(),
        },
    );
    assert_eq!(git_repo.flow_config().unwrap(), Some(config));
    assert_eq!(
        git_out(dir, &["branch", "--format=%(refname:short)"]),
        "develop\nmaster\n"
    );

    // A feature goes back into develop only.
    ok(
        dir,
        Op::FlowStart {
            kind: FlowKind::Feature,
            name: "login".into(),
        },
    );
    assert_eq!(
        git_out(dir, &["branch", "--show-current"]),
        "feature/login\n"
    );
    write(dir, "login.txt", "login\n");
    commit_all(dir, "login");
    ok(
        dir,
        Op::FlowFinish {
            kind: FlowKind::Feature,
            name: "login".into(),
            tag_message: None,
            keep_branch: false,
        },
    );
    assert_eq!(git_out(dir, &["branch", "--show-current"]), "develop\n");
    assert_eq!(git_out(dir, &["branch", "--list", "feature/*"]), "");
    assert_eq!(
        git_out(dir, &["log", "-1", "--format=%p"])
            .split(' ')
            .count(),
        2
    );
    assert_eq!(
        git_out(dir, &["ls-tree", "--name-only", "master"]),
        "a.txt\n"
    );

    // A release goes into master (tagged) and develop.
    ok(
        dir,
        Op::FlowStart {
            kind: FlowKind::Release,
            name: "1.0".into(),
        },
    );
    write(dir, "version.txt", "1.0\n");
    commit_all(dir, "1.0");
    ok(
        dir,
        Op::FlowFinish {
            kind: FlowKind::Release,
            name: "1.0".into(),
            tag_message: Some("First release".into()),
            keep_branch: true,
        },
    );
    assert_eq!(git_out(dir, &["branch", "--show-current"]), "develop\n");
    assert_eq!(
        git_out(dir, &["tag", "-n"])
            .split_whitespace()
            .collect::<Vec<_>>(),
        ["v1.0", "First", "release"]
    );
    assert_eq!(
        git_out(dir, &["ls-tree", "--name-only", "master"]),
        "a.txt\nlogin.txt\nversion.txt\n"
    );
    assert_eq!(
        git_out(dir, &["ls-tree", "--name-only", "v1.0"]),
        "a.txt\nlogin.txt\nversion.txt\n"
    );
    assert_eq!(
        git_out(dir, &["branch", "--list", "release/1.0"]),
        "  release/1.0\n"
    );

    // A hotfix starts from master.
    ok(
        dir,
        Op::FlowStart {
            kind: FlowKind::Hotfix,
            name: "1.0.1".into(),
        },
    );
    assert_eq!(
        git_out(dir, &["merge-base", "HEAD", "master"]),
        git_out(dir, &["rev-parse", "master"])
    );
}

#[test]
fn lfs_install_track_untrack() {
    use tenon_model::LfsCommand;
    if std::process::Command::new("git")
        .args(["lfs", "version"])
        .output()
        .map_or(true, |out| !out.status.success())
    {
        eprintln!("git-lfs is not installed; skipping");
        return;
    }
    let repo = repo_with_commit();
    let dir = repo.path();
    ok(dir, Op::Lfs(LfsCommand::Install));
    assert!(git_out(dir, &["config", "--local", "filter.lfs.clean"]).contains("git-lfs"));
    ok(
        dir,
        Op::Lfs(LfsCommand::Track {
            pattern: "*.bin".into(),
        }),
    );
    let attributes = std::fs::read_to_string(dir.join(".gitattributes")).unwrap();
    assert!(attributes.contains("*.bin filter=lfs"), "{attributes}");
    ok(
        dir,
        Op::Lfs(LfsCommand::Untrack {
            pattern: "*.bin".into(),
        }),
    );
    let attributes = std::fs::read_to_string(dir.join(".gitattributes")).unwrap();
    assert!(!attributes.contains("*.bin"), "{attributes}");
    // Locks need an LFS server; without a remote git-lfs fails, and that comes back as
    // an error. Option-like paths never reach git.
    let lock = |path: &str| {
        Op::Lfs(LfsCommand::Lock {
            path: path.to_owned(),
        })
    };
    assert!(run(dir, lock("a.txt")).is_err());
    assert!(run(dir, lock("--json")).is_err());
    let unlock = Op::Lfs(LfsCommand::Unlock {
        path: "a.txt".into(),
        force: true,
    });
    assert!(run(dir, unlock).is_err());
}

#[test]
fn a_push_reports_what_git_lfs_uploads() {
    use tenon_model::LfsCommand;
    if std::process::Command::new("git")
        .args(["lfs", "version"])
        .output()
        .map_or(true, |out| !out.status.success())
    {
        eprintln!("git-lfs is not installed; skipping");
        return;
    }
    let repo = repo_with_commit();
    let dir = repo.path();
    let remote = with_remote(dir);
    // git-lfs copies to a remote on this disk by itself, when its URL says so.
    let path = remote.path().display().to_string().replace('\\', "/");
    let url = format!("file:///{}", path.trim_start_matches('/'));
    git(dir, &["remote", "set-url", "origin", &url]);
    ok(dir, Op::Lfs(LfsCommand::Install));
    ok(
        dir,
        Op::Lfs(LfsCommand::Track {
            pattern: "*.bin".into(),
        }),
    );
    write(dir, "large.bin", &"large".repeat(10_000));
    commit_all(dir, "large");
    let mut seen = Vec::new();
    GitRepo::discover(dir)
        .unwrap()
        .run(
            &Op::Push {
                remote: Some("origin".into()),
                branches: vec![],
                force_with_lease: false,
                tags: false,
            },
            &CancelToken::default(),
            &mut |step| seen.push(step),
        )
        .unwrap();
    assert!(
        seen.iter()
            .any(|step| step.phase == "Uploading LFS objects" && step.transfer.is_some()),
        "{seen:?}"
    );
}

#[test]
fn refs_see_config_changes_made_after_opening() {
    let repo = repo_with_commit();
    let dir = repo.path();
    let remote = with_remote(dir);
    let git_repo = GitRepo::discover(dir).unwrap();
    let refs = git_repo.refs().unwrap();
    assert_eq!(refs.remotes.len(), 1);
    assert_eq!(refs.remote_branches[0].remote, "origin");

    // Renamed behind the open repository's back, as an operation would.
    git(dir, &["remote", "rename", "origin", "upstream"]);
    let refs = git_repo.refs().unwrap();
    let names: Vec<&str> = refs.remotes.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names, ["upstream"]);
    assert_eq!(refs.remote_branches[0].remote, "upstream");
    let master = refs.branches.iter().find(|b| b.name == "master").unwrap();
    assert_eq!(
        master.upstream.as_ref().map(|u| u.name.as_str()),
        Some("upstream/master")
    );
    drop(remote);
}

#[test]
fn fast_forward_a_branch_that_is_not_checked_out() {
    let repo = repo_with_commit();
    let dir = repo.path();
    let _remote = with_remote(dir);
    git(dir, &["branch", "--track", "topic", "origin/master"]);
    write(dir, "b.txt", "b\n");
    commit_all(dir, "second");
    git(dir, &["push", "-q", "origin", "master"]);
    let fast_forward = |branch: &str| Op::FastForward {
        branch: branch.to_owned(),
        upstream: "origin/master".into(),
    };
    ok(dir, fast_forward("topic"));
    assert_eq!(
        git_out(dir, &["rev-parse", "topic"]),
        git_out(dir, &["rev-parse", "master"])
    );
    // Not for the checked-out branch, and never a non-fast-forward.
    assert!(run(dir, fast_forward("master")).is_err());
    git(dir, &["branch", "-f", "topic", "HEAD~1"]);
    git(dir, &["switch", "-q", "topic"]);
    write(dir, "c.txt", "c\n");
    commit_all(dir, "diverged");
    git(dir, &["switch", "-q", "master"]);
    let before = git_out(dir, &["rev-parse", "topic"]);
    assert!(run(dir, fast_forward("topic")).is_err());
    assert_eq!(git_out(dir, &["rev-parse", "topic"]), before);
}

#[test]
fn reword_head_keeps_staged_changes_out() {
    let repo = repo_with_commit();
    let dir = repo.path();
    write(dir, "staged.txt", "s\n");
    git(dir, &["add", "staged.txt"]);
    ok(
        dir,
        Op::RewordHead {
            message: "New subject\n\nNew body".into(),
        },
    );
    assert_eq!(
        git_out(dir, &["log", "-1", "--format=%B"]).trim_end(),
        "New subject\n\nNew body"
    );
    assert_eq!(git_out(dir, &["rev-list", "--count", "HEAD"]).trim(), "1");
    assert_eq!(status(dir), "A  staged.txt\n");
}

#[test]
fn local_config_lists_and_edits_the_repository_config() {
    let repo = init();
    git(
        repo.path(),
        &["config", "--local", "--add", "x.multi", "one"],
    );
    git(
        repo.path(),
        &["config", "--local", "--add", "x.multi", "two"],
    );
    ok(
        repo.path(),
        Op::SetConfig {
            key: "core.hooksPath".into(),
            value: Some(".githooks".into()),
        },
    );
    let list = GitRepo::discover(repo.path())
        .unwrap()
        .local_config()
        .unwrap();
    let get = |key: &str| -> Vec<String> {
        list.iter()
            .filter(|(k, _)| k == key)
            .map(|(_, v)| v.clone())
            .collect()
    };
    assert_eq!(get("x.multi"), ["one", "two"]);
    // git lowercases the section and the name.
    assert_eq!(get("core.hookspath"), [".githooks"]);

    ok(
        repo.path(),
        Op::SetConfig {
            key: "x.multi".into(),
            value: None,
        },
    );
    let list = GitRepo::discover(repo.path())
        .unwrap()
        .local_config()
        .unwrap();
    assert!(list.iter().all(|(k, _)| k != "x.multi"));
}

/// Twelve commits; the seventh adds the line `MARKER here` to `f.txt`. Returns the repo
/// and the seventh commit's id.
fn repo_with_marker() -> (tempfile::TempDir, String) {
    let repo = init();
    let dir = repo.path();
    let mut text = String::new();
    let mut marked = String::new();
    for i in 1..=12 {
        text.push_str(&format!("line {i}\n"));
        if i == 7 {
            text.push_str("MARKER here\n");
        }
        write(dir, "f.txt", &text);
        commit_all(dir, &format!("c{i}"));
        if i == 7 {
            marked = git_trimmed(dir, &["rev-parse", "HEAD"]);
        }
    }
    (repo, marked)
}

fn start_bisect(dir: &Path) {
    git(dir, &["bisect", "start"]);
    git(dir, &["bisect", "bad", "HEAD"]);
    git(dir, &["bisect", "good", "HEAD~11"]);
}

fn bisect_run(dir: &Path, command: &str) -> Result<()> {
    run(
        dir,
        Op::BisectRun {
            command: command.into(),
        },
    )
}

#[test]
fn bisect_run_finds_the_commit_that_added_a_marker() {
    let (repo, marked) = repo_with_marker();
    let dir = repo.path();

    // Not before a good and a bad commit are known.
    git(dir, &["bisect", "start"]);
    let err = bisect_run(dir, "exit 0").unwrap_err();
    assert_eq!(
        err.kind,
        ErrorKind::BisectRunStopped {
            reason: BisectRunStop::NotReady
        }
    );
    git(dir, &["bisect", "reset"]);

    // The command line runs as typed: quotes with a space inside, `!`, `&&`, `;`.
    start_bisect(dir);
    bisect_run(
        dir,
        r#"test -f f.txt && ! git grep -q "MARKER here" -- f.txt; exit $?"#,
    )
    .unwrap();
    assert_eq!(git_trimmed(dir, &["rev-parse", "refs/bisect/bad"]), marked);
    let log = git_out(dir, &["bisect", "log"]);
    // `# first bad commit: [id] c7`; newer git quotes the term: `first 'bad' commit`.
    assert!(log.contains(&format!(" commit: [{marked}] c7")), "{log}");
    git(dir, &["bisect", "reset"]);

    // Only skipped commits left.
    start_bisect(dir);
    let err = bisect_run(dir, "exit 125").unwrap_err();
    match err.kind {
        ErrorKind::BisectRunStopped {
            reason: BisectRunStop::OnlySkipped { candidates },
        } => assert!(candidates.contains(&marked), "{candidates:?}"),
        other => panic!("{other:?}"),
    }
    git(dir, &["bisect", "reset"]);

    // An exit code git cannot read as good, bad or skip stops the run.
    start_bisect(dir);
    let err = bisect_run(dir, "exit 200").unwrap_err();
    assert_eq!(
        err.kind,
        ErrorKind::BisectRunStopped {
            reason: BisectRunStop::CommandFailed { code: 200 }
        }
    );
    // The bisect is still on.
    assert!(dir.join(".git/BISECT_LOG").exists());
    git(dir, &["bisect", "reset"]);
}

#[test]
fn cancelling_stops_a_slow_bisect_run() {
    let (repo, _) = repo_with_marker();
    let dir = repo.path();
    start_bisect(dir);
    let cancel = CancelToken::default();
    let canceller = cancel.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(500));
        canceller.cancel();
    });
    let start = Instant::now();
    let err = GitRepo::discover(dir)
        .unwrap()
        .run(
            &Op::BisectRun {
                command: "sleep 30".into(),
            },
            &cancel,
            &mut |_| {},
        )
        .unwrap_err();
    assert_eq!(err.kind, ErrorKind::Cancelled);
    assert!(
        start.elapsed() < Duration::from_secs(10),
        "{:?}",
        start.elapsed()
    );
    // The bisect is still on and can be stopped as usual.
    git(dir, &["bisect", "reset"]);
}

fn push_branch(local: &str, remote_branch: &str, track: bool) -> PushBranch {
    PushBranch {
        local: local.into(),
        remote_branch: remote_branch.into(),
        track,
        lease: None,
    }
}

/// A repository with a remote and branches `one` and `two`, each with its own commit.
fn repo_with_two_branches() -> (tempfile::TempDir, tempfile::TempDir) {
    let repo = repo_with_commit();
    let remote = with_remote(repo.path());
    for name in ["one", "two"] {
        git(repo.path(), &["checkout", "-q", "-b", name, "master"]);
        write(repo.path(), &format!("{name}.txt"), "x\n");
        commit_all(repo.path(), name);
    }
    (repo, remote)
}

fn upstream(dir: &Path, branch: &str) -> Option<String> {
    let out = command(
        dir,
        &[
            "rev-parse",
            "--abbrev-ref",
            &format!("{branch}@{{upstream}}"),
        ],
    )
    .output()
    .unwrap();
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

#[test]
fn push_several_branches_all_tracked() {
    let (repo, remote) = repo_with_two_branches();
    let dir = repo.path();
    ok(
        dir,
        Op::Push {
            remote: Some("origin".into()),
            branches: vec![
                push_branch("one", "one", true),
                push_branch("two", "other", true),
            ],
            force_with_lease: false,
            tags: false,
        },
    );
    // New remote branches are created, one of them under a different name.
    git(remote.path(), &["rev-parse", "--verify", "refs/heads/one"]);
    git(
        remote.path(),
        &["rev-parse", "--verify", "refs/heads/other"],
    );
    assert_eq!(upstream(dir, "one").as_deref(), Some("origin/one"));
    assert_eq!(upstream(dir, "two").as_deref(), Some("origin/other"));
}

#[test]
fn push_several_branches_only_tracked_get_upstreams() {
    let (repo, remote) = repo_with_two_branches();
    let dir = repo.path();
    ok(
        dir,
        Op::Push {
            remote: None,
            branches: vec![
                push_branch("one", "one", false),
                push_branch("two", "other", true),
            ],
            force_with_lease: false,
            tags: false,
        },
    );
    git(remote.path(), &["rev-parse", "--verify", "refs/heads/one"]);
    git(
        remote.path(),
        &["rev-parse", "--verify", "refs/heads/other"],
    );
    assert_eq!(upstream(dir, "one"), None);
    assert_eq!(upstream(dir, "two").as_deref(), Some("origin/other"));
}

#[test]
fn push_several_branches_with_lease_and_tags() {
    let (repo, remote) = repo_with_two_branches();
    let dir = repo.path();
    let branches = vec![
        push_branch("one", "one", false),
        push_branch("two", "two", false),
    ];
    ok(
        dir,
        Op::Push {
            remote: Some("origin".into()),
            branches: branches.clone(),
            force_with_lease: false,
            tags: false,
        },
    );
    // Rewrite both branches, then force them with a lease.
    for name in ["one", "two"] {
        git(dir, &["checkout", "-q", name]);
        git(dir, &["commit", "-q", "--amend", "-m", "rewritten"]);
    }
    git(dir, &["tag", "v1"]);
    let err = run(
        dir,
        Op::Push {
            remote: Some("origin".into()),
            branches: branches.clone(),
            force_with_lease: false,
            tags: false,
        },
    )
    .unwrap_err();
    assert!(matches!(err.kind, ErrorKind::GitFailed { .. }), "{err}");
    ok(
        dir,
        Op::Push {
            remote: Some("origin".into()),
            branches,
            force_with_lease: true,
            tags: true,
        },
    );
    for name in ["one", "two"] {
        assert_eq!(
            git_trimmed(remote.path(), &["rev-parse", name]),
            git_trimmed(dir, &["rev-parse", name])
        );
    }
    git(remote.path(), &["rev-parse", "--verify", "refs/tags/v1"]);
}

/// What the refs say about the upstream of `branch`: ahead, behind and the rewritten commit.
fn standing(dir: &Path, branch: &str) -> (Option<u32>, Option<u32>, Option<CommitId>) {
    let refs = GitRepo::discover(dir).unwrap().refs().unwrap();
    let branch = refs.branches.into_iter().find(|b| b.name == branch);
    let upstream = branch.unwrap().upstream.unwrap();
    (upstream.ahead, upstream.behind, upstream.rewritten)
}

/// The forced push of `one` over `expected`.
fn force_one(expected: &str) -> Op {
    let mut branch = push_branch("one", "one", false);
    branch.lease = Some(CommitId(expected.into()));
    Op::Push {
        remote: Some("origin".into()),
        branches: vec![branch],
        force_with_lease: false,
        tags: false,
    }
}

#[test]
fn a_rebased_branch_is_rewritten_and_forced_over_its_old_commit() {
    let (repo, remote) = repo_with_two_branches();
    let dir = repo.path();
    git(dir, &["push", "-q", "-u", "origin", "one"]);
    let pushed = git_trimmed(dir, &["rev-parse", "one"]);

    // Rebased onto new commits, as after `git rebase develop`.
    git(dir, &["checkout", "-q", "one"]);
    git(dir, &["rebase", "-q", "two"]);
    assert_eq!(
        standing(dir, "one"),
        (Some(2), Some(1), Some(CommitId(pushed.clone())))
    );
    ok(dir, force_one(&pushed));
    assert_eq!(
        git_trimmed(remote.path(), &["rev-parse", "one"]),
        git_trimmed(dir, &["rev-parse", "one"])
    );
    assert_eq!(standing(dir, "one"), (Some(0), Some(0), None));

    // Only moved back: nothing to push, so nothing to force.
    git(dir, &["reset", "-q", "--hard", "HEAD~1"]);
    assert_eq!(standing(dir, "one"), (Some(0), Some(1), None));
}

#[test]
fn a_forced_push_never_overwrites_commits_the_branch_did_not_have() {
    let (repo, remote) = repo_with_two_branches();
    let dir = repo.path();
    git(dir, &["push", "-q", "-u", "origin", "one"]);
    let pushed = git_trimmed(dir, &["rev-parse", "one"]);

    let other = tempfile::tempdir().unwrap();
    let url = remote.path().to_str().unwrap();
    git(other.path(), &["clone", "-q", "-b", "one", url, "."]);
    git(other.path(), &["config", "user.name", "Other"]);
    git(other.path(), &["config", "user.email", "o@example.com"]);
    write(other.path(), "theirs.txt", "t\n");
    commit_all(other.path(), "theirs");
    git(other.path(), &["push", "-q", "origin", "one"]);
    let theirs = git_trimmed(other.path(), &["rev-parse", "one"]);

    git(dir, &["checkout", "-q", "one"]);
    git(dir, &["commit", "-q", "--amend", "-m", "rewritten"]);
    // Also when a fetch in between has seen their commit, which satisfies a plain
    // `--force-with-lease`.
    for fetch in [false, true] {
        if fetch {
            git(dir, &["fetch", "-q"]);
            assert_eq!(standing(dir, "one"), (Some(1), Some(2), None));
        }
        let err = run(dir, force_one(&pushed)).unwrap_err();
        assert!(
            matches!(
                err.kind,
                ErrorKind::GitFailed {
                    reason: GitFailure::RemoteMoved,
                    ..
                }
            ),
            "{err}"
        );
        assert_eq!(git_trimmed(remote.path(), &["rev-parse", "one"]), theirs);
    }

    // Their commit under a rewritten one of ours: the branch had it without ever
    // pointing at it.
    git(dir, &["pull", "-q", "--rebase"]);
    git(dir, &["commit", "-q", "--allow-empty", "-m", "mine"]);
    git(dir, &["rebase", "-q", "two"]);
    let (_, _, rewritten) = standing(dir, "one");
    assert_eq!(rewritten, Some(CommitId(theirs)));
}
