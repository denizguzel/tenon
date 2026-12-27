//! Per-user installation on Windows: `%LOCALAPPDATA%\Programs\Tenon`, a Start menu
//! shortcut and an entry under "Installed apps" (HKCU, so no administrator rights).

use std::io;
use std::os::windows::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::CREATE_NO_WINDOW;

const UNINSTALL_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\Tenon";
const EXECUTABLE: &str = "tenon.exe";
const PUBLISHER: &str = "Handcut";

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
    let dir_str = dir.to_string_lossy().into_owned();
    let url = format!("https://github.com/{}", super::REPO);
    let size_kb = estimated_size_kb(&dir).map(|kb| kb.to_string());
    let mut values = vec![
        ("DisplayName", "REG_SZ", "Tenon"),
        ("DisplayVersion", "REG_SZ", env!("CARGO_PKG_VERSION")),
        ("Publisher", "REG_SZ", PUBLISHER),
        ("URLInfoAbout", "REG_SZ", url.as_str()),
        ("DisplayIcon", "REG_SZ", target_str.as_str()),
        ("InstallLocation", "REG_SZ", dir_str.as_str()),
        ("UninstallString", "REG_SZ", uninstall.as_str()),
        ("NoModify", "REG_DWORD", "1"),
        ("NoRepair", "REG_DWORD", "1"),
    ];
    if let Some(size) = size_kb.as_deref() {
        values.push(("EstimatedSize", "REG_DWORD", size));
    }
    for (name, kind, data) in values {
        set_value(name, kind, data)?;
    }
    Ok(target)
}

/// Total size of the installed files in `dir`, in KiB (`EstimatedSize` in Windows'
/// Uninstall registry key is a `REG_DWORD` in KiB). Ignores `.old`/`.new` files left by
/// an in-progress update.
fn estimated_size_kb(dir: &Path) -> Option<u32> {
    let bytes = dir_size_bytes(dir);
    (bytes > 0).then(|| u32::try_from(bytes.div_ceil(1024)).unwrap_or(u32::MAX))
}

fn dir_size_bytes(dir: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    let mut total = 0u64;
    for entry in entries.flatten() {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let path = entry.path();
        if kind.is_dir() {
            total = total.saturating_add(dir_size_bytes(&path));
        } else if kind.is_file()
            && !is_update_leftover(&path)
            && let Ok(meta) = entry.metadata()
        {
            total = total.saturating_add(meta.len());
        }
    }
    total
}

fn is_update_leftover(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("old") || ext.eq_ignore_ascii_case("new"))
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

/// After an update the "Installed apps" entry shows the new version and size; the swap
/// itself only replaced the executable. Only entries that exist and point at this
/// executable's folder are touched: the installer's, or the one `--install` writes. A
/// copy run from anywhere else leaves them alone.
pub(crate) fn refresh_version(exe: &Path) {
    let version = env!("CARGO_PKG_VERSION");
    let (major, minor) = {
        let mut parts = version.split(['.', '-']);
        (parts.next().unwrap_or("0"), parts.next().unwrap_or("0"))
    };
    let size_kb = exe
        .parent()
        .and_then(estimated_size_kb)
        .map(|kb| kb.to_string());
    let url = format!("https://github.com/{}", super::REPO);
    for key in [installer_key(), UNINSTALL_KEY.to_owned()] {
        let Some(location) = query_value(&key, "InstallLocation") else {
            continue;
        };
        if !is_location_of(&location, exe) {
            continue;
        }
        let mut values = vec![("DisplayVersion", "REG_SZ", version)];
        if let Some(size) = size_kb.as_deref() {
            values.push(("EstimatedSize", "REG_DWORD", size));
        }
        if key == UNINSTALL_KEY {
            // Backfill metadata earlier `--install` versions did not write.
            values.push(("Publisher", "REG_SZ", PUBLISHER));
            values.push(("URLInfoAbout", "REG_SZ", url.as_str()));
        } else {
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
                tracing::warn!("could not update the installed entry in {key}: {err}");
            }
        }
    }
}

/// Windows keeps showing the icon of the old executable in the taskbar, on the desktop and
/// in the Start menu until something tells it to read the icons again. The installer does
/// that itself (`ChangesAssociations` in `packaging/windows/tenon.iss`).
pub(crate) fn refresh_icon() {
    if let Err(err) = run("ie4uinit.exe", &["-show"]) {
        tracing::warn!("could not refresh the icon: {err}");
    }
}

/// Locale-independent Windows 10/11 taskbar and Start unpin via
/// `IStartMenuPinnedList::RemoveFromList`. Must run while the target files still exist.
const UNPIN_SCRIPT: &str = r#"param([string]$TargetExe, [string]$StartLnk)
try {
  Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public static class HandcutUnpin {
  [ComImport, Guid("4CD19ADA-25A5-4A32-B3B7-347BEE5BE36B"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
  interface IStartMenuPinnedList { [PreserveSig] int RemoveFromList(IShellItem pitem); }
  [ComImport, Guid("43826D1E-E718-42EE-BC55-A1E261C37BFE"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
  interface IShellItem {}
  [DllImport("shell32.dll", CharSet = CharSet.Unicode)]
  static extern int SHCreateItemFromParsingName(string p, IntPtr b, ref Guid r, out IShellItem i);
  public static void Unpin(string path) {
    if (string.IsNullOrEmpty(path) || !System.IO.File.Exists(path)) return;
    Guid clsid = new Guid("A2A9545D-A0C2-42B4-9708-A0B2BADD77C8");
    Guid iid = new Guid("43826D1E-E718-42EE-BC55-A1E261C37BFE");
    IShellItem item;
    if (SHCreateItemFromParsingName(path, IntPtr.Zero, ref iid, out item) != 0 || item == null) return;
    object obj = Activator.CreateInstance(Type.GetTypeFromCLSID(clsid));
    ((IStartMenuPinnedList)obj).RemoveFromList(item);
    Marshal.ReleaseComObject(obj); Marshal.ReleaseComObject(item);
  }
}
"@
  $tb = Join-Path $env:APPDATA "Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar"
  $ws = New-Object -ComObject WScript.Shell
  Get-ChildItem -LiteralPath $tb -Filter "*.lnk" -ErrorAction SilentlyContinue | ForEach-Object {
    if ($ws.CreateShortcut($_.FullName).TargetPath -ieq $TargetExe) { [HandcutUnpin]::Unpin($_.FullName) }
  }
  [HandcutUnpin]::Unpin($StartLnk)
  [HandcutUnpin]::Unpin($TargetExe)
} catch {}
"#;

/// Removes any taskbar or Start pins pointing at Tenon. Best-effort: failures never stop
/// uninstall.
fn unpin_from_taskbar(exe: &Path, start_link: Option<&Path>) {
    let script_path = std::env::temp_dir().join(format!("tenon-unpin-{}.ps1", std::process::id()));
    if std::fs::write(&script_path, UNPIN_SCRIPT).is_err() {
        return;
    }
    let script_str = script_path.to_string_lossy().into_owned();
    let exe_str = exe.to_string_lossy().into_owned();
    let start_str = start_link.map_or_default(|p| p.to_string_lossy().into_owned());
    let _ = run(
        "powershell.exe",
        &[
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-File",
            &script_str,
            &exe_str,
            &start_str,
        ],
    );
    let _ = std::fs::remove_file(script_path);
}

/// Removes taskbar pins, the registration and the shortcut, then the folder once this
/// process has exited. Settings in `%APPDATA%\tenon` stay.
pub(crate) fn uninstall() -> io::Result<()> {
    let dir = dir().ok_or_else(|| missing("LOCALAPPDATA"))?;
    let link = shortcut();
    // Unpin while the executable and Start menu shortcut still exist.
    unpin_from_taskbar(&dir.join(EXECUTABLE), link.as_deref());
    let _ = run("reg.exe", &["delete", UNINSTALL_KEY, "/f"]);
    if let Some(link) = link {
        let _ = std::fs::remove_file(link);
    }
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

    #[test]
    fn estimated_size_sums_installed_files_in_kib_and_skips_update_leftovers() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(estimated_size_kb(dir.path()), None);

        std::fs::write(dir.path().join("tenon.exe"), vec![0u8; 2049]).unwrap();
        std::fs::write(dir.path().join("tenon.exe.old"), vec![0u8; 4096]).unwrap();
        std::fs::write(dir.path().join("tenon.exe.new"), vec![0u8; 4096]).unwrap();
        assert_eq!(estimated_size_kb(dir.path()), Some(3));

        std::fs::create_dir(dir.path().join("sub")).unwrap();
        std::fs::write(dir.path().join("sub").join("extra.dat"), vec![0u8; 1024]).unwrap();
        assert_eq!(estimated_size_kb(dir.path()), Some(4));
    }
}
