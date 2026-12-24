//! The References view's data: rows for branches, remote branches, tags, stashes and
//! worktrees, their filtering and sorting, and what can be cleaned up. GPUI-free.

use std::collections::HashMap;

use tenon_model::{
    CommitId, RefDetails, RefSummary, RefsSnapshot, Signature, Upstream, WorktreeInfo,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tab {
    Branches,
    Remotes,
    Tags,
    Stashes,
    Worktrees,
}

impl Tab {
    pub(crate) const ALL: [Tab; 5] = [
        Tab::Branches,
        Tab::Remotes,
        Tab::Tags,
        Tab::Stashes,
        Tab::Worktrees,
    ];

    pub(crate) fn index(self) -> usize {
        Tab::ALL.iter().position(|tab| *tab == self).unwrap_or(0)
    }

    /// The columns of the tab's table, left to right.
    pub(crate) fn columns(self) -> &'static [Column] {
        use Column::*;
        match self {
            Tab::Branches | Tab::Worktrees => &[Name, Tracking, Message, Author, Time, Sha],
            _ => &[Name, Message, Author, Time, Sha],
        }
    }

    /// How the tab starts out sorted.
    pub(crate) fn default_sort(self) -> Sort {
        match self {
            Tab::Branches | Tab::Tags | Tab::Stashes => Sort {
                column: Column::Time,
                ascending: false,
            },
            Tab::Remotes | Tab::Worktrees => Sort {
                column: Column::Name,
                ascending: true,
            },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Column {
    Name,
    /// A branch's upstream with ahead and behind; a worktree's branch.
    Tracking,
    /// The last commit's first line (a stash's message).
    Message,
    Author,
    Time,
    Sha,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Sort {
    pub(crate) column: Column,
    pub(crate) ascending: bool,
}

impl Sort {
    /// What a click on `column`'s header does: the same column flips the order, another
    /// starts ascending (newest first for the time).
    pub(crate) fn clicked(self, column: Column) -> Sort {
        if self.column == column {
            Sort {
                column,
                ascending: !self.ascending,
            }
        } else {
            Sort {
                column,
                ascending: column != Column::Time,
            }
        }
    }
}

/// What a row stands for, for its menu and double click.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Kind {
    Branch { is_head: bool },
    RemoteBranch { remote: String, branch: String },
    Tag,
    Stash { index: u32 },
    Worktree(WorktreeInfo),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Row {
    /// Unique within a tab.
    pub(crate) key: String,
    pub(crate) name: String,
    pub(crate) kind: Kind,
    /// A branch's upstream.
    pub(crate) upstream: Option<Upstream>,
    /// A worktree's branch or detached HEAD, shown in the tracking column.
    pub(crate) detail: String,
    pub(crate) message: String,
    pub(crate) author: String,
    /// Author's signature, for the date; `None` while the commit is not read yet.
    pub(crate) when: Option<Signature>,
    pub(crate) commit: Option<CommitId>,
    /// The checked-out branch or the worktree this window shows.
    pub(crate) current: bool,
}

impl Row {
    fn time(&self) -> i64 {
        self.when.as_ref().map_or(i64::MIN, |when| when.time)
    }

    fn sha(&self) -> &str {
        self.commit.as_ref().map_or("", |id| id.0.as_str())
    }

    /// How far a branch is from its upstream; `None` without one.
    fn distance(&self) -> Option<u32> {
        let upstream = self.upstream.as_ref()?;
        Some(upstream.ahead.unwrap_or(0) + upstream.behind.unwrap_or(0))
    }
}

/// The folder name of a worktree path in either syntax.
pub(crate) fn folder_name(path: &str) -> &str {
    path.rsplit(['/', '\\'])
        .find(|part| !part.is_empty())
        .unwrap_or(path)
}

fn index(list: Option<&Vec<RefSummary>>) -> HashMap<&str, &RefSummary> {
    list.map(|list| {
        list.iter()
            .map(|entry| (entry.name.as_str(), entry))
            .collect()
    })
    .unwrap_or_default()
}

/// The rows of `tab`, in the order git gave them. `details` (the commits behind the refs)
/// may still be missing; the rows then lack their message, author and date.
pub(crate) fn rows(tab: Tab, refs: &RefsSnapshot, details: Option<&RefDetails>) -> Vec<Row> {
    let fill = |mut row: Row, summary: Option<&RefSummary>| {
        if let Some(summary) = summary {
            row.message = summary.commit.summary.clone();
            row.author = summary.commit.author.name.clone();
            row.when = Some(summary.commit.author.clone());
        }
        row
    };
    let base = |key: String, name: String, kind: Kind, commit: Option<CommitId>| Row {
        key,
        name,
        kind,
        upstream: None,
        detail: String::new(),
        message: String::new(),
        author: String::new(),
        when: None,
        commit,
        current: false,
    };
    match tab {
        Tab::Branches => {
            let branches = index(details.map(|d| &d.branches));
            refs.branches
                .iter()
                .map(|branch| {
                    let mut row = base(
                        branch.name.clone(),
                        branch.name.clone(),
                        Kind::Branch {
                            is_head: branch.is_head,
                        },
                        Some(branch.target.clone()),
                    );
                    row.upstream = branch.upstream.clone();
                    row.current = branch.is_head;
                    fill(row, branches.get(branch.name.as_str()).copied())
                })
                .collect()
        }
        Tab::Remotes => {
            let remotes = index(details.map(|d| &d.remote_branches));
            refs.remote_branches
                .iter()
                .map(|branch| {
                    let full = format!("{}/{}", branch.remote, branch.name);
                    let row = base(
                        full.clone(),
                        full.clone(),
                        Kind::RemoteBranch {
                            remote: branch.remote.clone(),
                            branch: branch.name.clone(),
                        },
                        Some(branch.target.clone()),
                    );
                    fill(row, remotes.get(full.as_str()).copied())
                })
                .collect()
        }
        Tab::Tags => {
            let tags = index(details.map(|d| &d.tags));
            refs.tags
                .iter()
                .map(|tag| {
                    let row = base(
                        tag.name.clone(),
                        tag.name.clone(),
                        Kind::Tag,
                        Some(tag.target.clone()),
                    );
                    fill(row, tags.get(tag.name.as_str()).copied())
                })
                .collect()
        }
        Tab::Stashes => {
            let stashes = index(details.map(|d| &d.stashes));
            refs.stashes
                .iter()
                .map(|stash| {
                    let name = format!("stash@{{{}}}", stash.index);
                    let mut row = base(
                        name.clone(),
                        name.clone(),
                        Kind::Stash { index: stash.index },
                        Some(stash.id.clone()),
                    );
                    row.message = stash.message.clone();
                    row = fill(row, stashes.get(name.as_str()).copied());
                    // The stash's own message beats the commit's "WIP on ...".
                    row.message = stash.message.clone();
                    if row.when.is_none() {
                        row.when = Some(Signature {
                            name: String::new(),
                            email: String::new(),
                            time: stash.time,
                            offset: 0,
                        });
                    }
                    row
                })
                .collect()
        }
        Tab::Worktrees => {
            let worktrees = index(details.map(|d| &d.worktrees));
            refs.worktrees
                .iter()
                .map(|worktree| {
                    let mut row = base(
                        worktree.path.clone(),
                        folder_name(&worktree.path).to_owned(),
                        Kind::Worktree(worktree.clone()),
                        worktree.head.clone(),
                    );
                    row.detail = match (&worktree.branch, &worktree.head) {
                        (Some(branch), _) => branch.clone(),
                        (None, Some(head)) => head.short(7).to_owned(),
                        (None, None) => String::new(),
                    };
                    row.current = worktree.is_current;
                    fill(row, worktrees.get(worktree.path.as_str()).copied())
                })
                .collect()
        }
    }
}

/// Whether the row shows up for `filter` (already lower case; empty matches everything):
/// the text of any column contains it.
pub(crate) fn matches(row: &Row, filter: &str) -> bool {
    if filter.is_empty() {
        return true;
    }
    let upstream = row.upstream.as_ref().map_or("", |u| u.name.as_str());
    [
        row.name.as_str(),
        upstream,
        row.detail.as_str(),
        row.message.as_str(),
        row.author.as_str(),
        row.sha(),
    ]
    .iter()
    .any(|text| text.to_lowercase().contains(filter))
}

/// `rows` that match `filter`, ordered by `sort`. Equal values keep the name order.
pub(crate) fn visible(rows: &[Row], filter: &str, sort: Sort) -> Vec<Row> {
    let filter = filter.trim().to_lowercase();
    let mut out: Vec<Row> = rows
        .iter()
        .filter(|row| matches(row, &filter))
        .cloned()
        .collect();
    out.sort_by(|a, b| {
        let by_name = || a.name.to_lowercase().cmp(&b.name.to_lowercase());
        let ordering = match sort.column {
            Column::Name => by_name(),
            Column::Tracking => match (a.distance(), b.distance()) {
                (None, None) => a.detail.to_lowercase().cmp(&b.detail.to_lowercase()),
                (x, y) => x.cmp(&y),
            },
            Column::Message => a.message.to_lowercase().cmp(&b.message.to_lowercase()),
            Column::Author => a.author.to_lowercase().cmp(&b.author.to_lowercase()),
            Column::Time => a.time().cmp(&b.time()),
            Column::Sha => a.sha().cmp(b.sha()),
        };
        let ordering = if sort.ascending {
            ordering
        } else {
            ordering.reverse()
        };
        ordering.then_with(by_name)
    });
    out
}

/// How many entries each tab has, in [`Tab::ALL`] order.
pub(crate) fn counts(refs: &RefsSnapshot) -> [usize; 5] {
    [
        refs.branches.len(),
        refs.remote_branches.len(),
        refs.tags.len(),
        refs.stashes.len(),
        refs.worktrees.len(),
    ]
}

/// The local branches "Delete merged branches" removes: merged ones that still exist.
pub(crate) fn merged_branches(refs: &RefsSnapshot, details: Option<&RefDetails>) -> Vec<String> {
    details
        .map(|details| {
            details
                .merged_branches
                .iter()
                .filter(|name| {
                    refs.branches
                        .iter()
                        .any(|branch| branch.name == **name && !branch.is_head)
                })
                .cloned()
                .collect()
        })
        .unwrap_or_default()
}

/// The worktrees `git worktree prune` forgets: linked ones whose folder is gone and that
/// are not locked.
pub(crate) fn prunable_worktrees(refs: &RefsSnapshot) -> Vec<&WorktreeInfo> {
    refs.worktrees
        .iter()
        .filter(|worktree| worktree.missing && !worktree.locked && !worktree.is_main)
        .collect()
}

#[cfg(test)]
mod tests {
    use tenon_model::{BranchInfo, CommitSummary, Head, RepoState, StashInfo, TagInfo};

    use super::*;

    fn id(n: u8) -> CommitId {
        CommitId(format!("{n:040x}"))
    }

    fn snapshot() -> RefsSnapshot {
        let branch = |name: &str, n: u8, is_head: bool, ahead: u32, behind: u32| BranchInfo {
            name: name.into(),
            target: id(n),
            is_head,
            upstream: Some(Upstream {
                name: format!("origin/{name}"),
                ahead: Some(ahead),
                behind: Some(behind),
                rewritten: None,
            }),
        };
        RefsSnapshot {
            head: Head::Branch("main".into()),
            head_commit: Some(id(1)),
            branches: vec![
                branch("main", 1, true, 0, 0),
                branch("Zeta", 2, false, 1, 4),
                BranchInfo {
                    name: "alpha".into(),
                    target: id(3),
                    is_head: false,
                    upstream: None,
                },
            ],
            remote_branches: Vec::new(),
            remotes: Vec::new(),
            tags: vec![TagInfo {
                name: "v1".into(),
                target: id(1),
                message: None,
                on_remote: None,
            }],
            stashes: vec![StashInfo {
                index: 0,
                id: id(9),
                message: "WIP on main".into(),
                time: 100,
            }],
            submodules: Vec::new(),
            worktrees: vec![
                worktree("/r", true, false, false),
                worktree("/r-gone", false, true, false),
                worktree("/r-locked", false, true, true),
            ],
            state: RepoState::Clean,
            last_fetch: None,
        }
    }

    fn worktree(path: &str, is_main: bool, missing: bool, locked: bool) -> WorktreeInfo {
        WorktreeInfo {
            path: path.into(),
            branch: None,
            head: Some(id(1)),
            is_main,
            is_current: is_main,
            locked,
            missing,
        }
    }

    fn summary(name: &str, text: &str, author: &str, time: i64) -> RefSummary {
        RefSummary {
            name: name.into(),
            commit: CommitSummary {
                id: id(1),
                parents: Vec::new(),
                author: Signature {
                    name: author.into(),
                    email: String::new(),
                    time,
                    offset: 0,
                },
                summary: text.into(),
            },
        }
    }

    fn details() -> RefDetails {
        RefDetails {
            branches: vec![
                summary("main", "Release", "Ann", 300),
                summary("Zeta", "Fix", "Bob", 100),
                summary("alpha", "Start", "ann", 200),
            ],
            merged_branches: vec!["alpha".into(), "main".into(), "gone".into()],
            ..RefDetails::default()
        }
    }

    fn names(rows: &[Row]) -> Vec<&str> {
        rows.iter().map(|row| row.name.as_str()).collect()
    }

    #[test]
    fn rows_carry_commit_facts_once_details_arrive() {
        let refs = snapshot();
        let before = rows(Tab::Branches, &refs, None);
        assert!(before.iter().all(|row| row.message.is_empty()));
        let after = rows(Tab::Branches, &refs, Some(&details()));
        assert_eq!(after[0].message, "Release");
        assert_eq!(after[0].author, "Ann");
        assert!(after[0].current);
    }

    #[test]
    fn sorting_by_name_ignores_case_and_flips() {
        let all = rows(Tab::Branches, &snapshot(), Some(&details()));
        let sort = Sort {
            column: Column::Name,
            ascending: true,
        };
        assert_eq!(names(&visible(&all, "", sort)), ["alpha", "main", "Zeta"]);
        let sort = sort.clicked(Column::Name);
        assert_eq!(names(&visible(&all, "", sort)), ["Zeta", "main", "alpha"]);
    }

    #[test]
    fn time_sorts_newest_first_by_default_and_tracking_by_distance() {
        let all = rows(Tab::Branches, &snapshot(), Some(&details()));
        let sort = Tab::Branches.default_sort();
        assert_eq!(names(&visible(&all, "", sort)), ["main", "alpha", "Zeta"]);
        let sort = Sort {
            column: Column::Tracking,
            ascending: false,
        };
        // Zeta is 5 commits away, main is in sync, alpha has no upstream.
        assert_eq!(names(&visible(&all, "", sort)), ["Zeta", "main", "alpha"]);
        assert_eq!(
            sort.clicked(Column::Time),
            Sort {
                column: Column::Time,
                ascending: false
            }
        );
        assert!(sort.clicked(Column::Author).ascending);
    }

    #[test]
    fn rows_without_details_sort_last_by_time() {
        let all = rows(Tab::Branches, &snapshot(), None);
        let sort = Tab::Branches.default_sort();
        assert_eq!(visible(&all, "", sort).len(), 3);
    }

    #[test]
    fn the_filter_looks_in_every_column_ignoring_case() {
        let all = rows(Tab::Branches, &snapshot(), Some(&details()));
        let sort = Tab::Branches.default_sort();
        assert_eq!(names(&visible(&all, " ZET ", sort)), ["Zeta"]);
        assert_eq!(names(&visible(&all, "bob", sort)), ["Zeta"]);
        assert_eq!(names(&visible(&all, "origin/main", sort)), ["main"]);
        assert_eq!(names(&visible(&all, "start", sort)), ["alpha"]);
        assert!(visible(&all, "nothing", sort).is_empty());
    }

    #[test]
    fn stashes_keep_their_message_and_time() {
        let all = rows(Tab::Stashes, &snapshot(), None);
        assert_eq!(all[0].name, "stash@{0}");
        assert_eq!(all[0].message, "WIP on main");
        assert_eq!(all[0].when.as_ref().map(|w| w.time), Some(100));
    }

    #[test]
    fn counts_follow_the_tabs() {
        assert_eq!(counts(&snapshot()), [3, 0, 1, 1, 3]);
    }

    #[test]
    fn merged_branches_skip_the_checked_out_and_vanished_ones() {
        let refs = snapshot();
        assert_eq!(merged_branches(&refs, Some(&details())), ["alpha"]);
        assert!(merged_branches(&refs, None).is_empty());
    }

    #[test]
    fn only_missing_unlocked_linked_worktrees_are_prunable() {
        let refs = snapshot();
        let paths: Vec<&str> = prunable_worktrees(&refs)
            .iter()
            .map(|w| w.path.as_str())
            .collect();
        assert_eq!(paths, ["/r-gone"]);
    }

    #[test]
    fn worktree_rows_are_named_after_their_folder() {
        assert_eq!(folder_name("C:\\work\\repo-two\\"), "repo-two");
        let all = rows(Tab::Worktrees, &snapshot(), None);
        assert_eq!(all[1].name, "r-gone");
    }
}
