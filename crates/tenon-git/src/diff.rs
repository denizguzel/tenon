//! File diffs.
//!
//! Why the git CLI and not gix: the patches must be accepted by `git apply` (also trimmed
//! to single hunks) and must match what git itself would show. That needs git's own
//! handling of `core.autocrlf` and attributes, `-w`, rename detection, mode lines, `index`
//! lines and "\ No newline at end of file", all of which gix's blob diff leaves to the
//! caller. Reproducing them is a lot of code for a ~4 ms process start. gix is still used
//! for the cheap parts: finding the index/tree entries and blob sizes (so oversized files
//! are rejected before git reads them) and a commit's parent.

use gix::bstr::ByteSlice;
use tenon_model::{
    DiffContent, DiffOptions, DiffSides, DiffTarget, Error, ErrorKind, FileDiff, Result,
};

use crate::GitRepo;
use crate::ops::{CancelToken, exec};

/// Files above this size on either side are not diffed.
const MAX_FILE_SIZE: u64 = 10 * 1024 * 1024;

impl GitRepo {
    pub fn diff(&self, target: &DiffTarget, options: &DiffOptions) -> Result<FileDiff> {
        self.diff_cancellable(target, options, &CancelToken::default())
    }

    /// Like [`Self::diff`]; `cancel` stops git and fails with [`ErrorKind::Cancelled`].
    pub fn diff_cancellable(
        &self,
        target: &DiffTarget,
        options: &DiffOptions,
        cancel: &CancelToken,
    ) -> Result<FileDiff> {
        match target {
            DiffTarget::Unstaged { path } => self.diff_unstaged(path, options, cancel),
            DiffTarget::Staged { path } => {
                let old = self.head_blob_size(path)?;
                let new = self.index_blob_size(path)?;
                if let Some(too_large) = too_large(old, new) {
                    return Ok(plain_result(path, None, too_large));
                }
                let out = self.git_diff(&["--cached"], options, &[path], cancel)?;
                Ok(self.finish(path, None, &out))
            }
            DiffTarget::Commit { id, path } => self.diff_commit(&id.0, path, options, cancel),
        }
    }

    fn diff_unstaged(
        &self,
        path: &str,
        options: &DiffOptions,
        cancel: &CancelToken,
    ) -> Result<FileDiff> {
        let worktree = std::fs::symlink_metadata(self.workdir().join(path))
            .ok()
            .map(|m| m.len());
        let index = self.index_blob_size(path)?;
        if let Some(too_large) = too_large(index, worktree) {
            return Ok(plain_result(path, None, too_large));
        }
        // A submodule's entry has no size here (its commit is not in this repository), so
        // ask the index whether the path is tracked.
        let tracked = index.is_some() || self.in_index(path)?;
        let out = if !tracked {
            if worktree.is_none() {
                return Err(Error::new(
                    ErrorKind::NotFound { what: path.into() },
                    format!("{path} is neither tracked nor in the worktree"),
                ));
            }
            // Untracked: the whole file as added. `--no-index` exits with 1 on differences.
            self.git_diff(&["--no-index"], options, &["/dev/null", path], cancel)?
        } else {
            self.git_diff(&[], options, &[path], cancel)?
        };
        Ok(self.finish(path, None, &out))
    }

    fn diff_commit(
        &self,
        id: &str,
        path: &str,
        options: &DiffOptions,
        cancel: &CancelToken,
    ) -> Result<FileDiff> {
        let commit = self
            .inner
            .rev_parse_single(id)
            .map_err(|err| Error::new(ErrorKind::NotFound { what: id.into() }, format!("{err:#}")))?
            .object()
            .map_err(Error::internal)?
            .peel_to_commit()
            .map_err(Error::internal)?;
        let new_id = commit.id;
        let base = match commit.parent_ids().next() {
            Some(parent) => parent.detach(),
            None => gix::ObjectId::empty_tree(self.inner.object_hash()),
        };
        let new_size = self.tree_blob_size(&commit.tree().map_err(Error::internal)?, path)?;
        let old_size = match self.inner.find_object(base).map_err(Error::internal)? {
            object if object.kind == gix::object::Kind::Commit => {
                let tree = object.into_commit().tree().map_err(Error::internal)?;
                self.tree_blob_size(&tree, path)?
            }
            _ => None,
        };
        if let Some(too_large) = too_large(old_size, new_size) {
            return Ok(plain_result(path, None, too_large));
        }

        let range = [base.to_string(), new_id.to_string()];
        let range: Vec<&str> = range.iter().map(String::as_str).collect();
        let run = |extra: &[&str], paths: &[&str]| -> Result<String> {
            let mut revs = extra.to_vec();
            revs.extend(range.iter().copied());
            self.git_diff(&revs, options, paths, cancel)
        };
        let out = run(&[], &[path])?;
        if out.starts_with("diff --git") && out.contains("\nnew file mode") {
            // An added file may be the new half of a rename: look for the old path.
            if let Some(old_path) = self.renamed_from(&range, path, cancel)? {
                let out = run(&["-M"], &[&old_path, path])?;
                return Ok(self.finish(path, Some(old_path), &out));
            }
        }
        Ok(self.finish(path, None, &out))
    }

    /// The path `path` was renamed from in `base..new`, if git detects a rename.
    fn renamed_from(
        &self,
        range: &[&str],
        path: &str,
        cancel: &CancelToken,
    ) -> Result<Option<String>> {
        let mut args: Vec<String> = ["diff", "--no-ext-diff", "-M", "--name-status", "-z"]
            .map(str::to_owned)
            .into();
        args.extend(range.iter().map(|s| (*s).to_owned()));
        let finished = exec(self.workdir(), &args, None, &[], cancel, &mut |_| {})?;
        let mut fields = finished.stdout.split(|&b| b == 0);
        while let Some(status) = fields.next() {
            if status.is_empty() {
                continue;
            }
            let paths = if matches!(status[0], b'R' | b'C') {
                2
            } else {
                1
            };
            let names: Vec<&[u8]> = fields.by_ref().take(paths).collect();
            if paths == 2
                && status[0] == b'R'
                && names.get(1).is_some_and(|n| *n == path.as_bytes())
            {
                return Ok(Some(String::from_utf8_lossy(names[0]).into_owned()));
            }
        }
        Ok(None)
    }

    /// Runs `git diff` for one file and returns the raw patch text.
    fn git_diff(
        &self,
        mode: &[&str],
        options: &DiffOptions,
        paths: &[&str],
        cancel: &CancelToken,
    ) -> Result<String> {
        let mut args: Vec<String> = [
            "--literal-pathspecs",
            "-c",
            "diff.noprefix=false",
            "-c",
            "diff.mnemonicPrefix=false",
            "diff",
            "--no-color",
            "--no-ext-diff",
            "--no-textconv",
            "--src-prefix=a/",
            "--dst-prefix=b/",
        ]
        .map(str::to_owned)
        .into();
        args.push(format!("-U{}", options.context_lines));
        if options.ignore_whitespace {
            args.push("--ignore-all-space".into());
        }
        if !mode.contains(&"-M") {
            args.push("--no-renames".into());
        }
        args.extend(mode.iter().map(|s| (*s).to_owned()));
        args.push("--".into());
        args.extend(paths.iter().map(|s| (*s).to_owned()));
        let finished = exec(self.workdir(), &args, None, &[], cancel, &mut |_| {})?;
        // `--no-index` reports differences with exit code 1.
        let ok = finished.success() || (mode.contains(&"--no-index") && finished.code == Some(1));
        if !ok {
            return Err(Error::new(
                ErrorKind::GitFailed {
                    command: "diff".into(),
                    message: finished.stderr.trim().to_owned(),
                    reason: crate::failure::classify(&finished.stderr),
                },
                format!("git diff exited with {:?}", finished.code),
            ));
        }
        // Lossy only for non-UTF-8 content; such files show with replacement characters.
        Ok(String::from_utf8_lossy(&finished.stdout).into_owned())
    }

    fn finish(&self, path: &str, old_path: Option<String>, patch: &str) -> FileDiff {
        let content = classify(patch);
        FileDiff {
            path: path.to_owned(),
            old_path,
            content,
        }
    }

    /// Both sides of `target` as bytes, for previewing images. `old_path` is where the file
    /// was before a rename. Sides larger than the diff limit are left out. A Git LFS
    /// pointer is replaced by the file it points to when that is in the local LFS store.
    pub fn diff_sides(&self, target: &DiffTarget, old_path: Option<&str>) -> Result<DiffSides> {
        let index_blob = |path: &str| -> Result<Option<Vec<u8>>> {
            let index = self.inner.index_or_empty().map_err(Error::internal)?;
            match index.entry_by_path(path.as_bytes().as_bstr()) {
                Some(entry) => self.blob_bytes(entry.id),
                None => Ok(None),
            }
        };
        let tree_blob = |tree: Option<gix::Tree<'_>>, path: &str| -> Result<Option<Vec<u8>>> {
            let Some(tree) = tree else { return Ok(None) };
            match tree.lookup_entry_by_path(path).map_err(Error::internal)? {
                Some(entry) => self.blob_bytes(entry.object_id()),
                None => Ok(None),
            }
        };
        let head_tree = || {
            self.inner
                .head_commit()
                .ok()
                .and_then(|commit| commit.tree().ok())
        };
        Ok(match target {
            DiffTarget::Unstaged { path } => DiffSides {
                old: index_blob(old_path.unwrap_or(path))?,
                new: self.worktree_bytes(path)?,
            },
            DiffTarget::Staged { path } => DiffSides {
                old: tree_blob(head_tree(), old_path.unwrap_or(path))?,
                new: index_blob(path)?,
            },
            DiffTarget::Commit { id, path } => {
                let commit = self.find_commit(id)?;
                let parent = commit
                    .parent_ids()
                    .next()
                    .and_then(|parent| parent.object().ok())
                    .and_then(|object| object.try_into_commit().ok())
                    .and_then(|parent| parent.tree().ok());
                DiffSides {
                    old: tree_blob(parent, old_path.unwrap_or(path))?,
                    new: tree_blob(commit.tree().ok(), path)?,
                }
            }
        })
    }

    fn blob_bytes(&self, id: gix::ObjectId) -> Result<Option<Vec<u8>>> {
        match self.blob_size(id)? {
            Some(size) if size <= MAX_FILE_SIZE => {}
            _ => return Ok(None),
        }
        Ok(self
            .inner
            .find_object(id)
            .ok()
            .filter(|object| object.kind == gix::object::Kind::Blob)
            .map(|object| {
                self.lfs_content(&object.data)
                    .unwrap_or_else(|| object.data.clone())
            }))
    }

    /// The file a Git LFS pointer stands for, from the local LFS store, if `blob` is a
    /// pointer and the object has been downloaded (and is within the diff limit).
    fn lfs_content(&self, blob: &[u8]) -> Option<Vec<u8>> {
        let pointer = LfsPointer::parse(blob)?;
        if pointer.size > MAX_FILE_SIZE {
            return None;
        }
        let oid = &pointer.oid;
        let path = self
            .common_dir()
            .join("lfs/objects")
            .join(&oid[..2])
            .join(&oid[2..4])
            .join(oid);
        std::fs::read(path)
            .ok()
            .filter(|bytes| bytes.len() as u64 == pointer.size)
    }

    fn worktree_bytes(&self, path: &str) -> Result<Option<Vec<u8>>> {
        let relative = std::path::Path::new(path);
        if relative
            .components()
            .any(|c| !matches!(c, std::path::Component::Normal(_)))
        {
            return Ok(None);
        }
        let full = self.workdir().join(relative);
        match std::fs::metadata(&full) {
            Ok(meta) if meta.is_file() && meta.len() <= MAX_FILE_SIZE => {
                std::fs::read(&full).map(Some).map_err(Error::internal)
            }
            _ => Ok(None),
        }
    }

    fn in_index(&self, path: &str) -> Result<bool> {
        let index = self.inner.index_or_empty().map_err(Error::internal)?;
        Ok(index.entry_by_path(path.as_bytes().as_bstr()).is_some())
    }

    fn index_blob_size(&self, path: &str) -> Result<Option<u64>> {
        let index = self.inner.index_or_empty().map_err(Error::internal)?;
        match index.entry_by_path(path.as_bytes().as_bstr()) {
            Some(entry) => self.blob_size(entry.id),
            None => Ok(None),
        }
    }

    fn head_blob_size(&self, path: &str) -> Result<Option<u64>> {
        let Ok(commit) = self.inner.head_commit() else {
            return Ok(None); // Unborn branch.
        };
        self.tree_blob_size(&commit.tree().map_err(Error::internal)?, path)
    }

    fn tree_blob_size(&self, tree: &gix::Tree<'_>, path: &str) -> Result<Option<u64>> {
        match tree.lookup_entry_by_path(path).map_err(Error::internal)? {
            Some(entry) => self.blob_size(entry.object_id()),
            None => Ok(None),
        }
    }

    fn blob_size(&self, id: gix::ObjectId) -> Result<Option<u64>> {
        // Submodule entries point at commits that are not in this object database.
        Ok(self.inner.find_header(id).ok().map(|h| h.size()))
    }
}

/// A Git LFS pointer file: the object's SHA-256 and size.
struct LfsPointer {
    oid: String,
    size: u64,
}

impl LfsPointer {
    /// `blob` read as a pointer (`version https://git-lfs.github.com/spec/v1`, `oid
    /// sha256:<hex>`, `size <bytes>`), if it is one.
    fn parse(blob: &[u8]) -> Option<Self> {
        if blob.len() > 1024 {
            return None;
        }
        let text = std::str::from_utf8(blob).ok()?;
        let mut lines = text.lines();
        if !lines
            .next()?
            .starts_with("version https://git-lfs.github.com/spec/")
        {
            return None;
        }
        let (mut oid, mut size) = (None, None);
        for line in lines {
            if let Some(hex) = line.strip_prefix("oid sha256:") {
                oid = Some(hex.trim().to_owned());
            } else if let Some(bytes) = line.strip_prefix("size ") {
                size = bytes.trim().parse().ok();
            }
        }
        let oid =
            oid.filter(|oid| oid.len() == 64 && oid.bytes().all(|b| b.is_ascii_hexdigit()))?;
        Some(Self { oid, size: size? })
    }
}

fn too_large(old: Option<u64>, new: Option<u64>) -> Option<DiffContent> {
    (old.unwrap_or(0) > MAX_FILE_SIZE || new.unwrap_or(0) > MAX_FILE_SIZE).then(|| {
        DiffContent::TooLarge {
            old_size: old.unwrap_or(0),
            new_size: new.unwrap_or(0),
        }
    })
}

fn plain_result(path: &str, old_path: Option<String>, content: DiffContent) -> FileDiff {
    FileDiff {
        path: path.to_owned(),
        old_path,
        content,
    }
}

fn classify(patch: &str) -> DiffContent {
    if patch.trim().is_empty() {
        return DiffContent::Unchanged;
    }
    let mut has_hunk = false;
    let mut has_structure = false;
    for line in patch.lines() {
        if line.starts_with("@@ ") {
            has_hunk = true;
            break;
        }
        if line.starts_with("Binary files ") || line == "GIT binary patch" {
            return DiffContent::Binary;
        }
        has_structure |= line.starts_with("new file mode")
            || line.starts_with("deleted file mode")
            || line.starts_with("rename from")
            || line.starts_with("old mode");
    }
    if has_hunk || has_structure {
        DiffContent::Text {
            patch: patch.to_owned(),
        }
    } else {
        // Nothing but whitespace with `-w`.
        DiffContent::Unchanged
    }
}
