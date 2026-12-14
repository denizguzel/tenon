//! What Tenon sends to a language model to write a commit message, and what it left out.
//!
//! The backend builds a [`CommitContext`] next to the files (in the WSL agent for WSL
//! repositories) from a [`CommitContextRequest`]; the UI turns it into a prompt and calls
//! the provider. Every rule that removed or masked something is listed in the context, so
//! the user can see exactly what was sent and why.

use serde::{Deserialize, Serialize};

/// What to gather for a commit message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommitContextRequest {
    /// Describe the commit being amended: `HEAD`'s changes plus the staged ones, and
    /// `HEAD`'s message as the starting point.
    pub amend: bool,
    /// Rough limit for the diff text, in tokens (about 4 bytes each).
    pub budget_tokens: u32,
    /// Read the repository's own instruction files (`.github/commit-instructions.md`,
    /// `commit.template`, commitlint and commitizen settings).
    pub read_repo_instructions: bool,
    /// Glob patterns of paths whose contents are never sent, on top of the built-in list
    /// (`.env`, keys, certificates, ...). Matching files are listed by name only.
    pub never_send: Vec<String>,
    /// How many recent commit messages of the repository to include, to follow its style.
    pub recent_messages: u32,
}

/// Everything gathered for one commit message.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommitContext {
    /// The current branch, if on one.
    pub branch: Option<String>,
    /// An issue key found in the branch name (`ABC-123`, `#42`), if any.
    pub issue_key: Option<String>,
    /// Every file in the commit, whether its diff was sent or not, in git's order. Empty
    /// when nothing is staged (and not amending): not an error, but nothing to describe.
    pub files: Vec<ContextFile>,
    /// The diff text that is sent: budgeted, with left-out files removed and secrets masked.
    /// Unified diffs with `a/` and `b/` prefixes; a truncated file ends with a line
    /// `[... N more lines in this file left out]`. At most `budget_tokens * 4` bytes.
    pub diff: String,
    /// The repository's recent commit messages (subject and body, each cut at 2 KiB), newest
    /// first, from the first-parent history of `HEAD` (of its parent when amending), merges
    /// skipped. Secrets in them are masked like in the diff.
    pub recent_messages: Vec<String>,
    /// The message convention the last 30 subjects follow, however many messages were asked
    /// for.
    pub convention: Convention,
    /// Instructions read from the repository (empty when reading them is off).
    pub instructions: Vec<RepoInstruction>,
    /// The message of the commit being amended, with secrets masked.
    pub amended_message: Option<String>,
    /// Values that looked like secrets and were replaced before sending, in `diff`,
    /// `instructions`, `recent_messages` and `amended_message`.
    pub masked: Vec<MaskedSecret>,
}

/// A file of the commit and what happened to its diff.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContextFile {
    pub path: String,
    /// The old path of a rename or copy.
    pub old_path: Option<String>,
    pub change: ContextChange,
    pub added_lines: u32,
    pub removed_lines: u32,
    /// `None`: the diff was sent in full.
    pub left_out: Option<LeftOut>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ContextChange {
    Added,
    Modified,
    Deleted,
    Renamed,
    Copied,
    TypeChanged,
}

/// Why a file's diff was not sent, or not in full.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum LeftOut {
    /// Matches the never-send list; `pattern` is the rule that matched.
    NeverSend {
        pattern: String,
        built_in: bool,
    },
    Binary,
    /// A lockfile (`Cargo.lock`, `package-lock.json`, ...).
    Lockfile,
    /// Generated or minified content.
    Generated,
    /// Only the first part fitted in the budget.
    Truncated {
        sent_lines: u32,
    },
    /// Nothing of it fitted in the budget; only its name and line counts were sent.
    OverBudget,
}

/// The commit message style a repository follows.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Convention {
    /// No recognizable convention.
    #[default]
    Free,
    /// Conventional Commits; the types and scopes seen recently.
    Conventional {
        types: Vec<String>,
        scopes: Vec<String>,
    },
    /// Subjects that start with an emoji.
    Gitmoji,
}

/// A piece of instructions found in the repository.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepoInstruction {
    /// Where it came from: a path relative to the root, or `commit.template`.
    pub source: String,
    pub text: String,
}

/// A value replaced before sending.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MaskedSecret {
    /// Where the value was.
    pub source: MaskedSource,
    /// The file it was in, or the [`RepoInstruction::source`] it was read from; empty for
    /// a commit message.
    pub path: String,
    /// 1-based line in the new version of the file, or in the old version when `removed`;
    /// for an instruction or a message, the line in its text.
    pub line: u32,
    pub kind: SecretKind,
    /// The line was removed by the commit.
    pub removed: bool,
}

/// What a masked value was part of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MaskedSource {
    Diff,
    Instruction,
    /// The message of the commit being amended.
    AmendedMessage,
    /// One of [`CommitContext::recent_messages`], by its index there.
    RecentMessage {
        index: u32,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SecretKind {
    /// A private key block (`-----BEGIN ... PRIVATE KEY-----`).
    PrivateKey,
    /// A token with a known shape (cloud provider keys, GitHub tokens, JWTs, ...).
    Token,
    /// A value assigned to a name like `password`, `secret`, `api_key`, or the password of
    /// a URL (`scheme://user:password@host`).
    Assignment,
    /// A long random-looking string.
    HighEntropy,
}

/// A service or program that writes text for Tenon.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum AiProvider {
    /// The Claude API with the user's own key.
    Anthropic,
    /// A server with an OpenAI-compatible chat completions endpoint: OpenAI, OpenRouter, or a
    /// local server such as Ollama, LM Studio or llama.cpp.
    OpenAiCompatible,
    /// The user's own `claude` program (Claude Code), signed in by the user.
    ClaudeCode,
    /// The user's own `codex` program (Codex CLI), signed in by the user.
    Codex,
    /// The user's own `gemini` program (Gemini CLI), signed in by the user.
    GeminiCli,
}

/// Why a request to a language model failed. The UI explains each and says what to do;
/// `message` fields carry the service's or program's own words, not localized by us.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum AiFailure {
    /// No API key is stored for the provider and none is in its environment variable.
    NoKey,
    /// The system keychain (Credential Manager, Keychain, Secret Service) cannot be used.
    KeychainUnavailable,
    /// The service refused the key (HTTP 401).
    AuthRejected,
    /// The service refused this request for the key's account or organization (HTTP 403).
    Forbidden { message: String },
    /// Too many requests; try again after `retry_after_secs` when the service said.
    RateLimited { retry_after_secs: Option<u32> },
    /// The account is out of credit or reached its spending limit.
    QuotaExceeded,
    /// The service or server does not have this model (or the account cannot use it).
    ModelNotFound { model: String },
    /// The request was too large for the model's context window.
    ContextTooLarge,
    /// The service is overloaded or temporarily unavailable.
    Overloaded,
    /// The service failed with a server error.
    ServerError { status: u16 },
    /// The service rejected the request; `message` is its own explanation.
    RequestRejected { status: u16, message: String },
    /// The server could not be reached (DNS, connection refused, proxy). For local servers
    /// this usually means it is not running.
    Unreachable { host: String },
    /// The secure connection failed (certificate not trusted, TLS interception).
    Tls { host: String },
    /// The server stopped answering.
    TimedOut,
    /// The model declined to answer (a safety classifier stopped it).
    Refused,
    /// The answer could not be read (not the expected format).
    InvalidResponse,
    /// The model answered with no text.
    EmptyResponse,
    /// The program was not found.
    CliMissing { program: String },
    /// The program runs but is not signed in; the user signs in in a terminal.
    CliNotSignedIn { program: String },
    /// The program failed. `code` is its exit code when it exited; `message` its own error
    /// output (last lines).
    CliFailed {
        program: String,
        code: Option<i32>,
        message: String,
    },
}
