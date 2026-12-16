//! What every provider takes and returns.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tenon_model::{AiFailure, AiProvider, Error, ErrorKind, Result};

/// A language model behind one of the supported interfaces. Calls block; run them on a
/// background thread.
pub trait Provider: Send + Sync + std::fmt::Debug {
    /// Which kind of provider this is (for errors, consent and cost).
    fn kind(&self) -> AiProvider;

    /// The model asked for, as configured (`None`: the program's own default).
    fn model(&self) -> Option<&str>;

    /// Sends `request` and streams the answer: `on_event` gets every piece of text as it
    /// arrives. Returns once the answer is complete, with [`ErrorKind::Cancelled`] soon after
    /// `cancel` is triggered from another thread, or with an [`ErrorKind::Ai`] error.
    fn complete(
        &self,
        request: &Request,
        cancel: &Cancel,
        on_event: &mut dyn FnMut(StreamEvent<'_>),
    ) -> Result<Completion>;
}

/// Something that happened while an answer streams in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StreamEvent<'a> {
    /// The next piece of the answer's text.
    Text(&'a str),
    /// The request failed in a way worth retrying and is sent again (`attempt` from 1).
    Retrying { attempt: u32 },
}

/// Stops a running request from another thread. Clones share the same flag.
#[derive(Debug, Clone, Default)]
pub struct Cancel(Arc<AtomicBool>);

impl Cancel {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cancel(&self) {
        self.0.store(true, Ordering::SeqCst);
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

/// One request: a system prompt and the conversation so far, ending with a user turn.
#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    /// Instructions that stay the same for every request of a feature (cached first).
    pub system: String,
    pub turns: Vec<Turn>,
    /// Upper limit for the answer, thinking included where the model thinks.
    pub max_output_tokens: u32,
    /// How hard the model thinks, where the provider supports it; `None` leaves the
    /// model's default.
    pub effort: Option<Effort>,
    /// Ask for JSON that follows this schema, where the provider supports it. The answer's
    /// text is the JSON; [`Completion::structured`] holds it parsed.
    pub schema: Option<serde_json::Value>,
}

/// A turn of the conversation.
#[derive(Debug, Clone, PartialEq)]
pub enum Turn {
    User(Vec<UserBlock>),
    /// An earlier answer, replayed for a follow-up request.
    Assistant(AssistantTurn),
}

/// A piece of a user turn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserBlock {
    pub text: String,
    /// Put a cache breakpoint after this block, where the provider supports it: everything
    /// up to here is reused by the next request that starts the same way.
    pub cache: bool,
    /// What the block's text is made of, in order, for showing a request section by
    /// section ([`crate::request_sections`]). The lengths add up to `text.len()`; empty for
    /// a block that is not split. It never changes the text that is sent.
    pub parts: Vec<BlockPart>,
}

/// A stretch of a [`UserBlock`]'s text and what it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlockPart {
    pub kind: SectionKind,
    /// Length in bytes.
    pub len: usize,
}

/// What a section of a request is, in the order a commit message request has them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SectionKind {
    /// The system prompt.
    System,
    /// The repository's convention (`<repository_style>`'s opening).
    Style,
    /// The recent commit messages.
    RecentMessages,
    /// The repository's own instruction files.
    RepoInstructions,
    /// The instructions typed in Tenon's settings, and the message style choices.
    UserInstructions,
    /// The branch, the files and the staged diff.
    Change,
    /// What the model is asked to do, with the developer's note and the amended message.
    Task,
    /// A follow-up's ask ("Shorter").
    FollowUp,
    /// An earlier answer, replayed for a follow-up.
    Answer,
    /// Text without a known role.
    Other,
}

impl UserBlock {
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            cache: false,
            parts: Vec::new(),
        }
    }

    pub fn cached(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            cache: true,
            parts: Vec::new(),
        }
    }

    /// A block made of `parts`, whose texts are joined unchanged.
    pub fn from_parts(cache: bool, parts: Vec<(SectionKind, String)>) -> Self {
        let mut text = String::new();
        let mut spans = Vec::with_capacity(parts.len());
        for (kind, part) in parts {
            spans.push(BlockPart {
                kind,
                len: part.len(),
            });
            text.push_str(&part);
        }
        Self {
            text,
            cache,
            parts: spans,
        }
    }

    /// Says the whole block is one section of `kind`.
    pub fn section(mut self, kind: SectionKind) -> Self {
        self.parts = vec![BlockPart {
            kind,
            len: self.text.len(),
        }];
        self
    }
}

/// An answer as it goes back into a follow-up request.
#[derive(Debug, Clone, PartialEq)]
pub struct AssistantTurn {
    /// The answer's text.
    pub text: String,
    /// The provider's own content blocks, replayed unchanged where the provider needs them
    /// (the Claude API's thinking blocks). `None` replays `text`.
    pub raw: Option<serde_json::Value>,
}

/// How much a model thinks before it answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Effort {
    Low,
    Medium,
    High,
}

impl Effort {
    pub fn as_str(self) -> &'static str {
        match self {
            Effort::Low => "low",
            Effort::Medium => "medium",
            Effort::High => "high",
        }
    }
}

/// A finished answer.
#[derive(Debug, Clone, PartialEq)]
pub struct Completion {
    /// The whole text as received (not cleaned; see [`crate::parse_commit`]).
    pub text: String,
    /// The JSON answer when the request had a schema and the text parsed.
    pub structured: Option<serde_json::Value>,
    pub usage: Usage,
    /// The model that answered, as the provider named it (a fallback can change it);
    /// `None` when the provider did not say.
    pub model: Option<String>,
    pub stop: StopReason,
    /// From sending the request to the end of the answer.
    pub elapsed: Duration,
    /// From sending the request to the first text.
    pub first_text_after: Option<Duration>,
    /// The answer as a turn for a follow-up request.
    pub assistant: AssistantTurn,
}

/// Tokens of one request. `input_tokens` counts only input that was not read from or
/// written to the cache, so the four numbers add up to everything processed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Usage {
    #[serde(default)]
    pub input_tokens: u64,
    #[serde(default)]
    pub output_tokens: u64,
    #[serde(default)]
    pub cache_read_tokens: u64,
    #[serde(default)]
    pub cache_write_tokens: u64,
}

impl Usage {
    /// Every input token, cached or not.
    pub fn total_input(&self) -> u64 {
        self.input_tokens + self.cache_read_tokens + self.cache_write_tokens
    }

    pub fn add(&mut self, other: &Usage) {
        self.input_tokens += other.input_tokens;
        self.output_tokens += other.output_tokens;
        self.cache_read_tokens += other.cache_read_tokens;
        self.cache_write_tokens += other.cache_write_tokens;
    }
}

/// Why the answer ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum StopReason {
    /// The model finished.
    EndTurn,
    /// The answer reached `max_output_tokens` and is cut off.
    MaxTokens,
    /// Anything else the provider reported (its own word).
    Other(String),
}

/// A model a server or program offers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelInfo {
    /// What to pass as the model.
    pub id: String,
    /// A friendlier name, when the server gives one.
    pub display_name: Option<String>,
    /// Size details from the server (Ollama's parameter size and quantization), if any.
    pub details: Option<String>,
}

/// An [`ErrorKind::Ai`] error.
pub(crate) fn ai_error(
    provider: AiProvider,
    failure: AiFailure,
    detail: impl Into<String>,
) -> Error {
    Error::new(ErrorKind::Ai { provider, failure }, detail)
}

pub(crate) fn cancelled() -> Error {
    Error::new(ErrorKind::Cancelled, "cancelled by the user")
}
