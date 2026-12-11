//! Per-user installation on Windows: `%LOCALAPPDATA%\Programs\Tenon`, a Start menu
//! shortcut and an entry under "Installed apps" (HKCU, so no administrator rights).

use std::io;
use std::os::windows::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::CREATE_NO_WINDOW;

const UNINSTALL_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\Tenon";
const EXECUTABLE: &str = "tenon.exe";

pub(crate) fn dir() -> Option<PathBuf> {
    Some(
        PathBuf::from(std::env::var_os("LOCALAPPDATA")?)
            .join("Programs")
            .join("Tenon"),
    )
}

fn shortcut() -> Option<PathBuf> {
    Some(
        PathBuf::from(std::env::var_os("APPDATA")?)
            .join(r"Microsoft\Windows\Start Menu\Programs\Tenon.lnk"),
    )
}

fn run(program: &str, args: &[&str]) -> io::Result<()> {
    let status = Command::new(program)
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .status()?;
    if status.success() {
        Ok(())
    } else {
        Err(io::Error::other(format!("{program} {args:?}: {status}")))
    }
}

fn missing(what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::NotFound, format!("{what} is not set"))
}

fn set_value(name: &str, kind: &str, data: &str) -> io::Result<()> {
    run(
        "reg.exe",
        &[
            "add",
            UNINSTALL_KEY,
            "/v",
            name,
            "/t",
            kind,
            "/d",
            data,
            "/f",
        ],
    )
}

/// Copies `exe` into the installation folder and registers it; returns the installed
/// executable.
pub(crate) fn install(exe: &Path) -> io::Result<PathBuf> {
    let dir = dir().ok_or_else(|| missing("LOCALAPPDATA"))?;
    std::fs::create_dir_all(&dir)?;
    let target = dir.join(EXECUTABLE);
    if exe != target {
        std::fs::copy(exe, &target)?;
    }
    let target_str = target.to_string_lossy().into_owned();
    let link = shortcut().ok_or_else(|| missing("APPDATA"))?;
    // WScript.Shell is the only shortcut API reachable without COM bindings.
    let script = format!(
        "$s = (New-Object -ComObject WScript.Shell).CreateShortcut('{}'); \
         $s.TargetPath = '{}'; $s.WorkingDirectory = '{}'; $s.Save()",
        quote(&link.to_string_lossy()),
        quote(&target_str),
        quote(&dir.to_string_lossy()),
    );
    run(
        "powershell.exe",
        &["-NoProfile", "-NonInteractive", "-Command", &script],
    )?;
    let uninstall = format!("\"{target_str}\" --uninstall");
    let values: [(&str, &str, &str); 7] = [
        ("DisplayName", "REG_SZ", "Tenon"),
        ("DisplayVersion", "REG_SZ", env!("CARGO_PKG_VERSION")),
        ("DisplayIcon", "REG_SZ", &target_str),
        ("InstallLocation", "REG_SZ", &dir.to_string_lossy()),
        ("UninstallString", "REG_SZ", &uninstall),
        ("NoModify", "REG_DWORD", "1"),
        ("NoRepair", "REG_DWORD", "1"),
    ];
    for (name, kind, data) in values {
        set_value(name, kind, data)?;
    }
    // Installing over an earlier copy replaces its executable in place.
    refresh_icons();
    Ok(target)
}

/// After an update of the installed copy, "Installed apps" shows the new version; the
/// swap itself only replaced the executable.
pub(crate) fn refresh_version(exe: &Path) {
    if dir().is_some_and(|dir| exe == dir.join(EXECUTABLE))
        && let Err(err) = set_value("DisplayVersion", "REG_SZ", env!("CARGO_PKG_VERSION"))
    {
        tracing::warn!("could not update the installed version: {err}");
    }
}

/// After an update the executable is a new file at the same path, which Explorer's icon
/// cache does not notice: the Start menu, the taskbar and pinned items keep the old icon.
/// `ie4uinit -show` makes Explorer reload its icons. Runs in the background.
pub(crate) fn refresh_icons() {
    let started = Command::new("ie4uinit.exe")
        .arg("-show")
        .stdin(std::process::Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn();
    if let Err(err) = started {
        tracing::warn!("could not refresh the icon cache: {err}");
    }
}

/// Removes the registration and the shortcut, then the folder once this process has
/// exited. Settings in `%APPDATA%\tenon` stay.
pub(crate) fn uninstall() -> io::Result<()> {
    let _ = run("reg.exe", &["delete", UNINSTALL_KEY, "/f"]);
    if let Some(link) = shortcut() {
        let _ = std::fs::remove_file(link);
    }
    let dir = dir().ok_or_else(|| missing("LOCALAPPDATA"))?;
    // The running executable cannot delete itself; cmd waits a moment, then does it.
    Command::new("cmd.exe")
        .raw_arg(format!(
            "/c ping -n 3 127.0.0.1 >nul & rmdir /s /q \"{}\"",
            dir.display()
        ))
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()?;
    Ok(())
}

/// A string inside PowerShell single quotes.
fn quote(text: &str) -> String {
    text.replace('\'', "''")
}
