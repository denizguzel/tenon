//! Starting and stopping git processes.
//!
//! On Windows the UI has no console, so a console program started without
//! `CREATE_NO_WINDOW` would flash a window of its own. A cancelled git must take its
//! children along (`git fetch` runs `git-remote-http`, which may run a credential helper),
//! so git runs in its own process group (Unix) or is stopped with its process tree
//! (Windows).

use std::ffi::OsStr;
use std::process::{Child, Command};

/// A command for `program`, without a console window, in its own process group.
pub(crate) fn command(program: impl AsRef<OsStr>) -> Command {
    let mut command = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    command
}

/// Stops `child` (started by [`command`]) and everything it started, then reaps it.
pub(crate) fn kill_tree(child: &mut Child) {
    let pid = child.id().to_string();
    #[cfg(windows)]
    let stopped = command("taskkill")
        .args(["/T", "/F", "/PID", &pid])
        .status();
    #[cfg(unix)]
    let stopped = Command::new("kill")
        .args(["-KILL", "--", &format!("-{pid}")])
        .status();
    if !stopped.is_ok_and(|status| status.success()) {
        let _ = child.kill();
    }
    let _ = child.wait();
}
