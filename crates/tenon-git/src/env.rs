//! Extra environment for the git processes Tenon starts.
//!
//! The agent runs inside WSL through `wsl.exe --exec`, without a login shell, so variables
//! the user's shell profile sets (`SSH_AUTH_SOCK` for the ssh-agent, a `PATH` with the tools
//! hooks need, ...) are missing. [`resolve_login_environment`] reads them from the login
//! shell once, in the background; every git process started afterwards gets them.

use std::ffi::OsString;
use std::io::Read as _;
use std::process::{Command, Stdio};
use std::sync::{Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

/// How long the login shell may take; slower profiles are given up on.
const SHELL_TIMEOUT: Duration = Duration::from_secs(5);
/// Printed before `env -0` so that whatever the profile prints itself can be skipped.
const MARKER: &str = "__TENON_ENV_BEGIN__";
/// Variables that describe the shell itself rather than the user's environment.
const SKIPPED: &[&str] = &[
    "_", "PWD", "OLDPWD", "SHLVL", "TERM", "COLUMNS", "LINES", "PS1", "PS2", "PROMPT",
];

struct State {
    resolving: bool,
    vars: Vec<(OsString, OsString)>,
}

static STATE: Mutex<State> = Mutex::new(State {
    resolving: false,
    vars: Vec::new(),
});
static READY: Condvar = Condvar::new();

/// Starts reading the login shell's environment (`$SHELL -lic env`) in the background.
/// Write operations started before it finishes wait for it, at most a few seconds. Does
/// nothing where there is no `SHELL` (Windows).
pub fn resolve_login_environment() {
    let Some(shell) = std::env::var_os("SHELL").filter(|shell| !shell.is_empty()) else {
        return;
    };
    STATE
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .resolving = true;
    std::thread::spawn(move || {
        let started = Instant::now();
        let vars = login_environment(&shell).unwrap_or_else(|err| {
            tracing::warn!("could not read the login shell's environment: {err}");
            Vec::new()
        });
        tracing::debug!(
            "read {} variables from the login shell in {:?}",
            vars.len(),
            started.elapsed()
        );
        set(vars);
    });
}

fn set(vars: Vec<(OsString, OsString)>) {
    let mut state = STATE.lock().unwrap_or_else(PoisonError::into_inner);
    state.vars = vars;
    state.resolving = false;
    READY.notify_all();
}

/// Waits (a few seconds at most) until the login shell's environment is known. Write
/// operations call it, since they may need `SSH_AUTH_SOCK` or hooks on the profile's
/// `PATH`; reads such as diffs do not wait.
pub(crate) fn wait_until_resolved() {
    let mut state = STATE.lock().unwrap_or_else(PoisonError::into_inner);
    let deadline = Instant::now() + SHELL_TIMEOUT + Duration::from_secs(1);
    while state.resolving {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            break;
        }
        state = READY
            .wait_timeout(state, left)
            .unwrap_or_else(PoisonError::into_inner)
            .0;
    }
}

/// Adds the variables resolved so far to `command`; call before setting Tenon's own
/// variables so that those win.
pub(crate) fn apply(command: &mut Command) {
    let state = STATE.lock().unwrap_or_else(PoisonError::into_inner);
    command.envs(state.vars.iter().map(|(k, v)| (k, v)));
}

/// Runs `shell -lic` and returns the variables that differ from this process's own.
pub fn login_environment(shell: &std::ffi::OsStr) -> std::io::Result<Vec<(OsString, OsString)>> {
    let mut child = Command::new(shell)
        .arg("-lic")
        .arg(format!("printf '%s' {MARKER}; env -0"))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let mut stdout = child
        .stdout
        .take()
        .ok_or_else(|| std::io::Error::other("no stdout"))?;
    let reader = std::thread::spawn(move || {
        let mut out = Vec::new();
        let _ = stdout.read_to_end(&mut out);
        out
    });
    let deadline = Instant::now() + SHELL_TIMEOUT;
    loop {
        if child.try_wait()?.is_some() {
            break;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err(std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                "the login shell did not finish in time",
            ));
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let out = reader
        .join()
        .map_err(|_| std::io::Error::other("the reader thread panicked"))?;
    let current: Vec<(OsString, OsString)> = std::env::vars_os().collect();
    Ok(parse(&out)
        .into_iter()
        .filter(|(key, value)| {
            !current
                .iter()
                .any(|(k, v)| k.as_os_str() == key.as_str() && v.as_os_str() == value.as_str())
        })
        .map(|(key, value)| (OsString::from(key), OsString::from(value)))
        .collect())
}

/// The variables in `env -0` output that follows [`MARKER`], minus the shell's own.
fn parse(out: &[u8]) -> Vec<(String, String)> {
    let text = String::from_utf8_lossy(out);
    let Some(start) = text.find(MARKER) else {
        return Vec::new();
    };
    text[start + MARKER.len()..]
        .split('\0')
        .filter_map(|entry| entry.split_once('='))
        .filter(|(key, _)| !key.is_empty() && !key.contains('\n') && !SKIPPED.contains(key))
        .map(|(key, value)| (key.to_owned(), value.to_owned()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_skips_profile_output_and_shell_variables() {
        let out = format!(
            "Welcome!\n{MARKER}SSH_AUTH_SOCK=/run/user/1000/ssh-agent.socket\0PWD=/tmp\0\
             MULTI=a\nb=c\0SHLVL=2\0"
        );
        assert_eq!(
            parse(out.as_bytes()),
            vec![
                (
                    "SSH_AUTH_SOCK".to_owned(),
                    "/run/user/1000/ssh-agent.socket".to_owned()
                ),
                ("MULTI".to_owned(), "a\nb=c".to_owned()),
            ]
        );
    }

    #[test]
    fn parse_without_marker_is_empty() {
        assert!(parse(b"zsh: no job control\n").is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn reads_a_real_shell() {
        let vars = login_environment(std::ffi::OsStr::new("/bin/sh")).expect("sh runs");
        // Everything returned differs from this process's environment.
        for (key, value) in &vars {
            assert_ne!(std::env::var_os(key).as_ref(), Some(value));
        }
    }
}
