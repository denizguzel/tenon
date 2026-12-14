//! Turning what a model wrote into a commit message: reasoning, code fences, quotes,
//! labels and chatter removed, subject and body split, the body wrapped.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Where commit message bodies are wrapped.
pub const BODY_WIDTH: usize = 72;

/// A commit message in two parts.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommitMessage {
    pub subject: String,
    /// Empty when there is no body.
    #[serde(default)]
    pub body: String,
}

impl CommitMessage {
    /// The whole message: the subject, then a blank line and the body when there is one.
    pub fn to_text(&self) -> String {
        if self.body.is_empty() {
            self.subject.clone()
        } else {
            format!("{}\n\n{}", self.subject, self.body)
        }
    }

    pub fn is_empty(&self) -> bool {
        self.subject.is_empty() && self.body.is_empty()
    }
}

/// Reads a commit message out of a model's answer. Works on a partial answer as well, so
/// the UI can show streamed text as it arrives.
pub fn parse_commit(text: &str) -> CommitMessage {
    let text = strip_think(text);
    let text = unfence(&text);
    let mut lines: Vec<String> = text.lines().map(|l| l.trim_end().to_owned()).collect();
    drop_preamble(&mut lines);
    let text = unquote(lines.join("\n").trim());
    let mut paragraphs = split_paragraphs(&text);
    drop_chatter(&mut paragraphs);

    let mut lines = paragraphs
        .join("\n\n")
        .lines()
        .map(str::to_owned)
        .collect::<Vec<_>>();
    while lines.first().is_some_and(|l| l.trim().is_empty()) {
        lines.remove(0);
    }
    let Some(first) = lines.first() else {
        return CommitMessage::default();
    };
    let subject = clean_subject(first);
    let body_lines: Vec<String> = lines[1..]
        .iter()
        .filter(|line| !is_body_label(line))
        .cloned()
        .collect();
    let body = body_lines.join("\n");
    CommitMessage {
        subject,
        body: wrap_body(body.trim_matches('\n').trim_end(), BODY_WIDTH),
    }
}

/// Reads several messages: the JSON `{"candidates": [{"subject", "body"}]}` asked for by
/// [`crate::CommitAsk::Candidates`], or, when the model wrote prose instead, numbered
/// paragraphs or blocks separated by `---`.
pub fn parse_candidates(text: &str) -> Vec<CommitMessage> {
    if let Some(value) = parse_json_answer(text)
        && let Some(items) = value["candidates"].as_array()
    {
        return items
            .iter()
            .filter_map(|item| {
                let subject = item["subject"].as_str()?;
                let body = item["body"].as_str().unwrap_or_default();
                let message = parse_commit(&format!("{subject}\n\n{body}"));
                (!message.is_empty()).then_some(message)
            })
            .collect();
    }
    let text = strip_think(text);
    let mut blocks: Vec<String> = Vec::new();
    let mut current = String::new();
    for line in text.lines() {
        let trimmed = line.trim();
        let numbered = candidate_number(trimmed);
        if trimmed == "---" || numbered.is_some() {
            if !current.trim().is_empty() {
                blocks.push(std::mem::take(&mut current));
            }
            current.clear();
            if let Some(rest) = numbered
                && !rest.is_empty()
            {
                current.push_str(rest);
                current.push('\n');
            }
            continue;
        }
        current.push_str(line);
        current.push('\n');
    }
    if !current.trim().is_empty() {
        blocks.push(current);
    }
    blocks
        .iter()
        .map(|block| parse_commit(block))
        .filter(|message| !message.is_empty())
        .collect()
}

/// `1. text`, `2) text`, `Option 3: text`: the text after the number.
fn candidate_number(line: &str) -> Option<&str> {
    let line = line.trim_start_matches(['*', '#', ' ']);
    let rest = line
        .strip_prefix("Option ")
        .or_else(|| line.strip_prefix("Candidate "))
        .unwrap_or(line);
    let digits = rest.chars().take_while(char::is_ascii_digit).count();
    if digits == 0 || digits > 2 {
        return None;
    }
    let after = &rest[digits..];
    let after = after
        .strip_prefix('.')
        .or_else(|| after.strip_prefix(')'))
        .or_else(|| after.strip_prefix(':'))?;
    Some(after.trim_start_matches(['*', ' ']).trim())
}

/// JSON in an answer, fenced or with words around it.
pub fn parse_json_answer(text: &str) -> Option<Value> {
    let text = unfence(&strip_think(text));
    let start = text.find('{')?;
    let end = text.rfind('}')?;
    serde_json::from_str(text.get(start..=end)?).ok()
}

const THINK_TAGS: [(&str, &str); 2] = [("<think>", "</think>"), ("<thinking>", "</thinking>")];

/// Removes a leading reasoning block (`<think>...</think>`), also an unfinished one.
fn strip_think(text: &str) -> String {
    let trimmed = text.trim_start();
    for (open, close) in THINK_TAGS {
        if let Some(rest) = trimmed.strip_prefix(open) {
            return match rest.find(close) {
                Some(end) => rest[end + close.len()..].trim_start().to_owned(),
                None => String::new(),
            };
        }
        if open.starts_with(trimmed) && !trimmed.is_empty() {
            return String::new();
        }
    }
    text.to_owned()
}

/// Hides a leading reasoning block (`<think>...</think>`) while text streams in.
#[derive(Debug, Default)]
pub struct ThinkFilter {
    state: ThinkState,
    buffer: String,
    close: &'static str,
}

#[derive(Debug, Default, PartialEq, Eq)]
enum ThinkState {
    /// Nothing but white space yet: a reasoning block may still start.
    #[default]
    Start,
    Inside,
    /// After a reasoning block: white space is dropped until the answer starts.
    After,
    Pass,
}

impl ThinkFilter {
    /// Takes the next piece; returns what can be shown of it.
    pub fn push(&mut self, piece: &str) -> String {
        self.buffer.push_str(piece);
        let mut out = String::new();
        loop {
            match self.state {
                ThinkState::Start => {
                    let trimmed = self.buffer.trim_start();
                    if trimmed.is_empty() {
                        return out;
                    }
                    if let Some((open, close)) = THINK_TAGS
                        .iter()
                        .find(|(open, _)| trimmed.starts_with(open))
                    {
                        self.buffer = trimmed[open.len()..].to_owned();
                        self.close = close;
                        self.state = ThinkState::Inside;
                        continue;
                    }
                    if THINK_TAGS.iter().any(|(open, _)| open.starts_with(trimmed)) {
                        return out;
                    }
                    self.state = ThinkState::Pass;
                }
                ThinkState::Inside => match self.buffer.find(self.close) {
                    Some(end) => {
                        self.buffer = self.buffer[end + self.close.len()..].to_owned();
                        self.state = ThinkState::After;
                    }
                    None => {
                        // Keep what could be the start of the closing tag.
                        let keep = self.close.len() - 1;
                        let mut cut = self.buffer.len().saturating_sub(keep);
                        while !self.buffer.is_char_boundary(cut) {
                            cut -= 1;
                        }
                        self.buffer.drain(..cut);
                        return out;
                    }
                },
                ThinkState::After => {
                    let trimmed = self.buffer.trim_start();
                    if trimmed.is_empty() {
                        self.buffer.clear();
                        return out;
                    }
                    self.buffer = trimmed.to_owned();
                    self.state = ThinkState::Pass;
                }
                ThinkState::Pass => {
                    out.push_str(&self.buffer);
                    self.buffer.clear();
                    return out;
                }
            }
        }
    }

    /// Ends the stream; returns what was held back.
    pub fn finish(&mut self) -> String {
        match self.state {
            ThinkState::Start | ThinkState::Pass => std::mem::take(&mut self.buffer),
            ThinkState::Inside | ThinkState::After => {
                self.buffer.clear();
                String::new()
            }
        }
    }
}

/// The inside of a code fence, when the answer is (or starts with) one.
fn unfence(text: &str) -> String {
    let trimmed = text.trim();
    let lines: Vec<&str> = trimmed.lines().collect();
    let Some(open) = lines.iter().position(|l| l.trim_start().starts_with("```")) else {
        return trimmed.to_owned();
    };
    // Only text before the fence that reads like a preamble may be dropped.
    let before = lines[..open].join("\n");
    if !before.trim().is_empty() && !looks_like_preamble(before.trim()) {
        return trimmed.to_owned();
    }
    let inner: Vec<&str> = lines[open + 1..]
        .iter()
        .take_while(|l| !l.trim_start().starts_with("```"))
        .copied()
        .collect();
    inner.join("\n")
}

fn looks_like_preamble(line: &str) -> bool {
    let lower = line.trim().trim_matches('*').to_lowercase();
    let lower = lower.trim();
    lower.ends_with(':')
        && lower.len() < 100
        && (lower.starts_with("here")
            || lower.starts_with("sure")
            || lower.starts_with("certainly")
            || lower.contains("commit message")
            || lower == "subject:"
            || lower == "message:")
}

fn drop_preamble(lines: &mut Vec<String>) {
    loop {
        while lines.first().is_some_and(|l| l.trim().is_empty()) {
            lines.remove(0);
        }
        match lines.first() {
            Some(first) if looks_like_preamble(first) => {
                lines.remove(0);
            }
            _ => return,
        }
    }
}

/// Removes quotes around the whole message.
fn unquote(text: &str) -> String {
    for (open, close) in [
        ("\"", "\""),
        ("'", "'"),
        ("`", "`"),
        ("\u{201c}", "\u{201d}"),
    ] {
        if text.len() > open.len() + close.len()
            && let Some(inner) = text.strip_prefix(open).and_then(|t| t.strip_suffix(close))
            && !inner.contains(open)
        {
            return inner.trim().to_owned();
        }
    }
    text.to_owned()
}

fn split_paragraphs(text: &str) -> Vec<String> {
    let mut paragraphs = Vec::new();
    let mut current: Vec<&str> = Vec::new();
    for line in text.lines() {
        if line.trim().is_empty() {
            if !current.is_empty() {
                paragraphs.push(current.join("\n"));
                current.clear();
            }
        } else {
            current.push(line);
        }
    }
    if !current.is_empty() {
        paragraphs.push(current.join("\n"));
    }
    paragraphs
}

/// Drops paragraphs after the message that talk to the user instead of describing the
/// change.
fn drop_chatter(paragraphs: &mut Vec<String>) {
    const OPENERS: [&str; 12] = [
        "let me know",
        "i hope",
        "feel free",
        "this commit message",
        "this message",
        "the commit message",
        "note:",
        "explanation:",
        "would you like",
        "if you want",
        "if you'd like",
        "alternatively",
    ];
    while paragraphs.len() > 1 {
        let last = paragraphs
            .last()
            .map(|p| p.trim().trim_matches('*').to_lowercase());
        match last {
            Some(last) if OPENERS.iter().any(|opener| last.starts_with(opener)) => {
                paragraphs.pop();
            }
            _ => return,
        }
    }
}

fn clean_subject(line: &str) -> String {
    let mut subject = line.trim();
    subject = subject.trim_start_matches('#').trim_start();
    for label in [
        "subject:",
        "title:",
        "commit message:",
        "**subject:**",
        "**title:**",
    ] {
        if subject.len() > label.len()
            && subject.is_char_boundary(label.len())
            && subject[..label.len()].eq_ignore_ascii_case(label)
        {
            subject = subject[label.len()..].trim_start();
        }
    }
    if subject.len() > 4 && subject.starts_with("**") && subject.ends_with("**") {
        subject = &subject[2..subject.len() - 2];
    }
    unquote(subject.trim())
}

fn is_body_label(line: &str) -> bool {
    let lower = line.trim().trim_matches('*').to_ascii_lowercase();
    lower == "body:" || lower == "description:"
}

/// Wraps the lines of `body` longer than `width` at spaces. Lines that are indented
/// (code), trailers (`Signed-off-by: ...`) and words longer than the width (URLs) are
/// left as they are; list items keep their hanging indent.
pub fn wrap_body(body: &str, width: usize) -> String {
    let mut out: Vec<String> = Vec::new();
    for line in body.lines() {
        if line.chars().count() <= width
            || line.starts_with(' ')
            || line.starts_with('\t')
            || is_trailer(line)
        {
            out.push(line.to_owned());
            continue;
        }
        let indent = list_indent(line);
        let mut current = String::new();
        for word in line.split(' ').filter(|w| !w.is_empty()) {
            let extra = if current.is_empty() { 0 } else { 1 };
            if !current.is_empty() && current.chars().count() + extra + word.chars().count() > width
            {
                out.push(std::mem::take(&mut current));
                current = " ".repeat(indent);
            }
            if !current.is_empty() && !current.chars().all(|c| c == ' ') {
                current.push(' ');
            }
            current.push_str(word);
        }
        if !current.trim().is_empty() {
            out.push(current);
        }
    }
    out.join("\n")
}

/// The width of a list marker (`- `, `* `, `12. `), 0 for other lines.
fn list_indent(line: &str) -> usize {
    if line.starts_with("- ") || line.starts_with("* ") {
        return 2;
    }
    let digits = line.chars().take_while(char::is_ascii_digit).count();
    if digits > 0 && line[digits..].starts_with(". ") {
        return digits + 2;
    }
    0
}

/// `Token-Name: value`, the form of git trailers.
pub(crate) fn is_trailer(line: &str) -> bool {
    let Some((key, value)) = line.split_once(": ") else {
        return false;
    };
    !key.is_empty()
        && !value.trim().is_empty()
        && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        && key.chars().next().is_some_and(|c| c.is_ascii_uppercase())
        && key.contains('-')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn msg(subject: &str, body: &str) -> CommitMessage {
        CommitMessage {
            subject: subject.into(),
            body: body.into(),
        }
    }

    #[test]
    fn plain_message() {
        assert_eq!(
            parse_commit("Fix the retry loop\n\nIt retried forever.\n"),
            msg("Fix the retry loop", "It retried forever.")
        );
    }

    #[test]
    fn fences_preamble_and_chatter() {
        let text = "Here is the commit message:\n\n```text\nfeat(ui): add a sparkle button\n\nIt writes the message.\n```\n\nLet me know if you want changes.";
        assert_eq!(
            parse_commit(text),
            msg("feat(ui): add a sparkle button", "It writes the message.")
        );
        let text = "Add retries\n\nBackoff doubles each time.\n\nThis commit message follows the repository's style.";
        assert_eq!(
            parse_commit(text),
            msg("Add retries", "Backoff doubles each time.")
        );
    }

    #[test]
    fn quotes_labels_and_think() {
        assert_eq!(
            parse_commit("\"Update the docs\""),
            msg("Update the docs", "")
        );
        assert_eq!(
            parse_commit(
                "<think>\nThe diff adds X.\n</think>\n\nSubject: Add X\n\nBody:\nBecause Y."
            ),
            msg("Add X", "Because Y.")
        );
        assert_eq!(
            parse_commit("<think>still thinking"),
            CommitMessage::default()
        );
        assert_eq!(
            parse_commit("**Fix the parser**"),
            msg("Fix the parser", "")
        );
        assert_eq!(parse_commit("# Fix the parser"), msg("Fix the parser", ""));
    }

    #[test]
    fn partial_answers() {
        assert_eq!(parse_commit("```\nfix: handle"), msg("fix: handle", ""));
        assert_eq!(parse_commit("Fix it\n\nBecause"), msg("Fix it", "Because"));
        assert_eq!(parse_commit(""), CommitMessage::default());
    }

    #[test]
    fn a_fence_inside_the_body_is_kept() {
        let text = "Document the config\n\nExample:\n```\nkey = 1\n```";
        assert_eq!(parse_commit(text).body, "Example:\n```\nkey = 1\n```");
    }

    #[test]
    fn wraps_long_lines_only() {
        let long = "word ".repeat(20);
        let wrapped = wrap_body(long.trim(), 24);
        assert!(wrapped.lines().all(|l| l.len() <= 24), "{wrapped}");
        assert_eq!(
            wrap_body("short\n\n  indented code that is very long indeed", 10),
            "short\n\n  indented code that is very long indeed"
        );
        let list = wrap_body("- one two three four five six", 12);
        assert_eq!(list, "- one two\n  three four\n  five six");
        let url = "See https://example.com/a/very/long/path/that/does/not/fit";
        assert_eq!(
            wrap_body(url, 20),
            "See\nhttps://example.com/a/very/long/path/that/does/not/fit"
        );
        let trailer = "Co-authored-by: Someone With A Very Long Name <someone@example.com>";
        assert_eq!(wrap_body(trailer, 20), trailer);
    }

    #[test]
    fn candidates_from_json_or_prose() {
        let json = "```json\n{\"candidates\": [{\"subject\": \"Add A\", \"body\": \"\"}, {\"subject\": \"feat: add A\", \"body\": \"Details.\"}]}\n```";
        assert_eq!(
            parse_candidates(json),
            vec![msg("Add A", ""), msg("feat: add A", "Details.")]
        );
        let prose = "1. Add A\n\n2. Add the A feature\n\nWith details.\n\n3) feat: A";
        assert_eq!(
            parse_candidates(prose),
            vec![
                msg("Add A", ""),
                msg("Add the A feature", "With details."),
                msg("feat: A", "")
            ]
        );
        assert_eq!(parse_candidates("Only one"), vec![msg("Only one", "")]);
    }

    #[test]
    fn think_filter_streams() {
        let mut filter = ThinkFilter::default();
        let pieces = ["  <thi", "nk>reason", "ing</th", "ink>\n\n", "Add", " X"];
        let shown: String = pieces.iter().map(|p| filter.push(p)).collect();
        assert_eq!(shown + &filter.finish(), "Add X");

        let mut filter = ThinkFilter::default();
        let shown: String = ["<", "b>", "old"].iter().map(|p| filter.push(p)).collect();
        assert_eq!(shown + &filter.finish(), "<b>old");

        let mut filter = ThinkFilter::default();
        assert_eq!(filter.push("Fix "), "Fix ");
        assert_eq!(filter.push("<think>"), "<think>");
    }
}
