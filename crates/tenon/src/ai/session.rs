//! A generation in the commit box: the text as it streams in, and what a follow-up
//! ("Shorter", "More detail") builds on.

use std::time::Duration;

use tenon_ai::{AssistantTurn, CommitAsk, CommitPrompt, Request, commit_request};
use tenon_model::AiProvider;

/// The subject and description to show while an answer streams in: the first line, then
/// the rest without the blank line between them.
pub(crate) fn split_streamed(text: &str) -> (String, String) {
    let text = text.trim_start();
    // Models told not to sometimes still open with a code fence; leave it out of view.
    let text = text.strip_prefix("```").map_or(text, |rest| {
        rest.split_once('\n').map_or("", |(_, rest)| rest)
    });
    match text.split_once('\n') {
        Some((subject, rest)) => (
            subject.trim().to_owned(),
            rest.trim_start_matches(['\n', '\r'])
                .trim_end()
                .trim_end_matches("```")
                .trim_end()
                .to_owned(),
        ),
        None => (text.trim().to_owned(), String::new()),
    }
}

/// The request and answer a follow-up continues from. When the commit box still holds
/// the last answer, that conversation; otherwise (nothing generated yet, or the user
/// changed the text) a first request whose answer is what the box holds now, so
/// "Shorter" works on the user's own text too. `None` when the box is empty.
pub(crate) fn follow_up_base(
    last: Option<(&Request, &AssistantTurn, &str)>,
    prompt: &CommitPrompt<'_>,
    box_text: &str,
) -> Option<(Request, AssistantTurn)> {
    let box_text = box_text.trim();
    if let Some((request, answer, shown)) = last
        && shown.trim() == box_text
        && !box_text.is_empty()
    {
        return Some((request.clone(), answer.clone()));
    }
    if box_text.is_empty() {
        return None;
    }
    let without_note = CommitPrompt {
        note: "",
        ..*prompt
    };
    Some((
        commit_request(&without_note, CommitAsk::Generate),
        AssistantTurn {
            text: without_assisted_by(box_text).to_owned(),
            raw: None,
        },
    ))
}

/// `message` without the `Assisted-by:` trailers Tenon adds, so that the model is not
/// shown them as part of its own answer.
fn without_assisted_by(message: &str) -> &str {
    let mut rest = message.trim_end();
    while let Some((before, last)) = rest.rsplit_once('\n') {
        if !last
            .trim_start()
            .to_ascii_lowercase()
            .starts_with("assisted-by:")
        {
            break;
        }
        rest = before.trim_end();
    }
    rest
}

/// What the footer under the commit box says about the last generation.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RunSummary {
    pub(crate) provider: AiProvider,
    /// The model that answered, else the one asked for.
    pub(crate) model: Option<String>,
    pub(crate) elapsed: Duration,
    pub(crate) cost_usd: Option<f64>,
    /// Files whose diff was not sent, or not in full.
    pub(crate) left_out: usize,
    /// Values masked as possible secrets.
    pub(crate) masked: usize,
}

#[cfg(test)]
mod tests {
    use super::*;
    use tenon_ai::CommitStyle;
    use tenon_model::CommitContext;

    #[test]
    fn splits_subject_and_description_while_streaming() {
        assert_eq!(split_streamed(""), (String::new(), String::new()));
        assert_eq!(split_streamed("Fix the"), ("Fix the".into(), String::new()));
        assert_eq!(
            split_streamed("Fix the retry\n"),
            ("Fix the retry".into(), String::new())
        );
        assert_eq!(
            split_streamed("\nFix the retry\n\nIt waited"),
            ("Fix the retry".into(), "It waited".into())
        );
        assert_eq!(
            split_streamed("```\nFix it\n\nBody\n```"),
            ("Fix it".into(), "Body".into())
        );
    }

    #[test]
    fn follow_ups_continue_the_last_answer_or_the_text_in_the_box() {
        let context = CommitContext::default();
        let style = CommitStyle::default();
        let prompt = CommitPrompt {
            context: &context,
            instructions: "",
            note: "my note",
            style: &style,
            effort: None,
        };
        assert_eq!(follow_up_base(None, &prompt, "  "), None);

        let (request, answer) = follow_up_base(None, &prompt, "Typed by hand").unwrap();
        assert_eq!(answer.text, "Typed by hand");
        assert_eq!(answer.raw, None);
        let first = commit_request(&prompt, CommitAsk::Generate);
        assert_ne!(request, first, "the user's text is the answer, not a note");

        let last = AssistantTurn {
            text: "Fix it".into(),
            raw: Some(serde_json::json!([{"type": "text"}])),
        };
        let (again, kept) =
            follow_up_base(Some((&first, &last, "Fix it\n")), &prompt, "Fix it").unwrap();
        assert_eq!(again, first);
        assert_eq!(kept, last);
        let (_, edited) =
            follow_up_base(Some((&first, &last, "Fix it")), &prompt, "Fix it now").unwrap();
        assert_eq!(edited.text, "Fix it now");
        let (_, trailer_dropped) = follow_up_base(
            None,
            &prompt,
            "Fix it\n\nBecause.\n\nAssisted-by: Claude Code:haiku\n",
        )
        .unwrap();
        assert_eq!(trailer_dropped.text, "Fix it\n\nBecause.");
    }
}
