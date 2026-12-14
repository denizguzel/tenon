//! The Start page's summary and statistics of a repository.

use std::collections::HashMap;

use tenon_model::{
    AuthorCommits, CommitId, CommitSummary, Head, LineCounts, MonthlyCommits, RefSummary,
    RepoOverview, RepoStatistics, Result, Upstream, WorktreeStatus,
};

use crate::{CancelToken, GitRepo};

/// How many of `HEAD`'s latest commits the overview lists.
const RECENT: usize = 5;

impl GitRepo {
    pub fn overview(&self) -> Result<RepoOverview> {
        let refs = self.refs()?;
        let uncommitted = self.status()?.entries.len() as u32;
        let summary = |id: &CommitId| self.find_commit(id).and_then(|c| crate::log::summary(&c));
        let mut branches: Vec<RefSummary> = refs
            .branches
            .iter()
            .filter_map(|branch| {
                Some(RefSummary {
                    name: branch.name.clone(),
                    commit: summary(&branch.target).ok()?,
                })
            })
            .collect();
        branches.sort_by_key(|b| std::cmp::Reverse(b.commit.author.time));
        let mut tags: Vec<RefSummary> = refs
            .tags
            .iter()
            .filter_map(|tag| {
                Some(RefSummary {
                    name: tag.name.clone(),
                    commit: summary(&tag.target).ok()?,
                })
            })
            .collect();
        tags.sort_by_key(|t| std::cmp::Reverse(t.commit.author.time));
        let upstream = refs
            .branches
            .iter()
            .find(|branch| branch.is_head)
            .and_then(|branch| branch.upstream.clone());
        let mut overview = RepoOverview {
            head: Some(refs.head.clone()),
            upstream,
            uncommitted,
            remotes: refs.remotes,
            branches,
            tags,
            worktrees: refs.worktrees,
            ..RepoOverview::default()
        };
        if matches!(refs.head, Head::Unborn(_)) || refs.head_commit.is_none() {
            return Ok(overview);
        }
        let cancel = CancelToken::default();
        let text = |args: &[&str]| -> Result<String> {
            Ok(String::from_utf8_lossy(&self.query(args, &cancel)?).into_owned())
        };
        overview.commits = text(&["rev-list", "--count", "HEAD"])?
            .trim()
            .parse()
            .unwrap_or(0);
        // A history can have several roots (merged unrelated histories): take the oldest.
        let first = text(&["log", "--max-parents=0", "--format=%at %H", "HEAD"])?
            .lines()
            .filter_map(|line| {
                let (time, id) = line.trim().split_once(' ')?;
                Some((time.parse::<i64>().ok()?, id.to_owned()))
            })
            .min();
        if let Some((_, id)) = first {
            overview.first_commit = Some(summary(&CommitId(id))?.author);
        }
        let max = RECENT.to_string();
        overview.recent = text(&["rev-list", "--max-count", &max, "HEAD"])?
            .lines()
            .filter(|line| !line.is_empty())
            .map(|line| summary(&CommitId(line.to_owned())))
            .collect::<Result<_>>()?;
        overview.last_commit = overview.recent.first().map(|c| c.author.clone());
        Ok(overview)
    }

    /// Every worktree of the repository with its changes, upstream and checked-out
    /// commit. A worktree that cannot be read is listed without them.
    pub fn worktree_statuses(&self) -> Result<Vec<WorktreeStatus>> {
        let worktrees = self.refs()?.worktrees;
        Ok(worktrees
            .into_iter()
            .map(|info| {
                let facts = (!info.missing)
                    .then(|| GitRepo::discover(std::path::Path::new(&info.path)))
                    .and_then(Result::ok)
                    .and_then(|repo| repo.worktree_facts().ok());
                let (uncommitted, lines, upstream, last_commit) = match facts {
                    Some(facts) => (
                        Some(facts.uncommitted),
                        facts.lines,
                        facts.upstream,
                        facts.last_commit,
                    ),
                    None => (None, None, None, None),
                };
                WorktreeStatus {
                    info,
                    uncommitted,
                    lines,
                    upstream,
                    last_commit,
                }
            })
            .collect())
    }

    /// This worktree's changed files and lines, the upstream of its branch and its
    /// `HEAD` commit.
    fn worktree_facts(&self) -> Result<WorktreeFacts> {
        let uncommitted = self.status()?.entries.len() as u32;
        let refs = self.refs()?;
        // A git process per worktree with changes (a clean one has no lines to count).
        let lines = match uncommitted {
            0 => Some(LineCounts::default()),
            _ if refs.head_commit.is_some() => self
                .uncommitted_lines()
                .inspect_err(|error| tracing::debug!("cannot count changed lines: {error}"))
                .ok(),
            _ => None,
        };
        let upstream = refs
            .branches
            .iter()
            .find(|branch| branch.is_head)
            .and_then(|branch| branch.upstream.clone());
        let last_commit = refs
            .head_commit
            .as_ref()
            .and_then(|id| self.find_commit(id).ok())
            .and_then(|commit| crate::log::summary(&commit).ok());
        Ok(WorktreeFacts {
            uncommitted,
            lines,
            upstream,
            last_commit,
        })
    }

    /// Lines added and removed from `HEAD` to the worktree, staged or not, in tracked
    /// files. Binary files count no lines.
    fn uncommitted_lines(&self) -> Result<LineCounts> {
        let args = [
            "diff",
            "HEAD",
            "--numstat",
            "-z",
            "--no-renames",
            "--no-ext-diff",
            "--no-textconv",
        ];
        // Reading must not refresh (and so lock) the index of a worktree in which
        // somebody else, such as a coding agent, may be running git just now.
        let out = self.git_with(&args, &[("GIT_OPTIONAL_LOCKS", "0")])?;
        Ok(numstat_lines(&out))
    }

    /// Commits of `HEAD`'s history by author, and per author and month, for commits
    /// authored between `since` and `until` (seconds since the Unix epoch, inclusive).
    pub fn statistics(&self, since: Option<i64>, until: Option<i64>) -> Result<RepoStatistics> {
        let head = self.refs()?;
        if head.head_commit.is_none() {
            return Ok(RepoStatistics::default());
        }
        let out = self.query(
            &["log", "--no-merges", "--format=%at%x09%aE%x09%aN", "HEAD"],
            &CancelToken::default(),
        )?;
        let text = String::from_utf8_lossy(&out);
        let mut authors: Vec<AuthorCommits> = Vec::new();
        let mut by_email: HashMap<String, usize> = HashMap::new();
        let mut monthly: HashMap<(i32, u32), u32> = HashMap::new();
        for line in text.lines() {
            let mut fields = line.splitn(3, '\t');
            let (Some(time), Some(email), Some(name)) =
                (fields.next(), fields.next(), fields.next())
            else {
                continue;
            };
            let Ok(time) = time.parse::<i64>() else {
                continue;
            };
            if since.is_some_and(|since| time < since) || until.is_some_and(|until| time > until) {
                continue;
            }
            let key = email.to_lowercase();
            let index = *by_email.entry(key).or_insert_with(|| {
                authors.push(AuthorCommits {
                    name: name.to_owned(),
                    email: email.to_owned(),
                    commits: 0,
                });
                authors.len() - 1
            });
            authors[index].commits += 1;
            *monthly
                .entry((month_index(time), index as u32))
                .or_default() += 1;
        }
        // The most commits first; the monthly counts follow the new order.
        let mut order: Vec<usize> = (0..authors.len()).collect();
        order.sort_by_key(|&i| (std::cmp::Reverse(authors[i].commits), i));
        let mut new_index = vec![0u32; authors.len()];
        for (new, &old) in order.iter().enumerate() {
            new_index[old] = new as u32;
        }
        let authors = order.iter().map(|&i| authors[i].clone()).collect();
        let mut monthly: Vec<MonthlyCommits> = monthly
            .into_iter()
            .map(|((month, author), commits)| MonthlyCommits {
                month,
                author: new_index[author as usize],
                commits,
            })
            .collect();
        monthly.sort_by_key(|m| (m.month, m.author));
        Ok(RepoStatistics { authors, monthly })
    }
}

/// What [`GitRepo::worktree_facts`] reads about one worktree.
struct WorktreeFacts {
    uncommitted: u32,
    lines: Option<LineCounts>,
    upstream: Option<Upstream>,
    last_commit: Option<CommitSummary>,
}

/// The sum of `git diff --numstat -z` output: `ADDED\tREMOVED\tPATH\0` per file, with
/// `-` for both counts of a binary file.
fn numstat_lines(out: &str) -> LineCounts {
    let mut counts = LineCounts::default();
    for record in out.split('\0') {
        let mut fields = record.split('\t');
        let (Some(added), Some(removed)) = (fields.next(), fields.next()) else {
            continue;
        };
        if let (Ok(added), Ok(removed)) = (added.trim().parse::<u32>(), removed.parse::<u32>()) {
            counts.added = counts.added.saturating_add(added);
            counts.removed = counts.removed.saturating_add(removed);
        }
    }
    counts
}

/// Months since January 1970 of a Unix time, in UTC.
pub fn month_index(seconds: i64) -> i32 {
    // Howard Hinnant's days-to-civil algorithm.
    let days = seconds.div_euclid(86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    ((year - 1970) * 12 + month - 1) as i32
}

#[cfg(test)]
mod tests {
    use super::{month_index, numstat_lines};
    use tenon_model::LineCounts;

    #[test]
    fn sums_numstat_records() {
        assert_eq!(numstat_lines(""), LineCounts::default());
        assert_eq!(
            numstat_lines(concat!(
                "3\t1\ta.txt\0",
                "-\t-\timage.png\0",
                "10\t0\tdir/b c.rs\0"
            )),
            LineCounts {
                added: 13,
                removed: 1
            }
        );
    }

    #[test]
    fn months_since_1970() {
        assert_eq!(month_index(0), 0);
        assert_eq!(month_index(31 * 86_400), 1); // 1970-02-01
        assert_eq!(month_index(-1), -1); // 1969-12-31
        assert_eq!(month_index(1_709_251_200), 650); // 2024-03-01
        assert_eq!(month_index(1_709_251_199), 649); // 2024-02-29 23:59:59
    }
}
