//! Gemini CLI: `gemini -p` with streamed JSON output.
//!
//! UNTESTED against a real `gemini`: written from its documentation (headless mode and the
//! CLI reference, 2026-12-15) because it is not installed on the development machine; the
//! tests use a fake program that prints the documented events.
//!
//! Hardened with an empty working directory, plan approval mode (read-only: no edits or
//! commands), no extensions (`--extensions none`) and no MCP servers (only an allowed
//! name that no server has). The context goes on stdin; `-p` adds the closing instruction,
//! which the CLI appends to stdin.

use std::ffi::OsString;

use serde_json::Value;

use super::{CliProvider, Emit, Parsed, Workspace, conversation_text, os};
use crate::provider::{Request, Usage};

/// An MCP server name no user has, so `--allowed-mcp-server-names` allows none.
const NO_MCP_SERVER: &str = "tenon-no-mcp-server";

pub(super) fn invocation(
    cli: &CliProvider,
    request: &Request,
    _workspace: &Workspace,
) -> std::io::Result<(Vec<OsString>, String)> {
    let mut args = os(&[
        "--output-format",
        "stream-json",
        "--approval-mode",
        "plan",
        "--extensions",
        "none",
        "--allowed-mcp-server-names",
        NO_MCP_SERVER,
    ]);
    if let Some(model) = &cli.model {
        args.extend(os(&["--model", model]));
    }
    args.extend(os(&[
        "-p",
        "Follow the instructions above and answer with the requested text only.",
    ]));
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
        "init" => {
            if let Some(model) = value["model"].as_str() {
                parsed.model = Some(model.to_owned());
            }
        }
        "message" if value["role"].as_str() == Some("assistant") => {
            let text = value["content"].as_str().unwrap_or_default();
            if value["delta"].as_bool() == Some(false) && !parsed.streamed.is_empty() {
                // A whole message after its deltas: nothing new.
                parsed.final_text = Some(text.to_owned());
            } else {
                parsed.streamed.push_str(text);
                emits.push(Emit::Text(text.to_owned()));
            }
        }
        "result" => {
            if value["status"].as_str().is_some_and(|s| s != "success") {
                let message = value["error"]["message"]
                    .as_str()
                    .or(value["error"].as_str())
                    .unwrap_or("error")
                    .to_owned();
                parsed.error = Some(message);
            } else {
                // Errors on the way were not fatal.
                parsed.error = None;
            }
            let stats = &value["stats"];
            let read = |name: &str| stats[name].as_u64().unwrap_or(0);
            let cached = read("cached");
            parsed.usage = Usage {
                input_tokens: read("input_tokens").saturating_sub(cached),
                output_tokens: read("output_tokens"),
                cache_read_tokens: cached,
                cache_write_tokens: 0,
            };
        }
        "error" => {
            // Non-fatal problems arrive this way too; a successful result clears it.
            if value["severity"].as_str() != Some("warning") {
                let message = value["message"].as_str().unwrap_or("error").to_owned();
                parsed.error = Some(message);
            }
        }
        _ => {}
    }
    emits
}
