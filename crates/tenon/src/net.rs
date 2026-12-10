//! HTTPS downloads through the system's `curl` (Windows 10 and later ship it): no TLS
//! library of our own, and the machine's proxy and certificate settings apply. Blocking;
//! call off the UI thread.

use std::path::Path;
use std::process::{Command, Stdio};

/// Requests `url` with `headers` (`Name: value`), following redirects but only over
/// HTTPS. Returns the body, or saves it to `dest` and returns an empty string.
pub(crate) fn fetch(
    url: &str,
    dest: Option<&Path>,
    seconds: u32,
    max_bytes: u64,
    headers: &[&str],
) -> Result<String, String> {
    let mut command = curl();
    command
        .args(["--fail", "--silent", "--show-error", "--location"])
        .args(["--proto", "=https", "--proto-redir", "=https"])
        .args(["--max-time", &seconds.to_string()])
        .args(["--max-filesize", &max_bytes.to_string()]);
    for header in headers {
        command.args(["--header", header]);
    }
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
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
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
