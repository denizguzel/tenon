//! Git-aware file system watcher for Tenon.
//!
//! [`RepoWatcher`] turns raw file system events into a debounced "the status may have
//! changed" signal. It ignores what cannot affect `git status` (object writes, lock files,
//! ignored paths) and, where the platform needs it, avoids watching ignored directories at
//! all so that large `node_modules` or `target` trees do not exhaust inotify watches.

mod classify;
mod watcher;

pub use watcher::{RepoWatcher, Strategy, WatchConfig, WatchSignal, watch_limit};
