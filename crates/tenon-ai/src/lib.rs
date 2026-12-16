//! Language models for Tenon's AI features: providers, the commit message prompt, output
//! cleaning, cost and key storage.
//!
//! The backend gathers a [`CommitContext`](tenon_model::CommitContext) next to the files;
//! the UI turns it into a [`Request`] with [`commit_request`], sends it through a
//! [`Provider`] on a background thread (text streams to a callback, [`Cancel`] stops it)
//! and reads the answer with [`parse_commit`]. Only the UI depends on this crate: the WSL
//! agent stays free of HTTP, TLS and secrets.
//!
//! Providers:
//! - [`AnthropicProvider`]: the Claude API with the user's key.
//! - [`OpenAiProvider`]: OpenAI-compatible servers, local ones included ([`list_models`]).
//! - [`CliProvider`]: Claude Code, Codex and Gemini CLI as installed and signed in by the
//!   user ([`detect`]).
//!
//! Failures are [`ErrorKind::Ai`](tenon_model::ErrorKind::Ai) with an
//! [`AiFailure`](tenon_model::AiFailure); a cancelled request is
//! [`ErrorKind::Cancelled`](tenon_model::ErrorKind::Cancelled).

mod anthropic;
mod cli;
mod commit;
mod cost;
mod http;
mod keys;
mod openai;
mod output;
mod provider;
mod sse;
mod trailer;

pub use anthropic::{ANTHROPIC_API_URL, ANTHROPIC_DEFAULT_MODEL, AnthropicProvider};
pub use cli::{
    CliInfo, CliKind, CliProvider, codex_model_or_default, codex_models, detect, detect_all,
    locate, locate_in, program_version,
};
pub use commit::{
    BodyChoice, COMMIT_SYSTEM_PROMPT, CommitAsk, CommitPrompt, CommitStyle, ConventionChoice,
    FollowUp, RequestSection, candidates_schema, commit_request, estimate_tokens,
    follow_up_request, request_sections,
};
pub use cost::{
    LimitStatus, LongPromptPrice, ModelPrice, MonthUsage, PRICES, PRICES_CHECKED, UsageLedger,
    YearMonth, estimate_cost, price,
};
pub use keys::{
    ApiKey, KEYCHAIN_SERVICE, KeyAccount, KeySource, MemoryStore, SecretStore, SystemKeychain,
    delete_key, load_key, load_key_with_env, require_key, save_key,
};
pub use openai::{OpenAiPreset, OpenAiProvider, key_account_for, list_models};
pub use output::{
    BODY_WIDTH, CommitMessage, ThinkFilter, parse_candidates, parse_commit, parse_json_answer,
    wrap_body,
};
pub use provider::{
    AssistantTurn, BlockPart, Cancel, Completion, Effort, ModelInfo, Provider, Request,
    SectionKind, StopReason, StreamEvent, Turn, Usage, UserBlock,
};
pub use trailer::{ASSISTED_BY, add_assisted_by, assisted_by_value};
