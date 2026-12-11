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
    set_value_in(UNINSTALL_KEY, name, kind, data)
}

fn set_value_in(key: &str, name: &str, kind: &str, data: &str) -> io::Result<()> {
    run(
        "reg.exe",
        &["add", key, "/v", name, "/t", kind, "/d", data, "/f"],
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
    Ok(target)
}

/// The "Installed apps" entry of the Windows installer (`packaging/windows/tenon.iss`),
/// which Inno Setup names after the AppId.
fn installer_key() -> String {
    format!(
        r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\{{{}}}_is1",
        env!("TENON_WINDOWS_APP_ID")
    )
}

/// A string value of a registry key, or `None` when the key or the value is missing.
fn query_value(key: &str, name: &str) -> Option<String> {
    let output = Command::new("reg.exe")
        .args(["query", key, "/v", name])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| registry_value(&String::from_utf8_lossy(&output.stdout), name))
        .flatten()
}

/// The data of `name` in `reg query` output: `    <name>    REG_SZ    <data>`.
fn registry_value(output: &str, name: &str) -> Option<String> {
    output.lines().find_map(|line| {
        let rest = line.trim_start().strip_prefix(name)?;
        let (_, data) = rest.trim_start().split_once(char::is_whitespace)?;
        Some(data.trim().to_owned())
    })
}

/// Whether `location` (as an installer wrote it) is the folder holding `exe`. Windows
/// paths compare without case and without a trailing separator.
fn is_location_of(location: &str, exe: &Path) -> bool {
    let norm = |path: &str| path.trim().trim_end_matches(['\\', '/']).to_lowercase();
    exe.parent().is_some_and(|dir| {
        !location.trim().is_empty() && norm(location) == norm(&dir.to_string_lossy())
    })
}

/// After an update the "Installed apps" entry shows the new version; the swap itself only
/// replaced the executable. Only entries that exist and point at this executable's folder
/// are touched: the installer's, or the one `--install` writes. A copy run from anywhere
/// else leaves them alone.
pub(crate) fn refresh_version(exe: &Path) {
    let version = env!("CARGO_PKG_VERSION");
    let (major, minor) = {
        let mut parts = version.split(['.', '-']);
        (parts.next().unwrap_or("0"), parts.next().unwrap_or("0"))
    };
    for key in [installer_key(), UNINSTALL_KEY.to_owned()] {
        let Some(location) = query_value(&key, "InstallLocation") else {
            continue;
        };
        if !is_location_of(&location, exe) {
            continue;
        }
        let mut values = vec![("DisplayVersion", "REG_SZ", version)];
        if key != UNINSTALL_KEY {
            // Inno Setup also writes the version as numbers.
            for name in ["MajorVersion", "VersionMajor"] {
                values.push((name, "REG_DWORD", major));
            }
            for name in ["MinorVersion", "VersionMinor"] {
                values.push((name, "REG_DWORD", minor));
            }
        }
        for (name, kind, data) in values {
            if let Err(err) = set_value_in(&key, name, kind, data) {
                tracing::warn!("could not update the installed version in {key}: {err}");
            }
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_value_from_reg_query_output() {
        let output = "\r\nHKEY_CURRENT_USER\\Software\\X\r\n    InstallLocation    REG_SZ    C:\\Users\\me\\AppData\\Local\\Programs\\Tenon\\\r\n\r\n";
        assert_eq!(
            registry_value(output, "InstallLocation").as_deref(),
            Some(r"C:\Users\me\AppData\Local\Programs\Tenon\")
        );
        assert_eq!(registry_value(output, "DisplayVersion"), None);
    }

    #[test]
    fn only_the_installed_folder_counts() {
        let exe = Path::new(r"C:\Users\me\AppData\Local\Programs\Tenon\tenon.exe");
        assert!(is_location_of(
            r"C:\Users\me\AppData\Local\Programs\Tenon\",
            exe
        ));
        assert!(is_location_of(
            r"c:\users\ME\appdata\local\programs\tenon",
            exe
        ));
        assert!(!is_location_of(r"C:\Users\me\Downloads", exe));
        assert!(!is_location_of("", exe));
    }

    #[test]
    fn the_installer_key_names_the_app_id() {
        assert!(installer_key().ends_with(&format!("\\{{{}}}_is1", env!("TENON_WINDOWS_APP_ID"))));
    }
}
