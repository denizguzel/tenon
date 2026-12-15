//! `tenon-agent`: serves the repositories on this machine to the Tenon UI.
//!
//! The UI starts it (inside WSL: `wsl.exe -d <distro> --exec tenon-agent`) and speaks the
//! `tenon-proto` protocol over its stdin and stdout. Logs go to stderr; set `TENON_LOG`
//! (e.g. `TENON_LOG=debug`) to change the level.

use std::io::IsTerminal;
use std::path::PathBuf;
use std::process::ExitCode;

use tenon_backend::{LocalBackend, askpass, serve};
use tenon_watch::WatchConfig;
use tracing_subscriber::EnvFilter;

// The static (musl) build: musl's allocator is much slower than glibc's.
#[cfg(target_env = "musl")]
#[global_allocator]
static ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

fn main() -> ExitCode {
    // git runs the agent to ask for passwords; see `tenon_backend::askpass`.
    if let Some(code) = askpass::run_if_requested() {
        return code;
    }
    if std::env::args()
        .nth(1)
        .is_some_and(|arg| arg == "--version")
    {
        println!("tenon-agent {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }
    if std::io::stdout().is_terminal() {
        eprintln!(
            "tenon-agent speaks a binary protocol on stdin/stdout and is started by Tenon.\n\
             Use `tenon-probe` to try it out by hand."
        );
        return ExitCode::from(2);
    }

    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_env("TENON_LOG").unwrap_or_else(|_| EnvFilter::new("warn")),
        )
        .with_writer(std::io::stderr)
        .init();

    // `wsl.exe --exec` skips the login shell; git needs what the profile sets
    // (`SSH_AUTH_SOCK`, `PATH`, ...) for push, fetch and hooks.
    tenon_git::resolve_login_environment();

    let backend = match askpass::current_executable() {
        Some(exe) => LocalBackend::with_askpass(WatchConfig::default(), exe),
        None => LocalBackend::new(WatchConfig::default()),
    };
    backend.set_graph_cache(graph_cache());
    match serve(&backend, std::io::stdin().lock(), std::io::stdout()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            tracing::error!("connection failed: {err}");
            ExitCode::FAILURE
        }
    }
}

/// Where History's graphs are saved: `$XDG_CACHE_HOME/tenon/graph`, or
/// `~/.cache/tenon/graph`.
fn graph_cache() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CACHE_HOME")
        .filter(|dir| !dir.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME")
                .filter(|dir| !dir.is_empty())
                .map(|home| PathBuf::from(home).join(".cache"))
        })?;
    Some(base.join("tenon").join("graph"))
}
