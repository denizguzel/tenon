//! `tenon-agent`: serves the repositories on this machine to the Tenon UI.
//!
//! The UI starts it (inside WSL: `wsl.exe -d <distro> --exec tenon-agent`) and speaks the
//! `tenon-proto` protocol over its stdin and stdout. Logs go to stderr; set `TENON_LOG`
//! (e.g. `TENON_LOG=debug`) to change the level.

use std::io::IsTerminal;
use std::process::ExitCode;

use tenon_backend::{LocalBackend, serve};
use tenon_watch::WatchConfig;
use tracing_subscriber::EnvFilter;

fn main() -> ExitCode {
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

    let backend = LocalBackend::new(WatchConfig::default());
    match serve(&backend, std::io::stdin().lock(), std::io::stdout()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            tracing::error!("connection failed: {err}");
            ExitCode::FAILURE
        }
    }
}
