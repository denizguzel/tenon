//! Git access for Tenon.
//!
//! Reads (status, refs, log, diffs, trees, blame) use gix. Write operations (commit,
//! rebase, push, ...) go through the git CLI in [`GitRepo::run`], so that the user's git
//! config, hooks, SSH keys and credential helpers apply unchanged.

mod bisect;
mod blame;
mod checkpoint;
mod commit_context;
mod config;
pub mod context_rules;
mod diff;
mod env;
mod failure;
mod ignore;
mod log;
mod merge;
mod metrics;
mod ops;
mod overview;
mod process;
mod program;
mod progress;
mod ref_details;
mod refs;
mod remote_tags;
mod repo;
mod secrets;
mod status;
mod tree;

pub use config::{global_config, set_global_config};
pub use env::{login_environment, resolve_login_environment};
pub use ignore::IgnoreMatcher;
pub use log::LogStep;
pub use ops::{
    CancelToken, ProgressFn, clone_repository, command_lines, command_text, init_repository,
};
pub use overview::month_index;
pub use program::{Detection, GitVersion, MIN_VERSION, detect, set_program, version_of};
pub use remote_tags::REMOTE_TAGS_FILE;
pub use repo::GitRepo;
