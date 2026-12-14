#![allow(clippy::unwrap_used)] // Test helpers may panic; that is how tests fail.

use std::time::{SystemTime, UNIX_EPOCH};

use tenon_git::GitRepo;
use tenon_test_support::*;

#[test]
fn last_fetch_is_none_until_a_fetch_and_then_recent() {
    let repo = init();
    let dir = repo.path();
    write(dir, "a.txt", "one\n");
    commit_all(dir, "init");

    let remote = tempfile::tempdir().unwrap();
    git(remote.path(), &["init", "-q", "--bare"]);
    git(
        dir,
        &["remote", "add", "origin", remote.path().to_str().unwrap()],
    );
    // Pushing does not write `FETCH_HEAD`.
    git(dir, &["push", "-q", "-u", "origin", "master"]);

    let handle = GitRepo::discover(dir).unwrap();
    assert_eq!(handle.refs().unwrap().last_fetch, None);

    git(dir, &["fetch", "-q", "origin"]);
    let fetched = handle.refs().unwrap().last_fetch.unwrap();
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    assert!((now - fetched).abs() < 60, "{fetched} vs {now}");
}
