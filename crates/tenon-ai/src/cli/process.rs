//! Running a CLI: stdin written from a thread, stdout read line by line, stderr kept for
//! errors, and the whole process tree stopped on cancel or timeout.

use std::ffi::OsString;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant};

use crate::provider::Cancel;

const POLL: Duration = Duration::from_millis(25);
/// `ETXTBSY` on Linux and macOS.
const ETXTBSY: i32 = 26;
/// How much of stderr is kept (its end).
const STDERR_TAIL: usize = 16 * 1024;

/// How a run ended without an exit.
#[derive(Debug)]
pub(crate) enum RunError {
    /// The program does not exist.
    Missing,
    Cancelled,
    TimedOut,
    Io(std::io::Error),
}

/// How a run ended.
#[derive(Debug)]
pub(crate) struct Exit {
    /// The exit code; `None` when a signal ended it.
    pub(crate) code: Option<i32>,
    pub(crate) success: bool,
    /// The end of what it wrote to stderr.
    pub(crate) stderr: String,
}

/// A command for `program`, without a console window, in its own process group.
pub(crate) fn command(program: &Path) -> Command {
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

/// Stops `child` and everything it started, then reaps it.
fn kill_tree(child: &mut Child) {
    let pid = child.id().to_string();
    #[cfg(windows)]
    let stopped = command(Path::new("taskkill"))
        .args(["/T", "/F", "/PID", &pid])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    #[cfg(unix)]
    let stopped = Command::new("kill")
        .args(["-KILL", "--", &format!("-{pid}")])
        .stderr(Stdio::null())
        .status();
    if !stopped.is_ok_and(|status| status.success()) {
        let _ = child.kill();
    }
    let _ = child.wait();
}

/// Runs `program args` in `cwd` with `stdin` as its input, calling `on_line` with every
/// line of its stdout as it comes.
pub(crate) fn run(
    program: &Path,
    args: &[OsString],
    cwd: &Path,
    stdin: String,
    cancel: &Cancel,
    timeout: Duration,
    on_line: &mut dyn FnMut(&str),
) -> Result<Exit, RunError> {
    let spawn = || {
        command(program)
            .args(args)
            .current_dir(cwd)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
    };
    let mut attempts = 0;
    let mut child = loop {
        match spawn() {
            Ok(child) => break child,
            // "Text file busy": the program was just written (an update in progress, or
            // another thread's fork still holds it open); it clears within moments.
            Err(err) if err.raw_os_error() == Some(ETXTBSY) && attempts < 10 => {
                attempts += 1;
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                return Err(RunError::Missing);
            }
            Err(err) => return Err(RunError::Io(err)),
        }
    };
    if let Some(mut input) = child.stdin.take() {
        std::thread::spawn(move || {
            // A program that exits early closes its stdin; that is not our failure.
            let _ = input.write_all(stdin.as_bytes());
        });
    }
    let (tx, rx) = mpsc::channel::<String>();
    if let Some(stdout) = child.stdout.take() {
        std::thread::spawn(move || {
            let mut reader = BufReader::new(stdout);
            let mut line = Vec::new();
            loop {
                line.clear();
                match reader.read_until(b'\n', &mut line) {
                    Ok(0) | Err(_) => return,
                    Ok(_) => {
                        let text = String::from_utf8_lossy(&line);
                        if tx
                            .send(text.trim_end_matches(['\n', '\r']).to_owned())
                            .is_err()
                        {
                            return;
                        }
                    }
                }
            }
        });
    }
    let (stderr_tx, stderr_rx) = mpsc::channel::<String>();
    if let Some(mut stderr) = child.stderr.take() {
        std::thread::spawn(move || {
            let mut tail = Vec::new();
            let mut buffer = [0u8; 4096];
            while let Ok(n) = stderr.read(&mut buffer) {
                if n == 0 {
                    break;
                }
                tail.extend_from_slice(&buffer[..n]);
                if tail.len() > STDERR_TAIL * 2 {
                    tail.drain(..tail.len() - STDERR_TAIL);
                }
            }
            let start = tail.len().saturating_sub(STDERR_TAIL);
            let _ = stderr_tx.send(String::from_utf8_lossy(&tail[start..]).into_owned());
        });
    }
    let deadline = Instant::now() + timeout;
    loop {
        if cancel.is_cancelled() {
            kill_tree(&mut child);
            return Err(RunError::Cancelled);
        }
        if Instant::now() >= deadline {
            kill_tree(&mut child);
            return Err(RunError::TimedOut);
        }
        match rx.recv_timeout(POLL) {
            Ok(line) => on_line(&line),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    // stdout is closed; the program is ending.
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if cancel.is_cancelled() {
                    kill_tree(&mut child);
                    return Err(RunError::Cancelled);
                }
                if Instant::now() >= deadline {
                    kill_tree(&mut child);
                    return Err(RunError::TimedOut);
                }
                std::thread::sleep(POLL);
            }
            Err(err) => return Err(RunError::Io(err)),
        }
    };
    // A leftover grandchild may hold stderr open; do not wait for it long.
    let stderr = stderr_rx
        .recv_timeout(Duration::from_secs(1))
        .unwrap_or_default();
    Ok(Exit {
        code: status.code(),
        success: status.success(),
        stderr,
    })
}

/// Runs `program args` and returns its stdout when it succeeds within `timeout`.
pub(crate) fn output(program: &Path, args: &[&str], timeout: Duration) -> Option<String> {
    let cwd = std::env::temp_dir();
    let args: Vec<OsString> = args.iter().map(OsString::from).collect();
    let mut out = String::new();
    let exit = run(
        program,
        &args,
        &cwd,
        String::new(),
        &Cancel::new(),
        timeout,
        &mut |line| {
            out.push_str(line);
            out.push('\n');
        },
    )
    .ok()?;
    exit.success.then_some(out)
}
