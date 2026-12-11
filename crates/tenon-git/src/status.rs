use std::collections::BTreeMap;

use gix::status::index_worktree::Item as WorktreeItem;
use gix::status::plumbing::index_as_worktree_with_renames::Summary;
use tenon_model::{ConflictKind, Error, FileChange, RepoStatus, Result, StatusEntry};

use crate::GitRepo;

impl GitRepo {
    /// Computes the equivalent of `git status`: staged and unstaged changes plus untracked
    /// files, without rename detection in the worktree.
    ///
    /// Never writes to the repository, not even the index stat cache.
    pub fn status(&self) -> Result<RepoStatus> {
        let head = self.head()?;
        let mut entries: BTreeMap<String, StatusEntry> = BTreeMap::new();

        let items = self
            .inner
            .status(gix::progress::Discard)
            .map_err(Error::internal)?
            .untracked_files(gix::status::UntrackedFiles::Files)
            .index_worktree_rewrites(None)
            .into_iter(None)
            .map_err(Error::internal)?;

        for item in items {
            match item.map_err(Error::internal)? {
                gix::status::Item::IndexWorktree(item) => {
                    if let Some(change) = worktree_change(&item) {
                        entry(&mut entries, item.rela_path().to_string()).unstaged = Some(change);
                    }
                }
                gix::status::Item::TreeIndex(change) => {
                    let (path, change) = index_change(&change);
                    entry(&mut entries, path).staged = Some(change);
                }
            }
        }

        Ok(RepoStatus {
            head,
            entries: entries.into_values().collect(),
            bisecting: self.inner.git_dir().join("BISECT_LOG").exists(),
        })
    }
}

fn worktree_change(item: &WorktreeItem) -> Option<FileChange> {
    let from = || match item {
        WorktreeItem::Rewrite { source, .. } => source.rela_path().to_string(),
        _ => String::new(),
    };
    Some(match item.summary()? {
        Summary::Removed => FileChange::Deleted,
        Summary::Added => FileChange::Untracked,
        Summary::Modified => FileChange::Modified,
        Summary::TypeChange => FileChange::TypeChange,
        Summary::Conflict => FileChange::Conflicted(conflict_kind(item)),
        Summary::IntentToAdd => FileChange::IntentToAdd,
        Summary::Renamed => FileChange::Renamed { from: from() },
        Summary::Copied => FileChange::Copied { from: from() },
    })
}

fn conflict_kind(item: &WorktreeItem) -> ConflictKind {
    use gix::status::plumbing::index_as_worktree::{Conflict, EntryStatus};
    match item {
        WorktreeItem::Modification {
            status: EntryStatus::Conflict { summary, .. },
            ..
        } => match summary {
            Conflict::BothDeleted => ConflictKind::BothDeleted,
            Conflict::AddedByUs => ConflictKind::AddedByUs,
            Conflict::DeletedByThem => ConflictKind::DeletedByThem,
            Conflict::AddedByThem => ConflictKind::AddedByThem,
            Conflict::DeletedByUs => ConflictKind::DeletedByUs,
            Conflict::BothAdded => ConflictKind::BothAdded,
            Conflict::BothModified => ConflictKind::BothModified,
        },
        _ => ConflictKind::BothModified,
    }
}

fn index_change(change: &gix::diff::index::Change) -> (String, FileChange) {
    use gix::diff::index::ChangeRef;
    match change {
        ChangeRef::Addition { location, .. } => (location.to_string(), FileChange::Added),
        ChangeRef::Deletion { location, .. } => (location.to_string(), FileChange::Deleted),
        ChangeRef::Modification { location, .. } => (location.to_string(), FileChange::Modified),
        ChangeRef::Rewrite {
            source_location,
            location,
            copy,
            ..
        } => {
            let from = source_location.to_string();
            let change = if *copy {
                FileChange::Copied { from }
            } else {
                FileChange::Renamed { from }
            };
            (location.to_string(), change)
        }
    }
}

fn entry(entries: &mut BTreeMap<String, StatusEntry>, path: String) -> &mut StatusEntry {
    entries.entry(path.clone()).or_insert_with(|| StatusEntry {
        path,
        staged: None,
        unstaged: None,
    })
}
