use std::path::{Path, PathBuf};

use tenon_model::{Error, ErrorKind, Head, Result};

/// An open repository with a worktree.
///
/// `GitRepo` is `Send` but not `Sync`; each thread that needs one should own a clone.
/// Cloning is cheap and shares the underlying object caches' configuration.
#[derive(Debug, Clone)]
pub struct GitRepo {
    pub(crate) inner: gix::Repository,
    workdir: PathBuf,
}

impl GitRepo {
    /// Opens the repository containing `path`, which may be anywhere inside the worktree.
    pub fn discover(path: &Path) -> Result<Self> {
        let path = &std::path::absolute(path).map_err(Error::internal)?;
        let inner = gix::discover(path).map_err(|err| {
            // gix's own error type is not matchable, so classify with the typed lookup.
            match gix::discover::upwards(path) {
                Err(_) => Error::new(
                    ErrorKind::NotARepository {
                        path: path.display().to_string(),
                    },
                    format!("{err:#}"),
                ),
                Ok(_) => Error::internal(err),
            }
        })?;
        let workdir = inner.workdir().map(Path::to_path_buf).ok_or_else(|| {
            Error::new(
                ErrorKind::BareRepository {
                    path: path.display().to_string(),
                },
                "repository has no worktree",
            )
        })?;
        Ok(Self { inner, workdir })
    }

    /// Root of the worktree.
    pub fn workdir(&self) -> &Path {
        &self.workdir
    }

    /// The `.git` directory of this worktree (for linked worktrees, the private one).
    pub fn git_dir(&self) -> &Path {
        self.inner.git_dir()
    }

    /// The directory holding refs and objects; differs from [`Self::git_dir`] in linked
    /// worktrees.
    pub fn common_dir(&self) -> &Path {
        self.inner.common_dir()
    }

    pub fn head(&self) -> Result<Head> {
        let head = self.inner.head().map_err(Error::internal)?;
        if let Some(name) = head.referent_name() {
            let short = name.shorten().to_string();
            return Ok(if head.is_unborn() {
                Head::Unborn(short)
            } else {
                Head::Branch(short)
            });
        }
        let id = head
            .id()
            .ok_or_else(|| Error::internal("detached HEAD without an object id"))?;
        Ok(Head::Detached(id.to_string()))
    }
}
