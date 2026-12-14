//! What a merge would do, worked out before it runs.

use tenon_model::{Error, ErrorKind, MergePreview, MergeRelation, Result};

use crate::GitRepo;
use crate::checkpoint::Scratch;
use crate::ops::{CancelToken, exec};

impl GitRepo {
    /// What merging `rev` into `HEAD` would do. Writes nothing to the repository:
    /// `git merge-tree` writes its objects to a scratch object directory that is removed
    /// afterwards.
    ///
    /// For unrelated histories `files` counts the files that differ between `HEAD` and
    /// `rev`, and `conflicts` is `None`.
    pub fn merge_preview(&self, rev: &str) -> Result<MergePreview> {
        let head = self
            .git_with(&["rev-parse", "--verify", "--quiet", "HEAD^{commit}"], &[])
            .map_err(|_| not_found("HEAD"))?;
        let target = self
            .git_with(
                &[
                    "rev-parse",
                    "--verify",
                    "--quiet",
                    &format!("{rev}^{{commit}}"),
                ],
                &[],
            )
            .map_err(|_| not_found(rev))?;

        let base = self
            .git_with(&["merge-base", &head, &target], &[])
            .ok()
            .filter(|base| !base.is_empty());
        let relation = match &base {
            None => MergeRelation::Unrelated,
            Some(base) if *base == target => MergeRelation::UpToDate,
            Some(base) if *base == head => MergeRelation::FastForward,
            Some(_) => MergeRelation::Diverged,
        };

        let commits = self
            .git_with(&["rev-list", "--count", &format!("{head}..{target}")], &[])?
            .parse()
            .unwrap_or(0);
        let from = base.as_deref().unwrap_or(&head);
        let names = self.git_with(
            &["diff", "--name-only", "-z", "--no-renames", from, &target],
            &[],
        )?;
        let files = names.split('\0').filter(|n| !n.is_empty()).count() as u32;

        let conflicts = match relation {
            MergeRelation::UpToDate | MergeRelation::FastForward => Some(Vec::new()),
            MergeRelation::Unrelated => None,
            MergeRelation::Diverged => self.merge_conflicts(&head, &target)?,
        };

        Ok(MergePreview {
            relation,
            commits,
            files,
            conflicts,
            message: self.merge_message(rev, &target)?,
        })
    }

    /// The files a merge of `target` into `head` would leave conflicted, or `None` when
    /// git cannot tell (before 2.38).
    fn merge_conflicts(&self, head: &str, target: &str) -> Result<Option<Vec<String>>> {
        let scratch = Scratch::new(self)?;
        let objects = scratch.objects()?;
        let env = [
            ("GIT_OBJECT_DIRECTORY".to_owned(), objects),
            (
                "GIT_ALTERNATE_OBJECT_DIRECTORIES".to_owned(),
                scratch.alternates.clone(),
            ),
        ];
        let args: Vec<String> = [
            "merge-tree",
            "--write-tree",
            "--name-only",
            "--no-messages",
            "-z",
            head,
            target,
        ]
        .map(str::to_owned)
        .to_vec();
        let finished = exec(
            self.workdir(),
            &args,
            None,
            &env,
            &CancelToken::default(),
            &mut |_, _| {},
        )?;
        match finished.code {
            Some(0) => Ok(Some(Vec::new())),
            Some(1) => {
                let out = String::from_utf8_lossy(&finished.stdout);
                // The tree id comes first, then the conflicted names.
                let mut names: Vec<String> = Vec::new();
                for name in out.split('\0').skip(1).filter(|n| !n.is_empty()) {
                    if !names.iter().any(|seen| seen == name) {
                        names.push(name.to_owned());
                    }
                }
                Ok(Some(names))
            }
            _ => Ok(None),
        }
    }

    /// The message `git merge` would write for `rev`, from `git fmt-merge-msg`.
    fn merge_message(&self, rev: &str, target: &str) -> Result<String> {
        let full = self
            .git_with(&["rev-parse", "--symbolic-full-name", rev], &[])
            .unwrap_or_default();
        let described = if let Some(name) = full.strip_prefix("refs/heads/") {
            format!("branch '{name}' of .")
        } else if let Some(name) = full.strip_prefix("refs/remotes/") {
            format!("remote-tracking branch '{name}' of .")
        } else if let Some(name) = full.strip_prefix("refs/tags/") {
            format!("tag '{name}' of .")
        } else {
            format!("'{rev}' of .")
        };
        let input = format!("{target}\t\t{described}\n");
        let args: Vec<String> = vec!["fmt-merge-msg".to_owned()];
        let finished = exec(
            self.workdir(),
            &args,
            Some(input.as_bytes()),
            &[],
            &CancelToken::default(),
            &mut |_, _| {},
        )?;
        if !finished.success() {
            return Err(finished.into_error("fmt-merge-msg"));
        }
        Ok(String::from_utf8_lossy(&finished.stdout)
            .trim_end()
            .to_owned())
    }
}

fn not_found(what: &str) -> Error {
    Error::new(
        ErrorKind::NotFound {
            what: what.to_owned(),
        },
        format!("{what} does not name a commit"),
    )
}
