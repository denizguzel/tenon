//! Relays git's and ssh's questions (passwords, passphrases, host keys) to the UI.
//!
//! Git runs with `GIT_ASKPASS` and `SSH_ASKPASS` pointing at Tenon's own executable (the
//! agent inside WSL, `tenon.exe` on Windows). Started that way, the executable calls
//! [`run_if_requested`] first: it connects to the backend's [`Server`] on the loopback
//! interface, which turns the prompt into a [`RepoEvent::CredentialRequested`] and waits
//! for `Backend::answer_credential`. The answer is printed on stdout for git to read.
//!
//! A random token, passed only to the git process, keeps other local processes from
//! asking questions in Tenon's name.

use std::collections::HashMap;
use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher as _, Hasher as _};
use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, Shutdown, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use tenon_model::{CredentialRequest, OpId, RepoId};

const PORT_VAR: &str = "TENON_ASKPASS_PORT";
const TOKEN_VAR: &str = "TENON_ASKPASS_TOKEN";
const OP_VAR: &str = "TENON_ASKPASS_OP";
/// How long a question waits for the user before the operation fails.
const ANSWER_TIMEOUT: Duration = Duration::from_secs(10 * 60);

/// If git started this process to ask a question, asks the backend that started git and
/// returns the exit code; `None` otherwise. Call first thing in `main`.
pub fn run_if_requested() -> Option<ExitCode> {
    let port = std::env::var(PORT_VAR).ok()?;
    let token = std::env::var(TOKEN_VAR).ok()?;
    let op = std::env::var(OP_VAR).ok()?;
    let prompt = std::env::args().nth(1).unwrap_or_default();
    Some(match ask(&port, &token, &op, &prompt) {
        Ok(Some(answer)) => {
            let mut stdout = io::stdout();
            if writeln!(stdout, "{answer}")
                .and_then(|()| stdout.flush())
                .is_ok()
            {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            }
        }
        Ok(None) => ExitCode::FAILURE,
        Err(err) => {
            eprintln!("tenon: cannot reach Tenon to ask {prompt:?}: {err}");
            ExitCode::FAILURE
        }
    })
}

/// The client side: `token`, `op` and `prompt` go out, `1<answer>` or `0` comes back.
fn ask(port: &str, token: &str, op: &str, prompt: &str) -> io::Result<Option<String>> {
    let port: u16 = port.parse().map_err(io::Error::other)?;
    let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port))?;
    stream.write_all(format!("{token}\n{op}\n{prompt}").as_bytes())?;
    stream.shutdown(Shutdown::Write)?;
    let mut reply = Vec::new();
    stream.read_to_end(&mut reply)?;
    Ok(match reply.split_first() {
        Some((b'1', answer)) => Some(String::from_utf8_lossy(answer).into_owned()),
        _ => None,
    })
}

/// Questions waiting for an answer, by request id.
#[derive(Default)]
struct Pending {
    waiting: HashMap<u64, (OpId, flume::Sender<Option<String>>)>,
}

/// The backend side: listens on a loopback port for the helper processes.
pub(crate) struct Server {
    port: u16,
    token: String,
    executable: PathBuf,
    pending: Arc<Mutex<Pending>>,
}

impl std::fmt::Debug for Server {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Server")
            .field("port", &self.port)
            .field("executable", &self.executable)
            .finish_non_exhaustive()
    }
}

impl Server {
    /// Starts listening. `executable` is what git runs to ask (it must call
    /// [`run_if_requested`]). `on_request` announces a question; returning `false` (unknown
    /// operation) declines it.
    pub(crate) fn start(
        executable: PathBuf,
        on_request: impl Fn(CredentialRequestDraft) -> bool + Send + Sync + 'static,
    ) -> io::Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let port = listener.local_addr()?.port();
        let token = random_token();
        let pending = Arc::new(Mutex::new(Pending::default()));
        let on_request: Arc<dyn Fn(CredentialRequestDraft) -> bool + Send + Sync> =
            Arc::new(on_request);
        let next_id = Arc::new(AtomicU64::new(1));
        {
            let token = token.clone();
            let pending = Arc::clone(&pending);
            std::thread::Builder::new()
                .name("askpass".into())
                .spawn(move || {
                    for stream in listener.incoming() {
                        let Ok(stream) = stream else { continue };
                        let token = token.clone();
                        let pending = Arc::clone(&pending);
                        let on_request = Arc::clone(&on_request);
                        let id = next_id.fetch_add(1, Ordering::Relaxed);
                        std::thread::spawn(move || {
                            if let Err(err) =
                                handle(stream, id, &token, &pending, on_request.as_ref())
                            {
                                tracing::warn!("askpass request failed: {err}");
                            }
                        });
                    }
                })?;
        }
        Ok(Self {
            port,
            token,
            executable,
            pending,
        })
    }

    /// Environment for a git process running operation `op`.
    pub(crate) fn env(&self, op: OpId) -> Vec<(String, String)> {
        let exe = self.executable.display().to_string();
        vec![
            ("GIT_ASKPASS".into(), exe.clone()),
            ("SSH_ASKPASS".into(), exe),
            // ssh only asks through SSH_ASKPASS without a terminal if forced to.
            ("SSH_ASKPASS_REQUIRE".into(), "force".into()),
            (PORT_VAR.into(), self.port.to_string()),
            (TOKEN_VAR.into(), self.token.clone()),
            (OP_VAR.into(), op.0.to_string()),
        ]
    }

    /// Answers request `id`; does nothing if it is not pending any more.
    pub(crate) fn answer(&self, id: u64, answer: Option<String>) {
        let waiting = lock(&self.pending).waiting.remove(&id);
        if let Some((_, reply)) = waiting {
            let _ = reply.send(answer);
        }
    }

    /// Declines every question of operation `op`, e.g. because it was cancelled.
    pub(crate) fn decline_all(&self, op: OpId) {
        let mut pending = lock(&self.pending);
        let ids: Vec<u64> = pending
            .waiting
            .iter()
            .filter(|(_, (owner, _))| *owner == op)
            .map(|(id, _)| *id)
            .collect();
        for id in ids {
            if let Some((_, reply)) = pending.waiting.remove(&id) {
                let _ = reply.send(None);
            }
        }
    }
}

/// A question as the server sees it, before the backend adds the repository.
#[derive(Debug, Clone)]
pub(crate) struct CredentialRequestDraft {
    pub(crate) id: u64,
    pub(crate) op: OpId,
    pub(crate) prompt: String,
    pub(crate) secret: bool,
}

impl CredentialRequestDraft {
    pub(crate) fn complete(self, repo: RepoId) -> CredentialRequest {
        CredentialRequest {
            id: self.id,
            repo,
            op: self.op,
            prompt: self.prompt,
            secret: self.secret,
        }
    }
}

fn handle(
    mut stream: TcpStream,
    id: u64,
    token: &str,
    pending: &Mutex<Pending>,
    on_request: &(dyn Fn(CredentialRequestDraft) -> bool + Send + Sync),
) -> io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    let mut request = Vec::new();
    stream.read_to_end(&mut request)?;
    let request = String::from_utf8_lossy(&request);
    let mut parts = request.splitn(3, '\n');
    let (Some(given), Some(op), Some(prompt)) = (parts.next(), parts.next(), parts.next()) else {
        return Err(io::Error::other("malformed request"));
    };
    if given != token {
        return Err(io::Error::other("wrong token"));
    }
    let op = OpId(op.parse().map_err(io::Error::other)?);
    let prompt = prompt.trim_end().to_owned();

    let (reply_tx, reply_rx) = flume::bounded(1);
    lock(pending).waiting.insert(id, (op, reply_tx));
    let draft = CredentialRequestDraft {
        id,
        op,
        secret: is_secret(&prompt),
        prompt,
    };
    let answer = if on_request(draft) {
        reply_rx.recv_timeout(ANSWER_TIMEOUT).ok().flatten()
    } else {
        None
    };
    lock(pending).waiting.remove(&id);
    match answer {
        Some(answer) => stream.write_all(format!("1{answer}").as_bytes()),
        None => stream.write_all(b"0"),
    }
}

/// Whether the prompt asks for something that should not be shown while typing.
fn is_secret(prompt: &str) -> bool {
    let prompt = prompt.to_lowercase();
    ["password", "passphrase", "pin for", "token"]
        .iter()
        .any(|word| prompt.contains(word))
}

fn random_token() -> String {
    // `RandomState` is seeded from the OS's random source.
    let a = RandomState::new().build_hasher().finish();
    let mut hasher = RandomState::new().build_hasher();
    hasher.write_u128(
        std::time::UNIX_EPOCH
            .elapsed()
            .unwrap_or_default()
            .as_nanos(),
    );
    format!("{a:016x}{:016x}", hasher.finish())
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The executable to use as `GIT_ASKPASS` for this process, if it can be found.
pub fn current_executable() -> Option<PathBuf> {
    std::env::current_exe()
        .ok()
        .filter(|path| Path::new(path).is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secret_prompts() {
        assert!(is_secret("Password for 'https://me@example.com': "));
        assert!(is_secret(
            "Enter passphrase for key '/home/me/.ssh/id_ed25519': "
        ));
        assert!(!is_secret("Username for 'https://example.com': "));
        assert!(!is_secret(
            "Are you sure you want to continue connecting (yes/no/[fingerprint])? "
        ));
    }

    #[test]
    fn relays_a_question_and_its_answer() {
        let (seen_tx, seen_rx) = flume::unbounded();
        let server = Server::start(PathBuf::from("/unused"), move |draft| {
            seen_tx.send(draft).is_ok()
        })
        .expect("server starts");
        let env: HashMap<String, String> = server.env(OpId(7)).into_iter().collect();
        let asker = std::thread::spawn(move || {
            ask(
                &env[PORT_VAR],
                &env[TOKEN_VAR],
                &env[OP_VAR],
                "Password for 'x': ",
            )
        });
        let draft = seen_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("request arrives");
        assert_eq!(draft.op, OpId(7));
        assert_eq!(draft.prompt, "Password for 'x':");
        assert!(draft.secret);
        server.answer(draft.id, Some("hunter2".into()));
        let answer = asker.join().expect("asker").expect("ask works");
        assert_eq!(answer.as_deref(), Some("hunter2"));
    }

    #[test]
    fn declines_on_cancel_and_rejects_wrong_tokens() {
        let (seen_tx, seen_rx) = flume::unbounded();
        let server = Server::start(PathBuf::from("/unused"), move |draft| {
            seen_tx.send(draft).is_ok()
        })
        .expect("server starts");
        let env: HashMap<String, String> = server.env(OpId(3)).into_iter().collect();
        let port = env[PORT_VAR].clone();
        assert_eq!(ask(&port, "wrong", "3", "Username: ").ok().flatten(), None);

        let asker = std::thread::spawn(move || ask(&port, &env[TOKEN_VAR], "3", "Username: "));
        let draft = seen_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("request arrives");
        assert!(!draft.secret);
        server.decline_all(OpId(3));
        assert_eq!(asker.join().expect("asker").expect("ask works"), None);
    }
}
