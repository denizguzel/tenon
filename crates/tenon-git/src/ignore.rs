use std::path::Path;

use tenon_model::{Error, Result};

use crate::GitRepo;

/// Answers "is this path ignored?" using the repository's `.gitignore` files,
/// `.git/info/exclude` and `core.excludesFile`.
///
/// It reads ignore files lazily and caches them, so create a fresh matcher after an ignore
/// file changes.
pub struct IgnoreMatcher<'repo> {
    stack: gix::AttributeStack<'repo>,
}

impl std::fmt::Debug for IgnoreMatcher<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("IgnoreMatcher").finish_non_exhaustive()
    }
}

impl GitRepo {
    pub fn ignore_matcher(&self) -> Result<IgnoreMatcher<'_>> {
        let index = self.inner.index_or_empty().map_err(Error::internal)?;
        let stack = self
            .inner
            .excludes(
                &index,
                None,
                gix::worktree::stack::state::ignore::Source::WorktreeThenIdMappingIfNotSkipped,
            )
            .map_err(Error::internal)?;
        Ok(IgnoreMatcher { stack })
    }
}

impl IgnoreMatcher<'_> {
    /// `rel_path` is relative to the worktree root. Errors count as "not ignored" so that a
    /// broken ignore file never hides changes.
    pub fn is_ignored(&mut self, rel_path: &Path, is_dir: bool) -> bool {
        let mode = if is_dir {
            gix::index::entry::Mode::DIR
        } else {
            gix::index::entry::Mode::FILE
        };
        self.stack
            .at_path(rel_path, Some(mode))
            .is_ok_and(|platform| platform.is_excluded())
    }
}
