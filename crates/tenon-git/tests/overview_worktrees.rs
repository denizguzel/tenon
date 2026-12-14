#![allow(clippy::unwrap_used)] // Test helpers may panic; that is how tests fail.

use tenon_git::GitRepo;
use tenon_test_support::{commit_all, git, init, write};

#[test]
fn overview_lists_linked_worktrees() {
    let dir = init();
    let p = dir.path();
    write(p, "a.txt", "a\n");
    commit_all(p, "one");
    let linked = tempfile::tempdir().unwrap();
    let linked_path = linked.path().join("wt");
    git(
        p,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "feature",
            linked_path.to_str().unwrap(),
        ],
    );

    let overview = GitRepo::discover(p).unwrap().overview().unwrap();
    assert_eq!(overview.worktrees.len(), 2);
    assert!(overview.worktrees[0].is_main && overview.worktrees[0].is_current);
    let other = &overview.worktrees[1];
    assert!(!other.is_main && !other.is_current && !other.missing);
    assert_eq!(other.branch.as_deref(), Some("feature"));

    // Seen from the linked worktree, the main one is not the current one.
    let overview = GitRepo::discover(&linked_path).unwrap().overview().unwrap();
    let current = overview.worktrees.iter().find(|w| w.is_current).unwrap();
    assert!(!current.is_main);
}
