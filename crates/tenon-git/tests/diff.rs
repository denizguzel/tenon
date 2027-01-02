#![allow(clippy::unwrap_used)] // Test helpers may panic; that is how tests fail.

use tenon_git::{CancelToken, GitRepo};
use tenon_model::{
    CommitId, DiffContent, DiffOptions, DiffTarget, ErrorKind, FileDiff, Operation, PatchTarget,
};
use tenon_test_support::*;

fn diff(dir: &std::path::Path, target: DiffTarget) -> FileDiff {
    GitRepo::discover(dir)
        .unwrap()
        .diff(&target, &DiffOptions::default())
        .unwrap()
}

fn patch_of(diff: FileDiff) -> String {
    match diff.content {
        DiffContent::Text { patch } => patch,
        other => panic!("expected a text diff, got {other:?}"),
    }
}

fn apply(dir: &std::path::Path, patch: String, target: PatchTarget, reverse: bool) {
    GitRepo::discover(dir)
        .unwrap()
        .run(
            &Operation::ApplyPatch {
                patch,
                target,
                reverse,
            },
            &CancelToken::default(),
            &mut |_| {},
        )
        .unwrap();
}

fn numbered(n: usize, changed: &[usize]) -> String {
    (1..=n)
        .map(|i| {
            if changed.contains(&i) {
                format!("changed {i}\n")
            } else {
                format!("line {i}\n")
            }
        })
        .collect()
}

/// Keeps the file header and only the `keep`th hunk (0-based) of a patch.
fn only_hunk(patch: &str, keep: usize) -> String {
    let mut out = String::new();
    let mut hunk = None;
    for line in patch.split_inclusive('\n') {
        if line.starts_with("@@ ") {
            hunk = Some(hunk.map_or(0, |h| h + 1));
        }
        if hunk.is_none() || hunk == Some(keep) {
            out.push_str(line);
        }
    }
    out
}

#[test]
fn unstaged_diff_is_a_git_style_patch() {
    let repo = init();
    let dir = repo.path();
    write(dir, "a.txt", "one\ntwo\nthree\n");
    commit_all(dir, "init");
    write(dir, "a.txt", "one\n2\nthree\n");

    let result = diff(
        dir,
        DiffTarget::Unstaged {
            path: "a.txt".into(),
        },
    );
    assert_eq!((result.path.as_str(), &result.old_path), ("a.txt", &None));
    let patch = patch_of(result);
    assert!(patch.starts_with("diff --git a/a.txt b/a.txt\n"), "{patch}");
    assert!(patch.contains("\n--- a/a.txt\n+++ b/a.txt\n@@ -1,3 +1,3 @@"));
    assert!(patch.contains("\n-two\n+2\n"));
}

#[test]
fn staged_and_unborn_staged() {
    let repo = init();
    let dir = repo.path();
    write(dir, "a.txt", "one\n");
    git(dir, &["add", "a.txt"]);
    let patch = patch_of(diff(
        dir,
        DiffTarget::Staged {
            path: "a.txt".into(),
        },
    ));
    assert!(patch.contains("new file mode 100644"), "{patch}");
    assert!(patch.contains("--- /dev/null\n+++ b/a.txt\n@@ -0,0 +1 @@\n+one\n"));

    git(dir, &["commit", "-q", "-m", "init"]);
    write(dir, "a.txt", "one\ntwo\n");
    git(dir, &["add", "a.txt"]);
    write(dir, "a.txt", "worktree only\n");
    let patch = patch_of(diff(
        dir,
        DiffTarget::Staged {
            path: "a.txt".into(),
        },
    ));
    assert!(
        patch.contains("+two") && !patch.contains("worktree only"),
        "{patch}"
    );
}

#[test]
fn untracked_file_is_entirely_added() {
    let repo = init();
    let dir = repo.path();
    write(dir, "tracked.txt", "x\n");
    commit_all(dir, "init");
    write(dir, "dir/new.txt", "a\nb\n");

    let patch = patch_of(diff(
        dir,
        DiffTarget::Unstaged {
            path: "dir/new.txt".into(),
        },
    ));
    assert!(
        patch.starts_with("diff --git a/dir/new.txt b/dir/new.txt\nnew file mode 100644\n"),
        "{patch}"
    );
    assert!(patch.contains("--- /dev/null\n+++ b/dir/new.txt\n@@ -0,0 +1,2 @@\n+a\n+b\n"));

    let err = GitRepo::discover(dir)
        .unwrap()
        .diff(
            &DiffTarget::Unstaged {
                path: "nope.txt".into(),
            },
            &DiffOptions::default(),
        )
        .unwrap_err();
    assert!(matches!(err.kind, tenon_model::ErrorKind::NotFound { .. }));
}

#[test]
fn deleted_file_in_worktree() {
    let repo = init();
    let dir = repo.path();
    write(dir, "gone.txt", "bye\n");
    commit_all(dir, "init");
    std::fs::remove_file(dir.join("gone.txt")).unwrap();
    let patch = patch_of(diff(
        dir,
        DiffTarget::Unstaged {
            path: "gone.txt".into(),
        },
    ));
    assert!(patch.contains("deleted file mode 100644"), "{patch}");
    assert!(patch.contains("+++ /dev/null"));
}

#[test]
fn commit_diff_with_rename_root_and_merge() {
    let repo = init();
    let dir = repo.path();
    let body = "a fairly long line of content\n".repeat(10);
    write(dir, "old.txt", &body);
    commit_all(dir, "root");
    let root = git_out(dir, &["rev-parse", "HEAD"]).trim().to_owned();
    git(dir, &["mv", "old.txt", "new.txt"]);
    write(dir, "new.txt", &format!("{body}extra\n"));
    commit_all(dir, "rename");
    let id = CommitId(git_out(dir, &["rev-parse", "HEAD"]).trim().to_owned());

    let result = diff(
        dir,
        DiffTarget::Commit {
            id: id.clone(),
            path: "new.txt".into(),
        },
    );
    assert_eq!(result.old_path.as_deref(), Some("old.txt"));
    let patch = patch_of(result);
    assert!(
        patch.contains("rename from old.txt\nrename to new.txt"),
        "{patch}"
    );
    assert!(patch.contains("+extra"));
    assert!(
        !patch.contains("+a fairly long"),
        "must be a rename, not an add"
    );

    let patch = patch_of(diff(
        dir,
        DiffTarget::Commit {
            id: CommitId(root),
            path: "old.txt".into(),
        },
    ));
    assert!(
        patch.contains("new file mode") && patch.contains("@@ -0,0 +1,10 @@"),
        "{patch}"
    );
}

#[test]
fn binary_and_too_large() {
    let repo = init();
    let dir = repo.path();
    std::fs::write(dir.join("bin.dat"), b"abc\0def").unwrap();
    commit_all(dir, "init");
    std::fs::write(dir.join("bin.dat"), b"abc\0xyz").unwrap();
    let result = diff(
        dir,
        DiffTarget::Unstaged {
            path: "bin.dat".into(),
        },
    );
    assert_eq!(result.content, DiffContent::Binary);

    std::fs::write(dir.join("untracked.bin"), b"\0\0\0").unwrap();
    let result = diff(
        dir,
        DiffTarget::Unstaged {
            path: "untracked.bin".into(),
        },
    );
    assert_eq!(result.content, DiffContent::Binary);

    let big = vec![b'x'; 11 * 1024 * 1024];
    std::fs::write(dir.join("big.txt"), &big).unwrap();
    let result = diff(
        dir,
        DiffTarget::Unstaged {
            path: "big.txt".into(),
        },
    );
    assert_eq!(
        result.content,
        DiffContent::TooLarge {
            old_size: 0,
            new_size: big.len() as u64
        }
    );
}

#[test]
fn sides_of_a_binary_change() {
    let repo = init();
    let dir = repo.path();
    std::fs::write(dir.join("logo.png"), b"one\0").unwrap();
    commit_all(dir, "init");
    let first = CommitId(git_out(dir, &["rev-parse", "HEAD"]).trim().to_owned());
    std::fs::write(dir.join("logo.png"), b"two\0").unwrap();
    git(dir, &["add", "logo.png"]);
    std::fs::write(dir.join("logo.png"), b"three\0").unwrap();
    let git_repo = GitRepo::discover(dir).unwrap();
    let sides = |target: DiffTarget| git_repo.diff_sides(&target, None).unwrap();
    let path = || "logo.png".to_owned();

    let unstaged = sides(DiffTarget::Unstaged { path: path() });
    assert_eq!(unstaged.old.as_deref(), Some(&b"two\0"[..]));
    assert_eq!(unstaged.new.as_deref(), Some(&b"three\0"[..]));
    let staged = sides(DiffTarget::Staged { path: path() });
    assert_eq!(staged.old.as_deref(), Some(&b"one\0"[..]));
    assert_eq!(staged.new.as_deref(), Some(&b"two\0"[..]));
    // The root commit has nothing before it.
    let root = sides(DiffTarget::Commit {
        id: first,
        path: path(),
    });
    assert_eq!(root.old, None);
    assert_eq!(root.new.as_deref(), Some(&b"one\0"[..]));
}

#[test]
fn no_trailing_newline_marker() {
    let repo = init();
    let dir = repo.path();
    write(dir, "a.txt", "one\ntwo");
    commit_all(dir, "init");
    write(dir, "a.txt", "one\ntwo\nthree");
    let patch = patch_of(diff(
        dir,
        DiffTarget::Unstaged {
            path: "a.txt".into(),
        },
    ));
    assert_eq!(
        patch.matches("\\ No newline at end of file").count(),
        2,
        "{patch}"
    );
    assert!(patch.ends_with("\\ No newline at end of file\n"));
}

#[test]
fn context_lines_and_ignore_whitespace() {
    let repo = init();
    let dir = repo.path();
    write(dir, "a.txt", &numbered(30, &[]));
    commit_all(dir, "init");
    write(dir, "a.txt", &numbered(30, &[15]));
    let repo = GitRepo::discover(dir).unwrap();
    let target = DiffTarget::Unstaged {
        path: "a.txt".into(),
    };

    let opts = DiffOptions {
        context_lines: 1,
        ignore_whitespace: false,
    };
    let DiffContent::Text { patch } = repo.diff(&target, &opts).unwrap().content else {
        panic!()
    };
    assert!(patch.contains("@@ -14,3 +14,3 @@"), "{patch}");

    write(
        dir,
        "a.txt",
        &numbered(30, &[]).replace("line 15\n", "line  15 \n"),
    );
    assert!(
        repo.diff(&target, &DiffOptions::default())
            .unwrap()
            .content
            .is_text()
    );
    let opts = DiffOptions {
        context_lines: 3,
        ignore_whitespace: true,
    };
    assert_eq!(
        repo.diff(&target, &opts).unwrap().content,
        DiffContent::Unchanged
    );
}

trait IsText {
    fn is_text(&self) -> bool;
}
impl IsText for DiffContent {
    fn is_text(&self) -> bool {
        matches!(self, DiffContent::Text { .. })
    }
}

#[test]
fn applying_one_unstaged_hunk_stages_exactly_that_hunk() {
    let repo = init();
    let dir = repo.path();
    write(dir, "a.txt", &numbered(40, &[]));
    commit_all(dir, "init");
    write(dir, "a.txt", &numbered(40, &[3, 35]));

    let patch = patch_of(diff(
        dir,
        DiffTarget::Unstaged {
            path: "a.txt".into(),
        },
    ));
    assert_eq!(patch.matches("\n@@ ").count(), 2, "{patch}");
    apply(dir, only_hunk(&patch, 1), PatchTarget::Index, false);

    let staged = patch_of(diff(
        dir,
        DiffTarget::Staged {
            path: "a.txt".into(),
        },
    ));
    assert!(
        staged.contains("+changed 35") && !staged.contains("changed 3\n"),
        "{staged}"
    );
    let unstaged = patch_of(diff(
        dir,
        DiffTarget::Unstaged {
            path: "a.txt".into(),
        },
    ));
    assert!(
        unstaged.contains("+changed 3\n") && !unstaged.contains("changed 35"),
        "{unstaged}"
    );

    // Reverse-applying a staged hunk unstages it.
    apply(dir, only_hunk(&staged, 0), PatchTarget::Index, true);
    let result = diff(
        dir,
        DiffTarget::Staged {
            path: "a.txt".into(),
        },
    );
    assert_eq!(result.content, DiffContent::Unchanged);
}

#[test]
fn zero_context_patch_applies_a_single_line() {
    let repo = init();
    let dir = repo.path();
    write(dir, "a.txt", &numbered(10, &[]));
    commit_all(dir, "init");
    write(dir, "a.txt", &numbered(10, &[2, 8]));
    let git_repo = GitRepo::discover(dir).unwrap();
    let opts = DiffOptions {
        context_lines: 0,
        ignore_whitespace: false,
    };
    let DiffContent::Text { patch } = git_repo
        .diff(
            &DiffTarget::Unstaged {
                path: "a.txt".into(),
            },
            &opts,
        )
        .unwrap()
        .content
    else {
        panic!()
    };
    apply(dir, only_hunk(&patch, 1), PatchTarget::Index, false);
    assert_eq!(
        git_out(dir, &["diff", "--cached", "--numstat"]).trim(),
        "1\t1\ta.txt"
    );
}

#[test]
fn applying_a_patch_to_the_worktree_in_reverse_discards_it() {
    let repo = init();
    let dir = repo.path();
    write(dir, "a.txt", "one\n");
    commit_all(dir, "init");
    write(dir, "a.txt", "two\n");
    let patch = patch_of(diff(
        dir,
        DiffTarget::Unstaged {
            path: "a.txt".into(),
        },
    ));
    apply(dir, patch, PatchTarget::Worktree, true);
    assert_eq!(read(dir, "a.txt"), "one\n");
}

#[test]
fn typical_file_diff_is_fast() {
    let repo = init();
    let dir = repo.path();
    write(dir, "a.rs", &numbered(500, &[]));
    commit_all(dir, "init");
    write(dir, "a.rs", &numbered(500, &[100, 400]));
    let git_repo = GitRepo::discover(dir).unwrap();
    let target = DiffTarget::Unstaged {
        path: "a.rs".into(),
    };
    git_repo.diff(&target, &DiffOptions::default()).unwrap();
    let start = std::time::Instant::now();
    for _ in 0..10 {
        git_repo.diff(&target, &DiffOptions::default()).unwrap();
    }
    eprintln!("diff latency: {:?} per call", start.elapsed() / 10);
}

#[test]
fn a_mode_change_alone_keeps_its_header() {
    let repo = init();
    let dir = repo.path();
    write(dir, "run.sh", "echo hi\n");
    commit_all(dir, "script");
    git(dir, &["update-index", "--chmod=+x", "run.sh"]);
    let patch = patch_of(diff(
        dir,
        DiffTarget::Staged {
            path: "run.sh".into(),
        },
    ));
    assert!(
        patch.contains("old mode 100644\nnew mode 100755"),
        "{patch}"
    );
    assert!(!patch.contains("@@"));
}

#[test]
fn lfs_pointers_are_read_from_the_local_store() {
    let repo = init();
    let dir = repo.path();
    // A pointer as Git LFS writes it, and its object where Git LFS keeps it.
    let content = b"real picture bytes";
    let oid = "4d7a214614ab2935c943f9e0ff69d22eadbb8f32b1258daaa5e2ca24d17e2393";
    let pointer = format!(
        "version https://git-lfs.github.com/spec/v1\noid sha256:{oid}\nsize {}\n",
        content.len()
    );
    write(dir, "logo.png", &pointer);
    commit_all(dir, "logo");
    let store = dir
        .join(".git/lfs/objects")
        .join(&oid[..2])
        .join(&oid[2..4]);
    std::fs::create_dir_all(&store).unwrap();
    std::fs::write(store.join(oid), content).unwrap();
    let id = git_trimmed(dir, &["rev-parse", "HEAD"]);
    let sides = GitRepo::discover(dir)
        .unwrap()
        .diff_sides(
            &DiffTarget::Commit {
                id: CommitId(id),
                path: "logo.png".into(),
            },
            None,
        )
        .unwrap();
    assert_eq!(sides.new.as_deref(), Some(&content[..]));
    // Without the object, the pointer itself.
    std::fs::remove_file(store.join(oid)).unwrap();
    let id = git_trimmed(dir, &["rev-parse", "HEAD"]);
    let sides = GitRepo::discover(dir)
        .unwrap()
        .diff_sides(
            &DiffTarget::Commit {
                id: CommitId(id),
                path: "logo.png".into(),
            },
            None,
        )
        .unwrap();
    assert_eq!(sides.new.as_deref(), Some(pointer.as_bytes()));
}

#[test]
fn a_cancelled_diff_stops() {
    let repo = init();
    write(repo.path(), "a.txt", "one\n");
    commit_all(repo.path(), "one");
    write(repo.path(), "a.txt", "two\n");
    let cancel = CancelToken::default();
    cancel.cancel();
    let error = GitRepo::discover(repo.path())
        .unwrap()
        .diff_cancellable(
            &DiffTarget::Unstaged {
                path: "a.txt".into(),
            },
            &DiffOptions::default(),
            &cancel,
        )
        .unwrap_err();
    assert_eq!(error.kind, ErrorKind::Cancelled);
}

#[test]
fn a_moved_submodule_shows_its_commits() {
    let library = init();
    write(library.path(), "lib.txt", "one\n");
    commit_all(library.path(), "one");
    write(library.path(), "lib.txt", "two\n");
    commit_all(library.path(), "two");
    let repo = init();
    let dir = repo.path();
    let url = library.path().to_str().unwrap();
    git(
        dir,
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            "-q",
            url,
            "lib",
        ],
    );
    git(&dir.join("lib"), &["checkout", "-q", "HEAD~1"]);
    commit_all(dir, "add lib");
    git(&dir.join("lib"), &["checkout", "-q", "-"]);
    let patch = patch_of(diff(dir, DiffTarget::Unstaged { path: "lib".into() }));
    assert!(patch.contains("-Subproject commit "), "{patch}");
    assert!(patch.contains("+Subproject commit "), "{patch}");
}
