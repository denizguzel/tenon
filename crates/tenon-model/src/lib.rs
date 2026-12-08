//! Domain types shared by every Tenon crate.
//!
//! These types carry data, never user-facing text. Turning them into localized strings is
//! the UI's job, so nothing here should contain prose meant for the user.

mod error;
mod event;
mod repo;
mod status;

pub use error::{Error, ErrorKind};
pub use event::{RefreshTiming, RepoEvent};
pub use repo::{Head, RepoId, RepoInfo};
pub use status::{FileChange, RepoStatus, StatusEntry};

/// Result type used across Tenon's library crates.
pub type Result<T, E = Error> = std::result::Result<T, E>;
