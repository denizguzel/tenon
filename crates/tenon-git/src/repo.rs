use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use tenon_model::{Error, ErrorKind, Head, Result};

/// An open repository with a worktree.
///
/// `GitRepo` is `Send` but not `Sync`; each thread that needs one should own a clone.
/// Cloning is cheap and shares the underlying object caches' configuration.
#[derive(Debug, Clone)]
pub struct GitRepo {
    pub(crate) inner: gix::Repository,
    workdir: PathBuf,
    /// gix reads the configuration once, when the repository is opened; git commands
    /// change it later (remotes, upstreams). Shared by all clones.
    config: Arc<Mutex<ConfigState>>,
}

#[derive(Debug)]
struct ConfigState {
    /// When `.git/config` was last modified, as seen by the last check.
    stamp: Option<SystemTime>,
    /// The repository reopened after the configuration changed.
    reopened: Option<gix::ThreadSafeRepository>,
}

impl GitRepo {
    /// Opens the repository containing `path`, which may be anywhere inside the worktree.
    pub fn discover(path: &Path) -> Result<Self> {
        let path = &std::path::absolute(path).map_err(Error::internal)?;
        if !path.exists() {
            return Err(Error::new(
                ErrorKind::PathNotFound {
                    path: path.display().to_string(),
                },
                format!("{} does not exist", path.display()),
            ));
        }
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
        let config = Arc::new(Mutex::new(ConfigState {
            stamp: config_stamp(inner.common_dir()),
            reopened: None,
        }));
        Ok(Self {
            inner,
            workdir,
            config,
        })
    }

    /// This repository with its configuration as it is on disk now, if that changed since
    /// it was opened; `None` when nothing changed.
    pub(crate) fn with_current_config(&self) -> Option<GitRepo> {
        let stamp = config_stamp(self.inner.common_dir());
        let mut state = self
            .config
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if state.stamp != stamp {
            match gix::discover(&self.workdir) {
                Ok(repo) => {
                    state.stamp = stamp;
                    state.reopened = Some(repo.into_sync());
                }
                Err(error) => tracing::debug!("reopening for the new config failed: {error}"),
            }
        }
        let inner = state.reopened.as_ref()?.to_thread_local();
        Some(GitRepo {
            inner,
            workdir: self.workdir.clone(),
            config: Arc::clone(&self.config),
        })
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

/// When the repository's `config` file was last modified.
fn config_stamp(common_dir: &Path) -> Option<SystemTime> {
    std::fs::metadata(common_dir.join("config"))
        .and_then(|meta| meta.modified())
        .ok()
}
