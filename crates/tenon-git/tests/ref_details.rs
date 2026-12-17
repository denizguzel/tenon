#![allow(clippy::unwrap_used)] // Test helpers may panic; that is how tests fail.

use tenon_git::GitRepo;
use tenon_test_support::*;

#[test]
fn details_list_commits_and_merged_branches() {
    let repo = init();
    let dir = repo.path();
    git(dir, &["checkout", "-q", "-B", "master"]);
    write(dir, "a.txt", "one\n");
    commit_all(dir, "init");
    // Merged into master and free to delete.
    git(dir, &["branch", "done"]);
    // Merged but checked out in another worktree: kept.
    git(dir, &["branch", "busy"]);
    write(dir, "a.txt", "two\n");
    commit_all(dir, "more");
    // On master's own commit: in step, not merged.
    git(dir, &["branch", "level"]);
    let wt = dir.join("wt");
    git(
        dir,
        &["worktree", "add", "-q", wt.to_str().unwrap(), "busy"],
    );
    // Not merged.
    git(dir, &["checkout", "-q", "-b", "wip"]);
    write(dir, "b.txt", "two\n");
    commit_all(dir, "wip work");
    git(dir, &["checkout", "-q", "master"]);
    git(dir, &["tag", "v1"]);
    write(dir, "a.txt", "changed\n");
    git(dir, &["stash", "push", "-q", "-m", "saved"]);

    let details = GitRepo::discover(dir).unwrap().ref_details().unwrap();
    assert_eq!(details.merged_branches, vec!["done".to_owned()]);
    let wip = details.branches.iter().find(|b| b.name == "wip").unwrap();
    assert_eq!(wip.commit.summary, "wip work");
    assert_eq!(details.tags[0].name, "v1");
    assert_eq!(details.stashes[0].name, "stash@{0}");
    assert_eq!(details.worktrees.len(), 2);
}

#[test]
fn details_of_an_unborn_branch_are_empty() {
    let repo = init();
    let details = GitRepo::discover(repo.path())
        .unwrap()
        .ref_details()
        .unwrap();
    assert!(details.branches.is_empty() && details.merged_branches.is_empty());
}
