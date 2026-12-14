//! Claude Code: `claude -p` with streamed JSON output.
//!
//! Not `--bare`: bare mode skips the user's subscription login. Safety comes from the
//! rest: an empty working directory, user settings only (`--setting-sources user`), no MCP
//! servers but those given (none, `--strict-mcp-config`), no built-in tools (`--tools ""`)
//! and no MCP tools, one turn, no saved session, and the context on stdin.

use std::ffi::OsString;

use serde_json::Value;

use super::{CliProvider, Emit, Parsed, Workspace, conversation_text, os};
use crate::provider::Request;

pub(super) fn invocation(
    cli: &CliProvider,
    request: &Request,
    workspace: &Workspace,
) -> std::io::Result<(Vec<OsString>, String)> {
    let system = workspace.write("system-prompt.md", &request.system)?;
    let mut args = os(&[
        "-p",
        "--output-format",
        "stream-json",
        "--verbose",
        "--include-partial-messages",
        "--tools",
        "",
        "--disallowedTools",
        "mcp__*",
        "--strict-mcp-config",
        "--setting-sources",
        "user",
        "--no-session-persistence",
        "--max-turns",
        "1",
    ]);
    args.push("--system-prompt-file".into());
    args.push(system.into_os_string());
    if let Some(model) = &cli.model {
        args.extend(os(&["--model", model]));
    }
    if let Some(effort) = request.effort {
        args.extend(os(&["--effort", effort.as_str()]));
    }
    if let Some(schema) = &request.schema {
        args.extend(os(&["--json-schema", &schema.to_string()]));
    }
    Ok((args, conversation_text(request)))
}

pub(super) fn on_line(value: &Value, parsed: &mut Parsed) -> Vec<Emit> {
    let mut emits = Vec::new();
    match value["type"].as_str().unwrap_or_default() {
        "stream_event" => {
            let event = &value["event"];
            match event["type"].as_str().unwrap_or_default() {
                "content_block_delta" if event["delta"]["type"] == "text_delta" => {
                    let text = event["delta"]["text"].as_str().unwrap_or_default();
                    parsed.streamed.push_str(text);
                    emits.push(Emit::Text(text.to_owned()));
                }
                "message_start" => {
                    if let Some(model) = event["message"]["model"].as_str() {
                        parsed.model = Some(model.to_owned());
                    }
                }
                "message_delta" => {
                    if let Some(stop) = event["delta"]["stop_reason"].as_str() {
                        parsed.stop = Some(stop.to_owned());
                    }
                }
                _ => {}
            }
        }
        "system" => match value["subtype"].as_str().unwrap_or_default() {
            "init" => {
                if let Some(model) = value["model"].as_str() {
                    parsed.model.get_or_insert_with(|| model.to_owned());
                }
            }
            "api_retry" => {
                let attempt = value["attempt"].as_u64().unwrap_or(1);
                emits.push(Emit::Retrying(u32::try_from(attempt).unwrap_or(u32::MAX)));
            }
            _ => {}
        },
        "assistant" => {
            if value["error"].as_str() == Some("authentication_failed")
                || value["message"]["error"].as_str() == Some("authentication_failed")
            {
                parsed.not_signed_in = true;
            }
        }
        "result" => {
            let text = value["result"].as_str().unwrap_or_default().to_owned();
            if value["is_error"].as_bool() == Some(true)
                || value["subtype"].as_str().is_some_and(|s| s != "success")
            {
                let subtype = value["subtype"].as_str().unwrap_or("error");
                parsed.error = Some(if text.is_empty() {
                    subtype.to_owned()
                } else {
                    text
                });
            } else {
                parsed.final_text = Some(text);
            }
            let usage = &value["usage"];
            let read = |name: &str| usage[name].as_u64().unwrap_or(0);
            parsed.usage = crate::provider::Usage {
                input_tokens: read("input_tokens"),
                output_tokens: read("output_tokens"),
                cache_read_tokens: read("cache_read_input_tokens"),
                cache_write_tokens: read("cache_creation_input_tokens"),
            };
            if !value["structured_output"].is_null() {
                parsed.structured = Some(value["structured_output"].clone());
            }
            if parsed.model.is_none()
                && let Some(models) = value["modelUsage"].as_object()
                && let Some(model) = models.keys().next()
            {
                parsed.model = Some(model.clone());
            }
        }
        _ => {}
    }
    emits
}
