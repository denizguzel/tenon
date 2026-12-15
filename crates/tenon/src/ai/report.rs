//! The words for what a generation did: the footer line under the commit box and the
//! "What was sent" view (the request as sent, and every rule that left something out or
//! masked it).

use tenon_ai::{Request, Turn};
use tenon_model::{CommitContext, LeftOut, MaskedSource, SecretKind};

use super::session::RunSummary;
use crate::i18n::fl;

/// The footer's parts, joined with a middle dot: provider and model, time, cost when
/// known, files left out and values masked when there were any.
pub(crate) fn footer_text(summary: &RunSummary) -> String {
    let provider = crate::text::ai_provider(summary.provider);
    let mut parts = vec![match &summary.model {
        Some(model) => fl!(
            "ai-footer-model",
            provider = provider,
            model = model.as_str()
        ),
        None => provider,
    }];
    parts.push(fl!(
        "ai-footer-seconds",
        seconds = format!("{:.1}", summary.elapsed.as_secs_f64())
    ));
    if let Some(cost) = summary.cost_usd {
        parts.push(cost_text(cost));
    }
    if summary.left_out > 0 {
        parts.push(fl!("ai-footer-left-out", count = summary.left_out));
    }
    if summary.masked > 0 {
        parts.push(fl!("ai-footer-masked", count = summary.masked));
    }
    parts.join(" · ")
}

/// An estimated cost in USD: two significant digits below a cent.
pub(crate) fn cost_text(usd: f64) -> String {
    let amount = if usd <= 0.0 {
        "0".to_owned()
    } else if usd < 0.01 {
        // 0.0012 rather than 0.00
        let digits = (-usd.log10()).floor() as usize + 2;
        format!("{usd:.digits$}")
    } else {
        format!("{usd:.2}")
    };
    fl!("ai-cost", cost = amount)
}

/// One thing a rule did: what it applied to, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RuleLine {
    pub(crate) subject: String,
    pub(crate) reason: String,
}

/// Every file whose diff was not sent, or not in full, with the rule that decided it.
pub(crate) fn left_out_lines(context: &CommitContext) -> Vec<RuleLine> {
    context
        .files
        .iter()
        .filter_map(|file| {
            let reason = match file.left_out.as_ref()? {
                LeftOut::NeverSend {
                    pattern,
                    built_in: true,
                } => fl!(
                    "ai-left-out-never-send-built-in",
                    pattern = pattern.as_str()
                ),
                LeftOut::NeverSend {
                    pattern,
                    built_in: false,
                } => fl!("ai-left-out-never-send-user", pattern = pattern.as_str()),
                LeftOut::Binary => fl!("ai-left-out-binary"),
                LeftOut::Lockfile => fl!("ai-left-out-lockfile"),
                LeftOut::Generated => fl!("ai-left-out-generated"),
                LeftOut::Truncated { sent_lines } => {
                    fl!("ai-left-out-truncated", lines = u64::from(*sent_lines))
                }
                LeftOut::OverBudget => fl!("ai-left-out-over-budget"),
            };
            Some(RuleLine {
                subject: file.path.clone(),
                reason,
            })
        })
        .collect()
}

/// Every value masked as a possible secret: where it was and what it looked like.
pub(crate) fn masked_lines(context: &CommitContext) -> Vec<RuleLine> {
    context
        .masked
        .iter()
        .map(|masked| {
            let line = masked.line;
            let subject = match masked.source {
                MaskedSource::Diff if masked.removed => fl!(
                    "ai-masked-in-file-removed",
                    path = masked.path.as_str(),
                    line = line
                ),
                MaskedSource::Diff => {
                    fl!(
                        "ai-masked-in-file",
                        path = masked.path.as_str(),
                        line = line
                    )
                }
                MaskedSource::Instruction => fl!(
                    "ai-masked-in-file",
                    path = masked.path.as_str(),
                    line = line
                ),
                MaskedSource::AmendedMessage => fl!("ai-masked-in-amended", line = line),
                MaskedSource::RecentMessage { index } => fl!(
                    "ai-masked-in-recent",
                    number = u64::from(index).saturating_add(1),
                    line = line
                ),
            };
            let reason = match masked.kind {
                SecretKind::PrivateKey => fl!("ai-secret-private-key"),
                SecretKind::Token => fl!("ai-secret-token"),
                SecretKind::Assignment => fl!("ai-secret-assignment"),
                SecretKind::HighEntropy => fl!("ai-secret-high-entropy"),
            };
            RuleLine { subject, reason }
        })
        .collect()
}

/// A part of a request as sent, with what it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RequestPart {
    pub(crate) label: String,
    pub(crate) text: String,
}

/// The request as the provider gets it: the system prompt, then every turn.
pub(crate) fn request_parts(request: &Request) -> Vec<RequestPart> {
    let mut parts = vec![RequestPart {
        label: fl!("ai-sent-system"),
        text: request.system.clone(),
    }];
    for turn in &request.turns {
        parts.push(match turn {
            Turn::User(blocks) => RequestPart {
                label: fl!("ai-sent-user"),
                text: blocks
                    .iter()
                    .map(|block| block.text.trim_end())
                    .collect::<Vec<_>>()
                    .join("\n\n"),
            },
            Turn::Assistant(answer) => RequestPart {
                label: fl!("ai-sent-assistant"),
                text: answer.text.clone(),
            },
        });
    }
    parts
}

/// [`request_parts`] as one text, for the clipboard.
pub(crate) fn request_plain_text(request: &Request) -> String {
    request_parts(request)
        .into_iter()
        .map(|part| format!("=== {} ===\n{}\n", part.label, part.text.trim_end()))
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use tenon_ai::{AssistantTurn, UserBlock};
    use tenon_model::{AiProvider, ContextChange, ContextFile, MaskedSecret};

    #[test]
    fn footer_lists_what_is_known() {
        let mut summary = RunSummary {
            provider: AiProvider::Anthropic,
            model: Some("claude-haiku-5-5".into()),
            elapsed: Duration::from_millis(1440),
            cost_usd: Some(0.00123),
            left_out: 1,
            masked: 2,
        };
        assert_eq!(
            footer_text(&summary),
            "Claude API: claude-haiku-5-5 · 1.4 s · ~$0.0012 · 1 file left out · 2 values masked"
        );
        summary.model = None;
        summary.cost_usd = None;
        summary.left_out = 0;
        summary.masked = 0;
        assert_eq!(footer_text(&summary), "Claude API · 1.4 s");
        assert_eq!(cost_text(0.031), "~$0.03");
        assert_eq!(cost_text(0.0), "~$0");
    }

    #[test]
    fn rules_name_each_file_and_value() {
        let file = |path: &str, left_out| ContextFile {
            path: path.into(),
            old_path: None,
            change: ContextChange::Modified,
            added_lines: 1,
            removed_lines: 0,
            left_out,
        };
        let context = CommitContext {
            files: vec![
                file("src/a.rs", None),
                file("Cargo.lock", Some(LeftOut::Lockfile)),
                file(
                    ".env",
                    Some(LeftOut::NeverSend {
                        pattern: ".env*".into(),
                        built_in: true,
                    }),
                ),
            ],
            masked: vec![MaskedSecret {
                source: MaskedSource::Diff,
                path: "src/a.rs".into(),
                line: 12,
                kind: SecretKind::Token,
                removed: false,
            }],
            ..CommitContext::default()
        };
        let left = left_out_lines(&context);
        assert_eq!(left.len(), 2);
        assert_eq!(left[0].subject, "Cargo.lock");
        assert!(left[1].reason.contains(".env*"));
        let masked = masked_lines(&context);
        assert_eq!(masked[0].subject, "src/a.rs, line 12");
    }

    #[test]
    fn request_parts_follow_the_turns() {
        let request = Request {
            system: "sys".into(),
            turns: vec![
                Turn::User(vec![UserBlock::cached("a\n"), UserBlock::new("b")]),
                Turn::Assistant(AssistantTurn {
                    text: "answer".into(),
                    raw: None,
                }),
                Turn::User(vec![UserBlock::new("shorter")]),
            ],
            max_output_tokens: 10,
            effort: None,
            schema: None,
        };
        let parts = request_parts(&request);
        assert_eq!(parts.len(), 4);
        assert_eq!(parts[1].text, "a\n\nb");
        assert_eq!(parts[2].text, "answer");
        assert!(request_plain_text(&request).starts_with("=== System prompt ===\nsys\n"));
    }
}
