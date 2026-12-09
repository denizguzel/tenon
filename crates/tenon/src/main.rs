//! Tenon, the desktop git client.
//!
//! `tenon [REPO_PATH]` opens the window (Windows only for now); `tenon --console REPO_PATH`
//! prints the live status in the terminal instead.

mod agent;
mod changes;
mod console;
mod graph;
mod i18n;
mod settings;
mod text;
#[cfg(windows)]
mod ui;

use std::process::ExitCode;
use std::sync::Arc;

use tenon_backend::{LocalBackend, Router};
use tenon_watch::WatchConfig;

fn main() -> ExitCode {
    i18n::init();

    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let console = args.first().is_some_and(|arg| arg == "--console");
    if console {
        args.remove(0);
    }
    let router = Arc::new(Router::with_boxed_launcher(
        LocalBackend::new(WatchConfig::default()),
        agent::launcher(),
    ));

    #[cfg(windows)]
    if !console {
        ui::run(router, args.into_iter().next());
        return ExitCode::SUCCESS;
    }
    console::run(&router, &args)
}
