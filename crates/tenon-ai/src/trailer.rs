//! The optional `Assisted-by:` trailer, for projects that ask contributors to disclose AI
//! help. Off by default; the UI decides when to add it.

use crate::output::is_trailer;

/// The trailer's name.
pub const ASSISTED_BY: &str = "Assisted-by";

/// The trailer's value: `tool:model`, or `tool` when the model is not known
/// (`Claude Code:haiku`, `Ollama:qwen3:8b`).
pub fn assisted_by_value(tool: &str, model: Option<&str>) -> String {
    match model.map(str::trim).filter(|m| !m.is_empty()) {
        Some(model) => format!("{}:{model}", tool.trim()),
        None => tool.trim().to_owned(),
    }
}

/// `message` with an `Assisted-by: <value>` trailer: added to the message's trailer block
/// when it ends with one, else after a blank line. A message that already has the same
/// trailer is returned unchanged.
pub fn add_assisted_by(message: &str, value: &str) -> String {
    let message = message.trim_end();
    let trailer = format!("{ASSISTED_BY}: {}", value.trim());
    if message.lines().any(|line| line.trim() == trailer) {
        return message.to_owned();
    }
    if message.is_empty() {
        return trailer;
    }
    let paragraphs: Vec<&str> = message.split("\n\n").collect();
    let ends_with_trailers = paragraphs.len() > 1
        && paragraphs
            .last()
            .is_some_and(|last| last.lines().all(|line| is_trailer(line.trim_end())));
    if ends_with_trailers {
        format!("{message}\n{trailer}")
    } else {
        format!("{message}\n\n{trailer}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adds_after_a_blank_line_or_to_the_trailer_block() {
        let value = assisted_by_value("Claude Code", Some("haiku"));
        assert_eq!(value, "Claude Code:haiku");
        assert_eq!(
            add_assisted_by("Fix it\n", &value),
            "Fix it\n\nAssisted-by: Claude Code:haiku"
        );
        assert_eq!(
            add_assisted_by(
                "Fix it\n\nBody.\n\nSigned-off-by: A <a@example.com>",
                &value
            ),
            "Fix it\n\nBody.\n\nSigned-off-by: A <a@example.com>\nAssisted-by: Claude Code:haiku"
        );
        let once = add_assisted_by("Fix it", &value);
        assert_eq!(add_assisted_by(&once, &value), once);
        assert_eq!(assisted_by_value("Ollama", None), "Ollama");
    }
}
