//! OpenAI-compatible chat completions (streamed): OpenAI, OpenRouter, and local servers
//! such as Ollama, LM Studio and llama.cpp's `llama-server`.
//!
//! The base URL is the one the server documents, ending in `/v1`; requests go to
//! `{base}/chat/completions` and `{base}/models`. There is no default model: the user picks
//! one from [`list_models`].

use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tenon_model::{AiFailure, AiProvider, Error, ErrorKind, Result};

use crate::http::{self, Exchange, HttpRequest, Message, Secret};
use crate::keys::{ApiKey, KeyAccount};
use crate::output::ThinkFilter;
use crate::provider::{
    AssistantTurn, Cancel, Completion, ModelInfo, Provider, Request, StopReason, StreamEvent, Turn,
    Usage, ai_error,
};
use crate::sse::SseParser;

const PROVIDER: AiProvider = AiProvider::OpenAiCompatible;

/// Well-known servers, to fill in the base URL.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum OpenAiPreset {
    OpenAi,
    OpenRouter,
    Ollama,
    LmStudio,
    LlamaCpp,
}

impl OpenAiPreset {
    pub const ALL: [OpenAiPreset; 5] = [
        OpenAiPreset::OpenAi,
        OpenAiPreset::OpenRouter,
        OpenAiPreset::Ollama,
        OpenAiPreset::LmStudio,
        OpenAiPreset::LlamaCpp,
    ];

    pub fn base_url(self) -> &'static str {
        match self {
            OpenAiPreset::OpenAi => "https://api.openai.com/v1",
            OpenAiPreset::OpenRouter => "https://openrouter.ai/api/v1",
            OpenAiPreset::Ollama => "http://localhost:11434/v1",
            OpenAiPreset::LmStudio => "http://localhost:1234/v1",
            OpenAiPreset::LlamaCpp => "http://localhost:8080/v1",
        }
    }

    /// Whether the server needs an API key (local servers do not).
    pub fn needs_key(self) -> bool {
        matches!(self, OpenAiPreset::OpenAi | OpenAiPreset::OpenRouter)
    }

    /// Whether the diff stays on this machine.
    pub fn is_local(self) -> bool {
        !self.needs_key()
    }
}

/// The keychain account for an endpoint's key: OpenAI's own, or one per host.
pub fn key_account_for(base_url: &str) -> KeyAccount {
    let host = http::host_of(base_url);
    if host == "api.openai.com" {
        KeyAccount::OpenAi
    } else {
        KeyAccount::Custom { host }
    }
}

/// An OpenAI-compatible server.
#[derive(Debug, Clone)]
pub struct OpenAiProvider {
    base_url: String,
    key: Option<ApiKey>,
    model: String,
    max_retries: u32,
}

impl OpenAiProvider {
    /// `base_url` ends in `/v1` (see [`OpenAiPreset::base_url`]); `key` is sent as a bearer
    /// token when there is one.
    pub fn new(base_url: impl Into<String>, key: Option<ApiKey>, model: impl Into<String>) -> Self {
        Self {
            base_url: base_url.into(),
            key: key.filter(|key| !key.is_empty()),
            model: model.into(),
            max_retries: 2,
        }
    }

    /// How often a rate-limited or failing request is sent again before any text arrived
    /// (default 2).
    pub fn with_max_retries(mut self, max_retries: u32) -> Self {
        self.max_retries = max_retries;
        self
    }

    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    /// The JSON body sent for `request`.
    pub fn request_body(&self, request: &Request) -> Value {
        let mut messages = vec![json!({"role": "system", "content": request.system})];
        for turn in &request.turns {
            match turn {
                Turn::User(blocks) => {
                    let text = blocks
                        .iter()
                        .map(|block| block.text.as_str())
                        .collect::<Vec<_>>()
                        .join("\n\n");
                    messages.push(json!({"role": "user", "content": text}));
                }
                Turn::Assistant(assistant) => {
                    messages.push(json!({"role": "assistant", "content": assistant.text}));
                }
            }
        }
        let mut body = json!({
            "model": self.model,
            "messages": messages,
            "stream": true,
            "stream_options": {"include_usage": true},
        });
        // OpenAI's own API wants the newer name (its reasoning models reject the older one);
        // local servers know the older one.
        let limit_field = if http::host_of(&self.base_url) == "api.openai.com" {
            "max_completion_tokens"
        } else {
            "max_tokens"
        };
        body[limit_field] = json!(request.max_output_tokens);
        if let Some(schema) = &request.schema {
            body["response_format"] = json!({
                "type": "json_schema",
                "json_schema": {"name": "answer", "schema": schema, "strict": true},
            });
        }
        body
    }

    fn http_request(&self, url: String, body: Option<String>) -> HttpRequest {
        HttpRequest {
            url,
            headers: Vec::new(),
            secret_headers: self
                .key
                .iter()
                .map(|key| ("authorization", Secret(format!("Bearer {}", key.expose()))))
                .collect(),
            body,
        }
    }
}

impl Provider for OpenAiProvider {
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
        let body = self.request_body(request).to_string();
        let started = Instant::now();
        let mut attempt = 0;
        loop {
            match self.attempt(&body, request, cancel, started, on_event) {
                Err(Attempt::Retry(error, delay)) if attempt < self.max_retries => {
                    attempt += 1;
                    tracing::debug!("OpenAI-compatible: retrying after {}", error.detail);
                    on_event(StreamEvent::Retrying { attempt });
                    let delay = delay.unwrap_or(Duration::from_millis(800 * u64::from(attempt)));
                    http::sleep_unless_cancelled(delay, cancel)?;
                }
                Err(Attempt::Retry(error, _) | Attempt::Fail(error)) => return Err(error),
                Ok(completion) => return Ok(completion),
            }
        }
    }
}

enum Attempt {
    Retry(Error, Option<Duration>),
    Fail(Error),
}

impl From<Error> for Attempt {
    fn from(error: Error) -> Self {
        Attempt::Fail(error)
    }
}

impl OpenAiProvider {
    fn attempt(
        &self,
        body: &str,
        request: &Request,
        cancel: &Cancel,
        started: Instant,
        on_event: &mut dyn FnMut(StreamEvent<'_>),
    ) -> std::result::Result<Completion, Attempt> {
        let url = http::join(&self.base_url, "chat/completions");
        let mut exchange = Exchange::start(
            PROVIDER,
            self.http_request(url, Some(body.to_owned())),
            cancel,
        );
        let mut parser = SseParser::default();
        let mut filter = ThinkFilter::default();
        let mut text = String::new();
        let mut usage = Usage::default();
        let mut model = None;
        let mut finish: Option<String> = None;
        let mut first_text = None;
        let mut emit = |piece: &str, text: &mut String| {
            if !piece.is_empty() {
                first_text.get_or_insert_with(|| started.elapsed());
                text.push_str(piece);
                on_event(StreamEvent::Text(piece));
            }
        };
        loop {
            let event = match exchange.next()? {
                Message::Status {
                    status,
                    retry_after_secs,
                    body,
                } => return Err(self.status_error(status, retry_after_secs, &body)),
                Message::Failed(error) => return Err(Attempt::Fail(error)),
                Message::Line(line) => parser.line(&line),
                Message::End => match parser.finish() {
                    Some(event) => Some(event),
                    None => break,
                },
            };
            let Some(event) = event else { continue };
            if event.data.trim() == "[DONE]" {
                break;
            }
            let Ok(data) = serde_json::from_str::<Value>(&event.data) else {
                return Err(Attempt::Fail(ai_error(
                    PROVIDER,
                    AiFailure::InvalidResponse,
                    format!("not JSON: {}", event.data),
                )));
            };
            if !data["error"].is_null() {
                let error = self.body_error(0, None, &data);
                return Err(match error {
                    Attempt::Retry(error, delay) if text.is_empty() => Attempt::Retry(error, delay),
                    Attempt::Retry(error, _) | Attempt::Fail(error) => Attempt::Fail(error),
                });
            }
            if let Some(name) = data["model"].as_str() {
                model = Some(name.to_owned());
            }
            if let Some(choice) = data["choices"].get(0) {
                if let Some(piece) = choice["delta"]["content"].as_str() {
                    let shown = filter.push(piece);
                    emit(&shown, &mut text);
                }
                if let Some(reason) = choice["finish_reason"].as_str() {
                    finish = Some(reason.to_owned());
                }
            }
            if data["usage"].is_object() {
                let read = |name: &str| data["usage"][name].as_u64().unwrap_or(0);
                let cached = data["usage"]["prompt_tokens_details"]["cached_tokens"]
                    .as_u64()
                    .unwrap_or(0);
                usage = Usage {
                    input_tokens: read("prompt_tokens").saturating_sub(cached),
                    output_tokens: read("completion_tokens"),
                    cache_read_tokens: cached,
                    cache_write_tokens: 0,
                };
            }
        }
        let rest = filter.finish();
        emit(&rest, &mut text);
        let stop = match finish.as_deref() {
            Some("stop") | None => StopReason::EndTurn,
            Some("length") => StopReason::MaxTokens,
            Some("content_filter") => {
                return Err(Attempt::Fail(ai_error(
                    PROVIDER,
                    AiFailure::Refused,
                    "finish_reason: content_filter",
                )));
            }
            Some(other) => StopReason::Other(other.to_owned()),
        };
        if text.trim().is_empty() {
            return Err(Attempt::Fail(ai_error(
                PROVIDER,
                AiFailure::EmptyResponse,
                format!("finish_reason: {finish:?}"),
            )));
        }
        let structured = request
            .schema
            .as_ref()
            .and_then(|_| crate::output::parse_json_answer(&text));
        Ok(Completion {
            assistant: AssistantTurn {
                text: text.clone(),
                raw: None,
            },
            text,
            structured,
            usage,
            model,
            stop,
            elapsed: started.elapsed(),
            first_text_after: first_text,
        })
    }

    fn status_error(&self, status: u16, retry_after_secs: Option<u32>, body: &str) -> Attempt {
        let data = serde_json::from_str::<Value>(body)
            .unwrap_or_else(|_| json!({"error": {"message": body.trim()}}));
        self.body_error(status, retry_after_secs, &data)
    }

    fn body_error(&self, status: u16, retry_after_secs: Option<u32>, data: &Value) -> Attempt {
        let (message, code) = error_message(data);
        // An error inside the stream has no status; some servers put one in its code.
        let status = match status {
            0 => code.parse::<u16>().unwrap_or(0),
            status => status,
        };
        let detail = format!("HTTP {status} {code}: {message}");
        let lower = message.to_ascii_lowercase();
        let fail = |failure| Attempt::Fail(ai_error(PROVIDER, failure, detail.clone()));
        let retry = |failure| {
            Attempt::Retry(
                ai_error(PROVIDER, failure, detail.clone()),
                retry_after_secs.map(|secs| Duration::from_secs(u64::from(secs.min(20)))),
            )
        };
        if code == "insufficient_quota" {
            return fail(AiFailure::QuotaExceeded);
        }
        if code == "context_length_exceeded"
            || lower.contains("context length")
            || lower.contains("context window")
            || lower.contains("maximum context")
        {
            return fail(AiFailure::ContextTooLarge);
        }
        if code == "model_not_found" || (lower.contains("model") && lower.contains("not found")) {
            return fail(AiFailure::ModelNotFound {
                model: self.model.clone(),
            });
        }
        match status {
            401 => fail(AiFailure::AuthRejected),
            402 => fail(AiFailure::QuotaExceeded),
            403 => fail(AiFailure::Forbidden { message }),
            404 => fail(AiFailure::ModelNotFound {
                model: self.model.clone(),
            }),
            413 => fail(AiFailure::ContextTooLarge),
            429 => retry(AiFailure::RateLimited { retry_after_secs }),
            503 | 529 => retry(AiFailure::Overloaded),
            500..=599 => retry(AiFailure::ServerError { status }),
            _ => fail(AiFailure::RequestRejected { status, message }),
        }
    }
}

/// The message and code of an error answer, in the shapes servers use:
/// `{"error": {"message", "code"}}` or `{"error": "message"}`.
fn error_message(data: &Value) -> (String, String) {
    let error = &data["error"];
    if let Some(message) = error.as_str() {
        return (message.to_owned(), String::new());
    }
    let message = error["message"].as_str().unwrap_or_default().to_owned();
    let code = match &error["code"] {
        Value::String(code) => code.clone(),
        Value::Number(code) => code.to_string(),
        _ => error["type"].as_str().unwrap_or_default().to_owned(),
    };
    (message, code)
}

/// The models a server offers: `{base}/models`, plus Ollama's own `/api/tags` (which also
/// tells sizes) when that is an Ollama server or the first list is empty.
pub fn list_models(
    base_url: &str,
    key: Option<&ApiKey>,
    cancel: &Cancel,
) -> Result<Vec<ModelInfo>> {
    let provider = OpenAiProvider::new(base_url, key.cloned(), "");
    let listed = fetch_json(&provider, &http::join(base_url, "models"), cancel);
    let mut first_error = None;
    let mut models: Vec<ModelInfo> = match listed {
        Ok(data) => data["data"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|model| model["id"].as_str())
            .map(|id| ModelInfo {
                id: id.to_owned(),
                display_name: None,
                details: None,
            })
            .collect(),
        Err(error) if error.kind == ErrorKind::Cancelled => return Err(error),
        Err(error) => {
            first_error = Some(error);
            Vec::new()
        }
    };
    let root = base_url
        .trim_end_matches('/')
        .strip_suffix("/v1")
        .unwrap_or(base_url.trim_end_matches('/'));
    let ollama_port = http::host_of(base_url).ends_with(":11434");
    if models.is_empty() || ollama_port {
        match fetch_json(&provider, &http::join(root, "api/tags"), cancel) {
            Ok(data) => {
                for tag in data["models"].as_array().into_iter().flatten() {
                    let Some(name) = tag["name"].as_str().or(tag["model"].as_str()) else {
                        continue;
                    };
                    let details = [
                        tag["details"]["parameter_size"].as_str(),
                        tag["details"]["quantization_level"].as_str(),
                    ]
                    .into_iter()
                    .flatten()
                    .collect::<Vec<_>>()
                    .join(" ");
                    let details = (!details.is_empty()).then_some(details);
                    match models.iter_mut().find(|model| model.id == name) {
                        Some(model) => model.details = details,
                        None => models.push(ModelInfo {
                            id: name.to_owned(),
                            display_name: None,
                            details,
                        }),
                    }
                }
            }
            Err(error) if error.kind == ErrorKind::Cancelled => return Err(error),
            Err(_) => {}
        }
    }
    if models.is_empty()
        && let Some(error) = first_error
    {
        return Err(error);
    }
    models.sort_by(|a, b| a.id.cmp(&b.id));
    models.dedup_by(|a, b| a.id == b.id);
    Ok(models)
}

fn fetch_json(provider: &OpenAiProvider, url: &str, cancel: &Cancel) -> Result<Value> {
    let (status, body) = http::fetch(
        PROVIDER,
        provider.http_request(url.to_owned(), None),
        cancel,
    )?;
    if status != 200 {
        let failure = match status {
            401 => AiFailure::AuthRejected,
            403 => AiFailure::Forbidden {
                message: error_message(&serde_json::from_str(&body).unwrap_or(Value::Null)).0,
            },
            _ => AiFailure::RequestRejected {
                status,
                message: body.trim().chars().take(500).collect(),
            },
        };
        return Err(ai_error(
            PROVIDER,
            failure,
            format!("GET {url}: HTTP {status}"),
        ));
    }
    serde_json::from_str(&body).map_err(|err| {
        ai_error(
            PROVIDER,
            AiFailure::InvalidResponse,
            format!("GET {url}: {err}"),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::provider::UserBlock;

    #[test]
    fn body_uses_the_right_token_limit_and_joins_blocks() {
        let request = Request {
            system: "sys".into(),
            turns: vec![Turn::User(vec![
                UserBlock::cached("a"),
                UserBlock::new("b"),
            ])],
            max_output_tokens: 500,
            effort: None,
            schema: None,
        };
        let local = OpenAiProvider::new(OpenAiPreset::Ollama.base_url(), None, "qwen3");
        let body = local.request_body(&request);
        assert_eq!(body["max_tokens"], 500);
        assert_eq!(body["messages"][1]["content"], "a\n\nb");
        assert_eq!(body["stream_options"]["include_usage"], true);
        let openai = OpenAiProvider::new(OpenAiPreset::OpenAi.base_url(), None, "gpt");
        assert_eq!(openai.request_body(&request)["max_completion_tokens"], 500);
    }

    #[test]
    fn key_accounts() {
        assert_eq!(
            key_account_for("https://api.openai.com/v1"),
            KeyAccount::OpenAi
        );
        assert_eq!(
            key_account_for("https://openrouter.ai/api/v1"),
            KeyAccount::Custom {
                host: "openrouter.ai".into()
            }
        );
    }
}
