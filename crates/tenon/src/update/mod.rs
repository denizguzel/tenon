//! Keeping Tenon current from the project's GitHub Releases: ask whether a newer release
//! exists, download its executable, check it against the release's `SHA256SUMS`, swap it
//! in and restart. Windows lets a running executable be renamed, so the running one
//! becomes `tenon.exe.old`, which the new process removes once the old one has exited.
//! On macOS the same happens to the whole app bundle: the release's zip is unpacked next
//! to `Tenon.app`, which becomes `Tenon.app.old`. On Linux the executable is swapped as
//! on Windows (`setup_linux.rs` installs it for the user).
//!
//! Releases are made by pushing a version tag; see `RELEASING.md`.

mod release;
#[cfg(windows)]
pub(crate) mod setup;
#[cfg(target_os = "linux")]
#[path = "setup_linux.rs"]
pub(crate) mod setup;
mod version;

use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[cfg_attr(not(gui), allow(unused_imports))]
pub(crate) use release::{Available, Download, is_release_url};

/// The GitHub repository that publishes the releases.
pub(crate) const REPO: &str = "handcut-sh/tenon";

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

/// Whether a package manager installed this executable (the .deb or .rpm put it under
/// `/usr`): it is then updated with the system, from Tenon's package repository, and must
/// not replace itself. `/usr/local` is where people copy programs by hand.
pub(crate) fn package_managed() -> bool {
    cfg!(target_os = "linux") && std::env::current_exe().is_ok_and(|exe| is_package_path(&exe))
}

fn is_package_path(exe: &Path) -> bool {
    exe.starts_with("/usr") && !exe.starts_with("/usr/local")
}

/// Asks GitHub whether a release newer than the running one exists, with the notes of
/// every release since. Blocks; call it off the UI thread.
pub(crate) fn check() -> Result<Option<Available>, String> {
    // Newest first; a hundred releases cover anyone who has not updated in a long time.
    let json = fetch(
        &format!("https://api.github.com/repos/{REPO}/releases?per_page=100"),
        None,
        20,
        10_000_000,
    )?;
    release::decide(&current_version(), &json)
}

/// The `.app` bundle `exe` runs from (`Tenon.app/Contents/MacOS/tenon`), if any.
pub(crate) fn app_bundle(exe: &Path) -> Option<PathBuf> {
    let macos = exe.parent()?;
    let contents = macos.parent()?;
    let app = contents.parent()?;
    (macos.file_name()? == "MacOS"
        && contents.file_name()? == "Contents"
        && app.extension()? == "app")
        .then(|| app.to_owned())
}

/// What an update replaces: the app bundle on macOS, the executable elsewhere.
fn installed(exe: &Path) -> PathBuf {
    if cfg!(target_os = "macos") {
        app_bundle(exe).unwrap_or_else(|| exe.to_owned())
    } else {
        exe.to_owned()
    }
}

/// Downloads the update next to `exe` (normally the running executable), checks it and
/// swaps it in. Blocks. Afterwards `restart` starts the new version.
pub(crate) fn apply(download: &Download, exe: &Path) -> Result<(), String> {
    let target = installed(exe);
    let staged = sibling(&target, "new");
    let result = fetch_verified(download, &staged)
        .and_then(|()| unpack(&staged, &target))
        .and_then(|new| swap(&target, &new).map_err(|err| format!("replacing Tenon: {err}")));
    clean_up_new(&target);
    result
}

/// The downloaded file as what goes in place of `target`: the executable itself, or on
/// macOS the app bundle inside the zip, unpacked with `ditto` next to `target` (renaming
/// only works within one volume).
fn unpack(staged: &Path, target: &Path) -> Result<PathBuf, String> {
    if !cfg!(target_os = "macos") {
        // A download is not executable.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(staged, std::fs::Permissions::from_mode(0o755))
                .map_err(|err| format!("making the update executable: {err}"))?;
        }
        return Ok(staged.to_owned());
    }
    let dir = sibling(target, "unpacked");
    let _ = std::fs::remove_dir_all(&dir);
    let status = Command::new("/usr/bin/ditto")
        .args(["-x", "-k"])
        .arg(staged)
        .arg(&dir)
        .stdin(Stdio::null())
        .status()
        .map_err(|err| format!("ditto: {err}"))?;
    if !status.success() {
        return Err(format!("ditto could not unpack the update ({status})"));
    }
    let app = dir.join("Tenon.app");
    if !app.join("Contents").join("MacOS").join("tenon").is_file() {
        return Err("the update has no Tenon.app".into());
    }
    Ok(app)
}

/// Starts `exe` (the new version) as the process that follows this one; on macOS the app
/// bundle through `open`, so it is a proper app (Dock icon, menu bar) again.
pub(crate) fn restart(exe: &Path) -> io::Result<()> {
    if cfg!(target_os = "macos")
        && let Some(app) = app_bundle(exe)
    {
        return Command::new("/usr/bin/open")
            .arg("-n")
            .arg(app)
            .args(["--args", UPDATED_ARG])
            .stdin(Stdio::null())
            .spawn()
            .map(drop);
    }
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
    let old = sibling(&installed(exe), "old");
    let deadline = Instant::now() + Duration::from_secs(10);
    while old.exists() && remove(&old).is_err() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(100));
    }
    #[cfg(windows)]
    {
        setup::refresh_version(exe);
        setup::refresh_icon(exe);
    }
    #[cfg(target_os = "linux")]
    setup::refresh_icon(exe);
    #[cfg(target_os = "macos")]
    refresh_macos_icon(exe);
}

#[cfg(target_os = "macos")]
fn refresh_macos_icon(exe: &Path) {
    let Some(app) = app_bundle(exe) else {
        return;
    };
    let _ = Command::new("/usr/bin/touch")
        .arg(&app)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    let _ = Command::new(
        "/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister",
    )
    .arg("-f")
    .arg(&app)
    .stdin(Stdio::null())
    .stdout(Stdio::null())
    .stderr(Stdio::null())
    .status();
}

/// Removes what an earlier update left behind; harmless when there is nothing.
pub(crate) fn clean_up(exe: &Path) {
    let target = installed(exe);
    let _ = remove(&sibling(&target, "old"));
    clean_up_new(&target);
}

/// Removes the download and what was unpacked from it.
fn clean_up_new(target: &Path) {
    let _ = remove(&sibling(target, "new"));
    let _ = remove(&sibling(target, "unpacked"));
}

/// Removes a file, or a folder (an old app bundle) with everything in it.
fn remove(path: &Path) -> io::Result<()> {
    if path.is_dir() {
        std::fs::remove_dir_all(path)
    } else {
        std::fs::remove_file(path)
    }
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
    let _ = remove(&old);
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

/// A request to GitHub; see [`crate::net::fetch`].
fn fetch(url: &str, dest: Option<&Path>, seconds: u32, max_bytes: u64) -> Result<String, String> {
    crate::net::fetch(
        url,
        dest,
        seconds,
        max_bytes,
        &[
            "Accept: application/vnd.github+json",
            "User-Agent: tenon-update",
        ],
    )
}

#[cfg(test)]
mod tests {

    #[test]
    fn only_executables_under_usr_belong_to_a_package() {
        assert!(is_package_path(Path::new("/usr/bin/tenon")));
        assert!(!is_package_path(Path::new("/usr/local/bin/tenon")));
        assert!(!is_package_path(Path::new("/home/me/.local/bin/tenon")));
        assert!(!is_package_path(Path::new("/usrx/bin/tenon")));
    }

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
    fn finds_the_app_bundle() {
        assert_eq!(
            app_bundle(Path::new("/Applications/Tenon.app/Contents/MacOS/tenon")),
            Some(PathBuf::from("/Applications/Tenon.app"))
        );
        assert_eq!(app_bundle(Path::new("/repo/target/debug/tenon")), None);
        assert_eq!(app_bundle(Path::new("/x/Contents/MacOS/tenon")), None);
    }

    #[test]
    fn swapping_replaces_a_bundle_and_clean_up_removes_the_old_one() {
        let dir = tempfile::tempdir().unwrap();
        let app = dir.path().join("Tenon.app");
        let new = dir.path().join("Tenon.app.unpacked").join("Tenon.app");
        std::fs::create_dir_all(app.join("Contents")).unwrap();
        std::fs::write(app.join("Contents").join("v"), "old").unwrap();
        std::fs::create_dir_all(new.join("Contents")).unwrap();
        std::fs::write(new.join("Contents").join("v"), "new").unwrap();

        swap(&app, &new).unwrap();
        assert_eq!(
            std::fs::read_to_string(app.join("Contents").join("v")).unwrap(),
            "new"
        );
        let old = dir.path().join("Tenon.app.old");
        assert!(old.is_dir());
        remove(&old).unwrap();
        clean_up_new(&app);
        assert!(!old.exists());
        assert!(!dir.path().join("Tenon.app.unpacked").exists());
    }

    #[test]
    fn suffixes_keep_the_extension() {
        assert_eq!(
            sibling(Path::new("/a/tenon.exe"), "new"),
            Path::new("/a/tenon.exe.new")
        );
    }
}
