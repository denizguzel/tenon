//! The OpenAI-compatible provider against a fake server: streaming with reasoning tags,
//! usage, errors in the shapes OpenAI and Ollama use, model lists, cancelling.

mod support;

use std::time::{Duration, Instant};

use serde_json::json;
use support::{FakeServer, Reply, closed_port_url, data};
use tenon_ai::{
    ApiKey, Cancel, OpenAiProvider, Provider, Request, StopReason, StreamEvent, Turn, Usage,
    UserBlock, list_models,
};
use tenon_model::{AiFailure, AiProvider, ErrorKind};

fn request() -> Request {
    Request {
        system: "You write commit messages.".into(),
        turns: vec![Turn::User(vec![
            UserBlock::cached("<diff>...</diff>"),
            UserBlock::new("Write the commit message."),
        ])],
        max_output_tokens: 512,
        effort: None,
        schema: None,
    }
}

fn chunk(content: &str) -> String {
    data(
        &json!({"id": "c1", "model": "qwen3:8b",
                 "choices": [{"index": 0, "delta": {"content": content}, "finish_reason": null}]})
        .to_string(),
    )
}

fn run(provider: &OpenAiProvider) -> (tenon_model::Result<tenon_ai::Completion>, String) {
    let mut text = String::new();
    let result = provider.complete(&request(), &Cancel::new(), &mut |event| {
        if let StreamEvent::Text(piece) = event {
            text.push_str(piece);
        }
    });
    (result, text)
}

fn failure(result: tenon_model::Result<tenon_ai::Completion>) -> AiFailure {
    match result.expect_err("should fail").kind {
        ErrorKind::Ai { provider, failure } => {
            assert_eq!(provider, AiProvider::OpenAiCompatible);
            failure
        }
        other => panic!("not an AI error: {other:?}"),
    }
}

#[test]
fn streams_text_without_reasoning_and_reads_usage() {
    let events = vec![
        chunk("<think>"),
        chunk("The diff adds retries."),
        chunk("</think>\n\n"),
        chunk("Add "),
        chunk("retries"),
        data(
            &json!({"id": "c1", "model": "qwen3:8b",
                     "choices": [{"index": 0, "delta": {}, "finish_reason": "stop"}]})
            .to_string(),
        ),
        data(
            &json!({"id": "c1", "model": "qwen3:8b", "choices": [],
                     "usage": {"prompt_tokens": 300, "completion_tokens": 12,
                               "prompt_tokens_details": {"cached_tokens": 100}}})
            .to_string(),
        ),
        data("[DONE]"),
    ];
    let server = FakeServer::start(move |_| Reply::sse(&events));
    let provider = OpenAiProvider::new(
        format!("{}/v1", server.url),
        Some(ApiKey::new("sk-local")),
        "qwen3:8b",
    );
    let (result, streamed) = run(&provider);
    let completion = result.expect("completes");
    assert_eq!(streamed, "Add retries");
    assert_eq!(completion.text, "Add retries");
    assert_eq!(completion.model.as_deref(), Some("qwen3:8b"));
    assert_eq!(completion.stop, StopReason::EndTurn);
    assert_eq!(
        completion.usage,
        Usage {
            input_tokens: 200,
            output_tokens: 12,
            cache_read_tokens: 100,
            cache_write_tokens: 0
        }
    );
    let sent = &server.requests()[0];
    assert_eq!(sent.path, "/v1/chat/completions");
    assert_eq!(sent.header("authorization"), Some("Bearer sk-local"));
    let body = sent.json();
    assert_eq!(body["model"], "qwen3:8b");
    assert_eq!(body["messages"][0]["role"], "system");
    assert_eq!(body["max_tokens"], 512);
}

#[test]
fn no_key_sends_no_authorization() {
    let server = FakeServer::start(|_| Reply::sse(&[chunk("Fix it"), data("[DONE]")]));
    let provider = OpenAiProvider::new(format!("{}/v1", server.url), None, "llama3");
    let (result, _) = run(&provider);
    assert_eq!(result.expect("completes").text, "Fix it");
    assert_eq!(server.requests()[0].header("authorization"), None);
}

#[test]
fn maps_errors() {
    let cases: Vec<(Reply, AiFailure)> = vec![
        (
            Reply::json(
                404,
                r#"{"error":{"message":"model \"llama9\" not found, try pulling it first","type":"api_error"}}"#,
            ),
            AiFailure::ModelNotFound {
                model: "llama9".into(),
            },
        ),
        (
            Reply::json(
                429,
                r#"{"error":{"message":"You exceeded your current quota","type":"insufficient_quota","code":"insufficient_quota"}}"#,
            ),
            AiFailure::QuotaExceeded,
        ),
        (
            Reply::json(429, r#"{"error":{"message":"Rate limit reached"}}"#)
                .with_header("retry-after", "7"),
            AiFailure::RateLimited {
                retry_after_secs: Some(7),
            },
        ),
        (
            Reply::json(401, r#"{"error":{"message":"Incorrect API key provided"}}"#),
            AiFailure::AuthRejected,
        ),
        (
            Reply::json(
                400,
                r#"{"error":{"message":"This model's maximum context length is 8192 tokens","code":"context_length_exceeded"}}"#,
            ),
            AiFailure::ContextTooLarge,
        ),
        (
            Reply::json(400, r#"{"error":"bad input"}"#),
            AiFailure::RequestRejected {
                status: 400,
                message: "bad input".into(),
            },
        ),
    ];
    for (reply, expected) in cases {
        let server = FakeServer::start(move |_| reply.clone());
        let provider =
            OpenAiProvider::new(format!("{}/v1", server.url), None, "llama9").with_max_retries(0);
        assert_eq!(failure(run(&provider).0), expected);
    }
}

#[test]
fn an_error_inside_the_stream() {
    let events = vec![data(
        r#"{"error":{"message":"model is loading","code":503}}"#,
    )];
    let server = FakeServer::start(move |_| Reply::sse(&events));
    let provider = OpenAiProvider::new(format!("{}/v1", server.url), None, "m").with_max_retries(0);
    assert_eq!(failure(run(&provider).0), AiFailure::Overloaded);
}

#[test]
fn a_local_server_that_is_not_running() {
    let url = closed_port_url();
    let provider = OpenAiProvider::new(format!("{url}/v1"), None, "m").with_max_retries(0);
    assert_eq!(
        failure(run(&provider).0),
        AiFailure::Unreachable {
            host: url.trim_start_matches("http://").to_owned()
        }
    );
}

#[test]
fn empty_answer_is_an_error() {
    let server = FakeServer::start(|_| Reply::sse(&[chunk("<think>hm</think>"), data("[DONE]")]));
    let provider = OpenAiProvider::new(format!("{}/v1", server.url), None, "m");
    assert_eq!(failure(run(&provider).0), AiFailure::EmptyResponse);
}

#[test]
fn lists_models_from_the_openai_endpoint() {
    let server = FakeServer::start(|request| match request.path.as_str() {
        "/v1/models" => Reply::json(
            200,
            r#"{"object":"list","data":[{"id":"qwen3:8b","object":"model"},{"id":"gemma3:4b","object":"model"}]}"#,
        ),
        _ => Reply::json(404, "{}"),
    });
    let models = list_models(&format!("{}/v1", server.url), None, &Cancel::new()).expect("models");
    let ids: Vec<&str> = models.iter().map(|m| m.id.as_str()).collect();
    assert_eq!(ids, ["gemma3:4b", "qwen3:8b"]);
}

#[test]
fn lists_models_from_ollama_tags_when_the_openai_list_fails() {
    let server = FakeServer::start(|request| match request.path.as_str() {
        "/api/tags" => Reply::json(
            200,
            r#"{"models":[{"name":"llama3.2:3b","model":"llama3.2:3b","details":{"parameter_size":"3.2B","quantization_level":"Q4_K_M"}}]}"#,
        ),
        _ => Reply::json(404, r#"{"error":"not found"}"#),
    });
    let models = list_models(&format!("{}/v1", server.url), None, &Cancel::new()).expect("models");
    assert_eq!(models.len(), 1);
    assert_eq!(models[0].id, "llama3.2:3b");
    assert_eq!(models[0].details.as_deref(), Some("3.2B Q4_K_M"));
}

#[test]
fn listing_models_with_a_rejected_key() {
    let server = FakeServer::start(|_| Reply::json(401, r#"{"error":{"message":"bad key"}}"#));
    let error = list_models(
        &format!("{}/v1", server.url),
        Some(&ApiKey::new("x")),
        &Cancel::new(),
    )
    .expect_err("fails");
    assert_eq!(
        error.kind,
        ErrorKind::Ai {
            provider: AiProvider::OpenAiCompatible,
            failure: AiFailure::AuthRejected
        }
    );
}

#[test]
fn cancelling_a_slow_local_model() {
    let server =
        FakeServer::start(|_| Reply::sse(&[chunk("Add")]).holding(Duration::from_secs(20)));
    let provider = OpenAiProvider::new(format!("{}/v1", server.url), None, "m");
    let cancel = Cancel::new();
    let started = Instant::now();
    let result = provider.complete(&request(), &cancel, &mut |event| {
        if let StreamEvent::Text(_) = event {
            cancel.cancel();
        }
    });
    assert_eq!(result.expect_err("cancelled").kind, ErrorKind::Cancelled);
    assert!(started.elapsed() < Duration::from_secs(5));
}
