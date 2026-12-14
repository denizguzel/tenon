//! The Claude API provider against a fake server: streaming, caching markers, replay of
//! thinking blocks, error mapping, retries and cancelling.

mod support;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use serde_json::json;
use support::{FakeServer, Reply, closed_port_url, named};
use tenon_ai::{
    AnthropicProvider, ApiKey, Cancel, Effort, FollowUp, Provider, Request, StopReason,
    StreamEvent, Turn, Usage, UserBlock, follow_up_request,
};
use tenon_model::{AiFailure, AiProvider, ErrorKind};

const KEY: &str = "sk-ant-test-key-never-shown";

fn request() -> Request {
    Request {
        system: "You write commit messages.".into(),
        turns: vec![Turn::User(vec![
            UserBlock::cached("<repository_style>...</repository_style>"),
            UserBlock::cached("<diff>...</diff>"),
            UserBlock::new("Write the commit message."),
        ])],
        max_output_tokens: 1024,
        effort: Some(Effort::Low),
        schema: None,
    }
}

fn provider(server: &FakeServer) -> AnthropicProvider {
    AnthropicProvider::new(ApiKey::new(KEY), "claude-haiku-5-5").with_base_url(&server.url)
}

fn success_events(texts: &[&str]) -> Vec<String> {
    let mut events = vec![
        named(json!({"type": "message_start", "message": {
            "id": "msg_1", "type": "message", "role": "assistant", "model": "claude-haiku-5-5",
            "content": [], "stop_reason": null,
            "usage": {"input_tokens": 120, "output_tokens": 1,
                      "cache_read_input_tokens": 900, "cache_creation_input_tokens": 40}}})),
        named(json!({"type": "content_block_start", "index": 0,
                     "content_block": {"type": "thinking", "thinking": "", "signature": ""}})),
        named(json!({"type": "content_block_delta", "index": 0,
                     "delta": {"type": "signature_delta", "signature": "sig-abc"}})),
        named(json!({"type": "content_block_stop", "index": 0})),
        named(json!({"type": "content_block_start", "index": 1,
                     "content_block": {"type": "text", "text": ""}})),
        "event: ping\ndata: {\"type\": \"ping\"}".to_owned(),
    ];
    for text in texts {
        events.push(named(json!({"type": "content_block_delta", "index": 1,
                                 "delta": {"type": "text_delta", "text": text}})));
    }
    events.push(named(json!({"type": "content_block_stop", "index": 1})));
    events.push(named(json!({"type": "message_delta",
                             "delta": {"stop_reason": "end_turn"},
                             "usage": {"output_tokens": 25}})));
    events.push(named(json!({"type": "message_stop"})));
    events
}

fn collect(
    provider: &dyn Provider,
    request: &Request,
    cancel: &Cancel,
) -> (tenon_model::Result<tenon_ai::Completion>, String, Vec<u32>) {
    let mut text = String::new();
    let mut retries = Vec::new();
    let result = provider.complete(request, cancel, &mut |event| match event {
        StreamEvent::Text(piece) => text.push_str(piece),
        StreamEvent::Retrying { attempt } => retries.push(attempt),
    });
    (result, text, retries)
}

fn failure(result: tenon_model::Result<tenon_ai::Completion>) -> (AiFailure, String) {
    let error = result.expect_err("should fail");
    assert!(!error.detail.contains(KEY), "key leaked: {}", error.detail);
    match error.kind {
        ErrorKind::Ai { provider, failure } => {
            assert_eq!(provider, AiProvider::Anthropic);
            (failure, error.detail)
        }
        other => panic!("not an AI error: {other:?}"),
    }
}

#[test]
fn streams_text_and_reports_usage_and_replayable_content() {
    let server = FakeServer::start(|_| Reply::sse(&success_events(&["Add ", "retries"])));
    let (result, streamed, retries) = collect(&provider(&server), &request(), &Cancel::new());
    let completion = result.expect("completes");
    assert_eq!(streamed, "Add retries");
    assert!(retries.is_empty());
    assert_eq!(completion.text, "Add retries");
    assert_eq!(completion.model.as_deref(), Some("claude-haiku-5-5"));
    assert_eq!(completion.stop, StopReason::EndTurn);
    assert_eq!(
        completion.usage,
        Usage {
            input_tokens: 120,
            output_tokens: 25,
            cache_read_tokens: 900,
            cache_write_tokens: 40
        }
    );
    assert!(completion.first_text_after.is_some());
    let raw = completion.assistant.raw.clone().expect("raw content");
    assert_eq!(raw[0]["type"], "thinking");
    assert_eq!(raw[0]["signature"], "sig-abc");
    assert_eq!(raw[1], json!({"type": "text", "text": "Add retries"}));

    let requests = server.requests();
    let sent = &requests[0];
    assert_eq!(sent.method, "POST");
    assert_eq!(sent.path, "/v1/messages");
    assert_eq!(sent.header("x-api-key"), Some(KEY));
    assert_eq!(sent.header("anthropic-version"), Some("2026-10-21"));
    let body = sent.json();
    assert_eq!(body["model"], "claude-haiku-5-5");
    assert_eq!(body["stream"], true);
    assert_eq!(body["output_config"]["effort"], "low");
    assert_eq!(body["system"][0]["cache_control"]["type"], "ephemeral");
    assert!(body.get("temperature").is_none());

    // A follow-up replays the answer's blocks unchanged after the first turn.
    let follow_up = follow_up_request(&request(), &completion.assistant, &FollowUp::Shorter);
    let (result, _, _) = collect(&provider(&server), &follow_up, &Cancel::new());
    result.expect("follow-up completes");
    let body = server.requests()[1].json();
    let messages = body["messages"].as_array().expect("messages");
    assert_eq!(messages.len(), 3);
    assert_eq!(messages[1]["role"], "assistant");
    assert_eq!(messages[1]["content"], raw);
    assert_eq!(
        messages[2]["content"][0]["cache_control"]["type"],
        "ephemeral"
    );
}

#[test]
fn maps_error_statuses() {
    let cases: Vec<(Reply, AiFailure)> = vec![
        (
            Reply::json(
                401,
                r#"{"type":"error","error":{"type":"authentication_error","message":"invalid x-api-key"}}"#,
            ),
            AiFailure::AuthRejected,
        ),
        (
            Reply::json(
                429,
                r#"{"type":"error","error":{"type":"rate_limit_error","message":"cap","details":{"error_code":"enforced_spend_limit_reached"}}}"#,
            ),
            AiFailure::QuotaExceeded,
        ),
        (
            Reply::json(
                429,
                r#"{"type":"error","error":{"type":"rate_limit_error","message":"slow down"}}"#,
            )
            .with_header("retry-after", "3"),
            AiFailure::RateLimited {
                retry_after_secs: Some(3),
            },
        ),
        (
            Reply::json(
                404,
                r#"{"type":"error","error":{"type":"not_found_error","message":"model: claude-haiku-5-5"}}"#,
            ),
            AiFailure::ModelNotFound {
                model: "claude-haiku-5-5".into(),
            },
        ),
        (
            Reply::json(
                400,
                r#"{"type":"error","error":{"type":"invalid_request_error","message":"prompt is too long: 1200000 tokens > 1000000 maximum"}}"#,
            ),
            AiFailure::ContextTooLarge,
        ),
        (
            Reply::json(
                400,
                r#"{"type":"error","error":{"type":"invalid_request_error","message":"max_tokens: must be positive"}}"#,
            ),
            AiFailure::RequestRejected {
                status: 400,
                message: "max_tokens: must be positive".into(),
            },
        ),
        (
            Reply::json(502, "<html>bad gateway</html>"),
            AiFailure::ServerError { status: 502 },
        ),
    ];
    for (reply, expected) in cases {
        let server = FakeServer::start(move |_| reply.clone());
        let provider = provider(&server).with_max_retries(0);
        let (result, _, _) = collect(&provider, &request(), &Cancel::new());
        assert_eq!(failure(result).0, expected);
    }
}

#[test]
fn retries_an_overload_then_succeeds() {
    let calls = Arc::new(AtomicUsize::new(0));
    let counter = calls.clone();
    let server = FakeServer::start(move |_| {
        if counter.fetch_add(1, Ordering::SeqCst) == 0 {
            Reply::json(
                529,
                r#"{"type":"error","error":{"type":"overloaded_error","message":"Overloaded"}}"#,
            )
            .with_header("retry-after", "0")
        } else {
            Reply::sse(&success_events(&["Fix it"]))
        }
    });
    let (result, text, retries) = collect(&provider(&server), &request(), &Cancel::new());
    assert_eq!(result.expect("second try completes").text, "Fix it");
    assert_eq!(text, "Fix it");
    assert_eq!(retries, [1]);
    assert_eq!(calls.load(Ordering::SeqCst), 2);
}

#[test]
fn an_error_event_mid_stream_fails() {
    let mut events = success_events(&["Partial"]);
    events.truncate(7);
    events.push(named(json!({"type": "error",
        "error": {"type": "overloaded_error", "message": "Overloaded"}})));
    let server = FakeServer::start(move |_| Reply::sse(&events));
    let (result, text, retries) = collect(&provider(&server), &request(), &Cancel::new());
    assert_eq!(text, "Partial");
    assert!(retries.is_empty(), "no retry once text was shown");
    assert_eq!(failure(result).0, AiFailure::Overloaded);
}

#[test]
fn refusal_is_its_own_failure() {
    let mut events = success_events(&["I can"]);
    let at = events.len() - 2;
    events[at] = named(json!({"type": "message_delta",
        "delta": {"stop_reason": "refusal"}, "usage": {"output_tokens": 3}}));
    let server = FakeServer::start(move |_| Reply::sse(&events));
    let (result, _, _) = collect(&provider(&server), &request(), &Cancel::new());
    assert_eq!(failure(result).0, AiFailure::Refused);
}

#[test]
fn max_tokens_keeps_the_text() {
    let mut events = success_events(&["Add a very long"]);
    let at = events.len() - 2;
    events[at] = named(json!({"type": "message_delta",
        "delta": {"stop_reason": "max_tokens"}, "usage": {"output_tokens": 1024}}));
    let server = FakeServer::start(move |_| Reply::sse(&events));
    let (result, _, _) = collect(&provider(&server), &request(), &Cancel::new());
    let completion = result.expect("completes");
    assert_eq!(completion.stop, StopReason::MaxTokens);
    assert_eq!(completion.text, "Add a very long");
}

#[test]
fn unreachable_server() {
    let url = closed_port_url();
    let provider = AnthropicProvider::new(ApiKey::new(KEY), "claude-haiku-5-5")
        .with_base_url(&url)
        .with_max_retries(0);
    let (result, _, _) = collect(&provider, &request(), &Cancel::new());
    let (failure, _) = failure(result);
    assert_eq!(
        failure,
        AiFailure::Unreachable {
            host: url.trim_start_matches("http://").to_owned()
        }
    );
}

#[test]
fn cancelling_stops_a_stalled_stream_at_once() {
    let mut events = success_events(&["Add "]);
    events.truncate(7);
    let server = FakeServer::start(move |_| Reply::sse(&events).holding(Duration::from_secs(20)));
    let cancel = Cancel::new();
    let provider = provider(&server);
    let started = Instant::now();
    let mut seen = String::new();
    let result = provider.complete(&request(), &cancel, &mut |event| {
        if let StreamEvent::Text(text) = event {
            seen.push_str(text);
            // Stop as soon as text arrives, like the Stop button would.
            cancel.cancel();
        }
    });
    assert_eq!(seen, "Add ");
    assert_eq!(result.expect_err("cancelled").kind, ErrorKind::Cancelled);
    assert!(started.elapsed() < Duration::from_secs(5));
}

#[test]
fn cancelling_from_another_thread_before_any_answer() {
    let server = FakeServer::start(|_| {
        std::thread::sleep(Duration::from_secs(20));
        Reply::json(500, "{}")
    });
    let cancel = Cancel::new();
    let other = cancel.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(200));
        other.cancel();
    });
    let started = Instant::now();
    let (result, _, _) = collect(&provider(&server), &request(), &cancel);
    assert_eq!(result.expect_err("cancelled").kind, ErrorKind::Cancelled);
    assert!(started.elapsed() < Duration::from_secs(5));
}
