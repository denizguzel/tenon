//! The CLI providers with fake programs: shell scripts that record how they were run and
//! print what the real programs print.

#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::json;
use tenon_ai::{
    Cancel, CliKind, CliProvider, Effort, Provider, Request, StreamEvent, Turn, Usage, UserBlock,
    codex_model_or_default, codex_models, locate_in, program_version,
};
use tenon_model::{AiFailure, AiProvider, ErrorKind};

/// A fake program `name` in its own folder that saves its arguments, stdin, working
/// directory and (for Claude Code) its system prompt file next to itself, then prints
/// `output` and exits with `code`.
struct Fake {
    dir: tempfile::TempDir,
    program: PathBuf,
}

impl Fake {
    fn new(name: &str, output: &[String], code: i32) -> Self {
        Self::with_tail(name, output, &format!("exit {code}"))
    }

    fn with_tail(name: &str, output: &[String], tail: &str) -> Self {
        let dir = tempfile::tempdir().expect("temp dir");
        let out = dir.path();
        let program = out.join(name);
        let mut script = format!(
            "#!/bin/sh\n\
             printf '%s\\n' \"$@\" > '{out}/args'\n\
             pwd > '{out}/cwd'\n\
             ls -A > '{out}/cwd-listing'\n\
             cat > '{out}/stdin'\n\
             prev=''\n\
             for arg in \"$@\"; do\n\
               if [ \"$prev\" = '--system-prompt-file' ]; then cp \"$arg\" '{out}/system'; fi\n\
               if [ \"$prev\" = '--output-schema' ]; then cp \"$arg\" '{out}/schema'; fi\n\
               prev=\"$arg\"\n\
             done\n\
             cat <<'TENON_EOF'\n",
            out = out.display()
        );
        for line in output {
            script.push_str(line);
            script.push('\n');
        }
        script.push_str("TENON_EOF\n");
        script.push_str(tail);
        script.push('\n');
        write_executable(&program, &script);
        Self { dir, program }
    }

    fn read(&self, name: &str) -> String {
        std::fs::read_to_string(self.dir.path().join(name)).unwrap_or_default()
    }

    fn args(&self) -> Vec<String> {
        self.read("args").lines().map(str::to_owned).collect()
    }
}

fn write_executable(path: &Path, script: &str) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::write(path, script).expect("write script");
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).expect("chmod");
}

fn request() -> Request {
    Request {
        system: "You write commit messages.".into(),
        turns: vec![Turn::User(vec![
            UserBlock::cached("<diff>\n+retry\n</diff>"),
            UserBlock::new("Write the commit message."),
        ])],
        max_output_tokens: 1024,
        effort: Some(Effort::Low),
        schema: None,
    }
}

fn run(provider: &CliProvider) -> (tenon_model::Result<tenon_ai::Completion>, String) {
    let mut text = String::new();
    let result = provider.complete(&request(), &Cancel::new(), &mut |event| {
        if let StreamEvent::Text(piece) = event {
            text.push_str(piece);
        }
    });
    (result, text)
}

fn failure(result: tenon_model::Result<tenon_ai::Completion>, provider: AiProvider) -> AiFailure {
    match result.expect_err("should fail").kind {
        ErrorKind::Ai {
            provider: actual,
            failure,
        } => {
            assert_eq!(actual, provider);
            failure
        }
        other => panic!("not an AI error: {other:?}"),
    }
}

fn claude_success() -> Vec<String> {
    let delta = |text: &str| {
        json!({"type": "stream_event", "event": {"type": "content_block_delta", "index": 0,
               "delta": {"type": "text_delta", "text": text}}})
        .to_string()
    };
    vec![
        json!({"type": "system", "subtype": "init", "model": "claude-haiku-5-5", "tools": []})
            .to_string(),
        json!({"type": "system", "subtype": "api_retry", "attempt": 1}).to_string(),
        delta("Add "),
        delta("retries"),
        json!({"type": "assistant", "message": {"content": [{"type": "text", "text": "Add retries"}]}})
            .to_string(),
        json!({"type": "result", "subtype": "success", "is_error": false,
               "result": "Add retries", "total_cost_usd": 0.001,
               "usage": {"input_tokens": 50, "output_tokens": 9,
                         "cache_read_input_tokens": 3000, "cache_creation_input_tokens": 0}})
        .to_string(),
    ]
}

#[test]
fn claude_code_runs_hardened_and_streams() {
    let fake = Fake::new("claude", &claude_success(), 0);
    let provider = CliProvider::new(
        CliKind::ClaudeCode,
        &fake.program,
        Some(CliKind::ClaudeCode.default_model().to_owned()),
    );
    let mut text = String::new();
    let mut retries = Vec::new();
    let completion = provider
        .complete(&request(), &Cancel::new(), &mut |event| match event {
            StreamEvent::Text(piece) => text.push_str(piece),
            StreamEvent::Retrying { attempt } => retries.push(attempt),
        })
        .expect("completes");
    assert_eq!(text, "Add retries");
    assert_eq!(retries, [1]);
    assert_eq!(completion.text, "Add retries");
    assert_eq!(completion.model.as_deref(), Some("claude-haiku-5-5"));
    assert_eq!(
        completion.usage,
        Usage {
            input_tokens: 50,
            output_tokens: 9,
            cache_read_tokens: 3000,
            cache_write_tokens: 0
        }
    );

    let args = fake.args();
    let has = |pair: &[&str]| args.windows(pair.len()).any(|w| w == pair);
    assert_eq!(args[0], "-p");
    assert!(has(&["--output-format", "stream-json"]));
    assert!(has(&["--include-partial-messages"]));
    assert!(has(&["--tools", ""]), "{args:?}");
    assert!(has(&["--disallowedTools", "mcp__*"]));
    assert!(has(&["--strict-mcp-config"]));
    assert!(has(&["--setting-sources", "user"]));
    assert!(has(&["--no-session-persistence"]));
    assert!(has(&["--max-turns", "1"]));
    assert!(has(&["--model", "haiku"]));
    assert!(has(&["--effort", "low"]));
    assert!(!args.iter().any(|a| a == "--bare"));
    // The context goes on stdin, the system prompt in a file, and the program runs in an
    // empty folder that is not the repository.
    assert!(fake.read("stdin").contains("+retry"));
    assert!(fake.read("stdin").contains("Write the commit message."));
    assert_eq!(fake.read("system"), "You write commit messages.");
    assert!(fake.read("cwd").contains("tenon-ai-"));
    assert_eq!(fake.read("cwd-listing"), "");
}

#[test]
fn claude_code_not_signed_in() {
    let output = vec![
        json!({"type": "assistant", "error": "authentication_failed",
               "message": {"content": [{"type": "text", "text": "Not logged in · Please run /login"}]}})
        .to_string(),
        json!({"type": "result", "subtype": "success", "is_error": true,
               "result": "Not logged in · Please run /login"})
        .to_string(),
    ];
    let fake = Fake::new("claude", &output, 1);
    let provider = CliProvider::new(CliKind::ClaudeCode, &fake.program, None);
    assert_eq!(
        failure(run(&provider).0, AiProvider::ClaudeCode),
        AiFailure::CliNotSignedIn {
            program: "claude".into()
        }
    );
    assert!(!fake.args().iter().any(|a| a == "--model"));
}

#[test]
fn claude_code_failure_without_output() {
    let fake = Fake::with_tail("claude", &[], "echo 'something broke' >&2\nexit 3");
    let provider = CliProvider::new(CliKind::ClaudeCode, &fake.program, None);
    assert_eq!(
        failure(run(&provider).0, AiProvider::ClaudeCode),
        AiFailure::CliFailed {
            program: "claude".into(),
            code: Some(3),
            message: "something broke".into()
        }
    );
}

#[test]
fn codex_runs_read_only_and_reads_the_final_message() {
    let output = vec![
        json!({"type": "thread.started", "thread_id": "t1"}).to_string(),
        json!({"type": "turn.started"}).to_string(),
        json!({"type": "item.completed", "item": {"id": "item_0", "type": "reasoning", "text": "thinking"}})
            .to_string(),
        json!({"type": "item.completed", "item": {"id": "item_1", "type": "agent_message",
               "text": "fix: stop retrying forever"}})
        .to_string(),
        json!({"type": "turn.completed", "usage": {"input_tokens": 1200, "cached_input_tokens": 1000,
               "output_tokens": 30}})
        .to_string(),
    ];
    let fake = Fake::new("codex", &output, 0);
    let provider = CliProvider::new(
        CliKind::Codex,
        &fake.program,
        Some(CliKind::Codex.default_model().to_owned()),
    );
    let (result, text) = run(&provider);
    let completion = result.expect("completes");
    assert_eq!(text, "fix: stop retrying forever");
    assert_eq!(completion.text, "fix: stop retrying forever");
    assert_eq!(completion.model.as_deref(), Some("gpt-6-luna"));
    assert_eq!(
        completion.usage,
        Usage {
            input_tokens: 200,
            output_tokens: 30,
            cache_read_tokens: 1000,
            cache_write_tokens: 0
        }
    );
    let args = fake.args();
    let has = |pair: &[&str]| args.windows(pair.len()).any(|w| w == pair);
    assert_eq!(args[0], "exec");
    assert!(has(&["--json"]));
    assert!(has(&["--sandbox", "read-only"]));
    assert!(has(&["--skip-git-repo-check"]));
    assert!(has(&["--ephemeral"]));
    assert!(has(&["--ignore-user-config"]));
    assert!(has(&["--model", "gpt-6-luna"]));
    assert_eq!(args.last().map(String::as_str), Some("-"));
    let stdin = fake.read("stdin");
    assert!(stdin.starts_with("<instructions>\nYou write commit messages."));
    assert!(stdin.contains("+retry"));
    assert_eq!(fake.read("cwd-listing"), "");
}

#[test]
fn codex_schema_goes_in_a_file() {
    let output = vec![
        json!({"type": "item.completed", "item": {"id": "i", "type": "agent_message",
               "text": "{\"candidates\": [{\"subject\": \"A\", \"body\": \"\"}]}"}})
        .to_string(),
        json!({"type": "turn.completed", "usage": {}}).to_string(),
    ];
    let fake = Fake::new("codex", &output, 0);
    let provider = CliProvider::new(CliKind::Codex, &fake.program, None);
    let mut request = request();
    request.schema = Some(tenon_ai::candidates_schema(3));
    let completion = provider
        .complete(&request, &Cancel::new(), &mut |_| {})
        .expect("completes");
    assert_eq!(
        completion.structured.expect("json")["candidates"][0]["subject"],
        "A"
    );
    let schema: serde_json::Value =
        serde_json::from_str(&fake.read("schema")).expect("schema file");
    assert_eq!(schema["required"][0], "candidates");
}

#[test]
fn codex_turn_failed() {
    let output = vec![
        json!({"type": "error", "message": "Reconnecting... 1/5"}).to_string(),
        json!({"type": "turn.failed", "error": {"message": "model gpt-x does not exist"}})
            .to_string(),
    ];
    let fake = Fake::new("codex", &output, 1);
    let provider = CliProvider::new(CliKind::Codex, &fake.program, Some("gpt-x".into()));
    assert_eq!(
        failure(run(&provider).0, AiProvider::Codex),
        AiFailure::CliFailed {
            program: "codex".into(),
            code: Some(1),
            message: "model gpt-x does not exist".into()
        }
    );
}

#[test]
fn codex_not_signed_in() {
    let fake = Fake::with_tail(
        "codex",
        &[],
        "echo 'Error: not logged in. Run `codex login`.' >&2\nexit 1",
    );
    let provider = CliProvider::new(CliKind::Codex, &fake.program, None);
    assert_eq!(
        failure(run(&provider).0, AiProvider::Codex),
        AiFailure::CliNotSignedIn {
            program: "codex".into()
        }
    );
}

#[test]
fn codex_model_catalog() {
    let catalog = json!({"models": [
        {"slug": "gpt-reserve", "display_name": "GPT-Reserve", "visibility": "hide"},
        {"slug": "gpt-6-luna", "display_name": "GPT-6 Luna", "visibility": "list"},
        {"slug": "gpt-5.6-luna", "display_name": "GPT-5.6 Luna", "visibility": "list"},
    ]});
    let fake = Fake::new("codex", &[catalog.to_string()], 0);
    let models = codex_models(&fake.program, &Cancel::new()).expect("catalog");
    let ids: Vec<&str> = models.iter().map(|m| m.id.as_str()).collect();
    assert_eq!(ids, ["gpt-6-luna", "gpt-5.6-luna"]);
    assert_eq!(models[0].display_name.as_deref(), Some("GPT-6 Luna"));
    assert_eq!(fake.args(), ["debug", "models"]);
    assert_eq!(
        codex_model_or_default("gpt-6-luna", &models).as_deref(),
        Some("gpt-6-luna")
    );
    assert_eq!(codex_model_or_default("gpt-9", &models), None);
}

#[test]
fn gemini_streams_documented_events() {
    let output = vec![
        json!({"type": "init", "session_id": "s", "model": "gemini-4-hydrogen"}).to_string(),
        json!({"type": "message", "role": "user", "content": "prompt"}).to_string(),
        json!({"type": "message", "role": "assistant", "content": "Add ", "delta": true}).to_string(),
        json!({"type": "message", "role": "assistant", "content": "retries", "delta": true}).to_string(),
        json!({"type": "error", "severity": "warning", "message": "slow"}).to_string(),
        json!({"type": "result", "status": "success",
               "stats": {"input_tokens": 500, "output_tokens": 8, "cached": 100, "total_tokens": 508}})
        .to_string(),
    ];
    let fake = Fake::new("gemini", &output, 0);
    let provider = CliProvider::new(
        CliKind::Gemini,
        &fake.program,
        Some(CliKind::Gemini.default_model().to_owned()),
    );
    let (result, text) = run(&provider);
    let completion = result.expect("completes");
    assert_eq!(text, "Add retries");
    assert_eq!(completion.model.as_deref(), Some("gemini-4-hydrogen"));
    assert_eq!(completion.usage.input_tokens, 400);
    assert_eq!(completion.usage.cache_read_tokens, 100);
    let args = fake.args();
    let has = |pair: &[&str]| args.windows(pair.len()).any(|w| w == pair);
    assert!(has(&["--output-format", "stream-json"]));
    assert!(has(&["--approval-mode", "plan"]));
    assert!(has(&["--extensions", "none"]));
    assert!(has(&["--model", "gemini-4-hydrogen"]));
    assert!(fake.read("stdin").contains("+retry"));
}

#[test]
fn missing_program() {
    let provider = CliProvider::new(CliKind::Gemini, "/nonexistent/gemini", None);
    assert_eq!(
        failure(run(&provider).0, AiProvider::GeminiCli),
        AiFailure::CliMissing {
            program: "gemini".into()
        }
    );
}

#[test]
fn cancelling_kills_the_program() {
    let first = json!({"type": "stream_event", "event": {"type": "content_block_delta", "index": 0,
                       "delta": {"type": "text_delta", "text": "Add"}}})
    .to_string();
    let fake = Fake::with_tail("claude", &[first], "sleep 30\nexit 0");
    let provider = CliProvider::new(CliKind::ClaudeCode, &fake.program, None);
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

#[test]
fn timeout() {
    let fake = Fake::with_tail("codex", &[], "sleep 30");
    let provider = CliProvider::new(CliKind::Codex, &fake.program, None)
        .with_timeout(Duration::from_millis(300));
    assert_eq!(
        failure(run(&provider).0, AiProvider::Codex),
        AiFailure::TimedOut
    );
}

#[test]
fn detection_on_path_and_version() {
    let fake = Fake::new("claude", &["2.1.346 (Claude Code)".to_owned()], 0);
    let path = std::env::join_paths([Path::new("/nonexistent"), fake.dir.path()]).expect("path");
    let found = locate_in(CliKind::ClaudeCode, &path, &[]).expect("found");
    assert_eq!(found, fake.program);
    assert_eq!(locate_in(CliKind::Gemini, &path, &[]), None);
    // Extra install folders are searched after PATH.
    let found = locate_in(
        CliKind::ClaudeCode,
        "".as_ref(),
        &[fake.dir.path().to_owned()],
    );
    assert_eq!(found.as_deref(), Some(fake.program.as_path()));
    assert_eq!(program_version(&fake.program).as_deref(), Some("2.1.346"));
}
