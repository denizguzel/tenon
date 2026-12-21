//! What the toolbar's branch picker lists: the branches checked out lately, then the rest;
//! while searching the local matches, the remote ones and an offer to create the typed name.
//! GPUI-free.

use std::collections::HashSet;

use tenon_model::{Head, RefsSnapshot};

use crate::palette_query::{fuzzy, rank};
use crate::ref_tree::valid_ref_name;

/// Branches under "Recent", without the current one.
const RECENT_LIMIT: usize = 5;
/// Rows of one group; the search finds the others.
const GROUP_LIMIT: usize = 200;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Choice {
    /// A local branch.
    Local(String),
    /// A remote branch without a local one of its name, as `origin/topic`.
    Remote(String),
    /// A new branch of this name at `HEAD`.
    Create(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Group {
    Recent,
    /// Every other local branch, or the local matches of a search.
    Local,
    Remote,
    Create,
}

/// The groups to list, and how many branches at rest were left out.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Choices {
    pub(crate) groups: Vec<(Group, Vec<Choice>)>,
    pub(crate) hidden: usize,
}

/// The branch names HEAD left, newest first, from its reflog's subjects
/// (`git reflog show --format=%gs`). They may be commits or branches deleted since.
pub(crate) fn left_branches(reflog: &str) -> Vec<String> {
    let mut seen = HashSet::new();
    reflog
        .lines()
        .filter_map(|line| {
            line.strip_prefix("checkout: moving from ")?
                .split_once(" to ")
        })
        .map(|(from, _)| from.to_owned())
        .filter(|name| seen.insert(name.clone()))
        .collect()
}

/// `query` is what was typed; `recent` comes from [`left_branches`].
pub(crate) fn choices(refs: &RefsSnapshot, recent: &[String], query: &str) -> Choices {
    let current = match &refs.head {
        Head::Branch(name) => Some(name.as_str()),
        _ => None,
    };
    let names: Vec<&str> = refs.branches.iter().map(|b| b.name.as_str()).collect();
    let local = |names: Vec<&str>| -> Vec<Choice> {
        names
            .into_iter()
            .map(|name| Choice::Local(name.to_owned()))
            .collect()
    };
    let mut groups = Vec::new();
    let query = query.trim();
    if query.is_empty() {
        let known: HashSet<&str> = names.iter().copied().collect();
        let left: Vec<&str> = recent
            .iter()
            .map(String::as_str)
            .filter(|name| known.contains(name) && current != Some(name))
            .take(RECENT_LIMIT)
            .collect();
        // The current branch leads what there is to choose from.
        let top: Vec<&str> = current
            .filter(|name| known.contains(name))
            .into_iter()
            .chain(left.iter().copied())
            .collect();
        let mut rest: Vec<&str> = names.into_iter().filter(|n| !top.contains(n)).collect();
        let hidden = rest.len().saturating_sub(GROUP_LIMIT);
        rest.truncate(GROUP_LIMIT);
        if left.is_empty() {
            groups.push((Group::Local, local(top.into_iter().chain(rest).collect())));
        } else {
            groups.push((Group::Recent, local(top)));
            groups.push((Group::Local, local(rest)));
        }
        groups.retain(|(_, choices)| !choices.is_empty());
        return Choices { groups, hidden };
    }

    let mut matches = rank(names.clone(), query, |name, q| fuzzy(name, q));
    // An exact name comes first whatever its score.
    matches.sort_by_key(|name| *name != query);
    matches.truncate(GROUP_LIMIT);
    groups.push((Group::Local, local(matches)));

    let remote: Vec<String> = refs
        .remote_branches
        .iter()
        .filter(|branch| !names.contains(&branch.name.as_str()))
        .map(|branch| format!("{}/{}", branch.remote, branch.name))
        .collect();
    let mut remote = rank(remote, query, |name, q| fuzzy(name, q));
    remote.truncate(GROUP_LIMIT);
    groups.push((
        Group::Remote,
        remote.into_iter().map(Choice::Remote).collect(),
    ));

    // Spaces become dashes, as in the New branch dialog.
    let typed = query.replace(char::is_whitespace, "-");
    let taken = names.contains(&typed.as_str());
    let on_remote = refs.remote_branches.iter().any(|branch| {
        branch.name == typed || format!("{}/{}", branch.remote, branch.name) == typed
    });
    if valid_ref_name(&typed) && !taken && !on_remote {
        groups.push((Group::Create, vec![Choice::Create(typed)]));
    }
    groups.retain(|(_, choices)| !choices.is_empty());
    Choices { groups, hidden: 0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tenon_model::{BranchInfo, CommitId, RemoteBranchInfo};

    fn refs(branches: &[&str], remote: &[&str], head: &str) -> RefsSnapshot {
        let target = CommitId("0".repeat(40));
        RefsSnapshot {
            head: Head::Branch(head.into()),
            branches: branches
                .iter()
                .map(|name| BranchInfo {
                    name: (*name).into(),
                    target: target.clone(),
                    is_head: *name == head,
                    upstream: None,
                })
                .collect(),
            remote_branches: remote
                .iter()
                .map(|name| RemoteBranchInfo {
                    remote: "origin".into(),
                    name: (*name).into(),
                    target: target.clone(),
                })
                .collect(),
            head_commit: Some(target),
            remotes: Vec::new(),
            tags: Vec::new(),
            stashes: Vec::new(),
            submodules: Vec::new(),
            worktrees: Vec::new(),
            state: tenon_model::RepoState::Clean,
            last_fetch: None,
        }
    }

    fn local(names: &[&str]) -> Vec<Choice> {
        names.iter().map(|n| Choice::Local((*n).into())).collect()
    }

    #[test]
    fn the_reflog_names_the_branches_head_left() {
        let log = "commit: x\ncheckout: moving from b to a\ncheckout: moving from a to b\n\
                   checkout: moving from b to a\nreset: moving to HEAD~1\n";
        assert_eq!(left_branches(log), ["b", "a"]);
    }

    #[test]
    fn at_rest_the_current_branch_and_the_recent_ones_lead() {
        let refs = refs(&["a", "b", "c", "main"], &["remote-only"], "main");
        let recent = ["c".to_owned(), "gone".to_owned(), "main".to_owned()];
        let found = choices(&refs, &recent, " ");
        assert_eq!(
            found.groups,
            vec![
                (Group::Recent, local(&["main", "c"])),
                (Group::Local, local(&["a", "b"])),
            ]
        );
        // Nothing left lately: one list, the current branch first.
        assert_eq!(
            choices(&refs, &[], "").groups,
            vec![(Group::Local, local(&["main", "a", "b", "c"]))]
        );
    }

    #[test]
    fn a_long_list_says_how_many_it_left_out() {
        let names: Vec<String> = (0..GROUP_LIMIT + 8).map(|n| format!("b{n:04}")).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        // The current branch leads and is not counted against the limit.
        assert_eq!(choices(&refs(&names, &[], "b0000"), &[], "").hidden, 7);
    }

    #[test]
    fn a_search_offers_remote_branches_and_a_new_one_last() {
        let refs = refs(
            &["login", "login-form", "main"],
            &["login", "logout"],
            "main",
        );
        let found = choices(&refs, &[], "log");
        assert_eq!(
            found.groups,
            vec![
                (Group::Local, local(&["login", "login-form"])),
                (Group::Remote, vec![Choice::Remote("origin/logout".into())]),
                (Group::Create, vec![Choice::Create("log".into())]),
            ]
        );
        // A name that exists here or on the remote is not offered again.
        let creates = |query: &str| {
            choices(&refs, &[], query)
                .groups
                .iter()
                .any(|(group, _)| *group == Group::Create)
        };
        assert!(!creates("login"));
        assert!(!creates("logout"));
        assert!(!creates("a..b"));
        assert_eq!(
            choices(&refs, &[], "fix the bug").groups,
            vec![(Group::Create, vec![Choice::Create("fix-the-bug".into())])]
        );
    }
}
