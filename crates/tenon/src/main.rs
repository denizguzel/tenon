//! Tenon, the desktop git client.
//!
//! `tenon [REPO_PATH] [--commit REV | --diff FROM[..TO]]` opens the window, or shows the
//! repository (and the commit or the changes) in the window that is already open;
//! `tenon --console REPO_PATH` prints the live status in the terminal instead.
//! `tenon tabs`, `tenon group …` and `tenon close …` arrange its tabs (see `control`).

// Release builds of the window have no console; logs go to a file (see `logging`).
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod agent;
// Only the window writes commit messages with AI.
#[cfg_attr(not(gui), allow(dead_code, unused_imports))]
mod ai;
#[cfg_attr(not(gui), allow(dead_code))]
#[cfg_attr(not(gui), allow(dead_code))]
mod avatar;
#[cfg_attr(not(gui), allow(dead_code))]
mod bisect;
#[cfg_attr(not(gui), allow(dead_code))]
mod blame;
#[cfg_attr(not(gui), allow(dead_code))]
mod branch_choices;
mod changes;
mod commits;
mod console;
#[cfg(gui)]
mod control;
#[cfg_attr(not(gui), allow(dead_code))]
mod custom;
mod diff_cursor;
mod diff_toolbar;
#[cfg_attr(not(gui), allow(dead_code))]
mod editors;
// Only the window draws the graph.
#[cfg_attr(not(gui), allow(dead_code))]
mod graph;
#[cfg_attr(not(gui), allow(dead_code))]
mod graph_rows;
#[cfg(gui)]
mod handoff;
#[cfg_attr(not(gui), allow(dead_code))]
mod hosting;
mod i18n;
// Only the window loads diffs while files change.
#[cfg_attr(not(gui), allow(dead_code))]
mod latest_load;
#[cfg_attr(not(gui), allow(dead_code))]
mod licenses;
// Only the window lists the log.
#[cfg_attr(not(gui), allow(dead_code))]
mod log_rows;
mod logging;
#[cfg_attr(not(gui), allow(dead_code))]
mod merge;
#[cfg_attr(not(gui), allow(dead_code))]
mod net;
#[cfg_attr(not(gui), allow(dead_code))]
mod os;
#[cfg_attr(not(gui), allow(dead_code))]
mod palette_query;
mod patch;
#[cfg_attr(not(gui), allow(dead_code))]
mod paths;
#[cfg_attr(not(gui), allow(dead_code))]
mod perf;
#[cfg_attr(not(gui), allow(dead_code))]
mod preview;
#[cfg_attr(not(gui), allow(dead_code))]
mod ref_selection;
mod ref_tree;
#[cfg_attr(not(gui), allow(dead_code))]
mod references;
#[cfg_attr(not(gui), allow(dead_code))]
mod repo_scan;
mod settings;
#[cfg_attr(not(gui), allow(dead_code))]
mod ssh;
mod sync;
#[cfg_attr(not(gui), allow(dead_code))]
mod tab_groups;
#[cfg_attr(not(gui), allow(dead_code))]
mod tab_titles;
mod text;
#[cfg(gui)]
mod ui;
#[cfg_attr(not(gui), allow(dead_code))]
mod update;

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
    #[cfg(any(windows, target_os = "linux"))]
    if let Some(code) = install_command(args.first().map(String::as_str)) {
        return code;
    }
    // A restart after an update: wait for the old version to exit first, so its
    // settings are saved before they are read below.
    let updated = args.first().is_some_and(|arg| arg == update::UPDATED_ARG);
    if updated {
        args.remove(0);
    }
    if let Ok(exe) = std::env::current_exe() {
        if updated {
            update::finish(&exe);
        }
        update::clean_up(&exe);
    }
    let settings_path = settings::Settings::default_path();
    let settings = settings_path
        .as_deref()
        .map(settings::Settings::load)
        .unwrap_or_default();
    i18n::init(settings.language.as_deref());
    #[cfg(gui)]
    if !console && let Some(invocation) = control::parse(&args) {
        return match invocation {
            Ok(invocation) => control::run(&invocation, settings_path.as_deref()),
            Err(handoff::UsageError) => usage(),
        };
    }
    // Started from Finder or the Dock, the app has launchd's bare environment: no PATH
    // entries from the shell profile (Homebrew, git-lfs, hooks' tools), no SSH_AUTH_SOCK.
    // A Linux desktop's launcher likewise knows nothing the shell's own files set up.
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    tenon_backend::resolve_login_environment();

    let router = Arc::new(Router::with_boxed_launcher(
        local_backend(),
        agent::launcher(),
    ));

    #[cfg(gui)]
    if !console {
        let request = match handoff::parse(&args) {
            Ok(request) => request,
            Err(handoff::UsageError) => return usage(),
        };
        let config_dir = settings_path.as_deref().and_then(std::path::Path::parent);
        // A window that is already open shows it; a restart after an update must not
        // talk to the version it replaces.
        if !request.is_empty()
            && !updated
            && config_dir.is_some_and(|dir| handoff::send(dir, &request))
        {
            return ExitCode::SUCCESS;
        }
        let requests = config_dir.and_then(handoff::listen);
        ui::run(router, settings, settings_path, request, requests);
        return ExitCode::SUCCESS;
    }
    console::run(&router, &args)
}

#[cfg(gui)]
fn usage() -> ExitCode {
    eprintln!("{}", i18n::fl!("cli-usage"));
    ExitCode::from(2)
}

/// `--install` (copy this executable to the per-user folder, register it, start it) and
/// `--uninstall` (what "Installed apps" runs on Windows). On Linux the folder is
/// `~/.local/bin` and registering adds Tenon to the application menu.
#[cfg(any(windows, target_os = "linux"))]
fn install_command(arg: Option<&str>) -> Option<ExitCode> {
    let result = match arg? {
        "--install" => std::env::current_exe().and_then(|exe| {
            let installed = update::setup::install(&exe)?;
            std::process::Command::new(installed).spawn().map(drop)
        }),
        "--uninstall" => update::setup::uninstall(),
        _ => return None,
    };
    Some(match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            tracing::error!("{arg:?} failed: {err}");
            ExitCode::FAILURE
        }
    })
}

fn local_backend() -> LocalBackend {
    let backend = match askpass::current_executable() {
        Some(exe) => LocalBackend::with_askpass(WatchConfig::default(), exe),
        None => LocalBackend::new(WatchConfig::default()),
    };
    backend.set_graph_cache(graph_cache_dir());
    backend
}

/// Where the in-process backend saves History's graphs: `tenon/graph` in the system's
/// cache folder; with `TENON_CONFIG_DIR` (development builds), `graph` inside it.
fn graph_cache_dir() -> Option<std::path::PathBuf> {
    if let Some(dir) = std::env::var_os("TENON_CONFIG_DIR").filter(|dir| !dir.is_empty()) {
        return Some(std::path::PathBuf::from(dir).join("graph"));
    }
    os::cache_base().map(|base| base.join("tenon").join("graph"))
}
