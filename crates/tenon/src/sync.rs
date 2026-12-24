#![cfg_attr(not(gui), allow(dead_code))]

//! What Pull and Push do at once and what their dialogs start with: which remote branch
//! to pull from and where to push the current branch. GPUI-free.

use tenon_model::{CommitId, Head, Operation, PushBranch, RefsSnapshot};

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
        Some(target) => Some(PushDefault { local, target }),
        None => Some(PushDefault {
            target: RemoteRef {
                remote: default_remote(refs)?.to_owned(),
                branch: local.clone(),
            },
            local,
        }),
    }
}

/// The push that Push runs at once: the current branch to its upstream, or to a branch of
/// its name on the default remote, which then becomes its upstream (`git push -u`). Forced
/// when the branch's history was rewritten since it was pushed. `None` when detached or
/// without remotes, where the Push dialog says why.
pub(crate) fn direct_push(refs: &RefsSnapshot) -> Option<Operation> {
    let current = current_branch(refs)?;
    force_push(refs, current).or_else(|| push_branches(refs, &[current.to_owned()], None))
}

/// The upstream's commit that local branch `name` had before its history was rewritten
/// (see [`tenon_model::Upstream::rewritten`]): pulling would bring the old commits back,
/// so the branch is to be pushed over it.
fn rewritten<'a>(refs: &'a RefsSnapshot, name: &str) -> Option<&'a CommitId> {
    let branch = refs.branches.iter().find(|branch| branch.name == name)?;
    branch.upstream.as_ref()?.rewritten.as_ref()
}

/// The forced push of local branch `name` over its upstream; `None` unless its history
/// was rewritten.
pub(crate) fn force_push(refs: &RefsSnapshot, name: &str) -> Option<Operation> {
    force_rewritten(refs, &push_branches(refs, &[name.to_owned()], None)?)
}

/// `push` again, forcing the branches whose history was rewritten since they were pushed,
/// each only while its remote branch still is at the commit it had. `None` when `push`
/// has no such branch or forces already.
pub(crate) fn force_rewritten(refs: &RefsSnapshot, push: &Operation) -> Option<Operation> {
    let mut forced = push.clone();
    let Operation::Push {
        remote: Some(remote),
        branches,
        force_with_lease: false,
        ..
    } = &mut forced
    else {
        return None;
    };
    let mut any = false;
    for branch in branches.iter_mut().filter(|branch| branch.lease.is_none()) {
        if is_upstream(refs, &branch.local, remote, &branch.remote_branch)
            && let Some(commit) = rewritten(refs, &branch.local)
        {
            branch.lease = Some(commit.clone());
            any = true;
        }
    }
    any.then_some(forced)
}

/// Branches usually shared by a team: forcing a push to one asks first.
const SHARED_BRANCHES: [&str; 3] = ["main", "master", "develop"];

/// The shared remote branch that `push` would force, if any.
pub(crate) fn forces_shared_branch(push: &Operation) -> Option<&str> {
    let Operation::Push { branches, .. } = push else {
        return None;
    };
    branches
        .iter()
        .filter(|branch| branch.lease.is_some())
        .map(|branch| branch.remote_branch.as_str())
        .find(|name| SHARED_BRANCHES.contains(name))
}

/// The commit `remote/remote_branch` was last seen at.
pub(crate) fn remote_commit(
    refs: &RefsSnapshot,
    remote: &str,
    remote_branch: &str,
) -> Option<CommitId> {
    refs.remote_branches
        .iter()
        .find(|branch| branch.remote == remote && branch.name == remote_branch)
        .map(|branch| branch.target.clone())
}

/// The push of local `branches` (checked out or not) in one `git push`: to `remote`, else
/// the first branch's upstream remote or the default one; each to its upstream's name
/// there, else its own, tracked when it has no upstream yet. `None` without branches or
/// remotes.
pub(crate) fn push_branches(
    refs: &RefsSnapshot,
    branches: &[String],
    remote: Option<&str>,
) -> Option<Operation> {
    let remote = match remote {
        Some(remote) => remote.to_owned(),
        None => push_default_for(refs, branches.first()?)?.target.remote,
    };
    let branches = branches
        .iter()
        .map(|local| PushBranch {
            local: local.clone(),
            remote_branch: default_remote_branch(refs, local, &remote),
            track: default_track(refs, local),
            lease: None,
        })
        .collect::<Vec<_>>();
    if branches.is_empty() {
        return None;
    }
    Some(Operation::Push {
        remote: Some(remote),
        branches,
        force_with_lease: false,
        tags: false,
    })
}

/// What a push of one branch to a remote branch would do, for the Push dialog's rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Pending {
    /// The remote has no branch of that name: the push creates it.
    NewBranch,
    /// The remote branch already is at the local branch's commit.
    UpToDate,
    /// The remote branch is the upstream, with these commits to send (and to fetch).
    Ahead { ahead: u32, behind: u32 },
    /// The remote branch exists elsewhere than at the local commit and is not the
    /// upstream: nothing can be said without comparing histories.
    Unknown,
}

/// The remote branch name local branch `local` goes to on `remote`: its upstream's name
/// when that is on `remote`, else its own name.
pub(crate) fn default_remote_branch(refs: &RefsSnapshot, local: &str, remote: &str) -> String {
    match upstream_of(refs, local) {
        Some(upstream) if upstream.remote == remote => upstream.branch,
        _ => local.to_owned(),
    }
}

/// Whether `remote/remote_branch` is the upstream of `local`.
pub(crate) fn is_upstream(
    refs: &RefsSnapshot,
    local: &str,
    remote: &str,
    remote_branch: &str,
) -> bool {
    upstream_of(refs, local)
        .is_some_and(|upstream| upstream.remote == remote && upstream.branch == remote_branch)
}

/// Whether the Track box starts checked: the branch has no upstream yet.
pub(crate) fn default_track(refs: &RefsSnapshot, local: &str) -> bool {
    refs.branches
        .iter()
        .find(|branch| branch.name == local)
        .is_some_and(|branch| branch.upstream.is_none())
}

/// What pushing `local` to `remote/remote_branch` would do.
pub(crate) fn pending(
    refs: &RefsSnapshot,
    local: &str,
    remote: &str,
    remote_branch: &str,
) -> Pending {
    let Some(target) = refs
        .remote_branches
        .iter()
        .find(|branch| branch.remote == remote && branch.name == remote_branch)
    else {
        return Pending::NewBranch;
    };
    let Some(branch) = refs.branches.iter().find(|branch| branch.name == local) else {
        return Pending::Unknown;
    };
    if is_upstream(refs, local, remote, remote_branch) {
        let upstream = branch.upstream.as_ref();
        let ahead = upstream.and_then(|upstream| upstream.ahead).unwrap_or(0);
        let behind = upstream.and_then(|upstream| upstream.behind).unwrap_or(0);
        return if ahead == 0 && behind == 0 {
            Pending::UpToDate
        } else {
            Pending::Ahead { ahead, behind }
        };
    }
    if target.target == branch.target {
        Pending::UpToDate
    } else {
        Pending::Unknown
    }
}

/// Whether `name` can be pushed to: not empty and not taken for an option by git.
pub(crate) fn valid_remote_branch(name: &str) -> bool {
    let name = name.trim();
    !name.is_empty() && !name.starts_with('-')
}

/// The local branches in the order the Push dialog lists them: the current one first,
/// then the rest by name.
pub(crate) fn push_order(refs: &RefsSnapshot) -> Vec<String> {
    let current = current_branch(refs);
    let mut names: Vec<String> = refs
        .branches
        .iter()
        .map(|branch| branch.name.clone())
        .collect();
    names.sort_by_key(|name| (current != Some(name.as_str()), name.clone()));
    names
}

/// What the status bar and the sync buttons say about the repository's standing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SyncSummary {
    /// The checked-out branch; `None` when detached or without refs.
    pub(crate) branch: Option<String>,
    /// Commits to push to the upstream; 0 without an upstream.
    pub(crate) ahead: u32,
    /// Commits to pull from the upstream; 0 without an upstream.
    pub(crate) behind: u32,
    /// The branch's history was rewritten since it was pushed: Push forces it over the
    /// upstream, and what is to pull are its own old commits.
    pub(crate) rewritten: bool,
    /// Files with uncommitted changes.
    pub(crate) changes: usize,
    /// When the repository was last fetched (Unix seconds); `None` if never.
    pub(crate) last_fetch: Option<i64>,
}

/// Reads the summary from the refs, the number of changed files and a fetch time Tenon
/// knows of itself (`fetched_here`, newer than `FETCH_HEAD` until the refs are read again).
pub(crate) fn summary(
    refs: Option<&RefsSnapshot>,
    changes: usize,
    fetched_here: Option<i64>,
) -> SyncSummary {
    let head = refs.and_then(|refs| refs.branches.iter().find(|branch| branch.is_head));
    let upstream = head.and_then(|branch| branch.upstream.as_ref());
    SyncSummary {
        branch: refs.and_then(|refs| match &refs.head {
            Head::Branch(name) | Head::Unborn(name) => Some(name.clone()),
            Head::Detached(_) => None,
        }),
        ahead: upstream.and_then(|upstream| upstream.ahead).unwrap_or(0),
        behind: upstream.and_then(|upstream| upstream.behind).unwrap_or(0),
        rewritten: upstream.is_some_and(|upstream| upstream.rewritten.is_some()),
        changes,
        last_fetch: refs.and_then(|refs| refs.last_fetch).max(fetched_here),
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
                    rewritten: None,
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
            last_fetch: None,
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

        let new = push_default(&refs("topic", None)).unwrap();
        assert_eq!(new.local, "topic");
        assert_eq!(new.target, at("origin", "topic"));

        let mut detached = refs("main", None);
        detached.head = Head::Detached("a".into());
        assert_eq!(push_default(&detached), None);
        let mut lonely = refs("main", None);
        lonely.remotes.clear();
        assert_eq!(push_default(&lonely), None);
    }

    #[test]
    fn push_runs_at_once_and_tracks_new_branches() {
        let push = |local: &str, remote_branch: &str, track: bool| {
            Some(Operation::Push {
                remote: Some("origin".into()),
                branches: vec![PushBranch {
                    local: local.into(),
                    remote_branch: remote_branch.into(),
                    track,
                    lease: None,
                }],
                force_with_lease: false,
                tags: false,
            })
        };
        assert_eq!(
            direct_push(&refs("main", Some("origin/main"))),
            push("main", "main", false)
        );
        assert_eq!(
            direct_push(&refs("topic", None)),
            push("topic", "topic", true)
        );
        let mut detached = refs("main", None);
        detached.head = Head::Detached("a".into());
        assert_eq!(direct_push(&detached), None);

        // A branch dropped on a remote goes there; no branches, no push.
        let Some(Operation::Push {
            remote, branches, ..
        }) = push_branches(
            &refs("main", Some("origin/main")),
            &["main".into()],
            Some("fork"),
        )
        else {
            panic!("expected a push");
        };
        assert_eq!(remote.as_deref(), Some("fork"));
        assert_eq!(branches[0].remote_branch, "main");
        assert_eq!(push_branches(&refs("main", None), &[], None), None);
    }

    #[test]
    fn push_forces_a_rewritten_branch() {
        let leases = |operation: &Operation| match operation {
            Operation::Push {
                branches,
                force_with_lease: false,
                ..
            } => branches
                .iter()
                .map(|branch| branch.lease.as_ref().map(|id| id.0.clone()))
                .collect::<Vec<_>>(),
            other => panic!("expected a push without a general force: {other:?}"),
        };
        let mut r = refs("main", Some("origin/main"));
        assert_eq!(force_push(&r, "main"), None);

        let upstream = r.branches[0].upstream.as_mut().unwrap();
        upstream.ahead = Some(3);
        upstream.behind = Some(1);
        // Someone else's commit on the remote: a plain push, which git rejects.
        assert_eq!(leases(&direct_push(&r).unwrap()), [None]);

        r.branches[0].upstream.as_mut().unwrap().rewritten = Some(CommitId("old".into()));
        assert!(summary(Some(&r), 0, None).rewritten);
        let forced = direct_push(&r).unwrap();
        assert_eq!(leases(&forced), [Some("old".to_owned())]);
        // The shared branches ask first, others do not.
        assert_eq!(forces_shared_branch(&forced), Some("main"));
        let plain = push_branches(&r, &["main".into()], None).unwrap();
        assert_eq!(forces_shared_branch(&plain), None);
        // Nothing left to force, and nothing known about another remote.
        assert_eq!(force_rewritten(&r, &forced), None);
        let elsewhere = push_branches(&r, &["main".into()], Some("mirror")).unwrap();
        assert_eq!(force_rewritten(&r, &elsewhere), None);

        // Among several branches only the rewritten one is forced.
        r.branches[0].name = "topic".into();
        r.branches.push(BranchInfo {
            name: "fresh".into(),
            target: CommitId("b".into()),
            is_head: false,
            upstream: None,
        });
        let both = push_branches(&r, &["topic".into(), "fresh".into()], None).unwrap();
        let both = force_rewritten(&r, &both).unwrap();
        assert_eq!(leases(&both), [Some("old".to_owned()), None]);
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
                rewritten: None,
            }),
        });
        let topic = push_default_for(&r, "topic").unwrap();
        assert_eq!(topic.target, at("team/eu", "feature/x"));
        let fresh = push_default_for(&r, "fresh").unwrap();
        assert_eq!(fresh.target, at("origin", "fresh"));
    }

    #[test]
    fn push_rows() {
        let mut r = refs("main", Some("origin/main"));
        r.branches[0].upstream.as_mut().unwrap().ahead = Some(2);
        r.branches.push(BranchInfo {
            name: "alpha".into(),
            target: CommitId("a".into()),
            is_head: false,
            upstream: Some(Upstream {
                name: "team/eu/feature/x".into(),
                ahead: Some(0),
                behind: Some(0),
                rewritten: None,
            }),
        });
        r.branches.push(BranchInfo {
            name: "fresh".into(),
            target: CommitId("b".into()),
            is_head: false,
            upstream: None,
        });
        assert_eq!(push_order(&r), ["main", "alpha", "fresh"]);

        assert_eq!(default_remote_branch(&r, "alpha", "team/eu"), "feature/x");
        assert_eq!(default_remote_branch(&r, "alpha", "origin"), "alpha");
        assert!(default_track(&r, "fresh"));
        assert!(!default_track(&r, "main"));

        assert_eq!(
            pending(&r, "main", "origin", "main"),
            Pending::Ahead {
                ahead: 2,
                behind: 0
            }
        );
        assert_eq!(pending(&r, "fresh", "origin", "fresh"), Pending::NewBranch);
        assert_eq!(
            pending(&r, "alpha", "team/eu", "feature/x"),
            Pending::UpToDate
        );
        // Not the upstream, but at the same commit / elsewhere.
        assert_eq!(pending(&r, "alpha", "origin", "main"), Pending::UpToDate);
        assert_eq!(pending(&r, "fresh", "origin", "main"), Pending::Unknown);
        assert!(is_upstream(&r, "main", "origin", "main"));
        assert!(!is_upstream(&r, "main", "origin", "other"));
    }

    #[test]
    fn remote_branch_names() {
        assert!(valid_remote_branch("feature/x"));
        assert!(!valid_remote_branch("  "));
        assert!(!valid_remote_branch("-f"));
    }

    fn counted(ahead: Option<u32>, behind: Option<u32>) -> RefsSnapshot {
        let mut r = refs("main", Some("origin/main"));
        let upstream = r.branches[0].upstream.as_mut().unwrap();
        upstream.ahead = ahead;
        upstream.behind = behind;
        r
    }

    #[test]
    fn summary_counts_come_from_the_upstream() {
        let mut r = counted(Some(1), Some(114));
        r.last_fetch = Some(1000);
        let s = summary(Some(&r), 3, None);
        assert_eq!(s.branch.as_deref(), Some("main"));
        assert_eq!((s.ahead, s.behind, s.changes), (1, 114, 3));
        assert_eq!(s.last_fetch, Some(1000));

        // A gone upstream has no counts; no upstream neither.
        let s = summary(Some(&counted(None, None)), 0, None);
        assert_eq!((s.ahead, s.behind), (0, 0));
        let s = summary(Some(&refs("main", None)), 0, None);
        assert_eq!((s.ahead, s.behind), (0, 0));
    }

    #[test]
    fn summary_without_a_branch_or_refs() {
        let mut r = refs("main", Some("origin/main"));
        r.head = Head::Detached("a".repeat(40));
        r.branches[0].is_head = false;
        let s = summary(Some(&r), 0, None);
        assert_eq!(s.branch, None);
        assert_eq!((s.ahead, s.behind), (0, 0));

        r.head = Head::Unborn("main".into());
        assert_eq!(summary(Some(&r), 0, None).branch.as_deref(), Some("main"));

        let s = summary(None, 2, None);
        assert_eq!(s.branch, None);
        assert_eq!(
            (s.ahead, s.behind, s.changes, s.last_fetch),
            (0, 0, 2, None)
        );
    }

    #[test]
    fn summary_takes_the_newer_fetch_time() {
        let mut r = refs("main", None);
        assert_eq!(summary(Some(&r), 0, None).last_fetch, None);
        assert_eq!(summary(Some(&r), 0, Some(50)).last_fetch, Some(50));
        r.last_fetch = Some(100);
        assert_eq!(summary(Some(&r), 0, Some(50)).last_fetch, Some(100));
        assert_eq!(summary(Some(&r), 0, Some(150)).last_fetch, Some(150));
    }
}
