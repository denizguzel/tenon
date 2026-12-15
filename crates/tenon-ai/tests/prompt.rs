//! Snapshots of the commit message prompts. Run with `TENON_UPDATE_SNAPSHOTS=1` to
//! rewrite the files under `tests/snapshots/` after a deliberate change, then read the diff.

use std::path::PathBuf;

use tenon_ai::{
    AssistantTurn, BodyChoice, CommitAsk, CommitPrompt, CommitStyle, ConventionChoice, Effort,
    FollowUp, Request, Turn, commit_request, follow_up_request,
};
use tenon_model::{
    CommitContext, ContextChange, ContextFile, Convention, LeftOut, MaskedSecret, MaskedSource,
    RepoInstruction, SecretKind,
};

fn file(path: &str, change: ContextChange, added: u32, removed: u32) -> ContextFile {
    ContextFile {
        path: path.into(),
        old_path: None,
        change,
        added_lines: added,
        removed_lines: removed,
        left_out: None,
    }
}

fn context() -> CommitContext {
    let mut renamed = file("src/net/retry.rs", ContextChange::Renamed, 4, 1);
    renamed.old_path = Some("src/retry.rs".into());
    let mut lock = file("Cargo.lock", ContextChange::Modified, 12, 12);
    lock.left_out = Some(LeftOut::Lockfile);
    let mut env = file(".env.example", ContextChange::Modified, 1, 0);
    env.left_out = Some(LeftOut::NeverSend {
        pattern: ".env*".into(),
        built_in: true,
    });
    let mut big = file("src/client.rs", ContextChange::Modified, 400, 20);
    big.left_out = Some(LeftOut::Truncated { sent_lines: 120 });
    CommitContext {
        branch: Some("feature/PROJ-142-retry-backoff".into()),
        issue_key: Some("PROJ-142".into()),
        files: vec![
            file("src/net/backoff.rs", ContextChange::Added, 42, 0),
            renamed,
            big,
            lock,
            env,
        ],
        diff: "diff --git a/src/net/backoff.rs b/src/net/backoff.rs\nnew file mode 100644\n--- /dev/null\n+++ b/src/net/backoff.rs\n@@ -0,0 +1,3 @@\n+pub fn delay(attempt: u32) -> u64 {\n+    100 * 2u64.pow(attempt)\n+}\n".into(),
        recent_messages: vec![
            "fix(net): close idle connections".into(),
            "feat(ui): show sync progress\n\nThe status bar shows how far a fetch got,\nso a slow remote no longer looks stuck.".into(),
            "PROJ-120: chore: bump serde".into(),
        ],
        convention: Convention::Conventional {
            types: vec!["fix".into(), "feat".into(), "chore".into()],
            scopes: vec!["net".into(), "ui".into()],
        },
        instructions: vec![RepoInstruction {
            source: ".github/commit-instructions.md".into(),
            text: "Mention the ticket key at the end of the subject.".into(),
        }],
        amended_message: None,
        masked: vec![MaskedSecret {
            source: MaskedSource::Diff,
            path: "src/client.rs".into(),
            line: 12,
            kind: SecretKind::Token,
            removed: false,
        }],
    }
}

fn render(request: &Request) -> String {
    let mut out = format!("=== system ===\n{}\n", request.system);
    for turn in &request.turns {
        match turn {
            Turn::User(blocks) => {
                for block in blocks {
                    let mark = if block.cache {
                        " (cache breakpoint)"
                    } else {
                        ""
                    };
                    out.push_str(&format!("=== user{mark} ===\n{}\n", block.text));
                }
            }
            Turn::Assistant(answer) => {
                out.push_str(&format!("=== assistant ===\n{}\n", answer.text));
            }
        }
    }
    out.push_str(&format!(
        "=== max_output_tokens: {}, effort: {:?}, schema: {} ===\n",
        request.max_output_tokens,
        request.effort,
        request
            .schema
            .as_ref()
            .map_or("none".to_owned(), |s| sorted(s).to_string())
    ));
    out
}

/// `value` with object keys sorted, so the snapshot does not depend on whether serde_json
/// keeps insertion order (a feature another workspace crate may turn on).
fn sorted(value: &serde_json::Value) -> serde_json::Value {
    match value {
        serde_json::Value::Object(map) => {
            let mut keys: Vec<_> = map.keys().collect();
            keys.sort();
            serde_json::Value::Object(
                keys.into_iter()
                    .map(|key| (key.clone(), sorted(&map[key])))
                    .collect(),
            )
        }
        serde_json::Value::Array(items) => {
            serde_json::Value::Array(items.iter().map(sorted).collect())
        }
        other => other.clone(),
    }
}

fn check(name: &str, request: &Request) {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/snapshots")
        .join(format!("{name}.txt"));
    let actual = render(request);
    if std::env::var_os("TENON_UPDATE_SNAPSHOTS").is_some() {
        std::fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
        std::fs::write(&path, &actual).expect("write snapshot");
        return;
    }
    let expected = std::fs::read_to_string(&path).unwrap_or_else(|_| {
        panic!(
            "missing snapshot {}; run with TENON_UPDATE_SNAPSHOTS=1",
            path.display()
        )
    });
    // A Windows checkout with `core.autocrlf` turns the snapshots' line ends into CRLF.
    let expected = expected.replace("\r\n", "\n");
    assert_eq!(actual, expected, "snapshot {name} differs");
}

fn prompt<'a>(ctx: &'a CommitContext, style: &'a CommitStyle) -> CommitPrompt<'a> {
    CommitPrompt {
        context: ctx,
        instructions: "",
        note: "",
        style,
        effort: Some(Effort::Low),
    }
}

#[test]
fn generate() {
    let ctx = context();
    let style = CommitStyle::default();
    check(
        "generate",
        &commit_request(&prompt(&ctx, &style), CommitAsk::Generate),
    );
}

#[test]
fn generate_with_note_instructions_and_preferences() {
    let ctx = context();
    let style = CommitStyle {
        convention: ConventionChoice::Plain,
        body: BodyChoice::Always,
        language: Some("Turkish".into()),
    };
    let mut prompt = prompt(&ctx, &style);
    prompt.instructions = "Never use emoji.";
    prompt.note = "retries hammered the server after the outage";
    check(
        "generate_with_note",
        &commit_request(&prompt, CommitAsk::Generate),
    );
}

#[test]
fn rephrase_mine_needs_a_note() {
    let ctx = context();
    let style = CommitStyle::default();
    let mut prompt = prompt(&ctx, &style);
    assert_eq!(
        commit_request(&prompt, CommitAsk::RephraseMine),
        commit_request(&prompt, CommitAsk::Generate)
    );
    prompt.note = "add backoff so we dont hammer the server";
    check(
        "rephrase_mine",
        &commit_request(&prompt, CommitAsk::RephraseMine),
    );
}

#[test]
fn candidates() {
    let ctx = context();
    let style = CommitStyle::default();
    check(
        "candidates",
        &commit_request(&prompt(&ctx, &style), CommitAsk::Candidates { count: 3 }),
    );
}

#[test]
fn amend() {
    let mut ctx = context();
    ctx.amended_message = Some("feat(net): add retries\n\nFirst try.".into());
    let style = CommitStyle::default();
    check(
        "amend",
        &commit_request(&prompt(&ctx, &style), CommitAsk::Generate),
    );
}

#[test]
fn new_repository_without_history_or_diff_text() {
    let ctx = CommitContext {
        files: vec![file("logo.png", ContextChange::Added, 0, 0)],
        ..CommitContext::default()
    };
    let style = CommitStyle::default();
    check(
        "new_repository",
        &commit_request(&prompt(&ctx, &style), CommitAsk::Generate),
    );
}

#[test]
fn follow_up_appends_turns() {
    let ctx = context();
    let style = CommitStyle::default();
    let first = commit_request(&prompt(&ctx, &style), CommitAsk::Generate);
    let answer = AssistantTurn {
        text: "feat(net): add exponential backoff PROJ-142\n\nRetries wait longer each time."
            .into(),
        raw: None,
    };
    let shorter = follow_up_request(&first, &answer, &FollowUp::Shorter);
    // The first request is a prefix of the follow-up, so its cache is reused.
    assert_eq!(shorter.turns[..first.turns.len()], first.turns[..]);
    check("follow_up_shorter", &shorter);
    let custom = follow_up_request(
        &shorter,
        &answer,
        &FollowUp::Custom("mention the outage".into()),
    );
    assert_eq!(custom.turns.len(), 5);
    check("follow_up_custom", &custom);
}
