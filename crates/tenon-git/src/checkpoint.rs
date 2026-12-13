//! Checkpoints: the worktree's files saved as a commit on no branch, to diff against
//! later. Nothing the user sees moves: the files, the index and `HEAD` stay as they are.

use std::sync::atomic::{AtomicU32, Ordering};

use tenon_model::{Checkpoint, CommitId, Error, Result};

use crate::GitRepo;
use crate::ops::{CancelToken, exec};

/// Where a worktree's checkpoint is kept. Refs under `refs/worktree/` belong to one
/// worktree, so linked worktrees do not share it; they are not fetched or pushed.
const CHECKPOINT_REF: &str = "refs/worktree/tenon/checkpoint";

/// Snapshot commits need no identity of the user's (and must not fail without one).
const IDENTITY: [(&str, &str); 4] = [
    ("GIT_AUTHOR_NAME", "Tenon"),
    ("GIT_AUTHOR_EMAIL", "tenon@localhost"),
    ("GIT_COMMITTER_NAME", "Tenon"),
    ("GIT_COMMITTER_EMAIL", "tenon@localhost"),
];

impl GitRepo {
    /// The worktree's files as they are now (tracked, modified and untracked ones, not
    /// ignored ones) as a commit that no ref points to.
    pub fn snapshot(&self) -> Result<CommitId> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        // A private index: the real one keeps what the user staged. Its name must not
        // look like git state to the watcher.
        let index = self.git_dir().join(format!(
            "tenon-snapshot-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        // Starting from the real index, `git add` only hashes what changed.
        let real = self.git_dir().join("index");
        if real.exists() {
            std::fs::copy(&real, &index).map_err(Error::internal)?;
        }
        let result = self.snapshot_with(&index.to_string_lossy());
        let _ = std::fs::remove_file(&index);
        result
    }

    fn snapshot_with(&self, index: &str) -> Result<CommitId> {
        let env = [("GIT_INDEX_FILE", index)];
        self.git_with(&["add", "--all"], &env)?;
        let tree = self.git_with(&["write-tree"], &env)?;
        let mut args = vec!["commit-tree", tree.as_str(), "-m", "Tenon checkpoint"];
        // Before the first commit there is no parent.
        let head = self.git_with(&["rev-parse", "--verify", "--quiet", "HEAD^{commit}"], &[]);
        if let Ok(head) = &head {
            args.extend(["-p", head.as_str()]);
        }
        self.git_with(&args, &IDENTITY).map(CommitId)
    }

    /// The saved checkpoint, if there is one.
    pub fn checkpoint(&self) -> Result<Option<Checkpoint>> {
        let Ok(line) = self.git_with(&["log", "-1", "--format=%H %ct", CHECKPOINT_REF, "--"], &[])
        else {
            return Ok(None);
        };
        Ok(line.split_once(' ').and_then(|(commit, time)| {
            Some(Checkpoint {
                commit: CommitId(commit.to_owned()),
                time: time.parse().ok()?,
            })
        }))
    }

    /// Saves the worktree as it is now as its checkpoint.
    pub fn set_checkpoint(&self) -> Result<Checkpoint> {
        let commit = self.snapshot()?;
        self.git_with(&["update-ref", CHECKPOINT_REF, &commit.0], &[])?;
        self.checkpoint()?
            .ok_or_else(|| Error::internal("the checkpoint was not saved"))
    }

    pub fn clear_checkpoint(&self) -> Result<()> {
        self.git_with(&["update-ref", "-d", CHECKPOINT_REF], &[])
            .map(drop)
    }

    /// The trimmed output of a git command run with `env`, or its failure.
    fn git_with(&self, args: &[&str], env: &[(&str, &str)]) -> Result<String> {
        let args: Vec<String> = args.iter().map(|arg| (*arg).to_owned()).collect();
        let env: Vec<(String, String)> = env
            .iter()
            .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
            .collect();
        let finished = exec(
            self.workdir(),
            &args,
            None,
            &env,
            &CancelToken::default(),
            &mut |_, _| {},
        )?;
        if !finished.success() {
            return Err(finished.into_error(&args[0]));
        }
        Ok(String::from_utf8_lossy(&finished.stdout).trim().to_owned())
    }
}
