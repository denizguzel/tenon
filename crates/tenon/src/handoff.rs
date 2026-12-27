//! Showing something in a Tenon that is already running: `tenon REPO`, `tenon REPO
//! --commit REV` and `tenon REPO --diff A..B` hand their request to the open window
//! instead of starting a second one. Made for coding agents and scripts that finish with
//! "have a look at this".
//!
//! The running window listens on a loopback port and writes the port and a random token
//! to the `instance` file in its settings folder, which only the user can read. A new
//! process sends one line of JSON (the token and the request) and exits when it is
//! answered with `ok`; with nobody answering it starts the window itself. What `control`
//! asks for travels the same way and is answered with a line of JSON once it is done.

use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::Path;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::control::{Command, CommandError, State};

/// What a command line asks the window to do.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Request {
    /// The repository to open (or switch to), as an absolute path.
    pub(crate) path: Option<String>,
    pub(crate) show: Option<Show>,
}

/// What to show in the repository once it is open.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Show {
    /// A commit, selected in History.
    Commit(String),
    /// The changes from `from` to `to`, or to the working tree without `to`.
    Diff { from: String, to: Option<String> },
}

impl Request {
    pub(crate) fn is_empty(&self) -> bool {
        self.path.is_none() && self.show.is_none()
    }
}

/// A command line that cannot be understood.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct UsageError;

/// Reads `[REPO] [--commit REV] [--diff FROM[..TO]]`. Without `REPO`, `--commit` and
/// `--diff` mean the repository in the current folder.
pub(crate) fn parse(args: &[String]) -> Result<Request, UsageError> {
    let mut request = Request::default();
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--commit" | "--diff" if request.show.is_some() => return Err(UsageError),
            "--commit" => {
                request.show = Some(Show::Commit(revision(args.next())?));
            }
            "--diff" => {
                let range = args.next().ok_or(UsageError)?;
                let (from, to) = match range.split_once("..") {
                    Some((from, to)) => (from, Some(to)),
                    None => (range.as_str(), None),
                };
                request.show = Some(Show::Diff {
                    from: revision(Some(&from.to_owned()))?,
                    to: to.map(|to| revision(Some(&to.to_owned()))).transpose()?,
                });
            }
            flag if flag.starts_with("--") => return Err(UsageError),
            _ if request.path.is_some() => return Err(UsageError),
            path => request.path = Some(absolute(path)),
        }
    }
    if request.path.is_none() && request.show.is_some() {
        request.path = Some(absolute("."));
    }
    Ok(request)
}

/// A revision as git takes it; never something git would read as an option.
fn revision(arg: Option<&String>) -> Result<String, UsageError> {
    match arg {
        Some(rev) if !rev.is_empty() && !rev.starts_with('-') => Ok(rev.clone()),
        _ => Err(UsageError),
    }
}

/// The running window may have another working directory, so paths travel absolute.
pub(crate) fn absolute(path: &str) -> String {
    #[cfg(windows)]
    let translated = from_wsl_shell(path);
    #[cfg(windows)]
    let path = translated.as_deref().unwrap_or(path);
    std::path::absolute(path)
        .map(|absolute| absolute.to_string_lossy().into_owned())
        .unwrap_or_else(|_| path.to_owned())
}

/// `tenon.exe /home/user/repo` typed in a WSL shell: a Linux path, which Windows would
/// take as one on the current drive. WSL tells a Windows process its distribution only
/// when `WSL_DISTRO_NAME` is listed in `WSLENV`; without it the path is left alone (from
/// a folder inside WSL it still works, since Windows then resolves it on that share).
#[cfg(windows)]
fn from_wsl_shell(path: &str) -> Option<String> {
    if !path.starts_with('/') || Path::new(path).exists() {
        return None;
    }
    let distro = std::env::var("WSL_DISTRO_NAME").ok()?;
    windows_path_of_wsl(&distro, path)
}

/// The Windows path of the absolute Linux path `path` in WSL distribution `distro`:
/// `/mnt/c/...` is the Windows drive `C:`, everything else is under
/// `\\wsl.localhost\<distro>`. `None` for what is not an absolute Linux path.
#[cfg_attr(not(windows), allow(dead_code))]
fn windows_path_of_wsl(distro: &str, path: &str) -> Option<String> {
    let distro = distro.trim();
    let valid_distro = !distro.is_empty() && !distro.contains(['\\', '/']);
    if !valid_distro || !path.starts_with('/') || path.starts_with("//") {
        return None;
    }
    let parts: Vec<&str> = path.split('/').filter(|part| !part.is_empty()).collect();
    if let ["mnt", drive, rest @ ..] = parts.as_slice()
        && let [letter] = drive.as_bytes()
        && letter.is_ascii_alphabetic()
    {
        let letter = char::from(letter.to_ascii_uppercase());
        return Some(format!("{letter}:\\{}", rest.join("\\")));
    }
    Some(format!(r"\\wsl.localhost\{distro}\{}", parts.join("\\")))
}

#[derive(Serialize, Deserialize)]
struct Message {
    token: String,
    /// `None` with a command: a Tenon from before there were commands then cannot read the
    /// message and hangs up, instead of answering `ok` to something it did not do.
    request: Option<Request>,
    #[serde(default)]
    command: Option<Command>,
}

/// What another process asked the window for.
pub(crate) enum Incoming {
    Show(Request),
    /// The outcome goes back through the sender.
    Command(Command, flume::Sender<Outcome>),
}

pub(crate) type Outcome = Result<State, CommandError>;

/// What became of a command handed to the open window.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Answer {
    Done(Outcome),
    /// No window is open.
    NotRunning,
    /// Something is listening but gave no answer: an older Tenon, or a stuck window.
    Nothing,
}

const INSTANCE_FILE: &str = "instance";
const CONNECT_TIMEOUT: Duration = Duration::from_millis(500);
const REPLY_TIMEOUT: Duration = Duration::from_secs(3);
/// A window that is still starting carries out commands once it is up.
const COMMAND_TIMEOUT: Duration = Duration::from_secs(10);
/// A request is a few paths and names; anything much longer is not one.
const MAX_REQUEST_BYTES: u64 = 64 * 1024;

/// Hands `request` to the Tenon whose settings are in `config_dir`. `false` when none is
/// running (or answering), and the caller should open the window itself.
pub(crate) fn send(config_dir: &Path, request: &Request) -> bool {
    let Some((port, token)) = read_instance(config_dir) else {
        return false;
    };
    let exchange = || -> std::io::Result<bool> {
        let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
        let stream = TcpStream::connect_timeout(&address, CONNECT_TIMEOUT)?;
        let message = Message {
            token,
            request: Some(request.clone()),
            command: None,
        };
        Ok(exchange_line(stream, &message, REPLY_TIMEOUT)?.trim() == "ok")
    };
    exchange().unwrap_or(false)
}

/// Has the Tenon whose settings are in `config_dir` carry out `command`.
pub(crate) fn command(config_dir: &Path, command: &Command) -> Answer {
    let Some((port, token)) = read_instance(config_dir) else {
        return Answer::NotRunning;
    };
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    // The file outlives the window, so nobody listening is the usual "not running".
    let Ok(stream) = TcpStream::connect_timeout(&address, CONNECT_TIMEOUT) else {
        return Answer::NotRunning;
    };
    let message = Message {
        token,
        request: None,
        command: Some(command.clone()),
    };
    exchange_line(stream, &message, COMMAND_TIMEOUT + REPLY_TIMEOUT)
        .ok()
        .and_then(|reply| serde_json::from_str(&reply).ok())
        .map_or(Answer::Nothing, Answer::Done)
}

/// Sends `message` as a line and returns the line that comes back.
fn exchange_line(
    mut stream: TcpStream,
    message: &Message,
    timeout: Duration,
) -> std::io::Result<String> {
    stream.set_read_timeout(Some(timeout))?;
    stream.set_write_timeout(Some(REPLY_TIMEOUT))?;
    let mut line = serde_json::to_string(message).map_err(std::io::Error::other)?;
    line.push('\n');
    stream.write_all(line.as_bytes())?;
    let mut reply = String::new();
    BufReader::new(stream).read_line(&mut reply)?;
    Ok(reply)
}

fn read_instance(config_dir: &Path) -> Option<(u16, String)> {
    let text = std::fs::read_to_string(config_dir.join(INSTANCE_FILE)).ok()?;
    let (port, token) = text.trim().split_once(' ')?;
    Some((port.parse().ok()?, token.to_owned()))
}

/// Starts listening for requests to the window whose settings are in `config_dir`.
/// `None` (and a logged warning) when that is not possible; the window works without.
pub(crate) fn listen(config_dir: &Path) -> Option<flume::Receiver<Incoming>> {
    let started = || -> std::io::Result<(TcpListener, String)> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let port = listener.local_addr()?.port();
        let token = random_token();
        std::fs::create_dir_all(config_dir)?;
        write_private(
            &config_dir.join(INSTANCE_FILE),
            &format!("{port} {token}\n"),
        )?;
        Ok((listener, token))
    };
    let (listener, token) = match started() {
        Ok(started) => started,
        Err(error) => {
            tracing::warn!("cannot listen for requests from other Tenon processes: {error}");
            return None;
        }
    };
    let (requests, incoming) = flume::unbounded();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            if let Err(error) = receive(stream, &token, &requests) {
                tracing::debug!("unreadable request: {error}");
            }
            if requests.is_disconnected() {
                break;
            }
        }
    });
    Some(incoming)
}

/// Reads one request, passes it on and answers it, unless its token is not this window's.
fn receive(
    stream: TcpStream,
    token: &str,
    requests: &flume::Sender<Incoming>,
) -> std::io::Result<()> {
    stream.set_read_timeout(Some(REPLY_TIMEOUT))?;
    stream.set_write_timeout(Some(REPLY_TIMEOUT))?;
    let mut writer = stream.try_clone()?;
    let mut line = String::new();
    BufReader::new(stream.take(MAX_REQUEST_BYTES)).read_line(&mut line)?;
    let message: Message = serde_json::from_str(&line).map_err(std::io::Error::other)?;
    if message.token != token {
        tracing::warn!("ignored a request with the wrong token");
        return writer.write_all(b"refused\n");
    }
    if let Some(command) = message.command {
        let (outcome, done) = flume::bounded(1);
        let sent = requests.send(Incoming::Command(command, outcome));
        // Without an outcome the connection just closes, which says so.
        if sent.is_ok()
            && let Ok(outcome) = done.recv_timeout(COMMAND_TIMEOUT)
        {
            let mut line = serde_json::to_string(&outcome).map_err(std::io::Error::other)?;
            line.push('\n');
            writer.write_all(line.as_bytes())?;
        }
    } else if let Some(request) = message.request {
        writer.write_all(b"ok\n")?;
        let _ = requests.send(Incoming::Show(request));
    }
    Ok(())
}

/// 128 random bits as hex, from the keys the standard library seeds its hash maps with.
fn random_token() -> String {
    use std::hash::{BuildHasher as _, Hasher as _};
    let part = || {
        let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
        hasher.write_u32(std::process::id());
        hasher.finish()
    };
    format!("{:016x}{:016x}", part(), part())
}

/// Writes a file only the user can read (elsewhere than Unix the settings folder is
/// already private to the user).
fn write_private(path: &Path, contents: &str) -> std::io::Result<()> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    options.open(path)?.write_all(contents.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(args: &[&str]) -> Result<Request, UsageError> {
        parse(&args.iter().map(|arg| (*arg).to_owned()).collect::<Vec<_>>())
    }

    fn here() -> Option<String> {
        Some(absolute("."))
    }

    #[test]
    fn reads_the_command_line() {
        assert_eq!(parsed(&[]), Ok(Request::default()));
        let repo = parsed(&["some/repo"]).unwrap();
        assert!(repo.show.is_none());
        assert!(Path::new(repo.path.as_deref().unwrap()).is_absolute());

        assert_eq!(
            parsed(&["--commit", "HEAD~2"]),
            Ok(Request {
                path: here(),
                show: Some(Show::Commit("HEAD~2".into())),
            })
        );
        assert_eq!(
            parsed(&["--diff", "main..feature"]).unwrap().show,
            Some(Show::Diff {
                from: "main".into(),
                to: Some("feature".into()),
            })
        );
        assert_eq!(
            parsed(&[".", "--diff", "abc123"]).unwrap().show,
            Some(Show::Diff {
                from: "abc123".into(),
                to: None,
            })
        );
    }

    #[test]
    fn linux_paths_become_windows_paths() {
        let path = |distro: &str, path: &str| windows_path_of_wsl(distro, path);
        assert_eq!(
            path("Ubuntu", "/home/user/repo").as_deref(),
            Some(r"\\wsl.localhost\Ubuntu\home\user\repo")
        );
        assert_eq!(
            path("Ubuntu-24.04", "/srv//work/repo/").as_deref(),
            Some(r"\\wsl.localhost\Ubuntu-24.04\srv\work\repo")
        );
        assert_eq!(
            path("Ubuntu", "/").as_deref(),
            Some(r"\\wsl.localhost\Ubuntu\")
        );
        // The Windows disk as WSL mounts it.
        assert_eq!(
            path("Ubuntu", "/mnt/c/work/repo").as_deref(),
            Some(r"C:\work\repo")
        );
        assert_eq!(path("Ubuntu", "/mnt/d").as_deref(), Some(r"D:\"));
        assert_eq!(
            path("Ubuntu", "/mnt/wsl/shared").as_deref(),
            Some(r"\\wsl.localhost\Ubuntu\mnt\wsl\shared")
        );
        // Not a Linux path, or no usable distribution.
        for (distro, linux) in [
            ("Ubuntu", "relative/repo"),
            ("Ubuntu", r"C:\work\repo"),
            ("Ubuntu", "//server/share"),
            ("", "/home/user/repo"),
            ("bad\\name", "/home/user/repo"),
        ] {
            assert_eq!(path(distro, linux), None, "{distro} {linux}");
        }
    }

    #[test]
    fn refuses_what_it_does_not_understand() {
        for args in [
            &["--commit"][..],
            &["--commit", "--force"],
            &["--diff", "main.."],
            &["--diff", "..main"],
            &["--diff", "a..-b"],
            &["--commit", "a", "--diff", "b"],
            &["one", "two"],
            &["--unknown"],
        ] {
            assert_eq!(parsed(args), Err(UsageError), "{args:?}");
        }
    }

    #[test]
    fn a_request_reaches_the_listening_window() {
        let dir = tempfile::tempdir().unwrap();
        let request = Request {
            path: Some("/work/repo".into()),
            show: Some(Show::Diff {
                from: "main".into(),
                to: None,
            }),
        };
        // Nobody is listening yet.
        assert!(!send(dir.path(), &request));

        let incoming = listen(dir.path()).unwrap();
        assert!(send(dir.path(), &request));
        let received = incoming.recv_timeout(Duration::from_secs(5));
        assert!(matches!(received, Ok(Incoming::Show(got)) if got == request));

        // Another process that guesses the port but not the token is turned away.
        let (port, token) = read_instance(dir.path()).unwrap();
        std::fs::write(
            dir.path().join(INSTANCE_FILE),
            format!("{port} not-{token}"),
        )
        .unwrap();
        assert!(!send(dir.path(), &request));
        assert_eq!(command(dir.path(), &Command::List), Answer::Nothing);
        assert!(incoming.try_recv().is_err());
    }

    #[test]
    fn a_command_is_answered_with_its_outcome() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(command(dir.path(), &Command::List), Answer::NotRunning);

        let incoming = listen(dir.path()).unwrap();
        let window = std::thread::spawn(move || {
            let Ok(Incoming::Command(command, outcome)) =
                incoming.recv_timeout(Duration::from_secs(5))
            else {
                panic!("no command arrived");
            };
            assert_eq!(command, Command::List);
            outcome
                .send(Err(CommandError::UnknownGroup("work".into())))
                .unwrap();
        });
        assert_eq!(
            command(dir.path(), &Command::List),
            Answer::Done(Err(CommandError::UnknownGroup("work".into())))
        );
        window.join().unwrap();
        // The window is gone but its file is still there.
        assert_ne!(
            command(dir.path(), &Command::List),
            Answer::Done(Err(CommandError::UnknownGroup("work".into())))
        );
    }

    #[test]
    fn an_older_window_cannot_read_a_command() {
        #[derive(Deserialize)]
        #[allow(dead_code)]
        struct OlderMessage {
            token: String,
            request: Request,
        }
        let json = |request, command| {
            serde_json::to_string(&Message {
                token: "t".into(),
                request,
                command,
            })
            .unwrap()
        };
        let command = json(None, Some(Command::List));
        assert!(serde_json::from_str::<OlderMessage>(&command).is_err());
        // What it knows still reaches it, and the other way around.
        let show = json(Some(Request::default()), None);
        assert!(serde_json::from_str::<OlderMessage>(&show).is_ok());
        let older = r#"{"token":"t","request":{"path":"/work/repo","show":null}}"#;
        assert!(serde_json::from_str::<Message>(older).is_ok());
    }
}
