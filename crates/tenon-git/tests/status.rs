#![allow(clippy::unwrap_used)] // Test helpers may panic; that is how tests fail.

use std::path::Path;
use std::process::Command;

use tenon_git::GitRepo;
use tenon_model::{ErrorKind, FileChange, Head, StatusEntry};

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

fn write(dir: &Path, rel: &str, contents: &str) {
    let path = dir.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, contents).unwrap();
}

fn entry(path: &str, staged: Option<FileChange>, unstaged: Option<FileChange>) -> StatusEntry {
    StatusEntry {
        path: path.into(),
        staged,
        unstaged,
    }
}

#[test]
fn reports_staged_unstaged_and_untracked_changes() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    git(dir, &["init", "-q"]);
    write(dir, ".gitignore", "target/\n");
    write(dir, "kept.txt", "a\n");
    write(dir, "edited.txt", "a\n");
    write(dir, "removed.txt", "a\n");
    write(
        dir,
        "moved.txt",
        "some content that is long enough to be a rename\n",
    );
    git(dir, &["add", "."]);
    git(dir, &["commit", "-q", "-m", "init"]);

    write(dir, "edited.txt", "b\n");
    std::fs::remove_file(dir.join("removed.txt")).unwrap();
    write(dir, "staged.txt", "new\n");
    git(dir, &["add", "staged.txt"]);
    write(dir, "staged.txt", "new, then edited\n");
    git(dir, &["mv", "moved.txt", "renamed.txt"]);
    write(dir, "sub/untracked.txt", "u\n");
    write(dir, "target/ignored.txt", "i\n");

    let status = GitRepo::discover(dir).unwrap().status().unwrap();

    assert_eq!(status.head, Head::Branch("master".into()));
    assert_eq!(
        status.entries,
        vec![
            entry("edited.txt", None, Some(FileChange::Modified)),
            entry("removed.txt", None, Some(FileChange::Deleted)),
            entry(
                "renamed.txt",
                Some(FileChange::Renamed {
                    from: "moved.txt".into()
                }),
                None
            ),
            entry(
                "staged.txt",
                Some(FileChange::Added),
                Some(FileChange::Modified)
            ),
            entry("sub/untracked.txt", None, Some(FileChange::Untracked)),
        ]
    );
}

#[test]
fn unborn_and_detached_heads() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    git(dir, &["init", "-q"]);
    assert_eq!(
        GitRepo::discover(dir).unwrap().head().unwrap(),
        Head::Unborn("master".into())
    );

    write(dir, "a.txt", "a\n");
    git(dir, &["add", "."]);
    git(dir, &["commit", "-q", "-m", "init"]);
    git(dir, &["checkout", "-q", "--detach"]);
    assert!(
        matches!(GitRepo::discover(dir).unwrap().head().unwrap(), Head::Detached(id) if id.len() == 40)
    );
}

#[test]
fn discovers_from_a_subdirectory() {
    let tmp = tempfile::tempdir().unwrap();
    git(tmp.path(), &["init", "-q"]);
    write(tmp.path(), "deep/er/file.txt", "x\n");
    let repo = GitRepo::discover(&tmp.path().join("deep/er")).unwrap();
    assert_eq!(
        repo.workdir().canonicalize().unwrap(),
        tmp.path().canonicalize().unwrap()
    );
}

#[test]
fn classifies_open_failures() {
    let tmp = tempfile::tempdir().unwrap();
    let err = GitRepo::discover(tmp.path()).unwrap_err();
    assert!(
        matches!(err.kind, ErrorKind::NotARepository { .. }),
        "{err}"
    );

    let err = GitRepo::discover(&tmp.path().join("gone")).unwrap_err();
    assert!(matches!(err.kind, ErrorKind::PathNotFound { .. }), "{err}");

    git(tmp.path(), &["init", "-q", "--bare", "bare.git"]);
    let err = GitRepo::discover(&tmp.path().join("bare.git")).unwrap_err();
    assert!(
        matches!(err.kind, ErrorKind::BareRepository { .. }),
        "{err}"
    );
}

#[test]
fn ignore_matcher_follows_gitignore() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    git(dir, &["init", "-q"]);
    write(dir, ".gitignore", "target/\n*.log\n");
    write(dir, "web/.gitignore", "node_modules/\n");

    let repo = GitRepo::discover(dir).unwrap();
    let mut ignore = repo.ignore_matcher().unwrap();
    assert!(ignore.is_ignored(Path::new("target"), true));
    assert!(ignore.is_ignored(Path::new("web/node_modules"), true));
    assert!(ignore.is_ignored(Path::new("web/debug.log"), false));
    assert!(!ignore.is_ignored(Path::new("web"), true));
    assert!(!ignore.is_ignored(Path::new("src"), true));
}
