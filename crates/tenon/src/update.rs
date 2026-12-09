//! Installing Tenon for the current user and updating it from a release folder.
//!
//! A release folder (a network share, a synced folder) holds `tenon.exe` and
//! `latest.json` (`{"version": "0.1.0", "build": 412}`), written by `scripts/release.sh`.
//! Builds are numbered by the commit count of the source (`TENON_BUILD` at build time); a
//! larger number is newer. Updating swaps the executable in place: Windows lets a running
//! executable be renamed, so the old one becomes `tenon.exe.old` and is removed on the
//! next start.

use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// The build number of this executable; 0 for development builds, which never update.
pub(crate) fn current_build() -> u32 {
    option_env!("TENON_BUILD")
        .and_then(|build| build.parse().ok())
        .unwrap_or(0)
}

pub(crate) const MANIFEST: &str = "latest.json";
pub(crate) const EXECUTABLE: &str = "tenon.exe";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Manifest {
    pub(crate) version: String,
    pub(crate) build: u32,
}

pub(crate) fn read_manifest(folder: &Path) -> io::Result<Manifest> {
    let text = std::fs::read_to_string(folder.join(MANIFEST))?;
    serde_json::from_str(&text).map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))
}

/// The release in `folder`, if it is newer than `build`. Development builds (0) never
/// update, so a local build is not replaced by an older release.
pub(crate) fn available(folder: &Path, build: u32) -> io::Result<Option<Manifest>> {
    let manifest = read_manifest(folder)?;
    Ok((build != 0 && manifest.build > build).then_some(manifest))
}

/// Replaces `exe` (normally the running executable) with the release in `folder`. The
/// new file is copied next to `exe` first, so a failed copy leaves `exe` untouched.
pub(crate) fn apply(folder: &Path, exe: &Path) -> io::Result<()> {
    let staged = sibling(exe, "new");
    let old = sibling(exe, "old");
    std::fs::copy(folder.join(EXECUTABLE), &staged)?;
    let _ = std::fs::remove_file(&old);
    std::fs::rename(exe, &old)?;
    if let Err(err) = std::fs::rename(&staged, exe) {
        // Put the running version back rather than leave no executable at all.
        let _ = std::fs::rename(&old, exe);
        return Err(err);
    }
    Ok(())
}

/// Removes what an earlier update left behind; harmless when there is nothing.
pub(crate) fn clean_up(exe: &Path) {
    let _ = std::fs::remove_file(sibling(exe, "old"));
    let _ = std::fs::remove_file(sibling(exe, "new"));
}

/// `tenon.exe` → `tenon.exe.<suffix>`.
fn sibling(exe: &Path, suffix: &str) -> PathBuf {
    let mut name = exe.file_name().unwrap_or_default().to_owned();
    name.push(".");
    name.push(suffix);
    exe.with_file_name(name)
}

/// Per-user installation on Windows: `%LOCALAPPDATA%\Programs\Tenon`, a Start menu
/// shortcut and an entry under "Installed apps" (HKCU, so no administrator rights).
#[cfg(windows)]
pub(crate) mod install {
    use std::io;
    use std::os::windows::process::CommandExt as _;
    use std::path::{Path, PathBuf};
    use std::process::Command;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const UNINSTALL_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\Tenon";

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

    /// Copies `exe` into the installation folder and registers it; returns the installed
    /// executable.
    pub(crate) fn install(exe: &Path) -> io::Result<PathBuf> {
        let dir = dir().ok_or_else(|| missing("LOCALAPPDATA"))?;
        std::fs::create_dir_all(&dir)?;
        let target = dir.join(super::EXECUTABLE);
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
            )?;
        }
        Ok(target)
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
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(folder: &Path, build: u32, contents: &str) {
        std::fs::write(folder.join(EXECUTABLE), contents).unwrap();
        let manifest = Manifest {
            version: "0.1.0".into(),
            build,
        };
        std::fs::write(
            folder.join(MANIFEST),
            serde_json::to_string(&manifest).unwrap(),
        )
        .unwrap();
    }

    #[test]
    fn only_newer_releases_are_offered() {
        let folder = tempfile::tempdir().unwrap();
        release(folder.path(), 12, "new");
        assert_eq!(available(folder.path(), 12).unwrap(), None);
        assert_eq!(available(folder.path(), 13).unwrap(), None);
        assert_eq!(available(folder.path(), 0).unwrap(), None);
        assert_eq!(available(folder.path(), 11).unwrap().unwrap().build, 12);
        assert!(available(&folder.path().join("missing"), 11).is_err());
    }

    #[test]
    fn apply_swaps_the_executable_and_clean_up_removes_the_old_one() {
        let folder = tempfile::tempdir().unwrap();
        release(folder.path(), 2, "new");
        let install = tempfile::tempdir().unwrap();
        let exe = install.path().join(EXECUTABLE);
        std::fs::write(&exe, "old").unwrap();

        apply(folder.path(), &exe).unwrap();
        assert_eq!(std::fs::read_to_string(&exe).unwrap(), "new");
        assert_eq!(
            std::fs::read_to_string(install.path().join("tenon.exe.old")).unwrap(),
            "old"
        );
        clean_up(&exe);
        assert!(!install.path().join("tenon.exe.old").exists());
        assert!(exe.exists());
    }

    #[test]
    fn a_failed_copy_leaves_the_executable_alone() {
        let folder = tempfile::tempdir().unwrap();
        let install = tempfile::tempdir().unwrap();
        let exe = install.path().join(EXECUTABLE);
        std::fs::write(&exe, "old").unwrap();
        assert!(apply(folder.path(), &exe).is_err());
        assert_eq!(std::fs::read_to_string(&exe).unwrap(), "old");
    }
}
