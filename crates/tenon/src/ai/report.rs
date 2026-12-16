//! The words for what a generation did: the footer line under the commit box and the
//! "What was sent" view (the request as sent in sections, the facts line, the outcome
//! sentences, the staged diff per file and every rule that left something out or masked
//! it).

use std::ops::Range;

use tenon_ai::{Request, SectionKind, Turn, estimate_tokens, request_sections};
use tenon_model::{CommitContext, ContextChange, LeftOut, MaskedSecret, MaskedSource, SecretKind};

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

/// A row of the "What was sent" dialog: a section of the request, or one of the two rows
/// about what was held back, which are not part of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum SectionId {
    Request(SectionKind),
    LeftOut,
    Masked,
}

/// A row with its text and size.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SentSection {
    pub(crate) id: SectionId,
    pub(crate) title: String,
    /// What the request holds in this section, exactly; `None` for the rows that are not in
    /// the request ([`SectionId::LeftOut`], [`SectionId::Masked`]).
    pub(crate) text: Option<String>,
    /// The section's estimated size (see [`estimate_tokens`]); 0 when it is not sent.
    pub(crate) tokens: u32,
    /// How many things it holds, for the pill after its name.
    pub(crate) count: Option<usize>,
}

fn section_title(kind: SectionKind) -> String {
    match kind {
        SectionKind::System => fl!("ai-sent-system"),
        SectionKind::Style => fl!("ai-sent-section-style"),
        SectionKind::RecentMessages => fl!("ai-sent-section-recent"),
        SectionKind::RepoInstructions => fl!("ai-sent-section-repo-instructions"),
        SectionKind::UserInstructions => fl!("ai-sent-section-user-instructions"),
        SectionKind::Change => fl!("ai-sent-section-diff"),
        SectionKind::Task => fl!("ai-sent-section-task"),
        SectionKind::FollowUp => fl!("ai-sent-section-follow-up"),
        SectionKind::Answer => fl!("ai-sent-assistant"),
        SectionKind::Other => fl!("ai-sent-user"),
    }
}

/// How many commit subjects a `<recent_messages>` section lists.
fn recent_subjects(text: &str) -> usize {
    text.lines()
        .skip_while(|line| !line.starts_with("subjects, newest first"))
        .skip(1)
        .take_while(|line| line.starts_with("- "))
        .count()
}

/// The rows of the dialog: the request section by section in the order it was sent, then
/// what was left out and what was masked when there is any.
pub(crate) fn sent_sections(request: &Request, context: &CommitContext) -> Vec<SentSection> {
    let mut rows: Vec<SentSection> = request_sections(request)
        .into_iter()
        .map(|section| {
            let count = match section.kind {
                SectionKind::RecentMessages => Some(recent_subjects(&section.text)),
                SectionKind::RepoInstructions => Some(
                    section
                        .text
                        .lines()
                        .filter(|line| line.starts_with("<repository_instructions "))
                        .count(),
                ),
                SectionKind::Change => Some(context.files.len()),
                _ => None,
            };
            SentSection {
                id: SectionId::Request(section.kind),
                title: section_title(section.kind),
                tokens: estimate_tokens(&section.text),
                text: Some(section.text),
                count,
            }
        })
        .collect();
    let left_out = context
        .files
        .iter()
        .filter(|f| f.left_out.is_some())
        .count();
    if left_out > 0 {
        rows.push(SentSection {
            id: SectionId::LeftOut,
            title: fl!("ai-sent-section-left-out"),
            text: None,
            tokens: 0,
            count: Some(left_out),
        });
    }
    if !context.masked.is_empty() {
        rows.push(SentSection {
            id: SectionId::Masked,
            title: fl!("ai-sent-section-masked"),
            text: None,
            tokens: 0,
            count: Some(context.masked.len()),
        });
    }
    rows
}

/// Why a file's diff was not sent in full, without the details.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LeftOutKind {
    NeverSend,
    Binary,
    Lockfile,
    Generated,
    Truncated,
    OverBudget,
}

impl LeftOutKind {
    pub(crate) fn of(left_out: &LeftOut) -> Self {
        match left_out {
            LeftOut::NeverSend { .. } => Self::NeverSend,
            LeftOut::Binary => Self::Binary,
            LeftOut::Lockfile => Self::Lockfile,
            LeftOut::Generated => Self::Generated,
            LeftOut::Truncated { .. } => Self::Truncated,
            LeftOut::OverBudget => Self::OverBudget,
        }
    }

    /// The kind in a list, in lower case: "lockfile, binary".
    fn name(self) -> String {
        match self {
            Self::NeverSend => fl!("ai-sent-kind-never-send"),
            Self::Binary => fl!("ai-sent-kind-binary"),
            Self::Lockfile => fl!("ai-sent-kind-lockfile"),
            Self::Generated => fl!("ai-sent-kind-generated"),
            Self::Truncated => fl!("ai-sent-kind-truncated"),
            Self::OverBudget => fl!("ai-sent-kind-over-budget"),
        }
    }
}

/// How much of the diff budget a request used, when the diff had to be cut to fit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct DiffCut {
    /// Estimated tokens of the diff text sent (bytes / 4, how the budget counts them).
    pub(crate) used: u32,
    /// The diff's token budget.
    pub(crate) limit: u32,
}

/// The numbers the dialog's header and sentences are made of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Overview {
    /// Files of the commit.
    pub(crate) staged: usize,
    /// Files whose diff was not sent, or not in full.
    pub(crate) left_out: usize,
    /// The reasons among them, each once, in the order they first appear.
    pub(crate) kinds: Vec<LeftOutKind>,
    /// Values replaced as possible secrets.
    pub(crate) masked: usize,
    /// The whole request's estimated size.
    pub(crate) tokens: u32,
    /// The whole request's length in characters.
    pub(crate) characters: usize,
    /// Set when a file was cut or reduced to its name to fit the diff budget.
    pub(crate) cut: Option<DiffCut>,
}

/// Counts what `sections` and `context` say. `budget_tokens` is what the request allowed
/// for the diff.
pub(crate) fn overview(
    context: &CommitContext,
    sections: &[SentSection],
    budget_tokens: u32,
) -> Overview {
    let mut kinds = Vec::new();
    let mut left_out = 0;
    let mut cut = false;
    for left in context.files.iter().filter_map(|f| f.left_out.as_ref()) {
        left_out += 1;
        let kind = LeftOutKind::of(left);
        if !kinds.contains(&kind) {
            kinds.push(kind);
        }
        cut |= matches!(kind, LeftOutKind::Truncated | LeftOutKind::OverBudget);
    }
    let texts = sections.iter().filter_map(|s| s.text.as_deref());
    Overview {
        staged: context.files.len(),
        left_out,
        kinds,
        masked: context.masked.len(),
        tokens: sections
            .iter()
            .map(|s| s.tokens)
            .fold(0, u32::saturating_add),
        characters: texts.map(|text| text.chars().count()).sum(),
        cut: cut.then(|| DiffCut {
            used: u32::try_from(context.diff.len().div_ceil(4)).unwrap_or(u32::MAX),
            limit: budget_tokens,
        }),
    }
}

/// The facts line under the title: provider and model, size, characters, time and cost
/// (when known).
pub(crate) fn facts(summary: &RunSummary, overview: &Overview) -> Vec<String> {
    let provider = crate::text::ai_provider(summary.provider);
    let mut facts = vec![match &summary.model {
        Some(model) => fl!(
            "ai-sent-fact-model",
            provider = provider,
            model = model.as_str()
        ),
        None => provider,
    }];
    facts.push(fl!(
        "ai-sent-fact-tokens",
        tokens = u64::from(overview.tokens)
    ));
    facts.push(fl!(
        "ai-sent-fact-characters",
        count = u64::try_from(overview.characters).unwrap_or(u64::MAX)
    ));
    facts.push(fl!(
        "ai-footer-seconds",
        seconds = format!("{:.1}", summary.elapsed.as_secs_f64())
    ));
    if let Some(cost) = summary.cost_usd {
        facts.push(cost_text(cost));
    }
    facts
}

/// The icon of an [`Outcome`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OutcomeMark {
    Shield,
    Prohibit,
    EyeSlash,
    Check,
}

/// One sentence of the privacy outcome.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Outcome {
    pub(crate) mark: OutcomeMark,
    /// Something was held back (drawn in the warning tone), as opposed to nothing.
    pub(crate) warn: bool,
    pub(crate) text: String,
    /// A muted line under the sentence.
    pub(crate) detail: Option<String>,
    /// The row a "Show" link opens.
    pub(crate) show: Option<SectionId>,
}

/// What the dialog says about privacy: only staged changes were sent, what was left out or
/// reduced, and what was masked. Always three sentences.
pub(crate) fn outcomes(overview: &Overview) -> Vec<Outcome> {
    let staged = Outcome {
        mark: OutcomeMark::Shield,
        warn: false,
        text: fl!("ai-sent-staged", count = overview.staged),
        detail: Some(fl!("ai-sent-staged-why")),
        show: None,
    };
    let left_out = if overview.left_out == 0 {
        Outcome {
            mark: OutcomeMark::Check,
            warn: false,
            text: fl!("ai-sent-none-left-out"),
            detail: None,
            show: None,
        }
    } else {
        let kinds = overview
            .kinds
            .iter()
            .map(|kind| kind.name())
            .collect::<Vec<_>>()
            .join(", ");
        Outcome {
            mark: OutcomeMark::Prohibit,
            warn: true,
            text: fl!("ai-sent-left-out", count = overview.left_out, kinds = kinds),
            detail: Some(fl!("ai-sent-left-out-why")),
            show: Some(SectionId::LeftOut),
        }
    };
    let masked = if overview.masked == 0 {
        Outcome {
            mark: OutcomeMark::Check,
            warn: false,
            text: fl!("ai-sent-no-secrets"),
            detail: Some(fl!("ai-sent-no-secrets-why")),
            show: None,
        }
    } else {
        Outcome {
            mark: OutcomeMark::EyeSlash,
            warn: true,
            text: fl!("ai-sent-masked", count = overview.masked),
            detail: Some(fl!("ai-sent-masked-why")),
            show: Some(SectionId::Masked),
        }
    };
    vec![staged, left_out, masked]
}

/// What a line of a staged diff is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DiffLineKind {
    /// `@@ -a,b +c,d @@ ...`
    Hunk,
    Added,
    Removed,
    Context,
    /// The line saying how much of a file was left out (`[... 12 more lines ...]`).
    Cut,
}

/// A line of a file's diff as sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DiffLine {
    pub(crate) kind: DiffLineKind,
    /// With its `+`, `-` or space, tabs as spaces.
    pub(crate) text: String,
    /// Where the `[masked: ...]` placeholders are, as byte ranges of `text`.
    pub(crate) masks: Vec<Range<usize>>,
    /// The line's number in the old and in the new version of the file.
    pub(crate) old_no: Option<u32>,
    pub(crate) new_no: Option<u32>,
}

/// A file's part of the staged diff as sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DiffFile {
    pub(crate) path: String,
    pub(crate) old_path: Option<String>,
    pub(crate) change: ContextChange,
    pub(crate) added: u32,
    pub(crate) removed: u32,
    /// Only the first lines were sent.
    pub(crate) cut: bool,
    pub(crate) lines: Vec<DiffLine>,
}

/// Where the placeholders `[masked: kind]` sit in `text`.
fn mask_ranges(text: &str) -> Vec<Range<usize>> {
    let mut ranges = Vec::new();
    let mut from = 0;
    while let Some(start) = text[from..].find("[masked: ") {
        let start = from + start;
        let Some(end) = text[start..].find(']') else {
            break;
        };
        let end = start + end + 1;
        ranges.push(start..end);
        from = end;
    }
    ranges
}

/// `@@ -a,b +c,d @@` as the first line numbers of both sides.
fn hunk_start(line: &str) -> Option<(u32, u32)> {
    let mut parts = line.split(' ');
    parts.next()?;
    let number = |part: &str, sign: char| {
        part.strip_prefix(sign)?
            .split(',')
            .next()?
            .parse::<u32>()
            .ok()
    };
    Some((number(parts.next()?, '-')?, number(parts.next()?, '+')?))
}

/// The diff text of `context`, file by file, as it was sent: the files whose diff is in it
/// (in full or cut), each with its hunks, lines colored by kind and the masked placeholders
/// located. The headers git writes before the hunks are left out.
pub(crate) fn diff_files(context: &CommitContext) -> Vec<DiffFile> {
    let mut files: Vec<DiffFile> = Vec::new();
    let (mut old_no, mut new_no) = (0u32, 0u32);
    let mut in_hunks = false;
    for line in context.diff.lines() {
        if let Some(header) = line.strip_prefix("diff --git ") {
            in_hunks = false;
            let known = context.files.iter().find(|file| {
                header.ends_with(&format!(" b/{}", file.path))
                    || header.ends_with(&format!(" \"b/{}\"", file.path))
            });
            files.push(match known {
                Some(file) => DiffFile {
                    path: file.path.clone(),
                    old_path: file.old_path.clone(),
                    change: file.change,
                    added: file.added_lines,
                    removed: file.removed_lines,
                    cut: matches!(file.left_out, Some(LeftOut::Truncated { .. })),
                    lines: Vec::new(),
                },
                None => DiffFile {
                    path: header
                        .rsplit_once(" b/")
                        .map_or(header, |(_, path)| path)
                        .to_owned(),
                    old_path: None,
                    change: ContextChange::Modified,
                    added: 0,
                    removed: 0,
                    cut: false,
                    lines: Vec::new(),
                },
            });
            continue;
        }
        let Some(file) = files.last_mut() else {
            continue;
        };
        let mut push = |kind, text: &str, old: Option<u32>, new: Option<u32>| {
            let text = text.replace('\t', "    ");
            file.lines.push(DiffLine {
                kind,
                masks: mask_ranges(&text),
                text,
                old_no: old,
                new_no: new,
            });
        };
        if line.starts_with("@@") {
            in_hunks = true;
            if let Some((old, new)) = hunk_start(line) {
                (old_no, new_no) = (old, new);
            }
            push(DiffLineKind::Hunk, line, None, None);
        } else if !in_hunks {
            continue;
        } else if let Some(rest) = line.strip_prefix('+') {
            push(DiffLineKind::Added, &format!("+{rest}"), None, Some(new_no));
            new_no += 1;
        } else if let Some(rest) = line.strip_prefix('-') {
            push(
                DiffLineKind::Removed,
                &format!("-{rest}"),
                Some(old_no),
                None,
            );
            old_no += 1;
        } else if line.starts_with(' ') || line.is_empty() {
            push(DiffLineKind::Context, line, Some(old_no), Some(new_no));
            old_no += 1;
            new_no += 1;
        } else if line.starts_with("[...") {
            push(DiffLineKind::Cut, line, None, None);
        }
        // `\ No newline at end of file` and the like say nothing worth a line here.
    }
    files
}

/// The line of the diff a masked value was on, as sent (with its placeholder), if it is in
/// `files`.
pub(crate) fn masked_excerpt<'a>(
    files: &'a [DiffFile],
    masked: &MaskedSecret,
) -> Option<&'a DiffLine> {
    if masked.source != MaskedSource::Diff {
        return None;
    }
    let file = files.iter().find(|file| file.path == masked.path)?;
    file.lines.iter().find(|line| {
        if masked.removed {
            line.kind == DiffLineKind::Removed && line.old_no == Some(masked.line)
        } else {
            line.new_no == Some(masked.line)
        }
    })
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

    /// A repository with a staged change of every kind a request reports on: a secret, a
    /// lockfile, a binary file and a file too large for a small budget.
    fn staged_context(budget_tokens: u32) -> (CommitContext, tempfile::TempDir) {
        use tenon_backend::{Backend, LocalBackend};
        use tenon_model::CommitContextRequest;
        use tenon_test_support::{commit_all, git, init, write};
        use tenon_watch::WatchConfig;

        let dir = init();
        let path = dir.path();
        write(
            path,
            "src/config.rs",
            "pub struct Config {\n    pub url: String,\n}\n",
        );
        write(path, "Cargo.lock", "version = 1\n");
        commit_all(path, "feat(core): start the config");
        write(
            path,
            "src/config.rs",
            "pub struct Config {\n    pub url: String,\n    // was: Authorization: ghp_aBcDeFgHiJkLmNoPqRsTuVwXyZ0123456789\n}\n",
        );
        write(
            path,
            "Cargo.lock",
            "version = 1\nname = \"a\"\nname = \"b\"\n",
        );
        write(path, "assets/logo.bin", "PNG\0\0\u{1}\u{2}");
        let big: String = (0..400)
            .map(|i| format!("let value_{i} = compute({i});\n"))
            .collect();
        write(path, "src/big.rs", &big);
        git(path, &["add", "-A"]);
        let backend = LocalBackend::new(WatchConfig::default());
        let info = backend.open_repo(path.to_str().unwrap()).unwrap();
        let context = backend
            .commit_context(
                info.id,
                CommitContextRequest {
                    amend: false,
                    budget_tokens,
                    read_repo_instructions: false,
                    never_send: Vec::new(),
                    recent_messages: 30,
                },
            )
            .unwrap();
        backend.close_repo(info.id).unwrap();
        (context, dir)
    }

    fn request_for(context: &CommitContext) -> Request {
        let style = tenon_ai::CommitStyle::default();
        tenon_ai::commit_request(
            &tenon_ai::CommitPrompt {
                context,
                instructions: "",
                note: "",
                style: &style,
                effort: None,
            },
            tenon_ai::CommitAsk::Generate,
        )
    }

    #[test]
    fn a_real_request_is_listed_section_by_section() {
        let (context, _dir) = staged_context(12_000);
        let request = request_for(&context);
        let sections = sent_sections(&request, &context);
        let ids: Vec<SectionId> = sections.iter().map(|s| s.id).collect();
        assert_eq!(
            ids,
            [
                SectionId::Request(SectionKind::System),
                SectionId::Request(SectionKind::Style),
                SectionId::Request(SectionKind::RecentMessages),
                SectionId::Request(SectionKind::Change),
                SectionId::Request(SectionKind::Task),
                SectionId::LeftOut,
                SectionId::Masked,
            ]
        );
        let recent = &sections[2];
        assert_eq!(recent.count, Some(1));
        assert!(
            recent
                .text
                .as_deref()
                .unwrap_or_default()
                .contains("- feat(core): start the config")
        );
        let diff = &sections[3];
        assert_eq!(diff.count, Some(4));
        assert!(diff.tokens > sections[4].tokens);
        // Left out and masked are not part of the request and have no size.
        assert_eq!((sections[5].text.as_deref(), sections[5].tokens), (None, 0));
        assert_eq!(sections[5].count, Some(2));
        assert_eq!(sections[6].count, Some(1));

        // The sizes and the characters add up over the request's own texts.
        let overview = overview(&context, &sections, 12_000);
        assert_eq!(overview.staged, 4);
        assert_eq!(overview.left_out, 2);
        assert_eq!(overview.kinds, [LeftOutKind::Lockfile, LeftOutKind::Binary]);
        assert_eq!(overview.masked, 1);
        assert_eq!(overview.cut, None);
        let sent: usize = request_sections(&request)
            .iter()
            .map(|s| s.text.chars().count())
            .sum();
        assert_eq!(overview.characters, sent);

        let outcomes = outcomes(&overview);
        assert_eq!(outcomes[0].text, "Only staged changes were sent (4 files).");
        assert_eq!(
            outcomes[1].text,
            "2 files were left out or reduced: lockfile, binary."
        );
        assert_eq!(outcomes[1].show, Some(SectionId::LeftOut));
        assert_eq!(outcomes[2].text, "1 value was masked before sending.");
        assert_eq!(outcomes[2].show, Some(SectionId::Masked));
        assert!(outcomes.iter().skip(1).all(|o| o.warn));
    }

    #[test]
    fn nothing_held_back_says_so() {
        let overview = Overview {
            staged: 1,
            left_out: 0,
            kinds: Vec::new(),
            masked: 0,
            tokens: 10,
            characters: 30,
            cut: None,
        };
        let outcomes = outcomes(&overview);
        assert_eq!(outcomes[0].text, "Only staged changes were sent (1 file).");
        assert_eq!(outcomes[1].text, "No file was left out.");
        assert_eq!(outcomes[2].text, "No value looked like a secret.");
        assert!(outcomes.iter().all(|o| !o.warn && o.show.is_none()));
    }

    #[test]
    fn the_diff_is_read_back_per_file_with_masks_located() {
        let (context, _dir) = staged_context(12_000);
        let files = diff_files(&context);
        let paths: Vec<&str> = files.iter().map(|f| f.path.as_str()).collect();
        // Only files whose diff is in the request: not the lockfile or the binary file.
        assert_eq!(paths, ["src/big.rs", "src/config.rs"]);
        let config = &files[1];
        assert_eq!((config.added, config.removed), (1, 0));
        assert_eq!(config.lines[0].kind, DiffLineKind::Hunk);
        let masked_line = config
            .lines
            .iter()
            .find(|line| !line.masks.is_empty())
            .expect("a masked line");
        assert_eq!(masked_line.kind, DiffLineKind::Added);
        assert!(
            masked_line
                .text
                .starts_with("+    // was: Authorization: [masked: token]")
        );
        assert_eq!(
            &masked_line.text[masked_line.masks[0].clone()],
            "[masked: token]"
        );
        // The excerpt of the masked value is found by its file and line, and holds no secret.
        let excerpt = masked_excerpt(&files, &context.masked[0]).expect("an excerpt");
        assert!(excerpt.text.contains("[masked: token]"));
        assert!(!excerpt.text.contains("ghp_"));
    }

    #[test]
    fn a_diff_cut_to_fit_reports_its_budget() {
        let (context, _dir) = staged_context(300);
        let request = request_for(&context);
        let sections = sent_sections(&request, &context);
        let overview = overview(&context, &sections, 300);
        let cut = overview.cut.expect("the big file did not fit");
        assert_eq!(cut.limit, 300);
        assert!(cut.used > 0 && cut.used <= 300 + 16, "{cut:?}");
        assert!(
            overview
                .kinds
                .iter()
                .any(|k| matches!(k, LeftOutKind::Truncated | LeftOutKind::OverBudget))
        );
        let files = diff_files(&context);
        if files.iter().any(|f| f.cut) {
            assert!(
                files
                    .iter()
                    .flat_map(|f| &f.lines)
                    .any(|l| l.kind == DiffLineKind::Cut)
            );
        }
    }
}
