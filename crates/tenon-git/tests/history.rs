#![allow(clippy::unwrap_used)] // Test helpers may panic; that is how tests fail.

use std::collections::HashMap;
use std::path::Path;

use tenon_git::GitRepo;
use tenon_model::{
    CommitId, ErrorKind, FileChange, FileContent, Head, LogQuery, RepoState, TreeEntryKind,
};
use tenon_test_support::{command, git_trimmed as git, init, write};

/// Commits everything with the given committer and author time.
fn commit_at(dir: &Path, message: &str, time: i64) -> CommitId {
    commit_with(dir, message, time, "-a")
}

/// Commits exactly the index (no `-a`).
fn commit_index_at(dir: &Path, message: &str, time: i64) -> CommitId {
    commit_with(dir, message, time, "--no-edit")
}

fn commit_with(dir: &Path, message: &str, time: i64, flag: &str) -> CommitId {
    let date = format!("@{time} +0000");
    let out = command(dir, &["commit", "-q", flag, "--allow-empty", "-m", message])
        .env("GIT_COMMITTER_DATE", &date)
        .env("GIT_AUTHOR_DATE", &date)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    CommitId(git(dir, &["rev-parse", "HEAD"]))
}

fn all_log(repo: &GitRepo) -> Vec<tenon_model::CommitSummary> {
    let page = repo
        .log(&LogQuery {
            limit: 1000,
            ..Default::default()
        })
        .unwrap();
    assert!(!page.has_more);
    page.commits
}

#[test]
fn log_puts_children_before_parents_despite_clock_skew() {
    let dir = init();
    let p = dir.path();
    write(p, "a", "1\n");
    git(p, &["add", "."]);
    // The root is the newest commit by the clock; its descendants are older.
    commit_at(p, "root", 9000);
    git(p, &["checkout", "-q", "-b", "side"]);
    write(p, "b", "side\n");
    git(p, &["add", "."]);
    commit_at(p, "side 1", 1000);
    commit_at(p, "side 2", 8000);
    git(p, &["checkout", "-q", "master"]);
    write(p, "c", "master\n");
    git(p, &["add", "."]);
    commit_at(p, "master 1", 500);
    let merge = {
        git(p, &["merge", "-q", "--no-ff", "-m", "merge", "side"]);
        git(p, &["rev-parse", "HEAD"])
    };
    commit_at(p, "after merge", 100);
    git(p, &["tag", "v1", &merge]);

    let repo = GitRepo::discover(p).unwrap();
    let commits = all_log(&repo);
    let position: HashMap<_, _> = commits
        .iter()
        .enumerate()
        .map(|(i, c)| (c.id.clone(), i))
        .collect();
    assert_eq!(commits.len(), 6);
    for (i, commit) in commits.iter().enumerate() {
        for parent in &commit.parents {
            assert!(
                position[parent] > i,
                "{} must come before its parent {parent}",
                commit.summary
            );
        }
    }
    let expected = git(p, &["log", "--all", "--date-order", "--format=%H"]);
    let ours: Vec<_> = commits.iter().map(|c| c.id.0.as_str()).collect();
    assert_eq!(ours, expected.lines().collect::<Vec<_>>());
    assert_eq!(commits[0].summary, "after merge");
}

#[test]
fn log_includes_all_refs_but_not_stashes() {
    let dir = init();
    let p = dir.path();
    write(p, "a", "1\n");
    git(p, &["add", "."]);
    commit_at(p, "one", 1000);
    git(p, &["checkout", "-q", "-b", "feature"]);
    commit_at(p, "only on feature", 2000);
    git(p, &["checkout", "-q", "master"]);
    git(p, &["tag", "-a", "-m", "annotated", "v1", "feature"]);
    git(p, &["branch", "-f", "feature", "master"]);
    write(p, "a", "dirty\n");
    git(p, &["stash", "push", "-q", "-m", "wip"]);

    let repo = GitRepo::discover(p).unwrap();
    let summaries: Vec<_> = all_log(&repo).into_iter().map(|c| c.summary).collect();
    // The annotated tag keeps the feature commit alive; the stash commits are not listed.
    assert_eq!(summaries, ["only on feature", "one"]);
}

#[test]
fn log_starts_only_from_filtered_refs_and_skips_hidden_ones() {
    let dir = init();
    let p = dir.path();
    write(p, "a", "1\n");
    git(p, &["add", "."]);
    commit_at(p, "base", 1000);
    git(p, &["checkout", "-q", "-b", "one"]);
    commit_at(p, "on one", 2000);
    git(p, &["checkout", "-q", "-b", "two", "master"]);
    commit_at(p, "on two", 3000);
    git(p, &["checkout", "-q", "master"]);

    let repo = GitRepo::discover(p).unwrap();
    let log = |only: &[&str], hidden: &[&str]| -> Vec<String> {
        let page = repo
            .log(&LogQuery {
                limit: 100,
                only: only.iter().map(|s| s.to_string()).collect(),
                hidden: hidden.iter().map(|s| s.to_string()).collect(),
                ..Default::default()
            })
            .unwrap();
        page.commits.into_iter().map(|c| c.summary).collect()
    };
    assert_eq!(log(&[], &[]), ["on two", "on one", "base"]);
    assert_eq!(log(&["refs/heads/one"], &[]), ["on one", "base"]);
    assert_eq!(
        log(&["refs/heads/one", "refs/heads/two"], &[]),
        ["on two", "on one", "base"]
    );
    // HEAD (master) stays even when hidden refs are left out.
    assert_eq!(log(&[], &["refs/heads/two"]), ["on one", "base"]);
    assert_eq!(
        log(
            &[],
            &["refs/heads/one", "refs/heads/two", "refs/heads/master"]
        ),
        ["base"]
    );
}

#[test]
fn log_follows_first_parents_and_finds_lost_commits() {
    let dir = init();
    let p = dir.path();
    write(p, "a", "1\n");
    git(p, &["add", "."]);
    commit_at(p, "base", 1000);
    git(p, &["checkout", "-q", "-b", "side"]);
    commit_at(p, "on side", 2000);
    git(p, &["checkout", "-q", "master"]);
    commit_at(p, "on master", 3000);
    git(p, &["merge", "-q", "--no-ff", "-m", "merge side", "side"]);
    git(p, &["branch", "-q", "-D", "side"]);

    let repo = GitRepo::discover(p).unwrap();
    let log = |first_parent: bool, reflog: bool| -> Vec<(String, usize)> {
        let page = repo
            .log(&LogQuery {
                limit: 100,
                first_parent,
                reflog,
                ..Default::default()
            })
            .unwrap();
        page.commits
            .into_iter()
            .map(|c| (c.summary, c.parents.len()))
            .collect()
    };
    let names = |log: Vec<(String, usize)>| -> Vec<String> {
        log.into_iter().map(|(name, _)| name).collect()
    };
    assert_eq!(
        names(log(false, false)),
        ["merge side", "on master", "on side", "base"]
    );
    let first = log(true, false);
    assert_eq!(
        first,
        [
            ("merge side".to_owned(), 1),
            ("on master".to_owned(), 1),
            ("base".to_owned(), 0)
        ]
    );

    // A commit only the reflog still names.
    write(p, "a", "2\n");
    commit_at(p, "amended away", 4000);
    git(p, &["reset", "-q", "--hard", "HEAD~1"]);
    assert!(!names(log(false, false)).contains(&"amended away".to_owned()));
    assert_eq!(names(log(false, true))[0], "amended away");
}

#[test]
fn log_pages_and_reports_has_more() {
    let dir = init();
    let p = dir.path();
    for i in 0..5 {
        write(p, "f", &format!("{i}\n"));
        git(p, &["add", "."]);
        commit_at(p, &format!("c{i}"), 1000 + i);
    }
    let repo = GitRepo::discover(p).unwrap();
    let page = |offset, limit| {
        repo.log(&LogQuery {
            offset,
            limit,
            ..Default::default()
        })
        .unwrap()
    };
    let titles = |page: &tenon_model::LogPage| -> Vec<String> {
        page.commits.iter().map(|c| c.summary.clone()).collect()
    };
    let first = page(0, 2);
    assert_eq!(titles(&first), ["c4", "c3"]);
    assert!(first.has_more);
    let second = page(2, 2);
    assert_eq!(titles(&second), ["c2", "c1"]);
    assert!(second.has_more);
    let last = page(4, 2);
    assert_eq!(titles(&last), ["c0"]);
    assert!(!last.has_more);
    let exact = page(3, 2);
    assert_eq!(titles(&exact), ["c1", "c0"]);
    assert!(!exact.has_more);
    assert!(page(10, 2).commits.is_empty());
}

#[test]
fn log_on_an_empty_repository_is_empty() {
    let dir = init();
    let repo = GitRepo::discover(dir.path()).unwrap();
    let page = repo
        .log(&LogQuery {
            limit: 10,
            ..Default::default()
        })
        .unwrap();
    assert!(page.commits.is_empty());
    assert!(!page.has_more);
}

#[test]
fn log_filters_by_path_and_search() {
    let dir = init();
    let p = dir.path();
    write(p, "src/lib.rs", "1\n");
    write(p, "README", "r\n");
    git(p, &["add", "."]);
    commit_at(p, "initial import", 1000);
    write(p, "README", "r2\n");
    commit_at(p, "Docs: Update readme", 2000);
    write(p, "src/lib.rs", "2\n");
    commit_at(p, "change lib", 3000);
    write(p, "src/new.rs", "n\n");
    git(p, &["add", "."]);
    commit_at(p, "add new", 4000);

    let repo = GitRepo::discover(p).unwrap();
    let log = |path: Option<&str>, search: Option<&str>| -> Vec<String> {
        repo.log(&LogQuery {
            limit: 100,
            path: path.map(Into::into),
            search: search.map(Into::into),
            ..Default::default()
        })
        .unwrap()
        .commits
        .into_iter()
        .map(|c| c.summary)
        .collect()
    };
    assert_eq!(
        log(Some("README"), None),
        ["Docs: Update readme", "initial import"]
    );
    assert_eq!(
        log(Some("src"), None),
        ["add new", "change lib", "initial import"]
    );
    assert_eq!(
        log(Some("src/lib.rs"), None),
        ["change lib", "initial import"]
    );
    assert!(log(Some("missing"), None).is_empty());

    assert_eq!(log(None, Some("UPDATE")), ["Docs: Update readme"]);
    assert_eq!(log(None, Some("test@example.com")).len(), 4);
    assert_eq!(log(None, Some("tEsT")).len(), 4);
    assert!(log(None, Some("nonsense")).is_empty());
    let head = git(p, &["rev-parse", "HEAD"]);
    assert_eq!(log(None, Some(&head[..8])), ["add new"]);
    assert_eq!(log(Some("src"), Some("lib")), ["change lib"]);

    // Paging counts only matching commits.
    let page = repo
        .log(&LogQuery {
            offset: 1,
            limit: 1,
            path: Some("src".into()),
            search: None,
            ..Default::default()
        })
        .unwrap();
    assert_eq!(page.commits[0].summary, "change lib");
    assert_eq!(page.paths, ["src"]);
    assert!(page.has_more);
}

#[test]
fn file_history_follows_renames() {
    let dir = init();
    let p = dir.path();
    let body =
        "fn main() {\n    println!(\"hello\");\n}\n// a few lines so the rename is detected\n";
    write(p, "old.rs", body);
    git(p, &["add", "."]);
    commit_at(p, "add old", 1000);
    write(p, "old.rs", &format!("{body}// more\n"));
    commit_at(p, "edit old", 2000);
    git(p, &["mv", "old.rs", "new.rs"]);
    commit_index_at(p, "rename", 3000);
    write(p, "new.rs", &format!("{body}// more\n// again\n"));
    commit_at(p, "edit new", 4000);
    // An unrelated file that reuses the old name later is not part of the history.
    write(p, "unrelated.txt", "x\n");
    git(p, &["add", "."]);
    commit_at(p, "unrelated", 5000);

    let repo = GitRepo::discover(p).unwrap();
    let page = repo
        .log(&LogQuery {
            limit: 100,
            path: Some("new.rs".into()),
            ..Default::default()
        })
        .unwrap();
    let summaries: Vec<&str> = page.commits.iter().map(|c| c.summary.as_str()).collect();
    assert_eq!(summaries, ["edit new", "rename", "edit old", "add old"]);
    assert_eq!(page.paths, ["new.rs", "new.rs", "old.rs", "old.rs"]);

    // Without a path there are no paths.
    let all = repo
        .log(&LogQuery {
            limit: 100,
            ..Default::default()
        })
        .unwrap();
    assert!(all.paths.is_empty());
}

#[test]
fn commit_details_cover_root_rename_and_unknown_ids() {
    let dir = init();
    let p = dir.path();
    let body = "line one\nline two\nline three\nline four\nline five\n";
    write(p, "old.txt", body);
    write(p, "keep.txt", "keep\n");
    write(p, "gone.txt", "gone\n");
    git(p, &["add", "."]);
    let root = commit_at(p, "root commit", 1000);

    std::fs::create_dir_all(p.join("dir")).unwrap();
    git(p, &["mv", "old.txt", "dir/new.txt"]);
    git(p, &["rm", "-q", "gone.txt"]);
    write(p, "keep.txt", "kept\n");
    write(p, "added.txt", "added\n");
    git(p, &["add", "."]);
    let second = {
        let date = "@2000 +0000";
        let out = command(p, &["commit", "-q", "-m", "second\n\nlong body"])
            .env("GIT_COMMITTER_DATE", date)
            .env("GIT_AUTHOR_DATE", date)
            .output()
            .unwrap();
        assert!(out.status.success());
        CommitId(git(p, &["rev-parse", "HEAD"]))
    };

    let repo = GitRepo::discover(p).unwrap();
    let details = repo.commit_details(&root).unwrap();
    assert!(details.parents.is_empty());
    assert_eq!(details.message, "root commit");
    let paths: Vec<_> = details
        .files
        .iter()
        .map(|f| (f.path.as_str(), f.change.clone()))
        .collect();
    assert_eq!(
        paths,
        [
            ("gone.txt", FileChange::Added),
            ("keep.txt", FileChange::Added),
            ("old.txt", FileChange::Added),
        ]
    );
    assert_eq!(details.author.name, "Test");
    assert_eq!(details.author.email, "test@example.com");
    assert_eq!(details.author.time, 1000);

    let details = repo.commit_details(&second).unwrap();
    assert_eq!(details.parents, [root]);
    assert_eq!(details.message, "second\n\nlong body");
    assert_eq!(details.committer.time, 2000);
    let paths: Vec<_> = details
        .files
        .iter()
        .map(|f| (f.path.as_str(), f.change.clone()))
        .collect();
    assert_eq!(
        paths,
        [
            ("added.txt", FileChange::Added),
            (
                "dir/new.txt",
                FileChange::Renamed {
                    from: "old.txt".into()
                }
            ),
            ("gone.txt", FileChange::Deleted),
            ("keep.txt", FileChange::Modified),
        ]
    );

    let err = repo
        .commit_details(&CommitId("0123456789abcdef0123456789abcdef01234567".into()))
        .unwrap_err();
    assert!(matches!(err.kind, ErrorKind::NotFound { .. }), "{err}");
    let err = repo
        .commit_details(&CommitId("nonsense".into()))
        .unwrap_err();
    assert!(matches!(err.kind, ErrorKind::NotFound { .. }), "{err}");
}

#[test]
fn refs_report_upstreams_remotes_tags_and_stashes() {
    let root = tempfile::tempdir().unwrap();
    let r = root.path();
    let bare = r.join("origin.git");
    let seed = r.join("seed");
    let work = r.join("work");
    std::fs::create_dir_all(&seed).unwrap();
    git(r, &["init", "-q", "--bare", "origin.git"]);
    git(&seed, &["init", "-q"]);
    write(&seed, "a", "1\n");
    git(&seed, &["add", "."]);
    commit_at(&seed, "one", 1000);
    git(&seed, &["remote", "add", "origin", bare.to_str().unwrap()]);
    git(&seed, &["push", "-q", "origin", "master"]);
    git(&seed, &["checkout", "-q", "-b", "other"]);
    commit_at(&seed, "other", 1500);
    git(&seed, &["push", "-q", "origin", "other"]);
    git(r, &["clone", "-q", bare.to_str().unwrap(), "work"]);

    // Three branches: in sync, ahead 2, and diverged (ahead 1, behind 1).
    write(&work, "a", "2\n");
    git(&work, &["branch", "synced"]);
    git(
        &work,
        &["branch", "--set-upstream-to=origin/master", "synced"],
    );
    commit_at(&work, "local 1", 2000);
    commit_at(&work, "local 2", 3000);
    git(&work, &["checkout", "-q", "-b", "diverged", "origin/other"]);
    commit_at(&work, "diverged local", 4000);
    git(&work, &["branch", "--set-upstream-to=origin/other"]);
    commit_at(&seed, "other 2", 5000);
    git(&seed, &["push", "-q", "origin", "other"]);
    git(&work, &["fetch", "-q"]);
    git(&work, &["checkout", "-q", "master"]);
    git(&work, &["branch", "gone", "master"]);
    git(&work, &["config", "branch.gone.remote", "origin"]);
    git(
        &work,
        &["config", "branch.gone.merge", "refs/heads/deleted"],
    );

    git(&work, &["tag", "light"]);
    git(&work, &["tag", "-a", "-m", "release notes", "annotated"]);
    write(&work, "a", "stash me\n");
    git(&work, &["stash", "push", "-q", "-m", "first stash"]);
    write(&work, "a", "stash me too\n");
    git(&work, &["stash", "push", "-q", "-m", "second stash"]);

    let repo = GitRepo::discover(&work).unwrap();
    let refs = repo.refs().unwrap();
    let head = git(&work, &["rev-parse", "HEAD"]);
    assert_eq!(refs.head, Head::Branch("master".into()));
    assert_eq!(refs.head_commit, Some(CommitId(head.clone())));
    assert_eq!(refs.state, RepoState::Clean);

    let names: Vec<_> = refs.branches.iter().map(|b| b.name.as_str()).collect();
    assert_eq!(names, ["diverged", "gone", "master", "synced"]);
    let branch = |name: &str| refs.branches.iter().find(|b| b.name == name).unwrap();
    assert!(branch("master").is_head);
    assert!(!branch("synced").is_head);
    assert_eq!(branch("master").target.0, head);
    let up = branch("master").upstream.clone().unwrap();
    assert_eq!(
        (up.name.as_str(), up.ahead, up.behind),
        ("origin/master", Some(2), Some(0))
    );
    let up = branch("diverged").upstream.clone().unwrap();
    assert_eq!(
        (up.name.as_str(), up.ahead, up.behind),
        ("origin/other", Some(1), Some(1))
    );
    // `diverged` never had the remote's new commit.
    assert_eq!(up.rewritten, None);
    let up = branch("synced").upstream.clone().unwrap();
    assert_eq!((up.ahead, up.behind), (Some(0), Some(0)));
    let up = branch("gone").upstream.clone().unwrap();
    assert_eq!(up.name, "origin/deleted");
    assert_eq!((up.ahead, up.behind), (None, None));

    let remote_names: Vec<_> = refs
        .remote_branches
        .iter()
        .map(|b| (b.remote.as_str(), b.name.as_str()))
        .collect();
    assert_eq!(
        remote_names,
        [("origin", "master"), ("origin", "other")],
        "origin/HEAD must be skipped"
    );
    assert_eq!(refs.remotes.len(), 1);
    assert_eq!(refs.remotes[0].name, "origin");
    assert_eq!(
        refs.remotes[0].fetch_url.as_deref(),
        Some(bare.to_str().unwrap())
    );
    assert_eq!(
        refs.remotes[0].push_url.as_deref(),
        Some(bare.to_str().unwrap())
    );

    let tags: Vec<_> = refs
        .tags
        .iter()
        .map(|t| (t.name.as_str(), t.target.0.as_str(), t.message.as_deref()))
        .collect();
    assert_eq!(
        tags,
        [
            ("annotated", head.as_str(), Some("release notes")),
            ("light", head.as_str(), None)
        ]
    );

    assert_eq!(refs.stashes.len(), 2);
    assert_eq!(refs.stashes[0].index, 0);
    assert!(
        refs.stashes[0].message.contains("second stash"),
        "{:?}",
        refs.stashes
    );
    assert!(refs.stashes[1].message.contains("first stash"));
    assert_eq!(
        refs.stashes[0].id.0,
        git(&work, &["rev-parse", "stash@{0}"])
    );
    assert_eq!(
        refs.stashes[1].id.0,
        git(&work, &["rev-parse", "stash@{1}"])
    );
    assert!(refs.stashes[0].time >= refs.stashes[1].time && refs.stashes[0].time > 1_000_000);
}

#[test]
fn refs_of_a_fresh_repository_and_detached_head() {
    let dir = init();
    let p = dir.path();
    let repo = GitRepo::discover(p).unwrap();
    let refs = repo.refs().unwrap();
    assert!(matches!(refs.head, Head::Unborn(_)));
    assert_eq!(refs.head_commit, None);
    assert!(refs.branches.is_empty() && refs.tags.is_empty() && refs.stashes.is_empty());

    write(p, "a", "1\n");
    git(p, &["add", "."]);
    let id = commit_at(p, "one", 1000);
    git(p, &["checkout", "-q", "--detach"]);
    let refs = repo.refs().unwrap();
    assert!(matches!(refs.head, Head::Detached(_)));
    assert_eq!(refs.head_commit, Some(id));
    assert!(refs.branches.iter().all(|b| !b.is_head));
}

#[test]
fn refs_report_a_merge_in_progress() {
    let dir = init();
    let p = dir.path();
    write(p, "f", "base\n");
    git(p, &["add", "."]);
    commit_at(p, "base", 1000);
    git(p, &["checkout", "-q", "-b", "other"]);
    write(p, "f", "other\n");
    commit_at(p, "other", 2000);
    git(p, &["checkout", "-q", "master"]);
    write(p, "f", "master\n");
    commit_at(p, "master", 3000);
    let out = command(p, &["merge", "other"]).output().unwrap();
    assert!(!out.status.success(), "the merge must conflict");

    let repo = GitRepo::discover(p).unwrap();
    assert_eq!(repo.refs().unwrap().state, RepoState::Merging);
    git(p, &["merge", "--abort"]);
    assert_eq!(repo.refs().unwrap().state, RepoState::Clean);
}

fn tree_repo() -> (tempfile::TempDir, CommitId) {
    let dir = init();
    let p = dir.path();
    write(p, "b.txt", "b\n");
    write(p, "A.txt", "a\n");
    write(p, "z/inner.txt", "inner\n");
    write(p, "z/deep/x.txt", "x\n");
    write(p, "a_dir/f", "f\n");
    write(p, "run.sh", "#!/bin/sh\n");
    write(p, "bin.dat", "ab\0cd");
    write(p, "latin1.txt", "");
    std::fs::write(p.join("latin1.txt"), [0xE9u8, 0xE8]).unwrap();
    git(p, &["add", "."]);
    git(p, &["update-index", "--chmod=+x", "run.sh"]);
    let blob = git(p, &["rev-parse", ":b.txt"]);
    git(
        p,
        &[
            "update-index",
            "--add",
            "--cacheinfo",
            &format!("120000,{blob},link"),
        ],
    );
    git(
        p,
        &[
            "update-index",
            "--add",
            "--cacheinfo",
            "160000,0123456789abcdef0123456789abcdef01234567,sub",
        ],
    );
    let id = commit_index_at(p, "tree", 1000);
    (dir, id)
}

#[test]
fn tree_lists_directories_first_and_knows_kinds() {
    let (dir, id) = tree_repo();
    let repo = GitRepo::discover(dir.path()).unwrap();
    let root: Vec<_> = repo
        .tree(&id, "")
        .unwrap()
        .into_iter()
        .map(|e| (e.name, e.kind))
        .collect();
    use TreeEntryKind::*;
    assert_eq!(
        root,
        [
            ("a_dir".to_string(), Directory),
            ("z".to_string(), Directory),
            ("A.txt".to_string(), File),
            ("b.txt".to_string(), File),
            ("bin.dat".to_string(), File),
            ("latin1.txt".to_string(), File),
            ("link".to_string(), Symlink),
            ("run.sh".to_string(), Executable),
            ("sub".to_string(), Submodule),
        ]
    );

    let z = repo.tree(&id, "z").unwrap();
    assert_eq!(
        z.iter().map(|e| e.path.as_str()).collect::<Vec<_>>(),
        ["z/deep", "z/inner.txt"]
    );
    assert_eq!(repo.tree(&id, "z/").unwrap(), z);
    assert_eq!(repo.tree(&id, "z/deep").unwrap()[0].path, "z/deep/x.txt");

    for bad in ["nope", "b.txt"] {
        let err = repo.tree(&id, bad).unwrap_err();
        assert!(
            matches!(err.kind, ErrorKind::NotFound { .. }),
            "{bad}: {err}"
        );
    }
}

#[test]
fn file_at_classifies_content() {
    let (dir, id) = tree_repo();
    let repo = GitRepo::discover(dir.path()).unwrap();
    assert_eq!(
        repo.file_at(&id, "z/inner.txt").unwrap(),
        FileContent::Text("inner\n".into())
    );
    assert_eq!(
        repo.file_at(&id, "bin.dat").unwrap(),
        FileContent::Binary { size: 5 }
    );
    assert_eq!(
        repo.file_at(&id, "latin1.txt").unwrap(),
        FileContent::Binary { size: 2 }
    );
    for bad in ["missing", "z", "sub"] {
        let err = repo.file_at(&id, bad).unwrap_err();
        assert!(
            matches!(err.kind, ErrorKind::NotFound { .. }),
            "{bad}: {err}"
        );
    }

    let big = tempfile::tempdir().unwrap();
    let p = big.path();
    git(p, &["init", "-q"]);
    let size = 10 * 1024 * 1024 + 1;
    std::fs::write(p.join("big.txt"), vec![b'a'; size]).unwrap();
    git(p, &["add", "."]);
    let id = commit_at(p, "big", 1000);
    let repo = GitRepo::discover(p).unwrap();
    assert_eq!(
        repo.file_at(&id, "big.txt").unwrap(),
        FileContent::TooLarge { size: size as u64 }
    );
}

#[test]
fn blame_attributes_lines_to_commits_and_the_worktree() {
    let dir = init();
    let p = dir.path();
    write(p, "f.txt", "one\ntwo\nthree\n");
    git(p, &["add", "."]);
    let first = commit_at(p, "first", 1000);
    write(p, "f.txt", "one\nTWO\nthree\nfour\n");
    let second = commit_at(p, "second", 2000);

    let repo = GitRepo::discover(p).unwrap();
    let blame = repo.blame("f.txt", Some(&second)).unwrap();
    assert_eq!(blame.lines, ["one", "TWO", "three", "four"]);
    let hunks: Vec<_> = blame
        .hunks
        .iter()
        .map(|h| (h.start, h.len, h.commit.clone(), h.summary.as_str()))
        .collect();
    assert_eq!(
        hunks,
        [
            (0, 1, first.clone(), "first"),
            (1, 1, second.clone(), "second"),
            (2, 1, first.clone(), "first"),
            (3, 1, second.clone(), "second"),
        ]
    );
    assert_eq!(blame.hunks[0].author.name, "Test");
    assert_eq!(blame.hunks[0].author.email, "test@example.com");
    assert_eq!(blame.hunks[0].author.time, 1000);

    let old = repo.blame("f.txt", Some(&first)).unwrap();
    assert_eq!(old.lines.len(), 3);
    assert_eq!(old.hunks.len(), 1);
    assert_eq!(old.hunks[0].len, 3);

    // Uncommitted changes belong to the all-zero id.
    write(p, "f.txt", "one\nTWO\nthree\nfour\nfive\n");
    let worktree = repo.blame("f.txt", None).unwrap();
    assert_eq!(worktree.lines.len(), 5);
    let last = worktree.hunks.last().unwrap();
    assert_eq!((last.start, last.len), (4, 1));
    assert!(last.commit.0.bytes().all(|b| b == b'0'));
    assert_eq!(
        worktree.hunks.iter().map(|h| h.len).sum::<u32>(),
        5,
        "every line belongs to exactly one hunk"
    );

    let err = repo.blame("missing.txt", Some(&second)).unwrap_err();
    assert!(matches!(err.kind, ErrorKind::NotFound { .. }), "{err}");
}

#[test]
fn topological_order_keeps_a_branch_together() {
    let dir = init();
    let p = dir.path();
    write(p, "a", "1\n");
    git(p, &["add", "."]);
    commit_at(p, "base", 1000);
    git(p, &["branch", "side"]);
    commit_at(p, "main 1", 2000);
    git(p, &["checkout", "-q", "side"]);
    commit_at(p, "side 1", 3000);
    commit_at(p, "side 2", 4000);
    git(p, &["checkout", "-q", "-"]);
    commit_at(p, "main 2", 5000);
    let repo = GitRepo::discover(p).unwrap();
    let messages = |order| -> Vec<String> {
        repo.log(&LogQuery {
            limit: 100,
            order,
            ..Default::default()
        })
        .unwrap()
        .commits
        .into_iter()
        .map(|c| c.summary)
        .collect()
    };
    assert_eq!(
        messages(tenon_model::LogOrder::Date),
        ["main 2", "side 2", "side 1", "main 1", "base"]
    );
    let topo = messages(tenon_model::LogOrder::Topological);
    let side = topo.iter().position(|m| m == "side 2").unwrap();
    assert_eq!(topo[side + 1], "side 1", "{topo:?}");
    let main = topo.iter().position(|m| m == "main 2").unwrap();
    assert_eq!(topo[main + 1], "main 1", "{topo:?}");
    assert_eq!(topo.last().map(String::as_str), Some("base"));
}

#[test]
fn overview_and_statistics() {
    let dir = init();
    let p = dir.path();
    let empty = GitRepo::discover(p).unwrap();
    assert_eq!(empty.overview().unwrap().commits, 0);
    assert!(empty.statistics(None, None).unwrap().authors.is_empty());

    // 2024-01-15, 2024-01-20 and 2024-03-02 (UTC), by two authors.
    let commit = |message: &str, time: i64, name: &str, email: &str| {
        let date = format!("@{time} +0000");
        let out = command(p, &["commit", "-q", "--allow-empty", "-m", message])
            .env("GIT_AUTHOR_DATE", &date)
            .env("GIT_COMMITTER_DATE", &date)
            .env("GIT_AUTHOR_NAME", name)
            .env("GIT_AUTHOR_EMAIL", email)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
    };
    commit("one", 1_705_276_800, "Ada Lovelace", "ada@example.com");
    commit("two", 1_705_708_800, "Grace Hopper", "grace@example.com");
    git(p, &["tag", "v1"]);
    commit("three", 1_709_337_600, "Ada Lovelace", "ADA@example.com");
    git(p, &["branch", "old", "HEAD~2"]);
    write(p, "dirty.txt", "x\n");

    let repo = GitRepo::discover(p).unwrap();
    let overview = repo.overview().unwrap();
    assert_eq!(overview.commits, 3);
    assert_eq!(overview.uncommitted, 1);
    assert_eq!(overview.first_commit.map(|s| s.time), Some(1_705_276_800));
    assert_eq!(overview.last_commit.map(|s| s.time), Some(1_709_337_600));
    let recent: Vec<_> = overview.recent.iter().map(|c| c.summary.as_str()).collect();
    assert_eq!(recent, ["three", "two", "one"]);
    let branches: Vec<_> = overview.branches.iter().map(|b| b.name.as_str()).collect();
    assert_eq!(branches, ["master", "old"]);
    assert_eq!(overview.tags[0].name, "v1");
    assert_eq!(overview.tags[0].commit.summary, "two");

    let stats = repo.statistics(None, None).unwrap();
    let authors: Vec<_> = stats
        .authors
        .iter()
        .map(|a| (a.name.as_str(), a.commits))
        .collect();
    assert_eq!(authors, [("Ada Lovelace", 2), ("Grace Hopper", 1)]);
    let jan = tenon_git::month_index(1_705_276_800);
    let monthly: Vec<_> = stats
        .monthly
        .iter()
        .map(|m| (m.month - jan, m.author, m.commits))
        .collect();
    assert_eq!(monthly, [(0, 0, 1), (0, 1, 1), (2, 0, 1)]);

    // Only February and later.
    let march = repo.statistics(Some(1_706_745_600), None).unwrap();
    assert_eq!(march.authors.len(), 1);
    assert_eq!(march.authors[0].commits, 1);
}

/// A repository with four commits by two authors at known times:
/// ann: `a.rs` (1000), bob: `b.md` (2000), ann: `src/c.RS` and `b.md` edit (3000),
/// bob: `a.rs` edit adding "needle" (4000).
fn filter_repo() -> tempfile::TempDir {
    let dir = init();
    let p = dir.path();
    let commit = |name: &str, email: &str, message: &str, time: i64| {
        let date = format!("@{time} +0000");
        let out = command(p, &["commit", "-q", "-m", message])
            .env("GIT_AUTHOR_NAME", name)
            .env("GIT_AUTHOR_EMAIL", email)
            .env("GIT_AUTHOR_DATE", &date)
            .env("GIT_COMMITTER_DATE", &date)
            .output()
            .unwrap();
        assert!(out.status.success());
    };
    write(p, "a.rs", "fn a() {}\n");
    git(p, &["add", "."]);
    commit("Ann", "ann@example.com", "first", 1000);
    write(p, "b.md", "# b\n");
    git(p, &["add", "."]);
    commit("Bob", "bob@example.com", "second", 2000);
    write(p, "src/c.RS", "fn c() {}\n");
    write(p, "b.md", "# b\nmore\n");
    git(p, &["add", "."]);
    commit("Ann", "ANN@example.com", "third", 3000);
    write(p, "a.rs", "fn a() {}\n// needle\n");
    git(p, &["add", "."]);
    commit("Bob", "bob@example.com", "fourth", 4000);
    dir
}

fn summaries(repo: &GitRepo, query: LogQuery) -> Vec<String> {
    let page = repo
        .log(&LogQuery {
            limit: 100,
            ..query
        })
        .unwrap();
    page.commits.into_iter().map(|c| c.summary).collect()
}

#[test]
fn log_filters_by_author_name_or_email() {
    let dir = filter_repo();
    let repo = GitRepo::discover(dir.path()).unwrap();
    let by = |authors: &[&str]| {
        summaries(
            &repo,
            LogQuery {
                authors: authors.iter().map(|a| a.to_string()).collect(),
                ..Default::default()
            },
        )
    };
    assert_eq!(by(&["ann@example.com"]), ["third", "first"]);
    assert_eq!(by(&["bob"]), ["fourth", "second"]);
    assert_eq!(by(&["Ann", "bob@example.com"]).len(), 4);
    assert!(by(&["nobody"]).is_empty());
}

#[test]
fn log_filters_by_author_time() {
    let dir = filter_repo();
    let repo = GitRepo::discover(dir.path()).unwrap();
    let between = |since, until| {
        summaries(
            &repo,
            LogQuery {
                since,
                until,
                ..Default::default()
            },
        )
    };
    assert_eq!(between(Some(2000), Some(3000)), ["third", "second"]);
    assert_eq!(between(Some(3001), None), ["fourth"]);
    assert_eq!(between(None, Some(999)), Vec::<String>::new());
}

#[test]
fn log_filters_by_file_type_and_pages() {
    let dir = filter_repo();
    let repo = GitRepo::discover(dir.path()).unwrap();
    let of = |types: &[&str], offset, limit| {
        let page = repo
            .log(&LogQuery {
                offset,
                limit,
                file_types: types.iter().map(|t| t.to_string()).collect(),
                ..Default::default()
            })
            .unwrap();
        (
            page.commits
                .into_iter()
                .map(|c| c.summary)
                .collect::<Vec<_>>(),
            page.has_more,
        )
    };
    // Case-insensitive, with or without the dot.
    assert_eq!(of(&["rs"], 0, 10).0, ["fourth", "third", "first"]);
    assert_eq!(of(&[".md"], 0, 10).0, ["third", "second"]);
    assert_eq!(of(&["md", "rs"], 0, 10).0.len(), 4);
    assert_eq!(of(&["toml"], 0, 10).0, Vec::<String>::new());
    // Paging counts matches only.
    assert_eq!(of(&["rs"], 1, 1), (vec!["third".to_owned()], true));
    assert_eq!(of(&["rs"], 2, 5), (vec!["first".to_owned()], false));
}

#[test]
fn log_searches_diffs() {
    let dir = filter_repo();
    let repo = GitRepo::discover(dir.path()).unwrap();
    let find = |text: &str, search_in, extra: LogQuery| {
        summaries(
            &repo,
            LogQuery {
                search: Some(text.to_owned()),
                search_in,
                ..extra
            },
        )
    };
    use tenon_model::LogSearchIn::{Diff, Message};
    assert_eq!(find("NEEDLE", Diff, Default::default()), ["fourth"]);
    // The message search does not see diffs, and the diff search does not see messages.
    assert!(find("needle", Message, Default::default()).is_empty());
    assert!(find("fourth", Diff, Default::default()).is_empty());
    // Other filters still apply.
    let ann = LogQuery {
        authors: vec!["ann".into()],
        ..Default::default()
    };
    assert!(find("needle", Diff, ann).is_empty());
    let rs = LogQuery {
        file_types: vec!["rs".into()],
        ..Default::default()
    };
    assert_eq!(find("fn ", Diff, rs), ["third", "first"]);
    // A regex-looking text is literal.
    assert!(find("fn .*", Diff, Default::default()).is_empty());
}

#[test]
fn log_authors_counts_by_email_ignoring_case() {
    let dir = filter_repo();
    let repo = GitRepo::discover(dir.path()).unwrap();
    let authors = repo.log_authors().unwrap();
    let counts: Vec<(&str, u32)> = authors
        .iter()
        .map(|a| (a.name.as_str(), a.commits))
        .collect();
    assert_eq!(counts, [("Bob", 2), ("Ann", 2)]);
    let empty = init();
    assert!(
        GitRepo::discover(empty.path())
            .unwrap()
            .log_authors()
            .unwrap()
            .is_empty()
    );
}
