use std::collections::{HashMap, HashSet};

use gix::bstr::ByteSlice;
use gix::object::tree::EntryKind;
use gix::revision::walk::Sorting;
use tenon_model::{
    AuthorCommits, ChangedFile, CommitDetails, CommitId, CommitSummary, Error, ErrorKind,
    FileChange, LogPage, LogQuery, LogSearchIn, Result, Signature,
};

use crate::GitRepo;

impl GitRepo {
    /// The tree of the first of `parents`, or `None` for a root commit.
    fn first_parent_tree(&self, parents: &[gix::ObjectId]) -> Result<Option<gix::Tree<'_>>> {
        let Some(parent) = parents.first() else {
            return Ok(None);
        };
        let commit = self.inner.find_commit(*parent).map_err(Error::internal)?;
        commit.tree().map(Some).map_err(Error::internal)
    }

    /// A page of the log of all refs; see [`LogPage`] for the order.
    ///
    /// The order comes from gix's `DateOrder` walk (`git log --all --date-order`), which
    /// explores the whole history before it yields the first commit unless a commit-graph
    /// file exists. Without a path or search filter only the commits of the requested page
    /// are read from the object database.
    pub fn log(&self, query: &LogQuery) -> Result<LogPage> {
        let mut tips = self.log_tips(&query.only, &query.hidden)?;
        if query.reflog {
            tips.extend(self.reflog_tips()?);
            tips.sort();
            tips.dedup();
        }
        if tips.is_empty() {
            return Ok(LogPage {
                commits: Vec::new(),
                paths: Vec::new(),
                has_more: false,
            });
        }
        // The names the file had; a rename adds the older one.
        let mut names: Vec<String> = query
            .path
            .as_deref()
            .map(|p| p.trim_matches('/'))
            .filter(|p| !p.is_empty())
            .map(str::to_owned)
            .into_iter()
            .collect();
        let needle = query
            .search
            .as_deref()
            .map(str::to_lowercase)
            .filter(|s| !s.is_empty());
        // A diff search asks git once for every matching commit; the walk below then keeps
        // those, in its own order and with every other filter.
        let diff_matches = match (&needle, query.search_in) {
            (Some(_), LogSearchIn::Diff) => Some(self.diff_matches(query)?),
            _ => None,
        };
        let authors: Vec<String> = query.authors.iter().map(|a| a.to_lowercase()).collect();
        let file_types: Vec<String> = query
            .file_types
            .iter()
            .map(|t| t.trim().trim_start_matches('.').to_lowercase())
            .filter(|t| !t.is_empty())
            .collect();
        let by_author = !authors.is_empty() || query.since.is_some() || query.until.is_some();

        let mut walk = self.inner.rev_walk(tips).sorting(match query.order {
            tenon_model::LogOrder::Date => Sorting::DateOrder,
            tenon_model::LogOrder::Topological => Sorting::TopoOrder,
        });
        if query.first_parent {
            walk = walk.first_parent_only();
        }
        let walk = walk.all().map_err(Error::internal)?;

        let offset = query.offset as usize;
        let limit = query.limit as usize;
        let mut matched = 0usize;
        let mut commits = Vec::new();
        let mut paths = Vec::new();
        let mut has_more = false;
        for info in walk {
            let info = info.map_err(Error::internal)?;
            let mut touched = None;
            if let Some(matches) = &diff_matches
                && !matches.contains(&info.id)
            {
                continue;
            }
            if by_author {
                let loaded = info.object().map_err(Error::internal)?;
                if !author_matches(&loaded, &authors, query.since, query.until)? {
                    continue;
                }
            }
            if !names.is_empty() {
                let Some((name, added)) = self.touched_name(&info, &names)? else {
                    continue;
                };
                if added
                    && let Some(source) = self.rename_source(&info, &name)?
                    && !names.contains(&source)
                {
                    names.push(source);
                }
                touched = Some(name);
            }
            if !file_types.is_empty() && !self.changes_type(&info, &file_types)? {
                continue;
            }
            let mut commit = None;
            if let (Some(needle), None) = (&needle, &diff_matches) {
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
            let mut summary = summary(&commit)?;
            if query.first_parent {
                summary.parents.truncate(1);
            }
            commits.push(summary);
            paths.extend(touched);
        }
        Ok(LogPage {
            commits,
            paths,
            has_more,
        })
    }

    /// Every commit (full id) from `query`'s starting points whose changes add or remove
    /// the search text, from `git log -S -i`. Merges have no diff of their own and never
    /// match.
    fn diff_matches(&self, query: &LogQuery) -> Result<HashSet<gix::ObjectId>> {
        let text = query.search.as_deref().unwrap_or_default();
        let pickaxe = format!("-S{text}");
        let mut args = vec!["log", "-i", "--format=%H", pickaxe.as_str()];
        if query.first_parent {
            args.push("--first-parent");
        }
        let tips: Vec<String>;
        if query.only.is_empty() && query.hidden.is_empty() && !query.reflog {
            args.extend(["--branches", "--tags", "--remotes", "HEAD"]);
        } else {
            let mut ids = self.log_tips(&query.only, &query.hidden)?;
            if query.reflog {
                ids.extend(self.reflog_tips()?);
            }
            ids.sort();
            ids.dedup();
            tips = ids.iter().map(|id| id.to_string()).collect();
            args.extend(tips.iter().map(String::as_str));
        }
        args.push("--");
        let out = self.query(&args, &crate::CancelToken::default())?;
        Ok(String::from_utf8_lossy(&out)
            .lines()
            .filter_map(|line| gix::ObjectId::from_hex(line.trim().as_bytes()).ok())
            .collect())
    }

    /// Whether the commit changed a file with one of the extensions `types` (lowercase,
    /// no dot) compared to its first parent.
    fn changes_type(&self, info: &gix::revision::walk::Info<'_>, types: &[String]) -> Result<bool> {
        let new_tree = info
            .object()
            .map_err(Error::internal)?
            .tree()
            .map_err(Error::internal)?;
        let old_tree = self.first_parent_tree(&info.parent_ids)?;
        let options = gix::diff::Options::default().with_rewrites(None);
        let changes = self
            .inner
            .diff_tree_to_tree(old_tree.as_ref(), Some(&new_tree), options)
            .map_err(Error::internal)?;
        Ok(changes.iter().any(|change| {
            let path = change.location().to_str_lossy().to_lowercase();
            let name = path.rsplit('/').next().unwrap_or_default();
            name.rsplit_once('.')
                .is_some_and(|(stem, ext)| !stem.is_empty() && types.iter().any(|t| t == ext))
        }))
    }

    /// Who wrote how many of the commits the log lists without filters (every branch,
    /// remote branch and tag), the most commits first. Authors are told apart by email,
    /// ignoring case; the name is the most recent one used with it.
    pub fn log_authors(&self) -> Result<Vec<AuthorCommits>> {
        if self.refs()?.head_commit.is_none() && self.log_tips(&[], &[])?.is_empty() {
            return Ok(Vec::new());
        }
        let out = self.query(
            &[
                "log",
                "--format=%aE%x09%aN",
                "--branches",
                "--tags",
                "--remotes",
                "HEAD",
            ],
            &crate::CancelToken::default(),
        )?;
        let mut authors: Vec<AuthorCommits> = Vec::new();
        let mut by_email: HashMap<String, usize> = HashMap::new();
        for line in String::from_utf8_lossy(&out).lines() {
            let Some((email, name)) = line.split_once('\t') else {
                continue;
            };
            let index = *by_email.entry(email.to_lowercase()).or_insert_with(|| {
                authors.push(AuthorCommits {
                    name: name.to_owned(),
                    email: email.to_owned(),
                    commits: 0,
                });
                authors.len() - 1
            });
            authors[index].commits += 1;
        }
        // Stable: equal counts stay in order of first (newest) appearance.
        authors.sort_by_key(|a| std::cmp::Reverse(a.commits));
        Ok(authors)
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
        let old_tree = self.first_parent_tree(&parents)?;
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
    /// The commits an interactive rebase onto `onto` rewrites, oldest first; with `None`,
    /// every commit up to `HEAD` (a rebase from the root).
    pub fn rebase_commits(&self, onto: Option<&CommitId>) -> Result<Vec<CommitSummary>> {
        let range = match onto {
            Some(onto) => {
                self.find_commit(onto)?;
                format!("{}..HEAD", onto.0)
            }
            None => "HEAD".to_owned(),
        };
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

    /// Everything the log starts from: local and remote branches, tags (peeled) and `HEAD`;
    /// with `only`, just those refs; without the refs in `hidden`.
    fn log_tips(&self, only: &[String], hidden: &[String]) -> Result<Vec<gix::ObjectId>> {
        let mut tips = Vec::new();
        if only.is_empty()
            && let Some(id) = self.inner.head().map_err(Error::internal)?.id()
        {
            tips.push(id.detach());
        }
        let platform = self.inner.references().map_err(Error::internal)?;
        let mut add = |mut reference: gix::Reference<'_>| {
            let name = reference.name().as_bstr().to_string();
            if (!only.is_empty() && !only.contains(&name)) || hidden.contains(&name) {
                return;
            }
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

    /// Every commit the reflogs of HEAD and the local branches name, old and new sides,
    /// for showing commits no ref reaches any more.
    fn reflog_tips(&self) -> Result<Vec<gix::ObjectId>> {
        let mut names = vec!["HEAD".to_owned()];
        let platform = self.inner.references().map_err(Error::internal)?;
        for reference in platform.local_branches().map_err(Error::internal)? {
            names.push(
                reference
                    .map_err(Error::internal)?
                    .name()
                    .as_bstr()
                    .to_string(),
            );
        }
        let mut tips = Vec::new();
        for name in names {
            let Ok(reference) = self.inner.find_reference(name.as_str()) else {
                continue;
            };
            let mut log = reference.log_iter();
            let Ok(Some(lines)) = log.all() else {
                continue;
            };
            for line in lines.flatten() {
                for id in [line.previous_oid(), line.new_oid()] {
                    if !id.is_null() && self.inner.find_commit(id).is_ok() {
                        tips.push(id);
                    }
                }
            }
        }
        Ok(tips)
    }

    /// The first of `names` the commit changed compared to its first parent, and whether
    /// the commit added a file under that name.
    fn touched_name(
        &self,
        info: &gix::revision::walk::Info<'_>,
        names: &[String],
    ) -> Result<Option<(String, bool)>> {
        let new_tree = info
            .object()
            .map_err(Error::internal)?
            .tree()
            .map_err(Error::internal)?;
        let old_tree = self.first_parent_tree(&info.parent_ids)?;
        let entry = |tree: &gix::Tree<'_>, name: &str| -> Result<Option<(gix::ObjectId, bool)>> {
            let entry = tree.lookup_entry_by_path(name).map_err(Error::internal)?;
            Ok(entry.map(|e| (e.object_id(), e.mode().is_blob_or_symlink())))
        };
        for name in names {
            let new = entry(&new_tree, name)?;
            let old = match &old_tree {
                Some(tree) => entry(tree, name)?,
                None => None,
            };
            if new != old {
                let added = old.is_none() && new.is_some_and(|(_, file)| file);
                return Ok(Some((name.clone(), added)));
            }
        }
        Ok(None)
    }

    /// The path `path` was renamed from in this commit, if it was.
    fn rename_source(
        &self,
        info: &gix::revision::walk::Info<'_>,
        path: &str,
    ) -> Result<Option<String>> {
        let Some(parent) = info.parent_ids.first() else {
            return Ok(None);
        };
        let old_tree = self
            .inner
            .find_commit(*parent)
            .map_err(Error::internal)?
            .tree()
            .map_err(Error::internal)?;
        let new_tree = info
            .object()
            .map_err(Error::internal)?
            .tree()
            .map_err(Error::internal)?;
        let options = gix::diff::Options::default().with_rewrites(Some(Default::default()));
        let changes = self
            .inner
            .diff_tree_to_tree(Some(&old_tree), Some(&new_tree), options)
            .map_err(Error::internal)?;
        Ok(changes.iter().find_map(|change| match change {
            gix::object::tree::diff::ChangeDetached::Rewrite {
                source_location,
                location,
                copy: false,
                ..
            } if location == path => Some(source_location.to_str_lossy().into_owned()),
            _ => None,
        }))
    }
}

fn author_matches(
    commit: &gix::Commit<'_>,
    authors: &[String],
    since: Option<i64>,
    until: Option<i64>,
) -> Result<bool> {
    let decoded = commit.decode().map_err(Error::internal)?;
    let author = decoded.author().map_err(Error::internal)?;
    let time = author.time().unwrap_or_default().seconds;
    if since.is_some_and(|since| time < since) || until.is_some_and(|until| time > until) {
        return Ok(false);
    }
    if authors.is_empty() {
        return Ok(true);
    }
    let name = author.name.to_str_lossy().to_lowercase();
    let email = author.email.to_str_lossy().to_lowercase();
    Ok(authors.iter().any(|a| *a == email || *a == name))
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

pub(crate) fn summary(commit: &gix::Commit<'_>) -> Result<CommitSummary> {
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
