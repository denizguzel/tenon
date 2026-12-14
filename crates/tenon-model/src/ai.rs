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
    /// Every file in the commit, whether its diff was sent or not.
    pub files: Vec<ContextFile>,
    /// The diff text that is sent: budgeted, with left-out files removed and secrets masked.
    pub diff: String,
    /// The repository's recent commit subjects and bodies, newest first.
    pub recent_messages: Vec<String>,
    /// The message convention the recent messages follow.
    pub convention: Convention,
    /// Instructions read from the repository (empty when reading them is off).
    pub instructions: Vec<RepoInstruction>,
    /// The message of the commit being amended.
    pub amended_message: Option<String>,
    /// Values that looked like secrets and were replaced before sending.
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
    pub path: String,
    /// 1-based line in the new version of the file.
    pub line: u32,
    pub kind: SecretKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SecretKind {
    /// A private key block (`-----BEGIN ... PRIVATE KEY-----`).
    PrivateKey,
    /// A token with a known shape (cloud provider keys, GitHub tokens, JWTs, ...).
    Token,
    /// A value assigned to a name like `password`, `secret`, `api_key`.
    Assignment,
    /// A long random-looking string.
    HighEntropy,
}
