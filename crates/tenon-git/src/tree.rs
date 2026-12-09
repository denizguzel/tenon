use gix::bstr::ByteSlice;
use gix::object::tree::EntryKind;
use tenon_model::{CommitId, Error, ErrorKind, FileContent, Result, TreeEntry, TreeEntryKind};

use crate::GitRepo;

/// Files larger than this are reported as [`FileContent::TooLarge`].
const MAX_TEXT_SIZE: u64 = 10 * 1024 * 1024;
/// Like git, only the start of a file is checked for NUL bytes to detect binary data.
const BINARY_SNIFF_LEN: usize = 8000;

impl GitRepo {
    /// The entries of directory `dir` (empty for the root) in the tree of commit `id`:
    /// directories first, then files, each sorted by name.
    pub fn tree(&self, id: &CommitId, dir: &str) -> Result<Vec<TreeEntry>> {
        let dir = dir.trim_matches('/');
        let root = self.find_commit(id)?.tree().map_err(Error::internal)?;
        let tree = if dir.is_empty() {
            root
        } else {
            let entry = root
                .lookup_entry_by_path(dir)
                .map_err(Error::internal)?
                .filter(|e| e.mode().is_tree())
                .ok_or_else(|| not_found(dir))?;
            entry
                .object()
                .map_err(Error::internal)?
                .try_into_tree()
                .map_err(Error::internal)?
        };

        let mut entries = Vec::new();
        for entry in tree.iter() {
            let entry = entry.map_err(Error::internal)?;
            let kind = match entry.mode().kind() {
                EntryKind::Tree => TreeEntryKind::Directory,
                EntryKind::Blob => TreeEntryKind::File,
                EntryKind::BlobExecutable => TreeEntryKind::Executable,
                EntryKind::Link => TreeEntryKind::Symlink,
                EntryKind::Commit => TreeEntryKind::Submodule,
            };
            let name = entry.filename().to_str_lossy().into_owned();
            let path = if dir.is_empty() {
                name.clone()
            } else {
                format!("{dir}/{name}")
            };
            entries.push(TreeEntry { name, path, kind });
        }
        entries.sort_by(|a, b| {
            let a_file = a.kind != TreeEntryKind::Directory;
            let b_file = b.kind != TreeEntryKind::Directory;
            (a_file, &a.name).cmp(&(b_file, &b.name))
        });
        Ok(entries)
    }

    /// The contents of `path` in commit `id`.
    pub fn file_at(&self, id: &CommitId, path: &str) -> Result<FileContent> {
        let path = path.trim_matches('/');
        let tree = self.find_commit(id)?.tree().map_err(Error::internal)?;
        let entry = tree
            .lookup_entry_by_path(path)
            .map_err(Error::internal)?
            .filter(|e| {
                matches!(
                    e.mode().kind(),
                    EntryKind::Blob | EntryKind::BlobExecutable | EntryKind::Link
                )
            })
            .ok_or_else(|| not_found(path))?;

        let size = self
            .inner
            .find_header(entry.object_id())
            .map_err(Error::internal)?
            .size();
        if size > MAX_TEXT_SIZE {
            return Ok(FileContent::TooLarge { size });
        }
        let blob = entry.object().map_err(Error::internal)?;
        Ok(classify(blob.data.clone(), size))
    }

    /// Contents of `path` in the worktree, e.g. a file with conflict markers.
    pub fn worktree_file(&self, path: &str) -> Result<FileContent> {
        let path = path.trim_matches('/');
        let relative = std::path::Path::new(path);
        if path.is_empty()
            || relative
                .components()
                .any(|c| !matches!(c, std::path::Component::Normal(_)))
        {
            return Err(not_found(path));
        }
        let full = self.workdir().join(relative);
        let metadata = std::fs::metadata(&full).map_err(|_| not_found(path))?;
        if !metadata.is_file() {
            return Err(not_found(path));
        }
        let size = metadata.len();
        if size > MAX_TEXT_SIZE {
            return Ok(FileContent::TooLarge { size });
        }
        let data = std::fs::read(&full).map_err(Error::internal)?;
        Ok(classify(data, size))
    }
}

/// Text if it has no NUL bytes near the start and is UTF-8, like git decides.
fn classify(data: Vec<u8>, size: u64) -> FileContent {
    if data[..data.len().min(BINARY_SNIFF_LEN)].contains(&0) {
        return FileContent::Binary { size };
    }
    match String::from_utf8(data) {
        Ok(text) => FileContent::Text(text),
        Err(_) => FileContent::Binary { size },
    }
}

fn not_found(path: &str) -> Error {
    Error::new(
        ErrorKind::NotFound {
            what: path.to_string(),
        },
        format!("no such path in the tree: {path}"),
    )
}
