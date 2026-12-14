//! A real request to the Claude API. Ignored by default because it costs money; run it by
//! hand with a key: `ANTHROPIC_API_KEY=... cargo test -p tenon-ai --test live -- --ignored`.

use tenon_ai::{
    ANTHROPIC_DEFAULT_MODEL, AnthropicProvider, ApiKey, Cancel, CommitAsk, CommitPrompt,
    CommitStyle, Effort, Provider, StreamEvent, commit_request, estimate_cost, parse_commit,
};
use tenon_model::{AiProvider, CommitContext, ContextChange, ContextFile};

#[test]
#[ignore = "calls the paid Claude API; needs ANTHROPIC_API_KEY"]
fn claude_api_writes_a_commit_message() {
    let Ok(key) = std::env::var("ANTHROPIC_API_KEY") else {
        eprintln!("ANTHROPIC_API_KEY is not set; skipped");
        return;
    };
    let ctx = CommitContext {
        files: vec![ContextFile {
            path: "src/math.rs".into(),
            old_path: None,
            change: ContextChange::Modified,
            added_lines: 1,
            removed_lines: 1,
            left_out: None,
        }],
        diff: "--- a/src/math.rs\n+++ b/src/math.rs\n@@ -1,3 +1,3 @@\n pub fn add(a: i32, b: i32) -> i32 {\n-    a - b\n+    a + b\n }\n".into(),
        ..CommitContext::default()
    };
    let style = CommitStyle::default();
    let request = commit_request(
        &CommitPrompt {
            context: &ctx,
            instructions: "",
            note: "",
            style: &style,
            effort: Some(Effort::Low),
        },
        CommitAsk::Generate,
    );
    let provider = AnthropicProvider::new(ApiKey::new(key), ANTHROPIC_DEFAULT_MODEL);
    let mut streamed = String::new();
    let completion = provider
        .complete(&request, &Cancel::new(), &mut |event| {
            if let StreamEvent::Text(text) = event {
                streamed.push_str(text);
            }
        })
        .expect("the API answers");
    assert_eq!(streamed, completion.text);
    let message = parse_commit(&completion.text);
    assert!(!message.subject.is_empty());
    eprintln!(
        "{}\n---\n{:?} in {:?}, ~${:.5}",
        message.to_text(),
        completion.usage,
        completion.elapsed,
        estimate_cost(
            AiProvider::Anthropic,
            completion
                .model
                .as_deref()
                .unwrap_or(ANTHROPIC_DEFAULT_MODEL),
            &completion.usage
        )
        .unwrap_or(0.0)
    );
}
