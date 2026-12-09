//! The [`Backend`] trait and its implementations.
//!
//! The UI talks to every repository through a [`Backend`], so Windows and WSL repositories
//! take the same code path:
//!
//! - [`LocalBackend`] reads repositories in-process and watches them for changes.
//! - [`RemoteBackend`] forwards to a `tenon-agent` process over its stdin/stdout.
//! - [`serve`] exposes a [`LocalBackend`] over a byte stream; `tenon-agent` is a thin
//!   wrapper around it.
//! - [`Router`] picks the right backend for a path, starting (and if needed installing)
//!   the agent of a WSL distribution on first use.

mod broadcast;
mod local;
mod location;
mod remote;
mod router;
mod server;
mod wsl;

pub use local::LocalBackend;
pub use location::{Location, locate};
pub use remote::{AgentCommand, RemoteBackend};
pub use router::{AgentLauncher, Resolved, Router};
pub use server::serve;
pub use wsl::{BundledAgent, WslLauncher};

use tenon_model::{RepoEvent, RepoId, RepoInfo, RepoStatus, Result};

/// Access to git repositories, wherever they live.
///
/// Methods block until the result is available; call them off the UI thread.
pub trait Backend: Send + Sync + std::fmt::Debug {
    /// Opens the repository containing `path` and starts watching it. `path` uses the
    /// backend's own path syntax.
    fn open_repo(&self, path: &str) -> Result<RepoInfo>;

    /// Stops watching the repository and forgets its id.
    fn close_repo(&self, repo: RepoId) -> Result<()>;

    /// Computes the current status.
    fn status(&self, repo: RepoId) -> Result<RepoStatus>;

    /// A new, independent stream of the events of every repository opened through this
    /// backend, starting now. The stream ends when the backend can no longer deliver events,
    /// e.g. because the agent process exited.
    fn subscribe(&self) -> flume::Receiver<RepoEvent>;
}
