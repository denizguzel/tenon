use tenon_model::{CommitId, Error, FileContent, Result, TreeEntry};

use crate::GitRepo;

impl GitRepo {
    /// The entries of directory `dir` (empty for the root) in the tree of commit `id`:
    /// directories first, then files, each sorted by name.
    pub fn tree(&self, id: &CommitId, dir: &str) -> Result<Vec<TreeEntry>> {
        let _ = (id, dir);
        Err(Error::internal("tree: not implemented yet"))
    }

    /// The contents of `path` in commit `id`.
    pub fn file_at(&self, id: &CommitId, path: &str) -> Result<FileContent> {
        let _ = (id, path);
        Err(Error::internal("file_at: not implemented yet"))
    }
}
