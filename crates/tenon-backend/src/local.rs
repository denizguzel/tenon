use std::collections::HashMap;
use std::path::{Component, Path};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::Instant;

use tenon_git::GitRepo;
use tenon_model::{
    Error, ErrorKind, RefreshTiming, RepoEvent, RepoId, RepoInfo, RepoStatus, Result,
};
use tenon_watch::{RepoWatcher, WatchConfig, WatchSignal};

use crate::Backend;
use crate::broadcast::Broadcast;

/// Reads repositories in this process and watches them for changes.
///
/// Cheap to clone; clones share the same set of open repositories.
#[derive(Debug, Clone)]
pub struct LocalBackend {
    shared: Arc<Shared>,
}

#[derive(Debug)]
struct Shared {
    config: WatchConfig,
    next_id: AtomicU32,
    repos: Mutex<HashMap<RepoId, OpenRepo>>,
    events: Arc<Broadcast<RepoEvent>>,
}

/// One open repository: a watcher feeding a refresher thread that recomputes the status.
/// Both are absent when the file system cannot be watched.
#[derive(Debug)]
struct OpenRepo {
    git: GitRepo,
    watcher: Option<RepoWatcher>,
    refresher: Option<JoinHandle<()>>,
}

impl Drop for OpenRepo {
    fn drop(&mut self) {
        // Dropping the watcher closes the signal channel, which ends the refresher.
        drop(self.watcher.take());
        if let Some(refresher) = self.refresher.take() {
            let _ = refresher.join();
        }
    }
}

impl LocalBackend {
    pub fn new(config: WatchConfig) -> Self {
        Self {
            shared: Arc::new(Shared {
                config,
                next_id: AtomicU32::new(1),
                repos: Mutex::new(HashMap::new()),
                events: Arc::new(Broadcast::new()),
            }),
        }
    }

    /// Writes `contents` to `rel_path` in the worktree, or deletes it if `None`.
    /// For tooling that needs to trigger a change on this side of a pipe.
    pub fn debug_write_file(
        &self,
        repo: RepoId,
        rel_path: &str,
        contents: Option<&[u8]>,
    ) -> Result<()> {
        let rel = Path::new(rel_path);
        if !rel.components().all(|c| matches!(c, Component::Normal(_))) {
            return Err(Error::internal(format!(
                "not a plain relative path: {rel_path}"
            )));
        }
        let path = self.git(repo)?.workdir().join(rel);
        match contents {
            Some(contents) => std::fs::write(&path, contents),
            None => std::fs::remove_file(&path),
        }
        .map_err(|err| Error::internal(format!("{}: {err}", path.display())))
    }

    fn repos(&self) -> MutexGuard<'_, HashMap<RepoId, OpenRepo>> {
        // A panic while holding the lock cannot leave the map half-updated.
        self.shared
            .repos
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// A handle for this thread; computing a status must not hold the lock.
    fn git(&self, repo: RepoId) -> Result<GitRepo> {
        self.repos()
            .get(&repo)
            .map(|open| open.git.clone())
            .ok_or_else(|| Error::new(ErrorKind::UnknownRepo, format!("{repo} is not open")))
    }
}

impl Backend for LocalBackend {
    fn open_repo(&self, path: &str) -> Result<RepoInfo> {
        let git = GitRepo::discover(Path::new(path))?;
        let id = RepoId(self.shared.next_id.fetch_add(1, Ordering::Relaxed));

        // Watch first, then read: a change between the two is caught either way.
        let (signals_tx, signals_rx) = flume::unbounded();
        let watcher = RepoWatcher::start(git.clone(), self.shared.config.clone(), move |s| {
            let _ = signals_tx.send(s);
        });
        let initial = git.status()?;

        let (watcher, refresher, watch_error) = match watcher {
            Ok(watcher) => {
                let git = git.clone();
                let events = Arc::clone(&self.shared.events);
                let refresher = std::thread::Builder::new()
                    .name(format!("tenon-refresh {id}"))
                    .spawn(move || refresh_loop(id, &git, initial, &signals_rx, &events))
                    .map_err(Error::internal)?;
                (Some(watcher), Some(refresher), None)
            }
            Err(err) => {
                // Still useful without live updates, e.g. on a network share.
                tracing::warn!("cannot watch {}: {err}", git.workdir().display());
                (
                    None,
                    None,
                    Some(Error::new(ErrorKind::WatchUnavailable, err.detail)),
                )
            }
        };

        let info = RepoInfo {
            id,
            workdir: git.workdir().display().to_string(),
            watch_error,
        };
        self.repos().insert(
            id,
            OpenRepo {
                git,
                watcher,
                refresher,
            },
        );
        tracing::info!("opened {id} at {}", info.workdir);
        Ok(info)
    }

    fn close_repo(&self, repo: RepoId) -> Result<()> {
        let open = self.repos().remove(&repo);
        // Dropped outside the lock: it waits for an in-flight refresh to finish.
        match open {
            Some(open) => {
                drop(open);
                tracing::info!("closed {repo}");
                Ok(())
            }
            None => Err(Error::new(
                ErrorKind::UnknownRepo,
                format!("{repo} is not open"),
            )),
        }
    }

    fn status(&self, repo: RepoId) -> Result<RepoStatus> {
        self.git(repo)?.status()
    }

    fn subscribe(&self) -> flume::Receiver<RepoEvent> {
        self.shared.events.subscribe()
    }
}

/// Recomputes the status whenever the watcher signals a change, and reports it if it
/// differs from the last one. Runs until the watcher is dropped.
fn refresh_loop(
    id: RepoId,
    git: &GitRepo,
    mut last: RepoStatus,
    signals: &flume::Receiver<WatchSignal>,
    events: &Broadcast<RepoEvent>,
) {
    while let Ok(signal) = signals.recv() {
        let mut first_event_at = match signal {
            WatchSignal::Changed { first_event_at } => first_event_at,
            WatchSignal::Problem(error) => {
                events.send(&RepoEvent::Problem { repo: id, error });
                continue;
            }
        };
        // Coalesce changes that piled up while the previous status was being computed.
        for signal in signals.try_iter() {
            match signal {
                WatchSignal::Changed { first_event_at: at } => {
                    first_event_at = first_event_at.min(at);
                }
                WatchSignal::Problem(error) => {
                    events.send(&RepoEvent::Problem { repo: id, error });
                }
            }
        }

        let started = Instant::now();
        let status = match git.status() {
            Ok(status) => status,
            Err(error) => {
                tracing::warn!("{id}: status failed: {error}");
                events.send(&RepoEvent::Problem { repo: id, error });
                continue;
            }
        };
        let ready = Instant::now();
        if status == last {
            continue;
        }
        let timing = RefreshTiming {
            since_first_event_us: micros(ready - first_event_at),
            compute_us: micros(ready - started),
        };
        last = status.clone();
        events.send(&RepoEvent::StatusChanged {
            repo: id,
            status,
            timing,
        });
    }
}

fn micros(duration: std::time::Duration) -> u64 {
    u64::try_from(duration.as_micros()).unwrap_or(u64::MAX)
}
