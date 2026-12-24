use gix::remote::Direction;
use gix::state::InProgress;
use tenon_model::{
    BranchInfo, CommitId, Error, RefsSnapshot, RemoteBranchInfo, RemoteInfo, RepoState, Result,
    StashInfo, SubmoduleInfo, TagInfo, Upstream, WorktreeInfo,
};

use crate::GitRepo;

/// Ahead/behind counts stop here; a branch that far away from its upstream shows this
/// number instead of walking the whole history on every file change.
const AHEAD_BEHIND_CAP: u32 = 10_000;

impl GitRepo {
    /// Branches, remote branches, remotes, tags, stashes and the operation in progress.
    pub fn refs(&self) -> Result<RefsSnapshot> {
        // Remotes and upstreams live in the configuration, which git commands change.
        match self.with_current_config() {
            Some(current) => current.refs_with_this_config(),
            None => self.refs_with_this_config(),
        }
    }

    fn refs_with_this_config(&self) -> Result<RefsSnapshot> {
        let repo = &self.inner;
        let head = self.head()?;
        let head_ref = repo.head().map_err(Error::internal)?;
        let head_commit = head_ref.id().map(|id| CommitId(id.to_string()));
        let head_branch = match &head {
            tenon_model::Head::Branch(name) => Some(name.clone()),
            _ => None,
        };

        let platform = repo.references().map_err(Error::internal)?;

        let mut remote_names: Vec<String> = repo
            .remote_names()
            .into_iter()
            .map(|n| n.to_string())
            .collect();
        remote_names.sort();

        let mut branches = Vec::new();
        for reference in platform.local_branches().map_err(Error::internal)? {
            let mut reference = reference.map_err(Error::internal)?;
            let name = reference.name().shorten().to_string();
            let full_name = reference.name().to_owned();
            let Ok(target) = reference.peel_to_id() else {
                continue;
            };
            let target_oid = target.detach();
            let upstream = self.upstream_of(&full_name, target_oid);
            branches.push(BranchInfo {
                is_head: head_branch.as_deref() == Some(name.as_str()),
                name,
                target: CommitId(target_oid.to_string()),
                upstream,
            });
        }
        branches.sort_by(|a, b| a.name.cmp(&b.name));

        let mut remote_branches = Vec::new();
        for reference in platform.remote_branches().map_err(Error::internal)? {
            let mut reference = reference.map_err(Error::internal)?;
            let short = reference.name().shorten().to_string();
            let Some((remote, name)) = split_remote(&remote_names, &short) else {
                continue;
            };
            if name == "HEAD" {
                continue;
            }
            let Ok(target) = reference.peel_to_id() else {
                continue;
            };
            remote_branches.push(RemoteBranchInfo {
                remote,
                name,
                target: CommitId(target.to_string()),
            });
        }
        remote_branches.sort_by(|a, b| (&a.remote, &a.name).cmp(&(&b.remote, &b.name)));

        let mut remotes = Vec::new();
        for name in &remote_names {
            let Ok(remote) = repo.find_remote(name.as_str()) else {
                continue;
            };
            let url = |dir| remote.url(dir).map(|u| u.to_bstring().to_string());
            remotes.push(RemoteInfo {
                name: name.clone(),
                fetch_url: url(Direction::Fetch),
                push_url: url(Direction::Push),
            });
        }

        let mut tags = Vec::new();
        for reference in platform.tags().map_err(Error::internal)? {
            let reference = reference.map_err(Error::internal)?;
            let name = reference.name().shorten().to_string();
            if let Some(tag) = self.tag_info(name, reference.id().detach()) {
                tags.push(tag);
            }
        }
        tags.sort_by(|a, b| a.name.cmp(&b.name));
        // Only remotes that still exist count.
        let remote_tags: Vec<_> = self
            .remote_tags()
            .into_iter()
            .filter(|(remote, _)| remote_names.contains(remote))
            .map(|(_, names)| names)
            .collect();
        if !remote_tags.is_empty() {
            for tag in &mut tags {
                tag.on_remote = Some(remote_tags.iter().any(|names| names.contains(&tag.name)));
            }
        }

        Ok(RefsSnapshot {
            head,
            head_commit,
            branches,
            remote_branches,
            remotes,
            tags,
            stashes: self.stashes()?,
            submodules: self.submodules(),
            worktrees: self.worktrees(),
            state: self.repo_state(),
            last_fetch: self.last_fetch(),
        })
    }

    /// The main and linked worktrees. Unreadable ones are left out; they should not hide
    /// the branches.
    fn worktrees(&self) -> Vec<WorktreeInfo> {
        let repo = &self.inner;
        let Ok(all) = repo.worktrees_including_main() else {
            return Vec::new();
        };
        let current = std::fs::canonicalize(repo.git_dir()).ok();
        let mut list = Vec::new();
        for (ix, worktree) in all.enumerate() {
            let worktree = match worktree {
                Ok(worktree) => worktree,
                Err(err) => {
                    tracing::debug!("cannot open a worktree: {err}");
                    continue;
                }
            };
            let Some(path) = worktree.workdir() else {
                continue; // a bare main repository
            };
            let is_main = ix == 0;
            list.push(WorktreeInfo {
                path: without_dots(path).display().to_string(),
                branch: worktree
                    .head_name()
                    .ok()
                    .flatten()
                    .map(|name| name.shorten().to_string()),
                head: worktree.head_id().ok().map(|id| CommitId(id.to_string())),
                is_main,
                is_current: current.is_some()
                    && std::fs::canonicalize(worktree.git_dir()).ok() == current,
                locked: !is_main && worktree.git_dir().join("locked").exists(),
                missing: !is_main && !path.exists(),
            });
        }
        list
    }

    /// The submodules listed in `.gitmodules`; empty if there are none or the file is
    /// unreadable (a broken `.gitmodules` should not hide the branches).
    fn submodules(&self) -> Vec<SubmoduleInfo> {
        let submodules = match self.inner.submodules() {
            Ok(Some(submodules)) => submodules,
            Ok(None) => return Vec::new(),
            Err(err) => {
                tracing::warn!("cannot read .gitmodules: {err}");
                return Vec::new();
            }
        };
        let mut list: Vec<SubmoduleInfo> =
            submodules
                .filter_map(|submodule| {
                    let path = submodule.path().ok()?.to_string();
                    Some(SubmoduleInfo {
                        name: submodule.name().to_string(),
                        url: submodule.url().ok().map(|url| url.to_bstring().to_string()),
                        recorded: submodule
                            .index_id()
                            .ok()
                            .flatten()
                            .map(|id| CommitId(id.to_string())),
                        // `head_id()` is what the superproject's HEAD records; the checkout
                        // is the submodule repository's own HEAD.
                        checked_out: submodule.open().ok().flatten().and_then(|repo| {
                            repo.head_id().ok().map(|id| CommitId(id.to_string()))
                        }),
                        path,
                    })
                })
                .collect();
        list.sort_by(|a, b| a.path.cmp(&b.path));
        list
    }

    fn upstream_of(&self, branch: &gix::refs::FullName, local: gix::ObjectId) -> Option<Upstream> {
        let tracking = self
            .inner
            .branch_remote_tracking_ref_name(branch.as_ref(), Direction::Fetch)?
            .ok()?;
        let name = tracking.as_ref().shorten().to_string();
        let remote = self
            .inner
            .try_find_reference(tracking.as_ref())
            .ok()
            .flatten()
            .and_then(|mut r| r.peel_to_id().ok().map(|id| id.detach()));
        let (ahead, behind) = match remote {
            Some(remote) if remote == local => (Some(0), Some(0)),
            Some(remote) => match (
                self.count_exclusive(local, remote),
                self.count_exclusive(remote, local),
            ) {
                (Some(a), Some(b)) => (Some(a), Some(b)),
                _ => (None, None),
            },
            None => (None, None),
        };
        // Without commits of its own the branch was only moved back, and has to be pulled.
        let both_moved = ahead.is_some_and(|n| n > 0) && behind.is_some_and(|n| n > 0);
        let rewritten = remote
            .filter(|remote| both_moved && self.branch_had(branch, local, *remote))
            .map(|remote| CommitId(remote.to_string()));
        Some(Upstream {
            name,
            ahead,
            behind,
            rewritten,
        })
    }

    /// Whether `branch`, now at `local`, once contained `commit`, which it no longer does:
    /// the commit is reachable from an entry of the branch's reflog (what git's
    /// `--force-if-includes` checks).
    fn branch_had(
        &self,
        branch: &gix::refs::FullName,
        local: gix::ObjectId,
        commit: gix::ObjectId,
    ) -> bool {
        let Ok(reference) = self.inner.find_reference(branch.as_ref()) else {
            return false;
        };
        let mut log = reference.log_iter();
        let Ok(Some(lines)) = log.all() else {
            return false;
        };
        let mut tips = Vec::new();
        for line in lines.flatten() {
            tips.extend([line.previous_oid(), line.new_oid()]);
        }
        if tips.contains(&commit) {
            return true;
        }
        tips.sort();
        tips.dedup();
        tips.retain(|id| !id.is_null() && *id != local && self.inner.find_commit(*id).is_ok());
        if tips.is_empty() {
            return false;
        }
        // `commit` is not in `local`'s history, so hiding that leaves only what was
        // rewritten to look through.
        self.inner
            .rev_walk(tips)
            .with_hidden([local])
            .all()
            .is_ok_and(|walk| {
                walk.take(AHEAD_BEHIND_CAP as usize)
                    .map_while(|info| info.ok())
                    .any(|info| info.id == commit)
            })
    }

    /// Commits reachable from `tip` but not from `hidden`, capped at [`AHEAD_BEHIND_CAP`].
    fn count_exclusive(&self, tip: gix::ObjectId, hidden: gix::ObjectId) -> Option<u32> {
        let walk = self
            .inner
            .rev_walk([tip])
            .with_hidden([hidden])
            .all()
            .ok()?;
        let mut count = 0u32;
        for info in walk {
            info.ok()?;
            count += 1;
            if count >= AHEAD_BEHIND_CAP {
                break;
            }
        }
        Some(count)
    }

    fn tag_info(&self, name: String, id: gix::ObjectId) -> Option<TagInfo> {
        let mut object = self.inner.find_object(id).ok()?;
        let mut message = None;
        // Peel through (possibly nested) annotated tags, keeping the outermost message.
        while object.kind == gix::object::Kind::Tag {
            let tag = object.try_into_tag().ok()?;
            let decoded = tag.decode().ok()?;
            if message.is_none() {
                let text = decoded.message.to_string();
                let text = text.trim_end().to_string();
                message = (!text.is_empty()).then_some(text);
            }
            let target = decoded.target();
            object = self.inner.find_object(target).ok()?;
        }
        (object.kind == gix::object::Kind::Commit).then(|| TagInfo {
            name,
            target: CommitId(object.id.to_string()),
            message,
            on_remote: None,
        })
    }

    fn stashes(&self) -> Result<Vec<StashInfo>> {
        let Some(reference) = self
            .inner
            .try_find_reference("refs/stash")
            .map_err(Error::internal)?
        else {
            return Ok(Vec::new());
        };
        let mut platform = reference.log_iter();
        let Some(lines) = platform.rev().map_err(Error::internal)? else {
            return Ok(Vec::new());
        };
        let mut stashes = Vec::new();
        // The reverse iterator yields the newest entry first, which is `stash@{0}`.
        for (index, line) in lines.enumerate() {
            let line = line.map_err(Error::internal)?;
            let time = line.signature.time.seconds;
            stashes.push(StashInfo {
                index: index as u32,
                id: CommitId(line.new_oid.to_string()),
                message: line.message.to_string(),
                time,
            });
        }
        Ok(stashes)
    }

    /// The modification time of `FETCH_HEAD` in the common git directory (every fetch
    /// writes it, even one that brings nothing).
    fn last_fetch(&self) -> Option<i64> {
        let modified = std::fs::metadata(self.inner.common_dir().join("FETCH_HEAD"))
            .ok()?
            .modified()
            .ok()?;
        let seconds = match modified.duration_since(std::time::UNIX_EPOCH) {
            Ok(after) => i64::try_from(after.as_secs()).ok()?,
            Err(before) => -i64::try_from(before.duration().as_secs()).ok()?,
        };
        Some(seconds)
    }

    fn repo_state(&self) -> RepoState {
        match self.inner.state() {
            None => RepoState::Clean,
            Some(InProgress::Merge) => RepoState::Merging,
            Some(InProgress::Rebase | InProgress::RebaseInteractive) => RepoState::Rebasing,
            Some(InProgress::CherryPick | InProgress::CherryPickSequence) => {
                RepoState::CherryPicking
            }
            Some(InProgress::Revert | InProgress::RevertSequence) => RepoState::Reverting,
            Some(InProgress::Bisect) => RepoState::Bisecting,
            Some(InProgress::ApplyMailbox | InProgress::ApplyMailboxRebase) => {
                RepoState::ApplyingPatches
            }
        }
    }
}

/// Splits `origin/feature/x` into the longest configured remote name and the rest.
fn split_remote(remotes: &[String], short: &str) -> Option<(String, String)> {
    let best = remotes
        .iter()
        .filter(|r| {
            short
                .strip_prefix(r.as_str())
                .is_some_and(|rest| rest.starts_with('/'))
        })
        .max_by_key(|r| r.len());
    match best {
        Some(remote) => Some((remote.clone(), short[remote.len() + 1..].to_string())),
        None => short
            .split_once('/')
            .map(|(r, n)| (r.to_string(), n.to_string())),
    }
}

/// `path` without its `.` and `..` parts, worked out from the text alone: git may record
/// a linked worktree relative to its own folder inside `.git`
/// (`.git/worktrees/x/../../../../x`), and a worktree whose folder is gone cannot be
/// resolved on disk.
fn without_dots(path: &std::path::Path) -> std::path::PathBuf {
    use std::path::Component;
    let mut clean = std::path::PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                // Above the root there is nothing to go up to.
                if matches!(clean.components().next_back(), Some(Component::Normal(_))) {
                    clean.pop();
                } else if !clean.has_root() {
                    clean.push("..");
                }
            }
            part => clean.push(part),
        }
    }
    clean
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dots_are_taken_out_of_paths() {
        let clean = |path: &str| without_dots(std::path::Path::new(path));
        assert_eq!(
            clean("/work/repo/.git/worktrees/x/../../../../x"),
            std::path::Path::new("/work/x")
        );
        assert_eq!(clean("/work/./repo"), std::path::Path::new("/work/repo"));
        assert_eq!(clean("/../work"), std::path::Path::new("/work"));
        assert_eq!(clean("../a/../b"), std::path::Path::new("../b"));
    }
}
