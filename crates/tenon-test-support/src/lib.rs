//! Helpers shared by the integration tests of the other crates. Tests use the real git CLI
//! in temporary directories; nothing here is mocked. Helpers panic on failure, which is how
//! tests fail.

#![allow(clippy::unwrap_used)]

use std::path::Path;
use std::process::Command;

/// A `git` command in `dir` with a fixed identity and config, ready to be run or extended
/// (for example with environment variables).
pub fn command(dir: &Path, args: &[&str]) -> Command {
    let mut cmd = Command::new("git");
    cmd.args(["-c", "user.name=Test", "-c", "user.email=test@example.com"])
        .args([
            "-c",
            "init.defaultBranch=master",
            "-c",
            "commit.gpgsign=false",
            "-c",
            "protocol.file.allow=always",
            // No background `git maintenance` after commits: it writes into the repository
            // while a test looks at it and keeps files open (on Windows, the temp dir).
            "-c",
            "maintenance.auto=false",
            "-c",
            "gc.auto=0",
        ])
        .args(args)
        .current_dir(dir);
    cmd
}

/// Runs git in `dir`, asserts success and returns its stdout.
pub fn git_out(dir: &Path, args: &[&str]) -> String {
    let out = command(dir, args)
        .output()
        .expect("git must be installed to run these tests");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// Runs git in `dir` and asserts success.
pub fn git(dir: &Path, args: &[&str]) {
    git_out(dir, args);
}

/// Runs git in `dir`, asserts success and returns its stdout without surrounding whitespace.
pub fn git_trimmed(dir: &Path, args: &[&str]) -> String {
    git_out(dir, args).trim().to_string()
}

/// Writes `contents` to `rel` under `dir`, creating parent directories.
pub fn write(dir: &Path, rel: &str, contents: &str) {
    let path = dir.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, contents).unwrap();
}

/// Reads `rel` under `dir` as text.
pub fn read(dir: &Path, rel: &str) -> String {
    std::fs::read_to_string(dir.join(rel)).unwrap()
}

/// A fresh temporary directory with an initialized (empty) repository.
pub fn init() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    git(tmp.path(), &["init", "-q"]);
    tmp
}

/// Stages everything and commits it.
pub fn commit_all(dir: &Path, message: &str) {
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-q", "-m", message]);
}
