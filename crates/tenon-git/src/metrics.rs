//! How big a repository is, for the performance check: files in the index, commits and
//! the object store.

use tenon_model::{Error, RepoMetrics, Result};

use crate::GitRepo;
use crate::ops::{CancelToken, exec};

impl GitRepo {
    /// Counts the index entries, the commits of `HEAD` and the object store. The watch
    /// fields are left for the caller, which owns the watcher.
    pub fn metrics(&self) -> Result<RepoMetrics> {
        let tracked_files = self
            .inner
            .index_or_empty()
            .map_err(Error::internal)?
            .entries()
            .len() as u64;
        // Fails before the first commit, which has none to count.
        let commits = self
            .git_output(&["rev-list", "--count", "HEAD"])
            .ok()
            .and_then(|out| out.trim().parse().ok())
            .unwrap_or(0);
        let objects = parse_count_objects(&self.git_output(&["count-objects", "-v"])?);
        Ok(RepoMetrics {
            tracked_files,
            commits,
            os: std::env::consts::OS.to_owned(),
            ..objects
        })
    }

    /// The output of a read-only git command, or its failure.
    fn git_output(&self, args: &[&str]) -> Result<String> {
        let args: Vec<String> = args.iter().map(|arg| (*arg).to_owned()).collect();
        let finished = exec(
            self.workdir(),
            &args,
            None,
            &[],
            &CancelToken::default(),
            &mut |_, _| {},
        )?;
        if !finished.success() {
            return Err(finished.into_error(&args[0]));
        }
        Ok(String::from_utf8_lossy(&finished.stdout).into_owned())
    }
}

/// The object store fields of `git count-objects -v` (`count: 12`, `size-pack: 340`, …).
fn parse_count_objects(text: &str) -> RepoMetrics {
    let mut metrics = RepoMetrics::default();
    for line in text.lines() {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let Ok(value) = value.trim().parse::<u64>() else {
            continue;
        };
        let field = match key.trim() {
            "count" => &mut metrics.loose_objects,
            "size" => &mut metrics.loose_size_kib,
            "in-pack" => &mut metrics.packed_objects,
            "packs" => &mut metrics.packs,
            "size-pack" => &mut metrics.pack_size_kib,
            "garbage" => &mut metrics.garbage,
            _ => continue,
        };
        *field = value;
    }
    metrics
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_count_objects() {
        let metrics = parse_count_objects(
            "count: 12\nsize: 48\nin-pack: 3400\npacks: 2\nsize-pack: 1024\n\
             prune-packable: 0\ngarbage: 1\nsize-garbage: 4\n",
        );
        assert_eq!(metrics.loose_objects, 12);
        assert_eq!(metrics.loose_size_kib, 48);
        assert_eq!(metrics.packed_objects, 3400);
        assert_eq!(metrics.packs, 2);
        assert_eq!(metrics.pack_size_kib, 1024);
        assert_eq!(metrics.garbage, 1);
    }
}
