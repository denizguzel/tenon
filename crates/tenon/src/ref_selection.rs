//! The refs picked in the sidebar (local branches, remote branches and tags, mixed) and
//! what its bulk actions do with them. GPUI-free, so the rules are tested.

use tenon_model::{CommitId, MergeMode, Operation, RefsSnapshot};

/// A ref the sidebar can pick.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum PickedRef {
    Branch(String),
    RemoteBranch { remote: String, name: String },
    Tag(String),
}

impl PickedRef {
    /// The name as the sidebar and git write it: `main`, `origin/main`, `v1.0`.
    pub(crate) fn label(&self) -> String {
        match self {
            Self::Branch(name) | Self::Tag(name) => name.clone(),
            Self::RemoteBranch { remote, name } => format!("{remote}/{name}"),
        }
    }

    /// The full ref name: `refs/heads/main`, `refs/remotes/origin/main`, `refs/tags/v1.0`.
    pub(crate) fn full(&self) -> String {
        match self {
            Self::Branch(name) => format!("refs/heads/{name}"),
            Self::RemoteBranch { remote, name } => format!("refs/remotes/{remote}/{name}"),
            Self::Tag(name) => format!("refs/tags/{name}"),
        }
    }

    /// The commit it points to, if it still exists.
    pub(crate) fn target(&self, refs: &RefsSnapshot) -> Option<CommitId> {
        match self {
            Self::Branch(name) => refs
                .branches
                .iter()
                .find(|b| &b.name == name)
                .map(|b| b.target.clone()),
            Self::RemoteBranch { remote, name } => refs
                .remote_branches
                .iter()
                .find(|b| &b.remote == remote && &b.name == name)
                .map(|b| b.target.clone()),
            Self::Tag(name) => refs
                .tags
                .iter()
                .find(|t| &t.name == name)
                .map(|t| t.target.clone()),
        }
    }
}

/// The sidebar's picked refs, in the order they were picked, and the one a Shift click
/// extends from.
#[derive(Debug, Default, Clone)]
pub(crate) struct Selection {
    picked: Vec<PickedRef>,
    anchor: Option<PickedRef>,
}

impl Selection {
    pub(crate) fn picked(&self) -> &[PickedRef] {
        &self.picked
    }

    pub(crate) fn len(&self) -> usize {
        self.picked.len()
    }

    /// Whether more than one ref is picked: the bulk menu and bar show then.
    pub(crate) fn is_multiple(&self) -> bool {
        self.picked.len() > 1
    }

    pub(crate) fn contains(&self, picked: &PickedRef) -> bool {
        self.picked.contains(picked)
    }

    /// A plain click: only this one.
    pub(crate) fn click(&mut self, picked: PickedRef) {
        self.picked = vec![picked.clone()];
        self.anchor = Some(picked);
    }

    /// A Ctrl (Cmd) click: adds it, or takes it out again.
    pub(crate) fn toggle(&mut self, picked: PickedRef) {
        if let Some(ix) = self.picked.iter().position(|p| *p == picked) {
            self.picked.remove(ix);
        } else {
            self.picked.push(picked.clone());
        }
        self.anchor = Some(picked);
    }

    /// A Shift click: every ref from the anchor to this one, in the sidebar's `order`.
    /// Without an anchor (or one no longer shown) it is a plain click.
    pub(crate) fn extend(&mut self, order: &[PickedRef], to: PickedRef) {
        let from = self
            .anchor
            .as_ref()
            .and_then(|anchor| order.iter().position(|p| p == anchor));
        let (Some(from), Some(to_ix)) = (from, order.iter().position(|p| *p == to)) else {
            self.click(to);
            return;
        };
        let (start, end) = (from.min(to_ix), from.max(to_ix));
        self.picked = order[start..=end].to_vec();
    }

    /// Replaces the selection (Select merged branches and the like).
    pub(crate) fn set(&mut self, picked: Vec<PickedRef>) {
        self.anchor = picked.first().cloned();
        self.picked = picked;
    }

    pub(crate) fn clear(&mut self) {
        self.picked.clear();
        self.anchor = None;
    }

    /// Drops refs that are gone (deleted, or a refresh no longer lists them).
    pub(crate) fn retain_existing(&mut self, refs: &RefsSnapshot) {
        self.picked.retain(|picked| picked.target(refs).is_some());
        if self
            .anchor
            .as_ref()
            .is_some_and(|anchor| !self.picked.contains(anchor))
        {
            self.anchor = self.picked.last().cloned();
        }
    }

    pub(crate) fn branches(&self) -> Vec<&str> {
        self.picked
            .iter()
            .filter_map(|p| match p {
                PickedRef::Branch(name) => Some(name.as_str()),
                _ => None,
            })
            .collect()
    }

    pub(crate) fn remote_branches(&self) -> Vec<(&str, &str)> {
        self.picked
            .iter()
            .filter_map(|p| match p {
                PickedRef::RemoteBranch { remote, name } => Some((remote.as_str(), name.as_str())),
                _ => None,
            })
            .collect()
    }

    pub(crate) fn tags(&self) -> Vec<&str> {
        self.picked
            .iter()
            .filter_map(|p| match p {
                PickedRef::Tag(name) => Some(name.as_str()),
                _ => None,
            })
            .collect()
    }

    /// The picked branches, local and remote, by full ref name: what History's marks use.
    pub(crate) fn branch_refs(&self) -> Vec<String> {
        self.picked
            .iter()
            .filter(|p| !matches!(p, PickedRef::Tag(_)))
            .map(PickedRef::full)
            .collect()
    }

    /// The names one per line, for the clipboard.
    pub(crate) fn names_text(&self) -> String {
        self.picked
            .iter()
            .map(PickedRef::label)
            .collect::<Vec<_>>()
            .join("\n")
    }
}

/// What "Delete" removes: the operations, in order, and the checked-out branch it leaves
/// alone.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct DeletePlan {
    pub(crate) operations: Vec<Operation>,
    pub(crate) skipped_head: Option<String>,
}

/// Deletes the picked refs: local branches with `git branch -D` (as a single Delete does
/// after asking), remote branches on their remote, tags here and, with `tags_remote`, on
/// that remote too. The checked-out branch cannot go and is left out.
pub(crate) fn delete_plan(
    selection: &Selection,
    refs: &RefsSnapshot,
    tags_remote: Option<&str>,
) -> DeletePlan {
    let head = refs.branches.iter().find(|b| b.is_head).map(|b| &b.name);
    let mut plan = DeletePlan::default();
    for name in selection.branches() {
        if head.is_some_and(|head| head == name) {
            plan.skipped_head = Some(name.to_owned());
            continue;
        }
        plan.operations.push(Operation::DeleteBranch {
            name: name.to_owned(),
            force: true,
        });
    }
    for (remote, name) in selection.remote_branches() {
        plan.operations.push(Operation::DeleteRemoteBranch {
            remote: remote.to_owned(),
            name: name.to_owned(),
        });
    }
    for name in selection.tags() {
        plan.operations.push(Operation::DeleteTag {
            name: name.to_owned(),
        });
        if let Some(remote) = tags_remote {
            plan.operations.push(delete_remote_tag(remote, name));
        }
    }
    plan
}

/// Deletes the tag `name` on `remote`. By its full name, so a branch of the same name is
/// safe and git does not fail when the remote no longer has the tag.
fn delete_remote_tag(remote: &str, name: &str) -> Operation {
    Operation::DeleteRemoteBranch {
        remote: remote.to_owned(),
        name: format!("refs/tags/{name}"),
    }
}

/// Deletes one tag on `remotes`, then here. The local tag goes last: when a remote refuses,
/// stopping there leaves the tag in place instead of having the next fetch bring it back.
pub(crate) fn delete_tag(name: &str, remotes: &[String]) -> Vec<Operation> {
    remotes
        .iter()
        .map(|remote| delete_remote_tag(remote, name))
        .chain([Operation::DeleteTag {
            name: name.to_owned(),
        }])
        .collect()
}

/// Pushes the picked tags to `remote`.
pub(crate) fn push_tags(selection: &Selection, remote: &str) -> Vec<Operation> {
    selection
        .tags()
        .into_iter()
        .map(|name| Operation::PushTag {
            remote: remote.to_owned(),
            name: name.to_owned(),
        })
        .collect()
}

/// Moves the picked local branches forward to their upstreams: only those behind and not
/// ahead. Other branches move without a checkout; the checked-out one goes last, through
/// `merge --ff-only`, which also updates the worktree (git refuses it when local changes
/// are in the way).
pub(crate) fn fast_forwards(selection: &Selection, refs: &RefsSnapshot) -> Vec<Operation> {
    let picked = selection.branches();
    let mut head = None;
    let mut operations: Vec<Operation> = refs
        .branches
        .iter()
        .filter(|b| picked.contains(&b.name.as_str()))
        .filter_map(|b| {
            let upstream = b.upstream.as_ref()?;
            if upstream.ahead != Some(0) || !upstream.behind.is_some_and(|n| n > 0) {
                return None;
            }
            if b.is_head {
                head = Some(Operation::Merge {
                    rev: format!("refs/remotes/{}", upstream.name),
                    mode: MergeMode::FastForwardOnly,
                    message: None,
                    log: false,
                    commit: true,
                });
                return None;
            }
            Some(Operation::FastForward {
                branch: b.name.clone(),
                upstream: upstream.name.clone(),
            })
        })
        .collect();
    operations.extend(head);
    operations
}

/// Creates a local branch for each picked remote branch that has none of its name yet;
/// git sets the remote branch as its upstream.
pub(crate) fn local_branches(selection: &Selection, refs: &RefsSnapshot) -> Vec<Operation> {
    let mut names: Vec<&str> = Vec::new();
    selection
        .remote_branches()
        .into_iter()
        .filter(|(_, name)| *name != "HEAD")
        .filter_map(|(remote, name)| {
            let exists = refs.branches.iter().any(|b| b.name == name);
            if exists || names.contains(&name) {
                return None;
            }
            names.push(name);
            Some(Operation::CreateBranch {
                name: name.to_owned(),
                start: Some(format!("{remote}/{name}")),
                checkout: false,
            })
        })
        .collect()
}

/// The local branches `merged` names (merged into `HEAD`, as the References view reads
/// them), in the sidebar's order.
pub(crate) fn merged_branches(refs: &RefsSnapshot, merged: &[String]) -> Vec<PickedRef> {
    refs.branches
        .iter()
        .filter(|b| !b.is_head && merged.contains(&b.name))
        .map(|b| PickedRef::Branch(b.name.clone()))
        .collect()
}

/// The local branches whose upstream branch is gone from the remote (deleted after a
/// merge, typically).
pub(crate) fn gone_branches(refs: &RefsSnapshot) -> Vec<PickedRef> {
    refs.branches
        .iter()
        .filter(|b| !b.is_head)
        .filter(|b| b.upstream.as_ref().is_some_and(|u| u.ahead.is_none()))
        .map(|b| PickedRef::Branch(b.name.clone()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use tenon_model::{BranchInfo, Head, RemoteBranchInfo, RepoState, TagInfo, Upstream};

    fn id(n: u8) -> CommitId {
        CommitId(format!("{n:040}"))
    }

    fn branch(name: &str, head: bool, upstream: Option<(Option<u32>, Option<u32>)>) -> BranchInfo {
        BranchInfo {
            name: name.into(),
            target: id(1),
            is_head: head,
            upstream: upstream.map(|(ahead, behind)| Upstream {
                name: format!("origin/{name}"),
                ahead,
                behind,
                rewritten: None,
            }),
        }
    }

    fn refs() -> RefsSnapshot {
        RefsSnapshot {
            head: Head::Branch("main".into()),
            head_commit: Some(id(1)),
            branches: vec![
                branch("main", true, Some((Some(0), Some(0)))),
                branch("behind", false, Some((Some(0), Some(3)))),
                branch("diverged", false, Some((Some(1), Some(2)))),
                branch("gone", false, Some((None, None))),
                branch("local", false, None),
            ],
            remote_branches: ["main", "behind", "new", "HEAD"]
                .into_iter()
                .map(|name| RemoteBranchInfo {
                    remote: "origin".into(),
                    name: name.into(),
                    target: id(2),
                })
                .collect(),
            tags: vec![TagInfo {
                name: "v1".into(),
                target: id(3),
                message: None,
                on_remote: None,
            }],
            remotes: Vec::new(),
            stashes: Vec::new(),
            submodules: Vec::new(),
            worktrees: Vec::new(),
            state: RepoState::Clean,
            last_fetch: None,
        }
    }

    fn b(name: &str) -> PickedRef {
        PickedRef::Branch(name.into())
    }

    fn r(name: &str) -> PickedRef {
        PickedRef::RemoteBranch {
            remote: "origin".into(),
            name: name.into(),
        }
    }

    #[test]
    fn clicks_toggle_and_extend() {
        let order = [b("a"), b("b"), r("c"), PickedRef::Tag("d".into())];
        let mut selection = Selection::default();
        selection.click(b("b"));
        selection.toggle(PickedRef::Tag("d".into()));
        assert_eq!(selection.len(), 2);
        // Extends from the last toggled row, across kinds.
        selection.extend(&order, b("a"));
        assert_eq!(selection.picked(), &order[..]);
        // Shift again from the same anchor shrinks the range.
        selection.extend(&order, r("c"));
        assert_eq!(selection.picked(), &order[2..]);
        selection.toggle(r("c"));
        assert_eq!(selection.picked(), &[PickedRef::Tag("d".into())]);
        selection.clear();
        selection.extend(&order, b("a"));
        assert_eq!(selection.picked(), &[b("a")]);
    }

    #[test]
    fn vanished_refs_leave_the_selection() {
        let mut selection = Selection::default();
        selection.set(vec![b("main"), b("deleted"), r("new")]);
        selection.retain_existing(&refs());
        assert_eq!(selection.picked(), &[b("main"), r("new")]);
    }

    #[test]
    fn delete_leaves_the_checked_out_branch() {
        let mut selection = Selection::default();
        selection.set(vec![
            b("main"),
            b("local"),
            r("new"),
            PickedRef::Tag("v1".into()),
        ]);
        let plan = delete_plan(&selection, &refs(), Some("origin"));
        assert_eq!(plan.skipped_head.as_deref(), Some("main"));
        assert_eq!(
            plan.operations,
            vec![
                Operation::DeleteBranch {
                    name: "local".into(),
                    force: true
                },
                Operation::DeleteRemoteBranch {
                    remote: "origin".into(),
                    name: "new".into()
                },
                Operation::DeleteTag { name: "v1".into() },
                Operation::DeleteRemoteBranch {
                    remote: "origin".into(),
                    name: "refs/tags/v1".into()
                },
            ]
        );
        let local_only = delete_plan(&selection, &refs(), None);
        assert_eq!(local_only.operations.len(), 3);
    }

    #[test]
    fn a_tag_goes_from_the_remotes_before_it_goes_here() {
        assert_eq!(
            delete_tag("v1", &["origin".into()]),
            vec![
                Operation::DeleteRemoteBranch {
                    remote: "origin".into(),
                    name: "refs/tags/v1".into()
                },
                Operation::DeleteTag { name: "v1".into() },
            ]
        );
        assert_eq!(
            delete_tag("v1", &[]),
            vec![Operation::DeleteTag { name: "v1".into() }]
        );
    }

    #[test]
    fn fast_forward_only_what_is_behind() {
        let mut selection = Selection::default();
        selection.set(vec![b("main"), b("behind"), b("diverged"), b("gone")]);
        assert_eq!(
            fast_forwards(&selection, &refs()),
            vec![Operation::FastForward {
                branch: "behind".into(),
                upstream: "origin/behind".into()
            }]
        );
    }

    #[test]
    fn fast_forward_the_checked_out_branch_last() {
        let mut refs = refs();
        refs.branches[0] = branch("main", true, Some((Some(0), Some(2))));
        let mut selection = Selection::default();
        selection.set(vec![b("main"), b("behind")]);
        assert_eq!(
            fast_forwards(&selection, &refs),
            vec![
                Operation::FastForward {
                    branch: "behind".into(),
                    upstream: "origin/behind".into()
                },
                Operation::Merge {
                    rev: "refs/remotes/origin/main".into(),
                    mode: MergeMode::FastForwardOnly,
                    message: None,
                    log: false,
                    commit: true,
                },
            ]
        );
    }

    #[test]
    fn local_branches_only_for_new_names() {
        let mut selection = Selection::default();
        selection.set(vec![r("main"), r("new"), r("HEAD")]);
        assert_eq!(
            local_branches(&selection, &refs()),
            vec![Operation::CreateBranch {
                name: "new".into(),
                start: Some("origin/new".into()),
                checkout: false
            }]
        );
    }

    #[test]
    fn merged_and_gone_selections() {
        let refs = refs();
        assert_eq!(
            merged_branches(&refs, &["main".into(), "local".into(), "nope".into()]),
            vec![b("local")]
        );
        assert_eq!(gone_branches(&refs), vec![b("gone")]);
    }

    #[test]
    fn names_and_refs() {
        let mut selection = Selection::default();
        selection.set(vec![b("a"), r("b"), PickedRef::Tag("c".into())]);
        assert_eq!(selection.names_text(), "a\norigin/b\nc");
        assert_eq!(
            selection.branch_refs(),
            vec![
                "refs/heads/a".to_owned(),
                "refs/remotes/origin/b".to_owned()
            ]
        );
    }
}
