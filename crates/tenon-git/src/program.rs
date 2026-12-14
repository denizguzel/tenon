//! Which git program runs, and whether a usable one is there.
//!
//! Git is `git` from `PATH` unless the UI sets another program (Preferences, or a Git for
//! Windows installed after Tenon started, which the process's `PATH` does not have yet).
//! The WSL agent never sets one: it uses the git inside WSL.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::RwLock;

/// The oldest git Tenon works with: 2.34, the one Ubuntu 22.04 ships. (Stashing only the
/// staged changes needs 2.35; nothing offers it.)
pub const MIN_VERSION: (u32, u32) = (2, 34);

static PROGRAM: RwLock<Option<PathBuf>> = RwLock::new(None);

/// Runs `program` for every git command from now on; `None` goes back to `git` from
/// `PATH`.
pub fn set_program(program: Option<PathBuf>) {
    if let Ok(mut current) = PROGRAM.write() {
        *current = program;
    }
}

/// The program git commands run.
pub(crate) fn program() -> OsString {
    PROGRAM
        .read()
        .ok()
        .and_then(|program| program.clone())
        .map_or_else(|| OsString::from("git"), PathBuf::into_os_string)
}

/// A git's version, from `git --version`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitVersion {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
    /// As git wrote it, e.g. `2.45.1.windows.1`.
    pub text: String,
}

impl GitVersion {
    /// Reads `git version 2.45.1.windows.1` (or `git version 2.39.3 (Apple Git-146)`).
    pub fn parse(output: &str) -> Option<Self> {
        let text = output.trim().strip_prefix("git version ")?;
        let text = text.split_whitespace().next()?.to_owned();
        let mut numbers = text.split('.').map(|part| part.parse::<u32>().ok());
        let major = numbers.next()??;
        let minor = numbers.next()??;
        let patch = numbers.next().flatten().unwrap_or(0);
        Some(Self {
            major,
            minor,
            patch,
            text,
        })
    }

    /// Whether Tenon works with this version ([`MIN_VERSION`] or later).
    pub fn is_supported(&self) -> bool {
        (self.major, self.minor) >= MIN_VERSION
    }
}

/// What looking for git found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Detection {
    /// A git that runs: `program` is `None` for `git` from `PATH`.
    Found {
        program: Option<PathBuf>,
        version: GitVersion,
    },
    /// The program set in Preferences does not run (or is not git).
    NotRunnable { program: PathBuf },
    /// No git anywhere Tenon looked.
    Missing,
}

/// The version of `program`, or `None` when it does not run or is not git.
pub fn version_of(program: &Path) -> Option<GitVersion> {
    let output = crate::process::command(program)
        .arg("--version")
        .env("LC_ALL", "C")
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    GitVersion::parse(&String::from_utf8_lossy(&output.stdout))
}

/// Looks for git: the `configured` program if there is one, else `git` from `PATH`, else
/// where Git for Windows installs itself. Blocks while it runs `git --version`.
pub fn detect(configured: Option<&Path>) -> Detection {
    if let Some(program) = configured {
        return match version_of(program) {
            Some(version) => Detection::Found {
                program: Some(program.to_owned()),
                version,
            },
            None => Detection::NotRunnable {
                program: program.to_owned(),
            },
        };
    }
    if let Some(version) = version_of(Path::new("git")) {
        return Detection::Found {
            program: None,
            version,
        };
    }
    for candidate in install_locations() {
        if candidate.is_file()
            && let Some(version) = version_of(&candidate)
        {
            return Detection::Found {
                program: Some(candidate),
                version,
            };
        }
    }
    Detection::Missing
}

/// Where Git for Windows puts `git.exe`: for all users, or for one user (winget's
/// `--scope user`). Empty elsewhere.
fn install_locations() -> Vec<PathBuf> {
    if !cfg!(windows) {
        return Vec::new();
    }
    let base = |name: &str| std::env::var_os(name).map(PathBuf::from);
    [
        base("ProgramFiles").map(|dir| dir.join("Git")),
        base("ProgramW6432").map(|dir| dir.join("Git")),
        base("ProgramFiles(x86)").map(|dir| dir.join("Git")),
        base("LOCALAPPDATA").map(|dir| dir.join("Programs").join("Git")),
    ]
    .into_iter()
    .flatten()
    .map(|dir| dir.join("cmd").join("git.exe"))
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_versions() {
        let version = GitVersion::parse("git version 2.45.1.windows.1\n").expect("parses");
        assert_eq!((version.major, version.minor, version.patch), (2, 45, 1));
        assert_eq!(version.text, "2.45.1.windows.1");
        assert!(version.is_supported());

        let apple = GitVersion::parse("git version 2.39.3 (Apple Git-146)").expect("parses");
        assert_eq!(apple.text, "2.39.3");

        let old = GitVersion::parse("git version 2.33.8").expect("parses");
        assert!(!old.is_supported());
        assert!(
            GitVersion::parse("git version 2.34.1")
                .expect("parses")
                .is_supported()
        );

        assert_eq!(GitVersion::parse("not git"), None);
        assert_eq!(GitVersion::parse("git version x.y"), None);
    }

    #[test]
    fn detects_git_and_rejects_other_programs() {
        assert!(matches!(
            detect(None),
            Detection::Found { program: None, .. }
        ));
        let missing = Path::new("/no/such/git");
        assert_eq!(
            detect(Some(missing)),
            Detection::NotRunnable {
                program: missing.to_owned()
            }
        );
    }
}
