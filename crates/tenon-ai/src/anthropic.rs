//! The Claude API (Messages, streamed), with the user's own key.
//!
//! Checked against the API on 2026-12-15: version `2026-10-21`; no `temperature`/`top_p`
//! (400 on this version) and no assistant prefill; thinking is controlled with
//! `output_config.effort` only (adaptive thinking is on by default on the current models);
//! structured output through `output_config.format`; prompt caching through
//! `cache_control` breakpoints (at most four, prefix order tools, system, messages);
//! refusals arrive as HTTP 200 with `stop_reason: "refusal"`.

use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tenon_model::{AiFailure, AiProvider, Error, Result};

use crate::http::{self, Exchange, HttpRequest, Message, Secret};
use crate::keys::ApiKey;
use crate::provider::{
    AssistantTurn, Cancel, Completion, Provider, Request, StopReason, StreamEvent, Turn, Usage,
    ai_error,
};
use crate::sse::SseParser;

/// The model used until the user picks another.
pub const ANTHROPIC_DEFAULT_MODEL: &str = "claude-haiku-5-5";
/// Where the Claude API lives.
pub const ANTHROPIC_API_URL: &str = "https://api.anthropic.com";
/// The `anthropic-version` header.
const API_VERSION: &str = "2026-10-21";
/// The server-side refusal fallback (`fallbacks: "default"`).
const FALLBACK_BETA: &str = "server-side-fallback-2026-07-01";
/// Most cache breakpoints one request may carry.
const MAX_BREAKPOINTS: usize = 4;
const PROVIDER: AiProvider = AiProvider::Anthropic;

/// The Claude API with the user's key.
#[derive(Debug, Clone)]
pub struct AnthropicProvider {
    key: ApiKey,
    model: String,
    base_url: String,
    max_retries: u32,
}

impl AnthropicProvider {
    pub fn new(key: ApiKey, model: impl Into<String>) -> Self {
        Self {
            key,
            model: model.into(),
            base_url: ANTHROPIC_API_URL.to_owned(),
            max_retries: 2,
        }
    }

    /// Another endpoint than [`ANTHROPIC_API_URL`] (a gateway, or a test server).
    pub fn with_base_url(mut self, base_url: impl Into<String>) -> Self {
        self.base_url = base_url.into();
        self
    }

    /// How often an overloaded or rate-limited request is sent again before any text
    /// arrived (default 2).
    pub fn with_max_retries(mut self, max_retries: u32) -> Self {
        self.max_retries = max_retries;
        self
    }

    /// The JSON body sent for `request`.
    pub fn request_body(&self, request: &Request) -> Value {
        let mut messages = Vec::new();
        for turn in &request.turns {
            match turn {
                Turn::User(blocks) => {
                    let content: Vec<Value> = blocks
                        .iter()
                        .map(|block| {
                            let mut value = json!({"type": "text", "text": block.text});
                            if block.cache {
                                value["cache_control"] = json!({"type": "ephemeral"});
                            }
                            value
                        })
                        .collect();
                    messages.push(json!({"role": "user", "content": content}));
                }
                Turn::Assistant(assistant) => {
                    let content = match &assistant.raw {
                        Some(raw) => raw.clone(),
                        None => json!([{"type": "text", "text": assistant.text}]),
                    };
                    messages.push(json!({"role": "assistant", "content": content}));
                }
            }
        }
        limit_breakpoints(&mut messages, MAX_BREAKPOINTS - 1);
        let mut body = json!({
            "model": self.model,
            "max_tokens": request.max_output_tokens,
            "stream": true,
            "system": [{
                "type": "text",
                "text": request.system,
                "cache_control": {"type": "ephemeral"},
            }],
            "messages": messages,
        });
        let mut output_config = serde_json::Map::new();
        if let Some(effort) = request.effort.filter(|_| supports_effort(&self.model)) {
            output_config.insert("effort".into(), json!(effort.as_str()));
        }
        if let Some(schema) = &request.schema {
            output_config.insert(
                "format".into(),
                json!({"type": "json_schema", "schema": schema}),
            );
        }
        if !output_config.is_empty() {
            body["output_config"] = Value::Object(output_config);
        }
        if supports_server_fallback(&self.model) {
            body["fallbacks"] = json!("default");
        }
        body
    }

    fn http_request(&self, body: &Value) -> HttpRequest {
        let mut headers = vec![("anthropic-version", API_VERSION.to_owned())];
        if supports_server_fallback(&self.model) {
            headers.push(("anthropic-beta", FALLBACK_BETA.to_owned()));
        }
        HttpRequest {
            url: http::join(&self.base_url, "v1/messages"),
            headers,
            secret_headers: vec![("x-api-key", Secret(self.key.expose().to_owned()))],
            body: Some(body.to_string()),
        }
    }
}

/// Whether `output_config.effort` is accepted (it is an error on the older small models).
fn supports_effort(model: &str) -> bool {
    !(model.starts_with("claude-3") || model.starts_with("claude-haiku-4-5"))
}

/// Whether the model has a server-side refusal fallback (Haiku has none).
fn supports_server_fallback(model: &str) -> bool {
    [
        "claude-opus-5-5",
        "claude-opus-5",
        "claude-sonnet-5-5",
        "claude-fable-5-1",
        "claude-fable-5-2",
    ]
    .contains(&model)
}

/// Keeps at most `max` cache breakpoints in `messages`, the last ones: the newest
/// breakpoint covers everything before it.
fn limit_breakpoints(messages: &mut [Value], max: usize) {
    let mut seen = 0;
    for message in messages.iter_mut().rev() {
        let Some(content) = message.get_mut("content").and_then(Value::as_array_mut) else {
            continue;
        };
        for block in content.iter_mut().rev() {
            if let Some(object) = block.as_object_mut()
                && object.contains_key("cache_control")
            {
                if seen >= max {
                    object.remove("cache_control");
                } else {
                    seen += 1;
                }
            }
        }
    }
}

impl Provider for AnthropicProvider {
    fn kind(&self) -> AiProvider {
        PROVIDER
    }

    fn model(&self) -> Option<&str> {
        Some(&self.model)
    }

    fn complete(
        &self,
        request: &Request,
        cancel: &Cancel,
        on_event: &mut dyn FnMut(StreamEvent<'_>),
    ) -> Result<Completion> {
        let body = self.request_body(request);
        let started = Instant::now();
        let mut attempt = 0;
        loop {
            match self.attempt(&body, request, cancel, started, on_event) {
                Err(Attempt::Retry(error, delay)) if attempt < self.max_retries => {
                    attempt += 1;
                    tracing::debug!("Claude API: retrying after {}", error.detail);
                    on_event(StreamEvent::Retrying { attempt });
                    http::sleep_unless_cancelled(delay.unwrap_or(backoff(attempt)), cancel)?;
                }
                Err(Attempt::Retry(error, _) | Attempt::Fail(error)) => return Err(error),
                Ok(completion) => return Ok(completion),
            }
        }
    }
}

fn backoff(attempt: u32) -> Duration {
    Duration::from_millis(800 * 2u64.pow(attempt.saturating_sub(1).min(4)))
}

/// Why one attempt ended without an answer.
enum Attempt {
    /// Worth sending again (after the delay the server asked for, if any).
    Retry(Error, Option<Duration>),
    Fail(Error),
}

impl From<Error> for Attempt {
    fn from(error: Error) -> Self {
        Attempt::Fail(error)
    }
}

#[derive(Default)]
struct Stream {
    text: String,
    blocks: Vec<Value>,
    usage: Usage,
    model: Option<String>,
    stop: Option<String>,
    first_text: Option<Duration>,
}

impl AnthropicProvider {
    fn attempt(
        &self,
        body: &Value,
        request: &Request,
        cancel: &Cancel,
        started: Instant,
        on_event: &mut dyn FnMut(StreamEvent<'_>),
    ) -> std::result::Result<Completion, Attempt> {
        let mut exchange = Exchange::start(PROVIDER, self.http_request(body), cancel);
        let mut parser = SseParser::default();
        let mut stream = Stream::default();
        loop {
            let event = match exchange.next()? {
                Message::Status {
                    status,
                    retry_after_secs,
                    body,
                } => return Err(self.status_error(status, retry_after_secs, &body)),
                Message::Failed(error) => {
                    let retry = stream.text.is_empty()
                        && matches!(
                            error.kind,
                            tenon_model::ErrorKind::Ai {
                                failure: AiFailure::TimedOut,
                                ..
                            }
                        );
                    return Err(if retry {
                        Attempt::Retry(error, None)
                    } else {
                        Attempt::Fail(error)
                    });
                }
                Message::Line(line) => parser.line(&line),
                Message::End => match parser.finish() {
                    Some(event) => Some(event),
                    None => break,
                },
            };
            let Some(event) = event else { continue };
            let Ok(data) = serde_json::from_str::<Value>(&event.data) else {
                return Err(Attempt::Fail(ai_error(
                    PROVIDER,
                    AiFailure::InvalidResponse,
                    format!("not JSON: {}", event.data),
                )));
            };
            if self.on_data(&data, &mut stream, started, on_event)? {
                break;
            }
        }
        let elapsed = started.elapsed();
        let stop = match stream.stop.as_deref() {
            Some("end_turn" | "stop_sequence") | None => StopReason::EndTurn,
            Some("max_tokens") => StopReason::MaxTokens,
            Some("refusal") => {
                return Err(Attempt::Fail(ai_error(
                    PROVIDER,
                    AiFailure::Refused,
                    "stop_reason: refusal",
                )));
            }
            Some(other) => StopReason::Other(other.to_owned()),
        };
        if stream.text.trim().is_empty() {
            return Err(Attempt::Fail(ai_error(
                PROVIDER,
                AiFailure::EmptyResponse,
                format!("stop_reason: {:?}", stream.stop),
            )));
        }
        let structured = request
            .schema
            .as_ref()
            .and_then(|_| serde_json::from_str(&stream.text).ok());
        Ok(Completion {
            assistant: AssistantTurn {
                text: stream.text.clone(),
                raw: Some(Value::Array(stream.blocks)),
            },
            text: stream.text,
            structured,
            usage: stream.usage,
            model: stream.model,
            stop,
            elapsed,
            first_text_after: stream.first_text,
        })
    }

    /// Handles one event; `Ok(true)` when the message is complete.
    fn on_data(
        &self,
        data: &Value,
        stream: &mut Stream,
        started: Instant,
        on_event: &mut dyn FnMut(StreamEvent<'_>),
    ) -> std::result::Result<bool, Attempt> {
        match data["type"].as_str().unwrap_or_default() {
            "message_start" => {
                let message = &data["message"];
                stream.model = message["model"].as_str().map(str::to_owned);
                read_usage(&message["usage"], &mut stream.usage);
            }
            "content_block_start" => {
                let index = data["index"].as_u64().unwrap_or(0) as usize;
                if stream.blocks.len() <= index {
                    stream.blocks.resize(index + 1, Value::Null);
                }
                stream.blocks[index] = data["content_block"].clone();
            }
            "content_block_delta" => {
                let index = data["index"].as_u64().unwrap_or(0) as usize;
                let delta = &data["delta"];
                let block = stream.blocks.get_mut(index);
                match delta["type"].as_str().unwrap_or_default() {
                    "text_delta" => {
                        let text = delta["text"].as_str().unwrap_or_default();
                        if let Some(block) = block {
                            append(block, "text", text);
                        }
                        if !text.is_empty() {
                            stream.first_text.get_or_insert_with(|| started.elapsed());
                            stream.text.push_str(text);
                            on_event(StreamEvent::Text(text));
                        }
                    }
                    "thinking_delta" => {
                        if let Some(block) = block {
                            append(block, "thinking", delta["thinking"].as_str().unwrap_or(""));
                        }
                    }
                    "signature_delta" => {
                        if let Some(block) = block {
                            append(
                                block,
                                "signature",
                                delta["signature"].as_str().unwrap_or(""),
                            );
                        }
                    }
                    _ => {}
                }
            }
            "message_delta" => {
                if let Some(stop) = data["delta"]["stop_reason"].as_str() {
                    stream.stop = Some(stop.to_owned());
                }
                read_usage(&data["usage"], &mut stream.usage);
            }
            "message_stop" => return Ok(true),
            "error" => {
                // An error event has no status of its own; its type says what happened.
                // Only an overload before any text is worth another try.
                return Err(match self.body_error(0, None, data) {
                    Attempt::Retry(error, delay) if stream.text.is_empty() => {
                        Attempt::Retry(error, delay)
                    }
                    Attempt::Retry(error, _) | Attempt::Fail(error) => Attempt::Fail(error),
                });
            }
            _ => {}
        }
        Ok(false)
    }

    fn status_error(&self, status: u16, retry_after_secs: Option<u32>, body: &str) -> Attempt {
        let data = serde_json::from_str::<Value>(body).unwrap_or(Value::Null);
        let mut attempt = self.body_error(status, retry_after_secs, &data);
        if let Attempt::Retry(error, _) | Attempt::Fail(error) = &mut attempt
            && data.is_null()
        {
            error.detail = format!("HTTP {status}: {body}");
        }
        attempt
    }

    /// The error for an error answer (`{"type": "error", "error": {...}}`).
    fn body_error(&self, status: u16, retry_after_secs: Option<u32>, data: &Value) -> Attempt {
        let error = &data["error"];
        let kind = error["type"].as_str().unwrap_or_default();
        let message = error["message"].as_str().unwrap_or_default().to_owned();
        let code = error["details"]["error_code"].as_str().unwrap_or_default();
        let detail = format!("HTTP {status} {kind} {code}: {message}");
        let fail = |failure| Attempt::Fail(ai_error(PROVIDER, failure, detail.clone()));
        let retry = |failure| {
            Attempt::Retry(
                ai_error(PROVIDER, failure, detail.clone()),
                retry_after_secs.map(|secs| Duration::from_secs(u64::from(secs.min(20)))),
            )
        };
        match (status, kind) {
            (_, "authentication_error") | (401, _) => fail(AiFailure::AuthRejected),
            (_, "permission_error") | (403, _) => fail(AiFailure::Forbidden { message }),
            (_, "billing_error") | (402, _) => fail(AiFailure::QuotaExceeded),
            (_, "not_found_error") | (404, _) => fail(AiFailure::ModelNotFound {
                model: self.model.clone(),
            }),
            (_, "request_too_large") | (413, _) => fail(AiFailure::ContextTooLarge),
            (_, "rate_limit_error") | (429, _) => {
                if code == "enforced_spend_limit_reached" {
                    fail(AiFailure::QuotaExceeded)
                } else {
                    retry(AiFailure::RateLimited { retry_after_secs })
                }
            }
            (_, "overloaded_error") | (529 | 503, _) => retry(AiFailure::Overloaded),
            (_, "api_error" | "timeout_error") | (500..=599, _) => {
                retry(AiFailure::ServerError { status })
            }
            _ if message.to_ascii_lowercase().contains("prompt is too long") => {
                fail(AiFailure::ContextTooLarge)
            }
            _ => fail(AiFailure::RequestRejected { status, message }),
        }
    }
}

fn append(block: &mut Value, field: &str, text: &str) {
    if let Some(object) = block.as_object_mut() {
        let current = object
            .get(field)
            .and_then(Value::as_str)
            .unwrap_or_default();
        let joined = format!("{current}{text}");
        object.insert(field.to_owned(), Value::String(joined));
    }
}

fn read_usage(usage: &Value, into: &mut Usage) {
    let read = |name: &str| usage.get(name).and_then(Value::as_u64);
    if let Some(n) = read("input_tokens") {
        into.input_tokens = n;
    }
    if let Some(n) = read("output_tokens") {
        into.output_tokens = n;
    }
    if let Some(n) = read("cache_read_input_tokens") {
        into.cache_read_tokens = n;
    }
    if let Some(n) = read("cache_creation_input_tokens") {
        into.cache_write_tokens = n;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::provider::{Effort, UserBlock};

    fn provider(model: &str) -> AnthropicProvider {
        AnthropicProvider::new(ApiKey::new("sk-test"), model)
    }

    #[test]
    fn body_has_cached_system_effort_and_no_sampling() {
        let request = Request {
            system: "sys".into(),
            turns: vec![Turn::User(vec![
                UserBlock::cached("style"),
                UserBlock::cached("diff"),
                UserBlock::new("note"),
            ])],
            max_output_tokens: 2048,
            effort: Some(Effort::Low),
            schema: None,
        };
        let body = provider("claude-haiku-5-5").request_body(&request);
        assert_eq!(body["system"][0]["cache_control"]["type"], "ephemeral");
        assert_eq!(body["output_config"]["effort"], "low");
        assert_eq!(body["stream"], true);
        assert!(body.get("temperature").is_none());
        assert!(body.get("thinking").is_none());
        assert!(body.get("fallbacks").is_none());
        let content = &body["messages"][0]["content"];
        assert!(content[0].get("cache_control").is_some());
        assert!(content[1].get("cache_control").is_some());
        assert!(content[2].get("cache_control").is_none());

        let body = provider("claude-opus-5-5").request_body(&request);
        assert_eq!(body["fallbacks"], "default");
        let body = provider("claude-haiku-4-5").request_body(&request);
        assert!(body.get("output_config").is_none());
    }

    #[test]
    fn at_most_four_breakpoints_keeping_the_newest() {
        let user = |a: &str, b: &str| Turn::User(vec![UserBlock::cached(a), UserBlock::cached(b)]);
        let assistant = Turn::Assistant(AssistantTurn {
            text: "x".into(),
            raw: None,
        });
        let request = Request {
            system: "sys".into(),
            turns: vec![
                user("a", "b"),
                assistant.clone(),
                user("c", "d"),
                assistant,
                user("e", "f"),
            ],
            max_output_tokens: 100,
            effort: None,
            schema: None,
        };
        let body = provider("claude-haiku-5-5").request_body(&request);
        let marked: Vec<&str> = body["messages"]
            .as_array()
            .into_iter()
            .flatten()
            .flat_map(|m| m["content"].as_array().into_iter().flatten())
            .filter(|b| b.get("cache_control").is_some())
            .filter_map(|b| b["text"].as_str())
            .collect();
        assert_eq!(marked, ["d", "e", "f"]);
    }
}
