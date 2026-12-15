//! HTTP for the API providers: one shared client (rustls with the operating system's
//! certificate store), requests sent from a worker thread so that cancelling never waits
//! on the network, and transport failures turned into [`AiFailure`]s.

use std::io::{BufRead, BufReader};
use std::sync::OnceLock;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::time::Duration;

use tenon_model::{AiFailure, AiProvider, Error, Result};
use ureq::Agent;
use ureq::config::Config;
use ureq::http::Uri;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
use ureq::unversioned::resolver::{DefaultResolver, ResolvedSocketAddrs, Resolver};
use ureq::unversioned::transport::{DefaultConnector, NextTimeout};

use crate::provider::{Cancel, ai_error, cancelled};

/// How often a waiting call looks at its [`Cancel`].
const CANCEL_POLL: Duration = Duration::from_millis(25);
/// Longest silence inside a streamed answer. Local models on a CPU can take long to read
/// a large prompt before the first token.
const READ_TIMEOUT: Duration = Duration::from_secs(180);
/// Errors and model lists are small; anything bigger is not what we asked for.
const SMALL_BODY_LIMIT: u64 = 4 * 1024 * 1024;

fn build_agent(proxy_from_env: bool) -> Agent {
    // ring is deprecated in rustls for lacking post-quantum key exchange; aws-lc-rs, its
    // replacement, needs cmake and NASM to build on Windows. Classic key exchange is fine
    // for short-lived API requests.
    #[allow(deprecated)]
    let crypto = std::sync::Arc::new(rustls::crypto::ring::default_provider());
    let tls = TlsConfig::builder()
        .provider(TlsProvider::Rustls)
        .root_certs(RootCerts::PlatformVerifier)
        .unversioned_rustls_crypto_provider(crypto)
        .build();
    let config = Agent::config_builder()
        .tls_config(tls)
        .http_status_as_error(false)
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_recv_response(Some(READ_TIMEOUT))
        .timeout_per_read(Some(READ_TIMEOUT))
        .user_agent(concat!("Tenon/", env!("CARGO_PKG_VERSION")));
    if proxy_from_env {
        return config.build().new_agent();
    }
    let config = config.proxy(None).build();
    Agent::with_parts(config, DefaultConnector::new(), Ipv4First::default())
}

/// The default resolver, with IPv4 addresses tried first. `localhost` resolves to `::1`
/// before `127.0.0.1`, while local model servers mostly listen on IPv4 only; ureq tries
/// the addresses one after the other, so a `::1` that never answers (as through WSL's
/// localhost relay) or that Windows refuses only after retrying would delay every request.
#[derive(Debug, Default)]
struct Ipv4First(DefaultResolver);

impl Resolver for Ipv4First {
    fn resolve(
        &self,
        uri: &Uri,
        config: &Config,
        timeout: NextTimeout,
    ) -> std::result::Result<ResolvedSocketAddrs, ureq::Error> {
        let mut addrs = self.0.resolve(uri, config, timeout)?;
        addrs.sort_by_key(std::net::SocketAddr::is_ipv6);
        Ok(addrs)
    }
}

/// The client for `url`: local servers are never reached through a proxy.
fn agent_for(url: &str) -> &'static Agent {
    static REMOTE: OnceLock<Agent> = OnceLock::new();
    static LOCAL: OnceLock<Agent> = OnceLock::new();
    if is_local(&host_of(url)) {
        LOCAL.get_or_init(|| build_agent(false))
    } else {
        REMOTE.get_or_init(|| build_agent(true))
    }
}

/// `host[:port]` of a URL, for messages.
pub(crate) fn host_of(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    let authority = rest.split(['/', '?', '#']).next().unwrap_or(rest);
    let authority = authority
        .rsplit_once('@')
        .map_or(authority, |(_, host)| host);
    authority.to_owned()
}

fn is_local(host: &str) -> bool {
    let name = if let Some(rest) = host.strip_prefix('[') {
        rest.split(']').next().unwrap_or(rest)
    } else {
        host.rsplit_once(':').map_or(host, |(name, _)| name)
    };
    matches!(name, "localhost" | "127.0.0.1" | "::1" | "0.0.0.0") || name.ends_with(".localhost")
}

/// A header value that must never be shown: kept out of `Debug` output.
pub(crate) struct Secret(pub(crate) String);

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Secret(..)")
    }
}

/// A request to send.
#[derive(Debug)]
pub(crate) struct HttpRequest {
    pub(crate) url: String,
    pub(crate) headers: Vec<(&'static str, String)>,
    /// Headers holding credentials.
    pub(crate) secret_headers: Vec<(&'static str, Secret)>,
    /// JSON body; `None` sends a GET.
    pub(crate) body: Option<String>,
}

/// What the worker thread reports.
#[derive(Debug)]
pub(crate) enum Message {
    /// The server answered with an error status; `body` is its (small) answer.
    Status {
        status: u16,
        retry_after_secs: Option<u32>,
        body: String,
    },
    /// The next line of a successful answer, without its line ending.
    Line(String),
    /// The successful answer ended.
    End,
    /// The connection failed.
    Failed(Error),
}

/// A request running on its own thread; read its messages with [`Exchange::next`].
#[derive(Debug)]
pub(crate) struct Exchange {
    rx: Receiver<Message>,
    cancel: Cancel,
}

impl Exchange {
    /// Starts `request`. Dropping the exchange abandons it; the thread ends with the
    /// connection.
    pub(crate) fn start(provider: AiProvider, request: HttpRequest, cancel: &Cancel) -> Self {
        let (tx, rx) = mpsc::channel();
        std::thread::Builder::new()
            .name("tenon-ai-http".into())
            .spawn(move || run(provider, request, |message| tx.send(message).is_ok()))
            .ok();
        Self {
            rx,
            cancel: cancel.clone(),
        }
    }

    /// The next message, or [`tenon_model::ErrorKind::Cancelled`] as soon as the request is
    /// cancelled.
    pub(crate) fn next(&mut self) -> Result<Message> {
        loop {
            if self.cancel.is_cancelled() {
                return Err(cancelled());
            }
            match self.rx.recv_timeout(CANCEL_POLL) {
                Ok(message) => return Ok(message),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return Ok(Message::End),
            }
        }
    }
}

fn run(provider: AiProvider, request: HttpRequest, mut send: impl FnMut(Message) -> bool) {
    let host = host_of(&request.url);
    let agent = agent_for(&request.url);
    let response = match &request.body {
        Some(body) => {
            let mut builder = agent.post(&request.url);
            for (name, value) in &request.headers {
                builder = builder.header(*name, value);
            }
            for (name, value) in &request.secret_headers {
                builder = builder.header(*name, &value.0);
            }
            builder
                .header("content-type", "application/json")
                .send(body.as_str())
        }
        None => {
            let mut builder = agent.get(&request.url);
            for (name, value) in &request.headers {
                builder = builder.header(*name, value);
            }
            for (name, value) in &request.secret_headers {
                builder = builder.header(*name, &value.0);
            }
            builder.call()
        }
    };
    let response = match response {
        Ok(response) => response,
        Err(err) => {
            send(Message::Failed(transport_error(provider, &host, err)));
            return;
        }
    };
    let status = response.status().as_u16();
    if !(200..300).contains(&status) {
        let retry_after_secs = response
            .headers()
            .get("retry-after")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.trim().parse::<f64>().ok())
            .map(|secs| secs.ceil().clamp(0.0, f64::from(u32::MAX)) as u32);
        let body = response
            .into_body()
            .into_with_config()
            .limit(SMALL_BODY_LIMIT)
            .lossy_utf8(true)
            .read_to_string()
            .unwrap_or_default();
        send(Message::Status {
            status,
            retry_after_secs,
            body,
        });
        return;
    }
    let mut reader = BufReader::new(response.into_body().into_reader());
    let mut line = Vec::new();
    loop {
        line.clear();
        match reader.read_until(b'\n', &mut line) {
            Ok(0) => {
                send(Message::End);
                return;
            }
            Ok(_) => {
                if line.last() == Some(&b'\n') {
                    line.pop();
                }
                if line.last() == Some(&b'\r') {
                    line.pop();
                }
                let text = String::from_utf8_lossy(&line).into_owned();
                if !send(Message::Line(text)) {
                    return;
                }
            }
            Err(err) => {
                send(Message::Failed(io_error(provider, &host, &err)));
                return;
            }
        }
    }
}

/// Sends a small request and returns the whole answer: `Ok((status, body))` for any
/// status the server sent.
pub(crate) fn fetch(
    provider: AiProvider,
    request: HttpRequest,
    cancel: &Cancel,
) -> Result<(u16, String)> {
    let mut exchange = Exchange::start(provider, request, cancel);
    let mut body = String::new();
    loop {
        match exchange.next()? {
            Message::Status { status, body, .. } => return Ok((status, body)),
            Message::Line(line) => {
                body.push_str(&line);
                body.push('\n');
                if body.len() as u64 > SMALL_BODY_LIMIT {
                    return Err(ai_error(
                        provider,
                        AiFailure::InvalidResponse,
                        "the answer is larger than expected",
                    ));
                }
            }
            Message::End => return Ok((200, body)),
            Message::Failed(err) => return Err(err),
        }
    }
}

fn transport_error(provider: AiProvider, host: &str, err: ureq::Error) -> Error {
    let detail = format!("{host}: {err}");
    let failure = match err {
        ureq::Error::Timeout(_) => AiFailure::TimedOut,
        ureq::Error::HostNotFound
        | ureq::Error::ConnectionFailed
        | ureq::Error::ConnectProxyFailed(_)
        | ureq::Error::InvalidProxyUrl => AiFailure::Unreachable {
            host: host.to_owned(),
        },
        ureq::Error::Tls(_) | ureq::Error::Rustls(_) | ureq::Error::Pem(_) => AiFailure::Tls {
            host: host.to_owned(),
        },
        ureq::Error::Io(io) => return io_error(provider, host, &io),
        ureq::Error::BadUri(_) | ureq::Error::Http(_) => AiFailure::Unreachable {
            host: host.to_owned(),
        },
        _ => AiFailure::InvalidResponse,
    };
    ai_error(provider, failure, detail)
}

fn io_error(provider: AiProvider, host: &str, err: &std::io::Error) -> Error {
    use std::io::ErrorKind as Io;
    let detail = format!("{host}: {err}");
    // ureq reports its own errors inside io errors while a body is read.
    if let Some(inner) = err.get_ref().and_then(|e| e.downcast_ref::<ureq::Error>())
        && matches!(inner, ureq::Error::Timeout(_))
    {
        return ai_error(provider, AiFailure::TimedOut, detail);
    }
    let failure = match err.kind() {
        Io::TimedOut | Io::WouldBlock => AiFailure::TimedOut,
        Io::InvalidData => {
            if err.to_string().to_ascii_lowercase().contains("certificate") {
                AiFailure::Tls {
                    host: host.to_owned(),
                }
            } else {
                AiFailure::InvalidResponse
            }
        }
        _ => AiFailure::Unreachable {
            host: host.to_owned(),
        },
    };
    ai_error(provider, failure, detail)
}

/// Waits `delay`, or returns [`tenon_model::ErrorKind::Cancelled`] early.
pub(crate) fn sleep_unless_cancelled(delay: Duration, cancel: &Cancel) -> Result<()> {
    let end = std::time::Instant::now() + delay;
    while std::time::Instant::now() < end {
        if cancel.is_cancelled() {
            return Err(cancelled());
        }
        std::thread::sleep(CANCEL_POLL.min(end - std::time::Instant::now()));
    }
    if cancel.is_cancelled() {
        return Err(cancelled());
    }
    Ok(())
}

/// Joins a base URL and a path with exactly one slash.
pub(crate) fn join(base: &str, path: &str) -> String {
    format!(
        "{}/{}",
        base.trim_end_matches('/'),
        path.trim_start_matches('/')
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hosts() {
        assert_eq!(
            host_of("https://api.anthropic.com/v1/messages"),
            "api.anthropic.com"
        );
        assert_eq!(host_of("http://localhost:11434/v1"), "localhost:11434");
        assert_eq!(host_of("http://user:pw@[::1]:8080/x"), "[::1]:8080");
        assert!(is_local("localhost:11434"));
        assert!(is_local("127.0.0.1:1234"));
        assert!(is_local("[::1]:8080"));
        assert!(!is_local("api.openai.com"));
    }

    #[test]
    fn joins() {
        assert_eq!(join("http://h/v1/", "/models"), "http://h/v1/models");
        assert_eq!(join("http://h/v1", "models"), "http://h/v1/models");
    }
}
