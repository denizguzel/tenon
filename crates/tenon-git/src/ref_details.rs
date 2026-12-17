//! The commits behind the References view's rows and the clean-up candidates.

use std::collections::HashSet;

use tenon_model::{CommitId, Head, RefDetails, RefSummary, Result};

use crate::{CancelToken, GitRepo};

/// Branches never offered for deletion, besides the one `origin/HEAD` names.
const DEFAULT_BRANCHES: [&str; 2] = ["main", "master"];

impl GitRepo {
    pub fn ref_details(&self) -> Result<RefDetails> {
        let refs = self.refs()?;
        let summary = |name: String, id: &CommitId| -> Option<RefSummary> {
            let commit = self
                .find_commit(id)
                .and_then(|c| crate::log::summary(&c))
                .ok()?;
            Some(RefSummary { name, commit })
        };
        let mut details = RefDetails {
            branches: refs
                .branches
                .iter()
                .filter_map(|b| summary(b.name.clone(), &b.target))
                .collect(),
            remote_branches: refs
                .remote_branches
                .iter()
                .filter_map(|b| summary(format!("{}/{}", b.remote, b.name), &b.target))
                .collect(),
            tags: refs
                .tags
                .iter()
                .filter_map(|t| summary(t.name.clone(), &t.target))
                .collect(),
            stashes: refs
                .stashes
                .iter()
                .filter_map(|s| summary(format!("stash@{{{}}}", s.index), &s.id))
                .collect(),
            worktrees: refs
                .worktrees
                .iter()
                .filter_map(|w| summary(w.path.clone(), w.head.as_ref()?))
                .collect(),
            merged_branches: Vec::new(),
        };
        if matches!(refs.head, Head::Unborn(_)) || refs.head_commit.is_none() {
            return Ok(details);
        }
        let cancel = CancelToken::default();
        let out = self.query(
            &["branch", "--merged", "HEAD", "--format=%(refname)"],
            &cancel,
        )?;
        let default = self
            .query(
                &["symbolic-ref", "--short", "refs/remotes/origin/HEAD"],
                &cancel,
            )
            .ok()
            .map(|out| String::from_utf8_lossy(&out).trim().to_owned())
            .and_then(|name| name.strip_prefix("origin/").map(str::to_owned));
        let checked_out: HashSet<&str> = refs
            .worktrees
            .iter()
            .filter_map(|w| w.branch.as_deref())
            .collect();
        details.merged_branches = String::from_utf8_lossy(&out)
            .lines()
            .filter_map(|line| line.trim().strip_prefix("refs/heads/"))
            .filter(|name| {
                // One on the very commit `HEAD` is on was never merged, it only stands at
                // the same place (an environment branch in step with the current one).
                let level = refs
                    .branches
                    .iter()
                    .any(|b| b.name == *name && Some(&b.target) == refs.head_commit.as_ref());
                !level
                    && !DEFAULT_BRANCHES.contains(name)
                    && default.as_deref() != Some(*name)
                    && !checked_out.contains(name)
                    && !refs.branches.iter().any(|b| b.is_head && b.name == *name)
            })
            .map(str::to_owned)
            .collect();
        Ok(details)
    }
}
