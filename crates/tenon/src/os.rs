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
        // The file managers that can select a file (Nautilus, Dolphin, Nemo, Thunar, ...)
        // offer it on the session bus; without `dbus-send` the containing folder opens.
        if let Some(dbus_send) = on_path("dbus-send") {
            let mut command = Command::new(dbus_send);
            command
                .args([
                    "--session",
                    "--type=method_call",
                    "--dest=org.freedesktop.FileManager1",
                    "/org/freedesktop/FileManager1",
                    "org.freedesktop.FileManager1.ShowItems",
                ])
                .arg(format!("array:string:{}", file_uri(path)))
                .arg("string:");
            return command;
        }
        let parent = std::path::Path::new(path)
            .parent()
            .map(|dir| dir.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.to_owned());
        open_path(&parent)
    }
}

/// `path` as a `file://` address, everything but letters, digits and `-._~/` escaped (so
/// it has no comma, which separates the items of a `dbus-send` array).
#[cfg_attr(any(windows, target_os = "macos"), allow(dead_code))]
fn file_uri(path: &str) -> String {
    use std::fmt::Write as _;
    let mut uri = String::from("file://");
    for byte in path.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~/".contains(&byte) {
            uri.push(char::from(byte));
        } else {
            let _ = write!(uri, "%{byte:02X}");
        }
    }
    uri
}

/// The full path of the program `name` in one of the `PATH` folders.
#[cfg_attr(any(windows, target_os = "macos"), allow(dead_code))]
fn on_path(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|dir| dir.join(name))
        .find(|candidate| candidate.is_file())
}

/// The terminals looked for on Linux, the desktop's own choice first. Each starts in the
/// folder it is started from.
const LINUX_TERMINALS: [&str; 13] = [
    "x-terminal-emulator",
    "ptyxis",
    "kgx",
    "gnome-terminal",
    "konsole",
    "xfce4-terminal",
    "ghostty",
    "kitty",
    "alacritty",
    "wezterm",
    "foot",
    "tilix",
    "xterm",
];

/// A command that opens a terminal in the local folder `path`: Windows Terminal on
/// Windows, Terminal.app on macOS, on Linux `$TERMINAL` or the first terminal found.
pub(crate) fn terminal_at(path: &str) -> Command {
    if cfg!(target_os = "macos") {
        let mut command = Command::new("open");
        command.args(["-a", "Terminal", path]);
        command
    } else if cfg!(windows) {
        let mut command = Command::new("wt.exe");
        command.args(["-d", path]);
        command
    } else {
        let chosen = std::env::var_os("TERMINAL")
            .filter(|terminal| !terminal.is_empty())
            .map(PathBuf::from);
        let terminal = chosen
            .or_else(|| LINUX_TERMINALS.iter().find_map(|name| on_path(name)))
            // Not found: starting it fails, and the failure names the usual one.
            .unwrap_or_else(|| PathBuf::from(LINUX_TERMINALS[0]));
        let mut command = Command::new(terminal);
        command.current_dir(path);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_addresses_escape_what_is_not_plain() {
        assert_eq!(file_uri("/work/repo/a.rs"), "file:///work/repo/a.rs");
        assert_eq!(
            file_uri("/work/my repo/a,b #1.rs"),
            "file:///work/my%20repo/a%2Cb%20%231.rs"
        );
        assert_eq!(file_uri("/work/çay.txt"), "file:///work/%C3%A7ay.txt");
    }
}
