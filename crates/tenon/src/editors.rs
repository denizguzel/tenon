//! Code editors a repository can be opened in (the header's Open in menu): the ones whose
//! command line launcher is on `PATH`, and how each opens a Windows folder or a folder
//! inside WSL. GPUI-free.

use std::path::{Path, PathBuf};

/// An editor Tenon knows how to start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Editor {
    /// Shown in the menu; a product name, so not translated.
    pub(crate) name: &'static str,
    /// The launcher's file name without extension, looked up on `PATH`.
    launcher: &'static str,
    /// The application bundle's name on macOS, looked up in the Applications folders:
    /// apps started from Finder do not see the shell's `PATH`, and the editors' command
    /// line launchers are often not installed there.
    mac_app: &'static str,
}

/// Editors built on VS Code, which all open WSL folders with `--remote wsl+<distro>`.
pub(crate) const KNOWN: [Editor; 4] = [
    Editor {
        name: "Visual Studio Code",
        launcher: "code",
        mac_app: "Visual Studio Code",
    },
    Editor {
        name: "Visual Studio Code Insiders",
        launcher: "code-insiders",
        mac_app: "Visual Studio Code - Insiders",
    },
    Editor {
        name: "Cursor",
        launcher: "cursor",
        mac_app: "Cursor",
    },
    Editor {
        name: "Windsurf",
        launcher: "windsurf",
        mac_app: "Windsurf",
    },
];

/// The editors installed, each with its launcher's full path (on macOS, its application
/// bundle).
pub(crate) fn installed() -> Vec<(Editor, PathBuf)> {
    if cfg!(target_os = "macos") {
        let mut dirs = vec![PathBuf::from("/Applications")];
        if let Some(home) = crate::os::home_dir() {
            dirs.push(home.join("Applications"));
        }
        return KNOWN
            .into_iter()
            .filter_map(|editor| {
                let bundle = format!("{}.app", editor.mac_app);
                dirs.iter()
                    .map(|dir| dir.join(&bundle))
                    .find(|app| app.is_dir())
                    .map(|app| (editor, app))
            })
            .collect();
    }
    let path = std::env::var_os("PATH").unwrap_or_default();
    let dirs: Vec<PathBuf> = std::env::split_paths(&path).collect();
    KNOWN
        .into_iter()
        .filter_map(|editor| find(&dirs, editor.launcher).map(|found| (editor, found)))
        .collect()
}

/// `name` with one of the launcher extensions in the first of `dirs` that has it.
fn find(dirs: &[PathBuf], name: &str) -> Option<PathBuf> {
    let extensions: &[&str] = if cfg!(windows) {
        &["cmd", "exe", "bat"]
    } else {
        &[""]
    };
    dirs.iter().find_map(|dir| {
        extensions.iter().find_map(|extension| {
            let candidate = if extension.is_empty() {
                dir.join(name)
            } else {
                dir.join(format!("{name}.{extension}"))
            };
            candidate.is_file().then_some(candidate)
        })
    })
}

/// The command that opens `folder` with the editor at `launcher` (from [`installed`]); see
/// [`arguments`]. An application bundle (macOS) gets the folder through `open -a`, which
/// also reaches an editor that is already running.
pub(crate) fn command(
    launcher: &Path,
    wsl: Option<(&str, &str)>,
    folder: &Path,
) -> std::process::Command {
    if launcher.extension().is_some_and(|ext| ext == "app") {
        let mut command = std::process::Command::new("open");
        command.arg("-a").arg(launcher).arg(folder);
        return command;
    }
    let mut command = std::process::Command::new(launcher);
    command.args(arguments(wsl, folder));
    command
}

/// The launcher's arguments for opening `folder`: a WSL folder (`distro`, Linux path)
/// through the editor's WSL remote, anything else as it is.
pub(crate) fn arguments(wsl: Option<(&str, &str)>, folder: &Path) -> Vec<String> {
    match wsl {
        Some((distro, linux_path)) => vec![
            "--remote".to_owned(),
            format!("wsl+{distro}"),
            linux_path.to_owned(),
        ],
        None => vec![folder.to_string_lossy().into_owned()],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opens_wsl_folders_through_the_remote() {
        assert_eq!(
            arguments(
                Some(("Ubuntu", "/home/user/repo")),
                Path::new(r"\\wsl.localhost\Ubuntu\home\user\repo")
            ),
            ["--remote", "wsl+Ubuntu", "/home/user/repo"]
        );
        assert_eq!(arguments(None, Path::new("/work/repo")), ["/work/repo"]);
    }

    #[test]
    fn finds_launchers_on_the_path() {
        let dir = tempfile::tempdir().unwrap();
        let file = if cfg!(windows) {
            "cursor.cmd"
        } else {
            "cursor"
        };
        std::fs::write(dir.path().join(file), "").unwrap();
        let dirs = vec![PathBuf::from("/nonexistent"), dir.path().to_path_buf()];
        assert_eq!(find(&dirs, "cursor"), Some(dir.path().join(file)));
        assert_eq!(find(&dirs, "code"), None);
    }
}
