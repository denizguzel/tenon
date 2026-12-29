//! Per-user installation on Linux: the executable in `~/.local/bin`, an entry for the
//! desktop's application menu and the icon under `$XDG_DATA_HOME` (`~/.local/share`).
//! Nothing needs root, and updates replace the executable where it is.

use std::io;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::SystemTime;

const EXECUTABLE: &str = "tenon";
/// Named after the window's application id, which is how desktops match the two.
const DESKTOP_ENTRY: &str = "applications/tenon.desktop";
const ICON: &str = "icons/hicolor/256x256/apps/tenon.png";
const ICON_PNG: &[u8] = include_bytes!("../../assets/tenon.png");

/// Where the executable goes: `~/.local/bin`.
fn bin_dir() -> Option<PathBuf> {
    Some(crate::os::home_dir()?.join(".local").join("bin"))
}

/// `$XDG_DATA_HOME`, or `~/.local/share`.
fn data_dir() -> Option<PathBuf> {
    std::env::var_os("XDG_DATA_HOME")
        .filter(|dir| !dir.is_empty())
        .map(PathBuf::from)
        .or_else(|| Some(crate::os::home_dir()?.join(".local").join("share")))
}

fn no_home() -> io::Error {
    io::Error::new(io::ErrorKind::NotFound, "HOME is not set")
}

/// Copies `exe` into `~/.local/bin` and adds it to the application menu; returns the
/// installed executable.
pub(crate) fn install(exe: &Path) -> io::Result<PathBuf> {
    install_into(
        exe,
        &bin_dir().ok_or_else(no_home)?,
        &data_dir().ok_or_else(no_home)?,
    )
}

fn install_into(exe: &Path, bin: &Path, data: &Path) -> io::Result<PathBuf> {
    std::fs::create_dir_all(bin)?;
    let target = bin.join(EXECUTABLE);
    if exe != target {
        // Through a new file and a rename: an installed copy may be running, and a
        // running executable cannot be written to.
        let staged = bin.join(format!("{EXECUTABLE}.new"));
        std::fs::copy(exe, &staged)?;
        std::fs::set_permissions(&staged, std::fs::Permissions::from_mode(0o755))?;
        std::fs::rename(&staged, &target)?;
    }
    write(&data.join(ICON), ICON_PNG)?;
    write(&data.join(DESKTOP_ENTRY), desktop_entry(&target).as_bytes())?;
    refresh_icon_cache(data);
    Ok(target)
}

/// After an in-app update, rewrites the per-user hicolor icon from the new binary and
/// notifies the desktop's icon cache so launchers and docks pick up icon changes.
pub(crate) fn refresh_icon(exe: &Path) {
    let Some(data) = data_dir() else {
        return;
    };
    let bin = bin_dir();
    if let Err(err) = refresh_icon_in(exe, bin.as_deref(), &data) {
        tracing::warn!("could not refresh the Linux icon: {err}");
    }
}

fn refresh_icon_in(exe: &Path, bin: Option<&Path>, data: &Path) -> io::Result<()> {
    let icon_path = data.join(ICON);
    let installed_here = bin.is_some_and(|dir| exe == dir.join(EXECUTABLE));
    if !installed_here && !icon_path.is_file() {
        return Ok(());
    }
    write(&icon_path, ICON_PNG)?;
    refresh_icon_cache(data);
    Ok(())
}

/// Touches the hicolor theme directory (per the Freedesktop Icon Theme spec) and invokes
/// `gtk-update-icon-cache` when available. Best-effort: desktop environments without the
/// helper still watch the theme directory timestamp.
fn refresh_icon_cache(data: &Path) {
    let theme_dir = data.join("icons").join("hicolor");
    if let Ok(dir) = std::fs::File::open(&theme_dir) {
        let _ = dir.set_modified(SystemTime::now());
    }
    let _ = Command::new("gtk-update-icon-cache")
        .args(["-q", "-t", "-f"])
        .arg(&theme_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, bytes)
}

/// The application menu entry that starts `exe`.
fn desktop_entry(exe: &Path) -> String {
    format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=Tenon\n\
         GenericName=Git Client\n\
         Comment=A git client that shows every change the moment it happens\n\
         Exec={}\n\
         Icon=tenon\n\
         Terminal=false\n\
         Categories=Development;RevisionControl;\n\
         StartupWMClass=tenon\n\
         StartupNotify=true\n",
        exec_argument(&exe.to_string_lossy())
    )
}

/// `text` as one argument of a desktop entry's `Exec` line: quoted, with the characters
/// that are special inside quotes escaped, then the backslashes doubled once more because
/// the whole value is a desktop entry string.
fn exec_argument(text: &str) -> String {
    let mut quoted = String::from("\"");
    for c in text.chars() {
        match c {
            '"' | '`' | '$' | '\\' => {
                quoted.push('\\');
                quoted.push(c);
            }
            // A field code such as %f starts with a percent sign; a literal one is doubled.
            '%' => quoted.push_str("%%"),
            c => quoted.push(c),
        }
    }
    quoted.push('"');
    quoted.replace('\\', "\\\\")
}

/// Removes what [`install`] put in place. Settings stay, as they do on the other systems.
pub(crate) fn uninstall() -> io::Result<()> {
    uninstall_from(
        &bin_dir().ok_or_else(no_home)?,
        &data_dir().ok_or_else(no_home)?,
    )
}

fn uninstall_from(bin: &Path, data: &Path) -> io::Result<()> {
    for path in [
        data.join(DESKTOP_ENTRY),
        data.join(ICON),
        bin.join(EXECUTABLE),
    ] {
        match std::fs::remove_file(&path) {
            Err(err) if err.kind() != io::ErrorKind::NotFound => return Err(err),
            _ => {}
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installing_puts_the_program_the_entry_and_the_icon_in_place() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("download").join("tenon-1.2.3-linux-x64");
        write(&exe, b"program").unwrap();
        let (bin, data) = (dir.path().join("bin"), dir.path().join("share"));

        let installed = install_into(&exe, &bin, &data).unwrap();
        assert_eq!(installed, bin.join("tenon"));
        assert_eq!(std::fs::read(&installed).unwrap(), b"program");
        let mode = std::fs::metadata(&installed).unwrap().permissions().mode();
        assert_eq!(mode & 0o111, 0o111);
        let entry = std::fs::read_to_string(data.join("applications/tenon.desktop")).unwrap();
        assert!(entry.contains(&format!("Exec=\"{}\"\n", installed.display())));
        assert!(data.join("icons/hicolor/256x256/apps/tenon.png").is_file());

        // Installing the installed copy again (an update's restart) keeps it.
        assert_eq!(install_into(&installed, &bin, &data).unwrap(), installed);
        assert_eq!(std::fs::read(&installed).unwrap(), b"program");

        uninstall_from(&bin, &data).unwrap();
        assert!(!installed.exists());
        assert!(!data.join("applications/tenon.desktop").exists());
        // Nothing left to remove is not a failure.
        uninstall_from(&bin, &data).unwrap();
    }

    #[test]
    fn refreshing_updates_an_installed_icon_and_skips_uninstalled_copies() {
        let dir = tempfile::tempdir().unwrap();
        let (bin, data) = (dir.path().join("bin"), dir.path().join("share"));
        let installed = bin.join("tenon");
        let icon = data.join(ICON);

        // An uninstalled copy from another folder leaves XDG_DATA_HOME alone.
        refresh_icon_in(&dir.path().join("other/tenon"), Some(&bin), &data).unwrap();
        assert!(!icon.exists());

        // An outdated installed icon is overwritten with the new binary's embedded PNG.
        write(&icon, b"old-icon").unwrap();
        refresh_icon_in(&installed, Some(&bin), &data).unwrap();
        assert_eq!(std::fs::read(&icon).unwrap(), ICON_PNG);
    }

    #[test]
    fn exec_arguments_are_quoted_for_the_desktop() {
        assert_eq!(
            exec_argument("/home/me/.local/bin/tenon"),
            "\"/home/me/.local/bin/tenon\""
        );
        assert_eq!(
            exec_argument("/opt/my apps/tenon"),
            "\"/opt/my apps/tenon\""
        );
        assert_eq!(
            exec_argument(r#"/a"b$c`d\e%f"#),
            r#""/a\\"b\\$c\\`d\\\\e%%f""#
        );
    }
}
