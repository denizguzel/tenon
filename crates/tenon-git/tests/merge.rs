#![allow(clippy::unwrap_used)] // Test helpers may panic; that is how tests fail.

use std::path::Path;

use tenon_git::{CancelToken, GitRepo};
use tenon_model::{
    ErrorKind, GitFailure, MergeMode, MergePreview, MergeRelation, Operation as Op, Result,
};
use tenon_test_support::*;

fn run(dir: &Path, op: Op) -> Result<()> {
    GitRepo::discover(dir)
        .unwrap()
        .run(&op, &CancelToken::default(), &mut |_, _| {})
}

fn preview(dir: &Path, rev: &str) -> MergePreview {
    GitRepo::discover(dir).unwrap().merge_preview(rev).unwrap()
}

fn merge(rev: &str, mode: MergeMode, message: Option<&str>, log: bool, commit: bool) -> Op {
    Op::Merge {
        rev: rev.into(),
        mode,
        message: message.map(str::to_owned),
        log,
        commit,
    }
}

fn repo() -> tempfile::TempDir {
    let repo = init();
    git(repo.path(), &["checkout", "-q", "-B", "master"]);
    write(repo.path(), "a.txt", "one\n");
    commit_all(repo.path(), "init");
    repo
}

/// `master` and `feature` each with a commit of their own, touching different files.
fn diverged() -> tempfile::TempDir {
    let repo = repo();
    let dir = repo.path();
    git(dir, &["checkout", "-q", "-b", "feature"]);
    write(dir, "f.txt", "f\n");
    commit_all(dir, "feature one");
    write(dir, "g.txt", "g\n");
    commit_all(dir, "feature two");
    git(dir, &["checkout", "-q", "master"]);
    write(dir, "m.txt", "m\n");
    commit_all(dir, "master one");
    repo
}

#[test]
fn up_to_date() {
    let repo = diverged();
    let dir = repo.path();
    git(dir, &["branch", "old", "HEAD~1"]);
    let p = preview(dir, "old");
    assert_eq!(p.relation, MergeRelation::UpToDate);
    assert_eq!((p.commits, p.files), (0, 0));
    assert_eq!(p.conflicts, Some(vec![]));
    let p = preview(dir, "HEAD");
    assert_eq!(p.relation, MergeRelation::UpToDate);
}

#[test]
fn fast_forward_counts() {
    let repo = repo();
    let dir = repo.path();
    git(dir, &["checkout", "-q", "-b", "feature"]);
    write(dir, "f.txt", "f\n");
    commit_all(dir, "one");
    write(dir, "g.txt", "g\n");
    write(dir, "f.txt", "f2\n");
    commit_all(dir, "two");
    git(dir, &["checkout", "-q", "master"]);
    let p = preview(dir, "feature");
    assert_eq!(p.relation, MergeRelation::FastForward);
    assert_eq!((p.commits, p.files), (2, 2));
    assert_eq!(p.conflicts, Some(vec![]));
}

#[test]
fn diverged_clean() {
    let repo = diverged();
    let p = preview(repo.path(), "feature");
    assert_eq!(p.relation, MergeRelation::Diverged);
    assert_eq!((p.commits, p.files), (2, 2));
    assert_eq!(p.conflicts, Some(vec![]));
}

#[test]
fn diverged_with_conflicts() {
    let repo = repo();
    let dir = repo.path();
    write(dir, "b.txt", "b\n");
    commit_all(dir, "b");
    git(dir, &["checkout", "-q", "-b", "side"]);
    write(dir, "a.txt", "side\n");
    write(dir, "b.txt", "side b\n");
    write(dir, "c.txt", "side c\n");
    commit_all(dir, "side");
    git(dir, &["checkout", "-q", "master"]);
    write(dir, "a.txt", "master\n");
    write(dir, "b.txt", "master b\n");
    commit_all(dir, "master");
    let p = preview(dir, "side");
    assert_eq!(p.relation, MergeRelation::Diverged);
    let mut conflicts = p.conflicts.unwrap();
    conflicts.sort();
    assert_eq!(conflicts, ["a.txt", "b.txt"]);
}

#[test]
fn unrelated_histories() {
    let repo = repo();
    let dir = repo.path();
    git(dir, &["checkout", "-q", "--orphan", "other"]);
    git(dir, &["rm", "-rfq", "."]);
    write(dir, "z.txt", "z\n");
    commit_all(dir, "other root");
    git(dir, &["checkout", "-q", "master"]);
    let p = preview(dir, "other");
    assert_eq!(p.relation, MergeRelation::Unrelated);
    assert_eq!(p.commits, 1);
    assert_eq!(p.files, 2); // a.txt and z.txt differ between the two tips
    assert_eq!(p.conflicts, None);
}

#[test]
fn unknown_revision() {
    let repo = repo();
    let err = GitRepo::discover(repo.path())
        .unwrap()
        .merge_preview("nope")
        .unwrap_err();
    assert!(matches!(err.kind, ErrorKind::NotFound { .. }), "{err:?}");
}

fn snapshot(dir: &Path) -> (String, String, Vec<String>) {
    let mut objects: Vec<String> = Vec::new();
    let mut stack = vec![dir.join(".git/objects")];
    while let Some(path) = stack.pop() {
        for entry in std::fs::read_dir(&path).unwrap() {
            let entry = entry.unwrap().path();
            if entry.is_dir() {
                stack.push(entry);
            } else {
                objects.push(entry.to_string_lossy().into_owned());
            }
        }
    }
    objects.sort();
    (
        git_out(dir, &["count-objects", "-v"]),
        git_out(dir, &["status", "--porcelain"]),
        objects,
    )
}

#[test]
fn preview_changes_nothing() {
    let repo = repo();
    let dir = repo.path();
    write(dir, "a.txt", "one\nmaster\n");
    commit_all(dir, "master a");
    git(dir, &["checkout", "-q", "-b", "side", "HEAD~1"]);
    write(dir, "a.txt", "side\none\n");
    write(dir, "n.txt", "n\n");
    commit_all(dir, "side a");
    git(dir, &["checkout", "-q", "master"]);
    write(dir, "a.txt", "master\nto\nconflict\n");
    commit_all(dir, "master again");
    write(dir, "dirty.txt", "x\n");
    let before = snapshot(dir);
    let refs = git_out(dir, &["for-each-ref"]);
    let p = preview(dir, "side");
    assert_eq!(p.relation, MergeRelation::Diverged);
    assert_eq!(snapshot(dir), before);
    assert_eq!(git_out(dir, &["for-each-ref"]), refs);
    let leftovers: Vec<_> = std::fs::read_dir(dir.join(".git"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with("tenon-"))
        .collect();
    assert!(leftovers.is_empty(), "{leftovers:?}");
}

/// The message git itself writes for `git merge --no-edit <rev>`, in a clone of `dir`.
fn real_message(dir: &Path, rev: &str) -> String {
    let copy = tempfile::tempdir().unwrap();
    let target = copy.path().join("r");
    git(
        copy.path(),
        &["clone", "-q", "--no-hardlinks", &dir.to_string_lossy(), "r"],
    );
    let head = git_trimmed(dir, &["rev-parse", "--abbrev-ref", "HEAD"]);
    git(
        &target,
        &["checkout", "-q", "-B", &head, &format!("origin/{head}")],
    );
    // Same refs as in `dir`.
    for line in git_out(dir, &["for-each-ref", "--format=%(refname) %(objectname)"]).lines() {
        let (name, id) = line.split_once(' ').unwrap();
        if !name.starts_with("refs/heads/") || name == format!("refs/heads/{head}") {
            if name.starts_with("refs/tags/") || name.starts_with("refs/remotes/") {
                git(&target, &["update-ref", name, id]);
            }
            continue;
        }
        git(&target, &["update-ref", name, id]);
    }
    git(&target, &["config", "user.name", "T"]);
    git(&target, &["config", "user.email", "t@example.com"]);
    git(&target, &["merge", "-q", "--no-ff", "--no-edit", rev]);
    git_trimmed(&target, &["log", "-1", "--format=%B"])
}

#[test]
fn default_message_matches_git() {
    let repo = diverged();
    let dir = repo.path();
    git(dir, &["tag", "v1", "feature"]);
    git(dir, &["update-ref", "refs/remotes/origin/x", "feature"]);
    let sha = git_trimmed(dir, &["rev-parse", "feature"]);
    for rev in ["feature", "origin/x", "v1", &sha] {
        assert_eq!(preview(dir, rev).message, real_message(dir, rev), "{rev}");
    }
    // HEAD on another branch: git adds " into <branch>".
    git(dir, &["checkout", "-q", "-b", "other"]);
    write(dir, "o.txt", "o\n");
    commit_all(dir, "other");
    let message = preview(dir, "feature").message;
    assert_eq!(message, "Merge branch 'feature' into other");
    assert_eq!(message, real_message(dir, "feature"));
}

#[test]
fn merge_commit_with_message_and_log() {
    let repo = diverged();
    let dir = repo.path();
    run(
        dir,
        merge(
            "feature",
            MergeMode::MergeCommit,
            Some("Join feature"),
            true,
            true,
        ),
    )
    .unwrap();
    let parents = git_trimmed(dir, &["rev-list", "--parents", "-1", "HEAD"]);
    assert_eq!(parents.split(' ').count(), 3);
    let message = git_out(dir, &["log", "-1", "--format=%B"]);
    assert!(message.starts_with("Join feature\n"), "{message}");
    assert!(message.contains("* feature:"), "{message}");
}

#[test]
fn fast_forward_only_fails_when_diverged() {
    let repo = diverged();
    let dir = repo.path();
    let head = git_trimmed(dir, &["rev-parse", "HEAD"]);
    let err = run(
        dir,
        merge("feature", MergeMode::FastForwardOnly, None, false, true),
    )
    .unwrap_err();
    assert!(
        matches!(
            &err.kind,
            ErrorKind::GitFailed { command, reason: GitFailure::Diverged, .. } if command == "merge"
        ),
        "{err:?}"
    );
    assert_eq!(git_trimmed(dir, &["rev-parse", "HEAD"]), head);
    assert!(!dir.join(".git/MERGE_HEAD").exists());
}

#[test]
fn fast_forward_only_fast_forwards() {
    let repo = repo();
    let dir = repo.path();
    git(dir, &["checkout", "-q", "-b", "feature"]);
    write(dir, "f.txt", "f\n");
    commit_all(dir, "f");
    git(dir, &["checkout", "-q", "master"]);
    run(
        dir,
        merge("feature", MergeMode::FastForwardOnly, None, false, true),
    )
    .unwrap();
    assert_eq!(
        git_trimmed(dir, &["rev-parse", "HEAD"]),
        git_trimmed(dir, &["rev-parse", "feature"])
    );
}

#[test]
fn squash_commits_once() {
    let repo = diverged();
    let dir = repo.path();
    let head = git_trimmed(dir, &["rev-parse", "HEAD"]);
    run(dir, merge("feature", MergeMode::Squash, None, false, true)).unwrap();
    let parents = git_trimmed(dir, &["rev-list", "--parents", "-1", "HEAD"]);
    assert_eq!(parents.split(' ').collect::<Vec<_>>()[1..], [head.as_str()]);
    let message = git_out(dir, &["log", "-1", "--format=%B"]);
    assert!(
        message.starts_with("Squashed commit of the following"),
        "{message}"
    );
    assert_eq!(git_out(dir, &["status", "--porcelain"]), "");
    assert!(dir.join("f.txt").exists() && dir.join("g.txt").exists());
}

#[test]
fn squash_without_commit_leaves_changes_staged() {
    let repo = diverged();
    let dir = repo.path();
    let head = git_trimmed(dir, &["rev-parse", "HEAD"]);
    run(dir, merge("feature", MergeMode::Squash, None, false, false)).unwrap();
    assert_eq!(git_trimmed(dir, &["rev-parse", "HEAD"]), head);
    assert!(git_out(dir, &["status", "--porcelain"]).contains("A  f.txt"));
}

#[test]
fn no_commit_leaves_merge_head() {
    let repo = diverged();
    let dir = repo.path();
    let head = git_trimmed(dir, &["rev-parse", "HEAD"]);
    run(
        dir,
        merge("feature", MergeMode::MergeCommit, None, false, false),
    )
    .unwrap();
    assert!(dir.join(".git/MERGE_HEAD").exists());
    assert_eq!(git_trimmed(dir, &["rev-parse", "HEAD"]), head);
}
