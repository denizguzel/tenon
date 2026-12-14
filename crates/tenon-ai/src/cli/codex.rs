//! Codex: `codex exec --json` with the prompt on stdin.
//!
//! Hardened with a read-only sandbox in an empty working directory, the user's
//! `config.toml` and exec-policy rules ignored (no MCP servers or hooks start; the login
//! in `CODEX_HOME` still works), and nothing saved (`--ephemeral`). Codex has no switch to
//! remove its tools; in an empty read-only folder they find nothing.

use std::ffi::OsString;
use std::path::Path;
use std::time::Duration;

use serde_json::Value;
use tenon_model::Result;

use super::{CliKind, CliProvider, Emit, Parsed, Workspace, conversation_text, list_error, os};
use crate::provider::{Cancel, ModelInfo, Request, Usage};

pub(super) fn invocation(
    cli: &CliProvider,
    request: &Request,
    workspace: &Workspace,
) -> std::io::Result<(Vec<OsString>, String)> {
    let mut args = os(&[
        "exec",
        "--json",
        "--color",
        "never",
        "--sandbox",
        "read-only",
        "--skip-git-repo-check",
        "--ephemeral",
        "--ignore-user-config",
        "--ignore-rules",
    ]);
    args.push("--cd".into());
    args.push(workspace.cwd().into_os_string());
    if let Some(model) = &cli.model {
        args.extend(os(&["--model", model]));
    }
    if let Some(schema) = &request.schema {
        let path = workspace.write("output-schema.json", &schema.to_string())?;
        args.push("--output-schema".into());
        args.push(path.into_os_string());
    }
    // `-`: the prompt is read from stdin.
    args.push("-".into());
    let stdin = format!(
        "<instructions>\n{}\n</instructions>\n\n{}",
        request.system.trim(),
        conversation_text(request)
    );
    Ok((args, stdin))
}

pub(super) fn on_line(value: &Value, parsed: &mut Parsed) -> Vec<Emit> {
    let mut emits = Vec::new();
    match value["type"].as_str().unwrap_or_default() {
        kind @ ("item.started" | "item.updated" | "item.completed") => {
            let item = &value["item"];
            let item_type = item["type"]
                .as_str()
                .or_else(|| item["item_type"].as_str())
                .unwrap_or_default();
            if !matches!(item_type, "agent_message" | "assistant_message") {
                return emits;
            }
            let id = item["id"].as_str().unwrap_or_default().to_owned();
            let text = item["text"].as_str().unwrap_or_default();
            // Stream what is new while the item grows; a rewritten item only counts at the
            // end.
            let done = parsed.shown.entry(id).or_default();
            if text.len() > *done
                && text.is_char_boundary(*done)
                && parsed.streamed.ends_with(&text[..*done])
            {
                let new = &text[*done..];
                parsed.streamed.push_str(new);
                emits.push(Emit::Text(new.to_owned()));
                *done = text.len();
            }
            if kind == "item.completed" {
                parsed.final_text = Some(text.to_owned());
            }
        }
        "turn.completed" => {
            let usage = &value["usage"];
            let read = |name: &str| usage[name].as_u64().unwrap_or(0);
            let cached = read("cached_input_tokens");
            parsed.usage = Usage {
                input_tokens: read("input_tokens").saturating_sub(cached),
                output_tokens: read("output_tokens"),
                cache_read_tokens: cached,
                cache_write_tokens: 0,
            };
            // A turn that completed is a success, whatever was reported on the way.
            parsed.error = None;
        }
        "turn.failed" => {
            let message = value["error"]["message"]
                .as_str()
                .unwrap_or("turn failed")
                .to_owned();
            parsed.error = Some(message);
        }
        "error" => {
            let message = value["message"].as_str().unwrap_or("error").to_owned();
            parsed.error = Some(message);
        }
        _ => {}
    }
    emits
}

/// The models Codex offers (`codex debug models`): those it lists, hidden ones left out.
pub fn codex_models(program: &Path, cancel: &Cancel) -> Result<Vec<ModelInfo>> {
    if cancel.is_cancelled() {
        return Err(crate::provider::cancelled());
    }
    let out = super::process::output(program, &["debug", "models"], Duration::from_secs(30))
        .ok_or_else(|| list_error(CliKind::Codex, "codex debug models failed".into()))?;
    let start = out.find('{').unwrap_or(0);
    let data: Value = serde_json::from_str(&out[start..])
        .map_err(|err| list_error(CliKind::Codex, format!("codex debug models: {err}")))?;
    let models = data["models"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|model| model["visibility"].as_str() != Some("hide"))
        .filter_map(|model| {
            let id = model["slug"].as_str()?;
            let mut info = super::model_info(id);
            info.display_name = model["display_name"].as_str().map(str::to_owned);
            Some(info)
        })
        .collect();
    Ok(models)
}

/// The model to pass to Codex: `requested` when the catalog has it, else `None` (the
/// CLI's own default).
pub fn codex_model_or_default(requested: &str, catalog: &[ModelInfo]) -> Option<String> {
    catalog
        .iter()
        .any(|model| model.id == requested)
        .then(|| requested.to_owned())
}
