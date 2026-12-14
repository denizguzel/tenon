//! Coding agent CLIs the user installed and signed in to: Claude Code (`claude`), Codex
//! (`codex`) and Gemini CLI (`gemini`).
//!
//! Tenon runs the user's own, unmodified program and never reads, stores or passes on its
//! credentials. Every run is hardened the same way: an empty temporary folder as the
//! working directory (so no project settings, hooks or MCP servers of a repository are
//! loaded), no tools, no saved session, and the context on stdin.

mod claude;
mod codex;
mod gemini;
mod process;

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tenon_model::{AiFailure, AiProvider, Error, Result};

use crate::provider::{
    AssistantTurn, Cancel, Completion, ModelInfo, Provider, Request, StopReason, StreamEvent, Turn,
    Usage, ai_error, cancelled,
};
use process::RunError;

pub use codex::{codex_model_or_default, codex_models};

/// The longest a CLI may take for one answer.
const DEFAULT_TIMEOUT: Duration = Duration::from_secs(300);
const VERSION_TIMEOUT: Duration = Duration::from_secs(15);

/// A supported CLI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum CliKind {
    ClaudeCode,
    Codex,
    Gemini,
}

impl CliKind {
    pub const ALL: [CliKind; 3] = [CliKind::ClaudeCode, CliKind::Codex, CliKind::Gemini];

    /// The program's name on `PATH`.
    pub fn program_name(self) -> &'static str {
        match self {
            CliKind::ClaudeCode => "claude",
            CliKind::Codex => "codex",
            CliKind::Gemini => "gemini",
        }
    }

    /// The model used until the user picks another (a plain setting value).
    pub fn default_model(self) -> &'static str {
        match self {
            CliKind::ClaudeCode => "haiku",
            CliKind::Codex => "gpt-6-luna",
            CliKind::Gemini => "gemini-4-hydrogen",
        }
    }

    pub fn provider(self) -> AiProvider {
        match self {
            CliKind::ClaudeCode => AiProvider::ClaudeCode,
            CliKind::Codex => AiProvider::Codex,
            CliKind::Gemini => AiProvider::GeminiCli,
        }
    }
}

/// A CLI found on this machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CliInfo {
    pub kind: CliKind,
    pub program: PathBuf,
    /// What `--version` printed, as `1.2.3`, when it answered.
    pub version: Option<String>,
}

/// Finds `kind` and asks for its version. Blocks for up to a few seconds.
pub fn detect(kind: CliKind) -> Option<CliInfo> {
    let program = locate(kind)?;
    let version = program_version(&program);
    Some(CliInfo {
        kind,
        program,
        version,
    })
}

/// [`detect`] for every supported CLI, the found ones only.
pub fn detect_all() -> Vec<CliInfo> {
    let handles: Vec<_> = CliKind::ALL
        .into_iter()
        .map(|kind| std::thread::spawn(move || detect(kind)))
        .collect();
    handles
        .into_iter()
        .filter_map(|handle| handle.join().ok().flatten())
        .collect()
}

/// Where `kind` is: on `PATH`, else in the places its installers use.
pub fn locate(kind: CliKind) -> Option<PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    locate_in(kind, &path, &extra_dirs())
}

/// [`locate`] with `PATH` and the extra folders given.
pub fn locate_in(kind: CliKind, path: &OsStr, extra: &[PathBuf]) -> Option<PathBuf> {
    let dirs = std::env::split_paths(path).chain(extra.iter().cloned());
    for dir in dirs {
        for name in file_names(kind.program_name()) {
            let candidate = dir.join(&name);
            if is_executable(&candidate) {
                return Some(candidate);
            }
        }
    }
    None
}

fn file_names(program: &str) -> Vec<String> {
    if cfg!(windows) {
        // Native installers ship an .exe, npm a .cmd shim.
        [".exe", ".cmd", ".bat", ".com"]
            .iter()
            .map(|ext| format!("{program}{ext}"))
            .collect()
    } else {
        vec![program.to_owned()]
    }
}

fn is_executable(path: &Path) -> bool {
    let Ok(metadata) = path.metadata() else {
        return false;
    };
    #[cfg(unix)]
    let runnable = {
        use std::os::unix::fs::PermissionsExt;
        metadata.permissions().mode() & 0o111 != 0
    };
    #[cfg(not(unix))]
    let runnable = true;
    metadata.is_file() && runnable
}

/// Install locations that are often missing from the `PATH` an app started from the
/// desktop sees.
fn extra_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let home =
        std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from);
    if let Some(home) = &home {
        dirs.push(home.join(".local").join("bin"));
        dirs.push(home.join(".bun").join("bin"));
        dirs.push(home.join(".npm-global").join("bin"));
        dirs.push(home.join(".claude").join("local"));
        dirs.push(home.join(".volta").join("bin"));
    }
    if cfg!(windows) {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            dirs.push(PathBuf::from(appdata).join("npm"));
        }
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            dirs.push(PathBuf::from(local).join("pnpm"));
        }
    } else {
        dirs.push(PathBuf::from("/opt/homebrew/bin"));
        dirs.push(PathBuf::from("/usr/local/bin"));
    }
    dirs
}

/// The version `program --version` prints.
pub fn program_version(program: &Path) -> Option<String> {
    let out = process::output(program, &["--version"], VERSION_TIMEOUT)?;
    parse_version(&out)
}

/// The first `1.2` or `1.2.3` in `text`.
fn parse_version(text: &str) -> Option<String> {
    text.split(|c: char| !(c.is_ascii_digit() || c == '.'))
        .map(|token| token.trim_matches('.'))
        .find(|token| {
            let parts: Vec<&str> = token.split('.').collect();
            parts.len() >= 2 && parts.iter().all(|p| !p.is_empty())
        })
        .map(str::to_owned)
}

/// One of the CLIs as a [`Provider`].
#[derive(Debug, Clone)]
pub struct CliProvider {
    kind: CliKind,
    program: PathBuf,
    model: Option<String>,
    timeout: Duration,
}

impl CliProvider {
    /// `model` is passed as `--model`; `None` leaves the program's own default.
    pub fn new(kind: CliKind, program: impl Into<PathBuf>, model: Option<String>) -> Self {
        Self {
            kind,
            program: program.into(),
            model: model.filter(|m| !m.trim().is_empty()),
            timeout: DEFAULT_TIMEOUT,
        }
    }

    /// The longest one answer may take (default 5 minutes).
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    pub fn cli(&self) -> CliKind {
        self.kind
    }

    pub fn program(&self) -> &Path {
        &self.program
    }

    fn program_label(&self) -> String {
        self.kind.program_name().to_owned()
    }
}

/// What a CLI's output said, collected line by line.
#[derive(Debug, Default)]
struct Parsed {
    /// Text streamed so far.
    streamed: String,
    /// The final text, when the program reports it at the end.
    final_text: Option<String>,
    usage: Usage,
    model: Option<String>,
    structured: Option<Value>,
    /// An error the program reported.
    error: Option<String>,
    /// The program said it is not signed in.
    not_signed_in: bool,
    stop: Option<String>,
    /// How much of each streamed message item was shown (Codex).
    shown: std::collections::HashMap<String, usize>,
}

/// What a line of output asks the caller to show.
enum Emit {
    Text(String),
    Retrying(u32),
}

/// Files a run needs, outside its (empty) working directory.
struct Workspace {
    dir: tempfile::TempDir,
}

impl Workspace {
    fn new() -> std::io::Result<Self> {
        let dir = tempfile::Builder::new().prefix("tenon-ai-").tempdir()?;
        std::fs::create_dir(dir.path().join("work"))?;
        Ok(Self { dir })
    }

    fn cwd(&self) -> PathBuf {
        self.dir.path().join("work")
    }

    fn write(&self, name: &str, text: &str) -> std::io::Result<PathBuf> {
        let path = self.dir.path().join(name);
        std::fs::write(&path, text)?;
        Ok(path)
    }
}

/// The conversation as one text, for programs that take a single prompt. Earlier answers
/// are marked so the model knows what it said.
fn conversation_text(request: &Request) -> String {
    let mut out = String::new();
    for turn in &request.turns {
        if !out.is_empty() {
            out.push_str("\n\n");
        }
        match turn {
            Turn::User(blocks) => {
                let text = blocks
                    .iter()
                    .map(|b| b.text.trim_end())
                    .collect::<Vec<_>>()
                    .join("\n\n");
                out.push_str(&text);
            }
            Turn::Assistant(answer) => {
                out.push_str("<your_previous_answer>\n");
                out.push_str(answer.text.trim());
                out.push_str("\n</your_previous_answer>");
            }
        }
    }
    out.push('\n');
    out
}

impl Provider for CliProvider {
    fn kind(&self) -> AiProvider {
        self.kind.provider()
    }

    fn model(&self) -> Option<&str> {
        self.model.as_deref()
    }

    fn complete(
        &self,
        request: &Request,
        cancel: &Cancel,
        on_event: &mut dyn FnMut(StreamEvent<'_>),
    ) -> Result<Completion> {
        let provider = self.kind.provider();
        let internal = |err: std::io::Error| {
            ai_error(
                provider,
                AiFailure::CliFailed {
                    program: self.program_label(),
                    code: None,
                    message: err.to_string(),
                },
                format!("preparing the run: {err}"),
            )
        };
        let workspace = Workspace::new().map_err(internal)?;
        let (args, stdin) = match self.kind {
            CliKind::ClaudeCode => claude::invocation(self, request, &workspace),
            CliKind::Codex => codex::invocation(self, request, &workspace),
            CliKind::Gemini => gemini::invocation(self, request, &workspace),
        }
        .map_err(internal)?;
        tracing::debug!(
            "running {} with {} bytes of context",
            self.program.display(),
            stdin.len()
        );

        let started = Instant::now();
        let mut parsed = Parsed::default();
        let mut first_text = None;
        let mut on_line = |line: &str| {
            let line = line.trim();
            if !line.starts_with('{') {
                return;
            }
            let Ok(value) = serde_json::from_str::<Value>(line) else {
                return;
            };
            let emits = match self.kind {
                CliKind::ClaudeCode => claude::on_line(&value, &mut parsed),
                CliKind::Codex => codex::on_line(&value, &mut parsed),
                CliKind::Gemini => gemini::on_line(&value, &mut parsed),
            };
            for emit in emits {
                match emit {
                    Emit::Text(text) if !text.is_empty() => {
                        first_text.get_or_insert_with(|| started.elapsed());
                        on_event(StreamEvent::Text(&text));
                    }
                    Emit::Text(_) => {}
                    Emit::Retrying(attempt) => on_event(StreamEvent::Retrying { attempt }),
                }
            }
        };
        let exit = process::run(
            &self.program,
            &args,
            &workspace.cwd(),
            stdin,
            cancel,
            self.timeout,
            &mut on_line,
        );
        let exit = match exit {
            Ok(exit) => exit,
            Err(RunError::Cancelled) => return Err(cancelled()),
            Err(RunError::Missing) => {
                return Err(ai_error(
                    provider,
                    AiFailure::CliMissing {
                        program: self.program_label(),
                    },
                    format!("{} not found", self.program.display()),
                ));
            }
            Err(RunError::TimedOut) => {
                return Err(ai_error(
                    provider,
                    AiFailure::TimedOut,
                    format!(
                        "{} took longer than {:?}",
                        self.program.display(),
                        self.timeout
                    ),
                ));
            }
            Err(RunError::Io(err)) => return Err(internal(err)),
        };
        self.finish(parsed, exit, started, first_text, request, on_event)
    }
}

impl CliProvider {
    fn finish(
        &self,
        parsed: Parsed,
        exit: process::Exit,
        started: Instant,
        first_text: Option<Duration>,
        request: &Request,
        on_event: &mut dyn FnMut(StreamEvent<'_>),
    ) -> Result<Completion> {
        let provider = self.kind.provider();
        let program = self.program_label();
        let stderr = exit.stderr.trim();
        let detail = format!(
            "{} exited with {:?}: {}{}",
            self.program.display(),
            exit.code,
            parsed.error.as_deref().unwrap_or_default(),
            if stderr.is_empty() {
                String::new()
            } else {
                format!("\n{stderr}")
            }
        );
        let signed_out = parsed.not_signed_in
            || mentions_sign_in(parsed.error.as_deref().unwrap_or_default())
            || (!exit.success && mentions_sign_in(stderr));
        if signed_out {
            return Err(ai_error(
                provider,
                AiFailure::CliNotSignedIn { program },
                detail,
            ));
        }
        let text = if parsed.streamed.trim().is_empty() {
            parsed.final_text.clone().unwrap_or_default()
        } else {
            parsed.streamed.clone()
        };
        if parsed.error.is_some() || !exit.success {
            let message = parsed
                .error
                .clone()
                .filter(|m| !m.trim().is_empty())
                .unwrap_or_else(|| last_lines(stderr, 6));
            return Err(ai_error(
                provider,
                AiFailure::CliFailed {
                    program,
                    code: exit.code,
                    message,
                },
                detail,
            ));
        }
        if text.trim().is_empty() {
            return Err(ai_error(provider, AiFailure::EmptyResponse, detail));
        }
        if parsed.streamed.trim().is_empty() {
            // Nothing streamed (an older version, or a program that only reports at the
            // end): show the whole answer at once.
            on_event(StreamEvent::Text(&text));
        }
        let structured = parsed.structured.clone().or_else(|| {
            request
                .schema
                .as_ref()
                .and_then(|_| crate::output::parse_json_answer(&text))
        });
        let stop = match parsed.stop.as_deref() {
            Some("max_tokens") => StopReason::MaxTokens,
            _ => StopReason::EndTurn,
        };
        Ok(Completion {
            assistant: AssistantTurn {
                text: text.clone(),
                raw: None,
            },
            text,
            structured,
            usage: parsed.usage,
            model: parsed.model.or_else(|| self.model.clone()),
            stop,
            elapsed: started.elapsed(),
            first_text_after: first_text.or_else(|| Some(started.elapsed())),
        })
    }
}

/// Whether a program's message says it needs signing in.
fn mentions_sign_in(text: &str) -> bool {
    let lower = text.to_lowercase();
    [
        "not logged in",
        "please run /login",
        "please log in",
        "please login",
        "run `codex login`",
        "codex login",
        "not signed in",
        "sign in",
        "authentication_failed",
        "invalid api key",
        "unauthorized",
        "please set an auth method",
        "401",
    ]
    .iter()
    .any(|needle| lower.contains(needle))
}

fn last_lines(text: &str, count: usize) -> String {
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    lines[lines.len().saturating_sub(count)..].join("\n")
}

fn os(args: &[&str]) -> Vec<OsString> {
    args.iter().map(OsString::from).collect()
}

/// [`Error`] for a CLI that cannot list models.
fn list_error(kind: CliKind, message: String) -> Error {
    ai_error(
        kind.provider(),
        AiFailure::CliFailed {
            program: kind.program_name().to_owned(),
            code: None,
            message: message.clone(),
        },
        message,
    )
}

fn model_info(id: &str) -> ModelInfo {
    ModelInfo {
        id: id.to_owned(),
        display_name: None,
        details: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        assert_eq!(
            parse_version("2.1.346 (Claude Code)\n").as_deref(),
            Some("2.1.346")
        );
        assert_eq!(
            parse_version("codex-cli 0.177.4").as_deref(),
            Some("0.177.4")
        );
        assert_eq!(parse_version("0.31.0").as_deref(), Some("0.31.0"));
        assert_eq!(parse_version("no version"), None);
    }

    #[test]
    fn sign_in_messages() {
        assert!(mentions_sign_in("Invalid API key · Please run /login"));
        assert!(mentions_sign_in("Not logged in"));
        assert!(!mentions_sign_in("model overloaded"));
    }
}
