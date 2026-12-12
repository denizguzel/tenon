//! What differs between the desktop platforms: the commands that open a file or folder,
//! reveal a file in the file manager or open a terminal, and where settings, logs and
//! caches live. GPUI-free.

use std::path::PathBuf;
use std::process::Command;

/// A command that opens `path` with its default application (a folder in the file
/// manager).
pub(crate) fn open_path(path: &str) -> Command {
    let mut command = if cfg!(target_os = "macos") {
        Command::new("open")
    } else if cfg!(windows) {
        Command::new("explorer.exe")
    } else {
        Command::new("xdg-open")
    };
    command.arg(path);
    command
}

/// A command that shows `path` selected in the file manager.
pub(crate) fn reveal_path(path: &str) -> Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        let mut command = Command::new("explorer.exe");
        command.raw_arg(format!("/select,\"{path}\""));
        command
    }
    #[cfg(target_os = "macos")]
    {
        let mut command = Command::new("open");
        command.arg("-R").arg(path);
        command
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        // No portable "select"; open the containing folder.
        let parent = std::path::Path::new(path)
            .parent()
            .map(|dir| dir.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.to_owned());
        open_path(&parent)
    }
}

/// A command that opens a terminal in the local folder `path`: Windows Terminal on
/// Windows, Terminal.app on macOS.
pub(crate) fn terminal_at(path: &str) -> Command {
    if cfg!(target_os = "macos") {
        let mut command = Command::new("open");
        command.args(["-a", "Terminal", path]);
        command
    } else {
        let mut command = Command::new("wt.exe");
        command.args(["-d", path]);
        command
    }
}

/// Keeps a console window from flashing up for `command` (Windows); nothing elsewhere.
pub(crate) fn hide_console(command: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    let _ = command;
}

fn home() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .filter(|home| !home.is_empty())
        .map(PathBuf::from)
}

/// The user's home folder (`USERPROFILE` on Windows).
pub(crate) fn home_dir() -> Option<PathBuf> {
    if cfg!(windows) {
        std::env::var_os("USERPROFILE")
            .filter(|dir| !dir.is_empty())
            .map(PathBuf::from)
            .or_else(home)
    } else {
        home()
    }
}

/// Where the settings folder `tenon` goes: `%APPDATA%`, `~/Library/Application Support`
/// on macOS, `$XDG_CONFIG_HOME` (or `~/.config`) elsewhere.
pub(crate) fn config_base() -> Option<PathBuf> {
    if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else if cfg!(target_os = "macos") {
        home().map(|home| home.join("Library").join("Application Support"))
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| home().map(|home| home.join(".config")))
    }
}

/// Where the cache folder `tenon` goes: `%LOCALAPPDATA%`, `~/Library/Caches` on macOS,
/// `$XDG_CACHE_HOME` (or `~/.cache`) elsewhere.
pub(crate) fn cache_base() -> Option<PathBuf> {
    if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
    } else if cfg!(target_os = "macos") {
        home().map(|home| home.join("Library").join("Caches"))
    } else {
        std::env::var_os("XDG_CACHE_HOME")
            .map(PathBuf::from)
            .or_else(|| home().map(|home| home.join(".cache")))
    }
}

/// The folder the window's log goes into: `%LOCALAPPDATA%\tenon\logs`,
/// `~/Library/Logs/tenon` on macOS, `$XDG_STATE_HOME/tenon` (or `~/.local/state/tenon`)
/// elsewhere.
pub(crate) fn log_dir() -> Option<PathBuf> {
    if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA").map(|base| PathBuf::from(base).join("tenon").join("logs"))
    } else if cfg!(target_os = "macos") {
        home().map(|home| home.join("Library").join("Logs").join("tenon"))
    } else {
        std::env::var_os("XDG_STATE_HOME")
            .map(PathBuf::from)
            .or_else(|| home().map(|home| home.join(".local/state")))
            .map(|base| base.join("tenon"))
    }
}
