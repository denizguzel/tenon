//! Keeping Tenon current from the project's GitHub Releases: ask whether a newer release
//! exists, download its executable, check it against the release's `SHA256SUMS`, swap it
//! in and restart. Windows lets a running executable be renamed, so the running one
//! becomes `tenon.exe.old`, which the new process removes once the old one has exited.
//!
//! Releases are made by pushing a version tag; see `RELEASING.md`.

mod release;
#[cfg(windows)]
pub(crate) mod setup;
mod version;

use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[cfg_attr(not(windows), allow(unused_imports))]
pub(crate) use release::{Available, Download, is_release_url};

/// The GitHub repository that publishes the releases.
pub(crate) const REPO: &str = "denizguzel/tenon";

/// What the restarted process is given, so it waits for the old one and tidies up.
pub(crate) const UPDATED_ARG: &str = "--updated";

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// The running version. `TENON_PRETEND_VERSION` overrides it, to try the update flow
/// against a published release.
pub(crate) fn current_version() -> String {
    std::env::var("TENON_PRETEND_VERSION")
        .ok()
        .filter(|version| !version.trim().is_empty())
        .unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_owned())
}

/// Whether the release workflow built this executable (`TENON_RELEASE` at build time).
/// Every other build is a development build: it says so in the window title and title bar.
pub(crate) const RELEASE_BUILD: bool = option_env!("TENON_RELEASE").is_some();

/// Whether this executable checks for updates by itself: only release builds, so
/// development builds stay quiet. Checking by hand works in every build.
pub(crate) fn checks_automatically() -> bool {
    RELEASE_BUILD || std::env::var_os("TENON_PRETEND_VERSION").is_some()
}

/// Asks GitHub whether a release newer than the running one exists. Blocks; call it off
/// the UI thread.
pub(crate) fn check() -> Result<Option<Available>, String> {
    let json = fetch(
        &format!("https://api.github.com/repos/{REPO}/releases/latest"),
        None,
        20,
        1_000_000,
    )?;
    release::decide(&current_version(), &json)
}

/// Downloads the update next to `exe` (normally the running executable), checks it and
/// swaps it in. Blocks. Afterwards `restart` starts the new version.
pub(crate) fn apply(download: &Download, exe: &Path) -> Result<(), String> {
    let staged = sibling(exe, "new");
    let result = fetch_verified(download, &staged)
        .and_then(|()| swap(exe, &staged).map_err(|err| format!("replacing Tenon: {err}")));
    if result.is_err() {
        let _ = std::fs::remove_file(&staged);
    }
    result
}

/// Starts `exe` (the new version) as the process that follows this one.
pub(crate) fn restart(exe: &Path) -> io::Result<()> {
    let mut command = Command::new(exe);
    command.arg(UPDATED_ARG).stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command.spawn().map(drop)
}

/// Run by the restarted process before anything else: waits (a few seconds at most) for
/// the old version to exit, which is when its renamed file can be deleted, so the old
/// process has saved its settings before these are read.
pub(crate) fn finish(exe: &Path) {
    let old = sibling(exe, "old");
    let deadline = Instant::now() + Duration::from_secs(10);
    while old.exists() && std::fs::remove_file(&old).is_err() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(100));
    }
    #[cfg(windows)]
    setup::refresh_version(exe);
}

/// Removes what an earlier update left behind; harmless when there is nothing.
pub(crate) fn clean_up(exe: &Path) {
    let _ = std::fs::remove_file(sibling(exe, "old"));
    let _ = std::fs::remove_file(sibling(exe, "new"));
}

/// Downloads the file to `dest` and checks it against the release's `SHA256SUMS`.
fn fetch_verified(download: &Download, dest: &Path) -> Result<(), String> {
    let sums = release::parse_sums(&fetch(&download.sums_url, None, 30, 1_000_000)?);
    let want = sums
        .get(&download.name)
        .ok_or_else(|| format!("{} has no entry for {}", release::SUMS, download.name))?;
    fetch(&download.asset_url, Some(dest), 900, 300_000_000)?;
    let got = release::sha256_file(dest).map_err(|err| format!("reading the download: {err}"))?;
    if &got != want {
        return Err("the download does not match its checksum".into());
    }
    Ok(())
}

/// Puts `new` where `exe` is, keeping the old file as `exe.old`. If the second step fails
/// the first is undone, so there is always an executable.
fn swap(exe: &Path, new: &Path) -> io::Result<()> {
    let old = sibling(exe, "old");
    let _ = std::fs::remove_file(&old);
    std::fs::rename(exe, &old)?;
    if let Err(err) = std::fs::rename(new, exe) {
        let _ = std::fs::rename(&old, exe);
        return Err(err);
    }
    Ok(())
}

/// `tenon.exe` → `tenon.exe.<suffix>`.
fn sibling(exe: &Path, suffix: &str) -> PathBuf {
    let mut name = exe.file_name().unwrap_or_default().to_owned();
    name.push(".");
    name.push(suffix);
    exe.with_file_name(name)
}

/// An HTTPS request through the system's `curl` (Windows 10 and later ship it): no TLS
/// library of our own, and the machine's proxy and certificate settings apply. Returns
/// the body, or saves it to `dest`.
fn fetch(url: &str, dest: Option<&Path>, seconds: u32, max_bytes: u64) -> Result<String, String> {
    let mut command = curl();
    command
        .args(["--fail", "--silent", "--show-error", "--location"])
        .args(["--proto", "=https", "--proto-redir", "=https"])
        .args(["--max-time", &seconds.to_string()])
        .args(["--max-filesize", &max_bytes.to_string()])
        .args(["--header", "Accept: application/vnd.github+json"])
        .args(["--header", "User-Agent: tenon-update"]);
    if let Some(dest) = dest {
        command.arg("--output").arg(dest);
    }
    let out = command
        .arg(url)
        .stdin(Stdio::null())
        .output()
        .map_err(|err| format!("curl: {err}"))?;
    if !out.status.success() {
        return Err(format!(
            "curl: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

#[cfg(windows)]
fn curl() -> Command {
    use std::os::windows::process::CommandExt as _;
    // The full path: a bare name is looked up in the program's own folder first, where a
    // planted curl.exe would run instead.
    let root = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
    let mut command = Command::new(Path::new(&root).join("System32").join("curl.exe"));
    command.creation_flags(CREATE_NO_WINDOW);
    command
}

#[cfg(not(windows))]
fn curl() -> Command {
    Command::new("curl")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn swapping_keeps_the_old_file_and_clean_up_removes_it() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("tenon.exe");
        let new = dir.path().join("tenon.exe.new");
        std::fs::write(dir.path().join("tenon.exe.old"), "ancient").unwrap();
        std::fs::write(&exe, "old").unwrap();
        std::fs::write(&new, "new").unwrap();

        swap(&exe, &new).unwrap();
        assert_eq!(std::fs::read_to_string(&exe).unwrap(), "new");
        assert_eq!(
            std::fs::read_to_string(dir.path().join("tenon.exe.old")).unwrap(),
            "old"
        );
        assert!(!new.exists());
        finish(&exe);
        assert!(!dir.path().join("tenon.exe.old").exists());
        assert!(exe.exists());
    }

    #[test]
    fn a_failed_swap_leaves_the_executable_in_place() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("tenon.exe");
        std::fs::write(&exe, "old").unwrap();
        assert!(swap(&exe, &dir.path().join("missing")).is_err());
        assert_eq!(std::fs::read_to_string(&exe).unwrap(), "old");
    }

    #[test]
    fn suffixes_keep_the_extension() {
        assert_eq!(
            sibling(Path::new("/a/tenon.exe"), "new"),
            Path::new("/a/tenon.exe.new")
        );
    }
}
