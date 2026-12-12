//! Log output: stderr for the console view, a file for the window, which has no console in
//! release builds. The level comes from `TENON_LOG` (default `info`).

use std::path::PathBuf;

use tracing_subscriber::EnvFilter;

/// Where the window writes its log: `%LOCALAPPDATA%\tenon\logs\tenon.log` on Windows,
/// `~/Library/Logs/tenon/tenon.log` on macOS, `$XDG_STATE_HOME/tenon/tenon.log` (or
/// `~/.local/state/tenon`) elsewhere; with
/// `TENON_CONFIG_DIR` (development builds), `logs` inside it.
pub(crate) fn log_file() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("TENON_CONFIG_DIR").filter(|dir| !dir.is_empty()) {
        return Some(PathBuf::from(dir).join("logs").join("tenon.log"));
    }
    crate::os::log_dir().map(|dir| dir.join("tenon.log"))
}

/// Installs the global subscriber. Logging problems never stop the app.
pub(crate) fn init(console: bool) {
    let filter = EnvFilter::try_from_env("TENON_LOG").unwrap_or_else(|_| EnvFilter::new("info"));
    let builder = tracing_subscriber::fmt().with_env_filter(filter);
    if console || !cfg!(gui) {
        let _ = builder.with_writer(std::io::stderr).try_init();
        return;
    }
    let file = log_file().and_then(|path| {
        std::fs::create_dir_all(path.parent()?).ok()?;
        // One run per file: the previous run's log is kept next to it.
        let _ = std::fs::rename(&path, path.with_extension("old.log"));
        std::fs::File::create(&path).ok()
    });
    match file {
        Some(file) => {
            let _ = builder
                .with_ansi(false)
                .with_writer(std::sync::Mutex::new(file))
                .try_init();
        }
        None => {
            let _ = builder.with_writer(std::io::stderr).try_init();
        }
    }
}
