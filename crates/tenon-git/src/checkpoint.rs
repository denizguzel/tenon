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
        let scratch = Scratch::new(self)?;
        scratch.copy_index(self)?;
        self.snapshot_with(&scratch.index)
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

    /// How many files differ between the checkpoint and the worktree as it is now
    /// (untracked files included), or `None` without a checkpoint. Meant to be asked
    /// often: the snapshot it takes is a tree written to a scratch object directory that
    /// is deleted afterwards, so it leaves nothing behind in the repository.
    pub fn checkpoint_changes(&self) -> Result<Option<u32>> {
        let Some(checkpoint) = self.checkpoint()? else {
            return Ok(None);
        };
        let scratch = Scratch::new(self)?;
        scratch.copy_index(self)?;
        let objects = scratch.objects()?;
        let env = [
            ("GIT_INDEX_FILE", scratch.index.as_str()),
            ("GIT_OBJECT_DIRECTORY", objects.as_str()),
            (
                "GIT_ALTERNATE_OBJECT_DIRECTORIES",
                scratch.alternates.as_str(),
            ),
        ];
        self.git_with(&["add", "--all"], &env)?;
        let tree = self.git_with(&["write-tree"], &env)?;
        let names = self.git_with(
            &[
                "diff-tree",
                "-r",
                "-z",
                "--name-only",
                "--no-renames",
                &checkpoint.commit.0,
                &tree,
            ],
            &env,
        )?;
        Ok(Some(
            names.split('\0').filter(|name| !name.is_empty()).count() as u32,
        ))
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
    pub(crate) fn git_with(&self, args: &[&str], env: &[(&str, &str)]) -> Result<String> {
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

/// Files for one snapshot next to the repository's own: a private index (the real one
/// keeps what the user staged) and, when asked for, an object directory of its own.
/// Their names must not look like git state to the watcher. Removed on drop.
pub(crate) struct Scratch {
    pub(crate) index: String,
    objects: std::path::PathBuf,
    /// The repository's object directory, quoted for `GIT_ALTERNATE_OBJECT_DIRECTORIES`.
    pub(crate) alternates: String,
}

impl Scratch {
    pub(crate) fn new(repo: &GitRepo) -> Result<Self> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!(
            "tenon-snapshot-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        let objects =
            std::path::absolute(repo.common_dir().join("objects")).map_err(Error::internal)?;
        Ok(Self {
            index: repo.git_dir().join(&name).to_string_lossy().into_owned(),
            objects: repo.git_dir().join(format!("{name}-objects")),
            alternates: quoted(&objects.to_string_lossy()),
        })
    }

    /// Starting from the real index, `git add` only hashes what changed.
    fn copy_index(&self, repo: &GitRepo) -> Result<()> {
        let real = repo.git_dir().join("index");
        if real.exists() {
            std::fs::copy(&real, &self.index).map_err(Error::internal)?;
        }
        Ok(())
    }

    /// Creates the scratch object directory and returns its path.
    pub(crate) fn objects(&self) -> Result<String> {
        std::fs::create_dir_all(&self.objects).map_err(Error::internal)?;
        Ok(self.objects.to_string_lossy().into_owned())
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.index);
        let _ = std::fs::remove_dir_all(&self.objects);
    }
}

/// A path as a C-style quoted entry of `GIT_ALTERNATE_OBJECT_DIRECTORIES`, so that the
/// list separator (`:`, or `;` on Windows) and backslashes in it are taken literally.
fn quoted(path: &str) -> String {
    let mut quoted = String::with_capacity(path.len() + 2);
    quoted.push('"');
    for c in path.chars() {
        if matches!(c, '"' | '\\') {
            quoted.push('\\');
        }
        quoted.push(c);
    }
    quoted.push('"');
    quoted
}
