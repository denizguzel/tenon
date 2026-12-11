#![cfg_attr(not(windows), allow(dead_code))]

//! What the Pull and Push dialogs start with: which remote branch to pull from and where
//! to push the current branch. GPUI-free.

use tenon_model::{Head, RefsSnapshot};

/// A branch on a remote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RemoteRef {
    pub(crate) remote: String,
    pub(crate) branch: String,
}

impl RemoteRef {
    /// `origin/main`.
    pub(crate) fn display(&self) -> String {
        format!("{}/{}", self.remote, self.branch)
    }
}

/// Splits `origin/feature/x` into a remote of `refs` and a branch, preferring the longest
/// remote name (remote names may contain `/` too).
pub(crate) fn split_remote(name: &str, refs: &RefsSnapshot) -> Option<RemoteRef> {
    refs.remotes
        .iter()
        .filter_map(|remote| {
            let branch = name.strip_prefix(&remote.name)?.strip_prefix('/')?;
            (!branch.is_empty()).then(|| RemoteRef {
                remote: remote.name.clone(),
                branch: branch.to_owned(),
            })
        })
        .max_by_key(|found| found.remote.len())
}

fn current_branch(refs: &RefsSnapshot) -> Option<&str> {
    match &refs.head {
        Head::Branch(name) => Some(name),
        _ => None,
    }
}

/// The remote everything defaults to: `origin` if it exists, else the first one.
fn default_remote(refs: &RefsSnapshot) -> Option<&str> {
    refs.remotes
        .iter()
        .find(|remote| remote.name == "origin")
        .or_else(|| refs.remotes.first())
        .map(|remote| remote.name.as_str())
}

/// The upstream of the current branch, as a remote branch.
fn upstream(refs: &RefsSnapshot) -> Option<RemoteRef> {
    upstream_of(refs, current_branch(refs)?)
}

/// The upstream of local branch `name`, as a remote branch.
fn upstream_of(refs: &RefsSnapshot, name: &str) -> Option<RemoteRef> {
    let branch = refs.branches.iter().find(|branch| branch.name == name)?;
    split_remote(&branch.upstream.as_ref()?.name, refs)
}

/// What Pull offers first: the upstream, else a remote branch with the current branch's
/// name, else nothing (the user picks one).
pub(crate) fn pull_default(refs: &RefsSnapshot) -> Option<RemoteRef> {
    upstream(refs).or_else(|| {
        let name = current_branch(refs)?;
        let remote = default_remote(refs)?;
        refs.remote_branches
            .iter()
            .find(|branch| branch.remote == remote && branch.name == name)
            .map(|branch| RemoteRef {
                remote: branch.remote.clone(),
                branch: branch.name.clone(),
            })
    })
}

/// What Push starts with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PushDefault {
    pub(crate) local: String,
    pub(crate) target: RemoteRef,
    /// The branch has no upstream yet, so pushing should create the tracking reference.
    pub(crate) set_upstream: bool,
}

/// Pushes the current branch to its upstream, or to a branch of the same name on the
/// default remote. `None` when detached or without remotes.
pub(crate) fn push_default(refs: &RefsSnapshot) -> Option<PushDefault> {
    push_default_for(refs, current_branch(refs)?)
}

/// Where Push sends local branch `local` (checked out or not): its upstream, or a branch
/// of the same name on the default remote. `None` without remotes.
pub(crate) fn push_default_for(refs: &RefsSnapshot, local: &str) -> Option<PushDefault> {
    let local = local.to_owned();
    match upstream_of(refs, &local) {
        Some(target) => Some(PushDefault {
            local,
            target,
            set_upstream: false,
        }),
        None => Some(PushDefault {
            target: RemoteRef {
                remote: default_remote(refs)?.to_owned(),
                branch: local.clone(),
            },
            local,
            set_upstream: true,
        }),
    }
}

/// The refspec pushing `local` to `remote_branch`: just the name when they match.
pub(crate) fn refspec(local: &str, remote_branch: &str) -> String {
    if local == remote_branch {
        local.to_owned()
    } else {
        format!("{local}:{remote_branch}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tenon_model::{BranchInfo, CommitId, RemoteBranchInfo, RemoteInfo, RepoState, Upstream};

    fn remote(name: &str) -> RemoteInfo {
        RemoteInfo {
            name: name.into(),
            fetch_url: None,
            push_url: None,
        }
    }

    fn refs(head: &str, upstream: Option<&str>) -> RefsSnapshot {
        RefsSnapshot {
            head: Head::Branch(head.into()),
            head_commit: Some(CommitId("a".into())),
            branches: vec![BranchInfo {
                name: head.into(),
                target: CommitId("a".into()),
                is_head: true,
                upstream: upstream.map(|name| Upstream {
                    name: name.into(),
                    ahead: Some(0),
                    behind: Some(0),
                }),
            }],
            remote_branches: vec![
                RemoteBranchInfo {
                    remote: "origin".into(),
                    name: "main".into(),
                    target: CommitId("a".into()),
                },
                RemoteBranchInfo {
                    remote: "team/eu".into(),
                    name: "feature/x".into(),
                    target: CommitId("a".into()),
                },
            ],
            remotes: vec![
                remote("mirror"),
                remote("origin"),
                remote("team"),
                remote("team/eu"),
            ],
            tags: vec![],
            stashes: vec![],
            submodules: vec![],
            worktrees: vec![],
            state: RepoState::Clean,
        }
    }

    fn at(remote: &str, branch: &str) -> RemoteRef {
        RemoteRef {
            remote: remote.into(),
            branch: branch.into(),
        }
    }

    #[test]
    fn splits_on_the_longest_remote() {
        let r = refs("main", None);
        assert_eq!(split_remote("origin/main", &r), Some(at("origin", "main")));
        assert_eq!(
            split_remote("team/eu/feature/x", &r),
            Some(at("team/eu", "feature/x"))
        );
        assert_eq!(split_remote("team/y", &r), Some(at("team", "y")));
        assert_eq!(split_remote("nowhere/main", &r), None);
        assert_eq!(split_remote("origin/", &r), None);
    }

    #[test]
    fn pull_prefers_the_upstream() {
        assert_eq!(
            pull_default(&refs("x", Some("team/eu/feature/x"))),
            Some(at("team/eu", "feature/x"))
        );
        // No upstream: the same name on origin, if it exists.
        assert_eq!(
            pull_default(&refs("main", None)),
            Some(at("origin", "main"))
        );
        assert_eq!(pull_default(&refs("other", None)), None);
    }

    #[test]
    fn push_sets_up_tracking_for_new_branches() {
        let tracked = push_default(&refs("main", Some("origin/main"))).unwrap();
        assert_eq!(tracked.target, at("origin", "main"));
        assert!(!tracked.set_upstream);

        let new = push_default(&refs("topic", None)).unwrap();
        assert_eq!(new.local, "topic");
        assert_eq!(new.target, at("origin", "topic"));
        assert!(new.set_upstream);

        let mut detached = refs("main", None);
        detached.head = Head::Detached("a".into());
        assert_eq!(push_default(&detached), None);
        let mut lonely = refs("main", None);
        lonely.remotes.clear();
        assert_eq!(push_default(&lonely), None);
    }

    #[test]
    fn push_any_local_branch() {
        let mut r = refs("main", Some("origin/main"));
        r.branches.push(BranchInfo {
            name: "topic".into(),
            target: CommitId("b".into()),
            is_head: false,
            upstream: Some(Upstream {
                name: "team/eu/feature/x".into(),
                ahead: Some(1),
                behind: Some(0),
            }),
        });
        let topic = push_default_for(&r, "topic").unwrap();
        assert_eq!(topic.target, at("team/eu", "feature/x"));
        assert!(!topic.set_upstream);
        let fresh = push_default_for(&r, "fresh").unwrap();
        assert_eq!(fresh.target, at("origin", "fresh"));
        assert!(fresh.set_upstream);
    }

    #[test]
    fn refspecs() {
        assert_eq!(refspec("main", "main"), "main");
        assert_eq!(refspec("topic", "feature/topic"), "topic:feature/topic");
    }
}
