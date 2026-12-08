//! Read-only git access for Tenon, built on gix.
//!
//! Write operations (commit, rebase, push, ...) will go through the git CLI instead, so that
//! the user's git config, hooks, SSH keys and credential helpers apply unchanged.

mod ignore;
mod repo;
mod status;

pub use ignore::IgnoreMatcher;
pub use repo::GitRepo;
