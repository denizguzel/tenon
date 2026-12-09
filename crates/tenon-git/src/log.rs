use gix::bstr::ByteSlice;
use gix::object::tree::EntryKind;
use gix::revision::walk::Sorting;
use tenon_model::{
    ChangedFile, CommitDetails, CommitId, CommitSummary, Error, ErrorKind, FileChange, LogPage,
    LogQuery, Result, Signature,
};

use crate::GitRepo;

impl GitRepo {
    /// A page of the log of all refs; see [`LogPage`] for the order.
    ///
    /// The order comes from gix's `DateOrder` walk (`git log --all --date-order`), which
    /// explores the whole history before it yields the first commit unless a commit-graph
    /// file exists. Without a path or search filter only the commits of the requested page
    /// are read from the object database.
    pub fn log(&self, query: &LogQuery) -> Result<LogPage> {
        let tips = self.log_tips()?;
        if tips.is_empty() {
            return Ok(LogPage {
                commits: Vec::new(),
                has_more: false,
            });
        }
        let path = query
            .path
            .as_deref()
            .map(|p| p.trim_matches('/'))
            .filter(|p| !p.is_empty());
        let needle = query
            .search
            .as_deref()
            .map(str::to_lowercase)
            .filter(|s| !s.is_empty());

        let walk = self
            .inner
            .rev_walk(tips)
            .sorting(Sorting::DateOrder)
            .all()
            .map_err(Error::internal)?;

        let offset = query.offset as usize;
        let limit = query.limit as usize;
        let mut matched = 0usize;
        let mut commits = Vec::new();
        let mut has_more = false;
        for info in walk {
            let info = info.map_err(Error::internal)?;
            if let Some(path) = path
                && !self.touches_path(&info, path)?
            {
                continue;
            }
            let mut commit = None;
            if let Some(needle) = &needle {
                let loaded = info.object().map_err(Error::internal)?;
                if !commit_matches(&loaded, &info.id.to_string(), needle)? {
                    continue;
                }
                commit = Some(loaded);
            }
            if matched < offset {
                matched += 1;
                continue;
            }
            if commits.len() >= limit {
                has_more = true;
                break;
            }
            matched += 1;
            let commit = match commit {
                Some(c) => c,
                None => info.object().map_err(Error::internal)?,
            };
            commits.push(summary(&commit)?);
        }
        Ok(LogPage { commits, has_more })
    }

    pub fn commit_details(&self, id: &CommitId) -> Result<CommitDetails> {
        let commit = self.find_commit(id)?;
        let decoded = commit.decode().map_err(Error::internal)?;
        let parents: Vec<gix::ObjectId> = decoded.parents().collect();
        let author = signature(&decoded.author().map_err(Error::internal)?);
        let committer = signature(&decoded.committer().map_err(Error::internal)?);
        let message = decoded
            .message
            .to_str_lossy()
            .trim_end_matches(['\n', '\r'])
            .to_string();

        let new_tree = commit.tree().map_err(Error::internal)?;
        let old_tree = match parents.first() {
            Some(parent) => Some(
                self.inner
                    .find_commit(*parent)
                    .map_err(Error::internal)?
                    .tree()
                    .map_err(Error::internal)?,
            ),
            None => None,
        };
        let options = gix::diff::Options::default().with_rewrites(Some(Default::default()));
        let changes = self
            .inner
            .diff_tree_to_tree(old_tree.as_ref(), Some(&new_tree), options)
            .map_err(Error::internal)?;

        let mut files: Vec<ChangedFile> = changes.iter().filter_map(changed_file).collect();
        files.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(CommitDetails {
            id: CommitId(commit.id.to_string()),
            parents: parents.iter().map(|p| CommitId(p.to_string())).collect(),
            author,
            committer,
            message,
            files,
        })
    }

    /// Looks up a commit by its full hex id.
    /// The commits `git rebase -i <onto>` would list, oldest first: those reachable from
    /// `HEAD` but not from `onto`, without merges.
    pub fn rebase_commits(&self, onto: &CommitId) -> Result<Vec<CommitSummary>> {
        self.find_commit(onto)?;
        let range = format!("{}..HEAD", onto.0);
        let out = self.query(
            &[
                "rev-list",
                "--reverse",
                "--topo-order",
                "--no-merges",
                &range,
            ],
            &crate::CancelToken::default(),
        )?;
        String::from_utf8_lossy(&out)
            .lines()
            .filter(|line| !line.is_empty())
            .map(|line| summary(&self.find_commit(&CommitId(line.to_owned()))?))
            .collect()
    }

    pub(crate) fn find_commit(&self, id: &CommitId) -> Result<gix::Commit<'_>> {
        let not_found = || {
            Error::new(
                ErrorKind::NotFound { what: id.0.clone() },
                format!("no commit {}", id.0),
            )
        };
        let oid = gix::ObjectId::from_hex(id.0.as_bytes()).map_err(|_| not_found())?;
        match self.inner.try_find_object(oid).map_err(Error::internal)? {
            Some(object) if object.kind == gix::object::Kind::Commit => Ok(object.into_commit()),
            _ => Err(not_found()),
        }
    }

    /// Everything the log starts from: local and remote branches, tags (peeled) and `HEAD`.
    fn log_tips(&self) -> Result<Vec<gix::ObjectId>> {
        let mut tips = Vec::new();
        if let Some(id) = self.inner.head().map_err(Error::internal)?.id() {
            tips.push(id.detach());
        }
        let platform = self.inner.references().map_err(Error::internal)?;
        let mut add = |mut reference: gix::Reference<'_>| {
            // Tags may point to trees or blobs; those are not part of the log.
            if let Ok(commit) = reference.peel_to_commit() {
                tips.push(commit.id);
            }
        };
        for reference in platform.local_branches().map_err(Error::internal)? {
            add(reference.map_err(Error::internal)?);
        }
        for reference in platform.remote_branches().map_err(Error::internal)? {
            add(reference.map_err(Error::internal)?);
        }
        for reference in platform.tags().map_err(Error::internal)? {
            add(reference.map_err(Error::internal)?);
        }
        tips.sort();
        tips.dedup();
        Ok(tips)
    }

    /// Whether the commit changed `path` compared to its first parent.
    fn touches_path(&self, info: &gix::revision::walk::Info<'_>, path: &str) -> Result<bool> {
        let entry_id = |commit: gix::Commit<'_>| -> Result<Option<gix::ObjectId>> {
            let tree = commit.tree().map_err(Error::internal)?;
            let entry = tree.lookup_entry_by_path(path).map_err(Error::internal)?;
            Ok(entry.map(|e| e.object_id()))
        };
        let new = entry_id(info.object().map_err(Error::internal)?)?;
        let old = match info.parent_ids.first() {
            Some(parent) => entry_id(self.inner.find_commit(*parent).map_err(Error::internal)?)?,
            None => None,
        };
        Ok(new != old)
    }
}

fn commit_matches(commit: &gix::Commit<'_>, hex: &str, needle: &str) -> Result<bool> {
    if hex.starts_with(needle) {
        return Ok(true);
    }
    let decoded = commit.decode().map_err(Error::internal)?;
    let author = decoded.author().map_err(Error::internal)?;
    Ok(decoded
        .message
        .to_str_lossy()
        .to_lowercase()
        .contains(needle)
        || author.name.to_str_lossy().to_lowercase().contains(needle)
        || author.email.to_str_lossy().to_lowercase().contains(needle))
}

fn summary(commit: &gix::Commit<'_>) -> Result<CommitSummary> {
    let decoded = commit.decode().map_err(Error::internal)?;
    let first_line = decoded
        .message
        .lines()
        .next()
        .unwrap_or_default()
        .to_str_lossy()
        .trim()
        .to_string();
    Ok(CommitSummary {
        id: CommitId(commit.id.to_string()),
        parents: decoded.parents().map(|p| CommitId(p.to_string())).collect(),
        author: signature(&decoded.author().map_err(Error::internal)?),
        summary: first_line,
    })
}

pub(crate) fn signature(sig: &gix::actor::SignatureRef<'_>) -> Signature {
    let time = sig.time().unwrap_or_default();
    Signature {
        name: sig.name.to_str_lossy().into_owned(),
        email: sig.email.to_str_lossy().into_owned(),
        time: time.seconds,
        offset: time.offset,
    }
}

fn changed_file(change: &gix::object::tree::diff::ChangeDetached) -> Option<ChangedFile> {
    use gix::object::tree::diff::ChangeDetached as C;
    let (path, change) = match change {
        C::Addition {
            location,
            entry_mode,
            ..
        } if !entry_mode.is_tree() => (location, FileChange::Added),
        C::Deletion {
            location,
            entry_mode,
            ..
        } if !entry_mode.is_tree() => (location, FileChange::Deleted),
        C::Modification {
            location,
            previous_entry_mode,
            entry_mode,
            ..
        } if !entry_mode.is_tree() && !previous_entry_mode.is_tree() => {
            let change = if is_link(*previous_entry_mode) != is_link(*entry_mode) {
                FileChange::TypeChange
            } else {
                FileChange::Modified
            };
            (location, change)
        }
        C::Rewrite {
            source_location,
            location,
            entry_mode,
            copy,
            ..
        } if !entry_mode.is_tree() => {
            let from = source_location.to_str_lossy().into_owned();
            let change = if *copy {
                FileChange::Copied { from }
            } else {
                FileChange::Renamed { from }
            };
            (location, change)
        }
        _ => return None,
    };
    Some(ChangedFile {
        path: path.to_str_lossy().into_owned(),
        change,
    })
}

fn is_link(mode: gix::object::tree::EntryMode) -> bool {
    mode.kind() == EntryKind::Link
}
