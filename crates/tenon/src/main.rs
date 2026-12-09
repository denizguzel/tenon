//! Tenon, the desktop git client.
//!
//! `tenon [REPO_PATH]` opens the window (Windows only for now); `tenon --console REPO_PATH`
//! prints the live status in the terminal instead.

// Release builds of the window have no console; logs go to a file (see `logging`).
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod agent;
#[cfg_attr(not(windows), allow(dead_code))]
mod blame;
mod changes;
mod commits;
mod console;
#[cfg_attr(not(windows), allow(dead_code))]
mod custom;
// Only the window (Windows for now) draws the graph.
#[cfg_attr(not(windows), allow(dead_code))]
mod graph;
#[cfg_attr(not(windows), allow(dead_code))]
mod hosting;
mod i18n;
mod logging;
mod patch;
#[cfg_attr(not(windows), allow(dead_code))]
mod paths;
mod ref_tree;
mod settings;
mod sync;
mod text;
#[cfg(windows)]
mod ui;

use std::process::ExitCode;
use std::sync::Arc;

use tenon_backend::{LocalBackend, Router, askpass};
use tenon_watch::WatchConfig;

fn main() -> ExitCode {
    // git runs this executable to ask for passwords; see `tenon_backend::askpass`.
    if let Some(code) = askpass::run_if_requested() {
        return code;
    }
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let console = args.first().is_some_and(|arg| arg == "--console");
    if console {
        args.remove(0);
    }
    logging::init(console);
    let settings_path = settings::Settings::default_path();
    let settings = settings_path
        .as_deref()
        .map(settings::Settings::load)
        .unwrap_or_default();
    i18n::init(settings.language.as_deref());

    let router = Arc::new(Router::with_boxed_launcher(
        local_backend(),
        agent::launcher(),
    ));

    #[cfg(windows)]
    if !console {
        ui::run(router, settings, settings_path, args.into_iter().next());
        return ExitCode::SUCCESS;
    }
    console::run(&router, &args)
}

fn local_backend() -> LocalBackend {
    match askpass::current_executable() {
        Some(exe) => LocalBackend::with_askpass(WatchConfig::default(), exe),
        None => LocalBackend::new(WatchConfig::default()),
    }
}
