//! AI commit messages in the window: the settings as a global (saved by the workspace),
//! the one-time consent per provider, the notices when AI cannot run, and the "What was
//! sent" view. The commit box's part is `local_changes/ai.rs`; Preferences > AI is
//! `preferences/ai.rs`.

use crate::ui::toast::ToastExt as _;
use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::component::{ActiveTheme as _, Icon, StyledExt as _, WindowExt as _, h_flex, v_flex};
use gpui_kit::{
    AnyElement, App, ClipboardItem, Global, HighlightStyle, IntoElement as _, ParentElement as _,
    ScrollHandle, SharedString, Styled as _, Window, div, prelude::FluentBuilder as _, rems,
};
use tenon_ai::{Request, SectionKind};
use tenon_kit::code::{CodeLine, CodeMetrics, DiffStats, FileHeader, LineTint};
use tenon_kit::controls::{ActionButton, Link};
use tenon_kit::dialog::{DialogFooter, DialogHeading};
use tenon_kit::feedback::StatusSentence;
use tenon_kit::foundations::tokens::{Tint, icon};
use tenon_kit::foundations::{Badge, BulletList, FileStatus, Tone, text};
use tenon_kit::layout::ScrollArea;
use tenon_kit::list::{FoldEdge, FoldSection};
use tenon_kit::theme::TenonColors;
use tenon_model::{CommitContext, ContextChange};

use super::icons::Ph;
use crate::ai::{
    AiSettings, Blocked, DiffFile, DiffLine, DiffLineKind, LeftOutKind, Outcome, OutcomeMark,
    ProviderChoice, RunSummary, SectionId, SentSection,
};
use crate::i18n::fl;

/// The AI settings in use; the workspace saves them whenever they change.
pub(super) struct AiState(pub(super) AiSettings);

impl Global for AiState {}

/// Reads the settings.
pub(super) fn with<R>(cx: &App, read: impl FnOnce(&AiSettings) -> R) -> R {
    match cx.try_global::<AiState>() {
        Some(state) => read(&state.0),
        None => read(&AiSettings::default()),
    }
}

pub(super) fn settings(cx: &App) -> AiSettings {
    with(cx, Clone::clone)
}

/// Changes the settings (and so saves them).
pub(super) fn update(cx: &mut App, change: impl FnOnce(&mut AiSettings)) {
    let mut settings = settings(cx);
    change(&mut settings);
    cx.set_global(AiState(settings));
}

/// A provider's name as the user knows it.
pub(super) fn provider_name(provider: ProviderChoice) -> String {
    match provider {
        ProviderChoice::OpenAiCompatible => fl!("ai-provider-openai-compatible"),
        other => crate::text::ai_provider(other.provider()),
    }
}

/// Where changes go when sent to `provider`, in a sentence's middle.
fn destination(settings: &AiSettings, provider: ProviderChoice) -> String {
    match provider {
        ProviderChoice::ClaudeApi => fl!("ai-destination-claude-api"),
        ProviderChoice::OpenAiCompatible => {
            let host = crate::ai::host_of(&settings.base_url);
            if crate::ai::is_local(&settings.base_url) {
                fl!("ai-destination-local", host = host)
            } else {
                fl!("ai-destination-server", host = host)
            }
        }
        cli => fl!("ai-destination-cli", program = provider_name(cli)),
    }
}

/// Asks once per provider whether changes may be sent there; `on_allow` runs after the
/// user agreed (and the consent is saved).
pub(super) fn ask_consent(
    provider: ProviderChoice,
    window: &mut Window,
    cx: &mut App,
    on_allow: impl Fn(&mut Window, &mut App) + 'static,
) {
    let settings = settings(cx);
    let id = settings.consent_id(provider);
    let title = SharedString::from(fl!("ai-consent-title", provider = provider_name(provider)));
    let destination = SharedString::from(destination(&settings, provider));
    let on_allow = Rc::new(on_allow);
    window.open_dialog(cx, move |dialog, _, cx| {
        let (id, on_allow) = (id.clone(), Rc::clone(&on_allow));
        dialog
            .title(super::dialogs::heading_with(
                Ph::ShieldCheck,
                title.clone(),
                Some(destination.clone()),
                cx,
            ))
            .w(super::dialogs::width(cx))
            .child(
                v_flex()
                    .gap_2()
                    .child(text::body(fl!("ai-consent-what")))
                    .child(BulletList::new([
                        fl!("ai-consent-diff"),
                        fl!("ai-consent-files"),
                        fl!("ai-consent-history"),
                        fl!("ai-consent-instructions"),
                    ]))
                    .child(text::caption(fl!("ai-consent-never"), cx).pt_1()),
            )
            .footer(super::dialogs::footer(fl!("ai-consent-allow"), true, false))
            .on_ok(move |_, window, cx| {
                let id = id.clone();
                update(cx, |settings| {
                    settings.consented.insert(id);
                });
                on_allow(window, cx);
                true
            })
    });
}

/// Says why AI cannot run, and where to change that.
pub(super) fn explain_blocked(blocked: &Blocked, window: &mut Window, cx: &mut App) {
    let (title, text) = match blocked {
        Blocked::Disabled | Blocked::NoProvider | Blocked::NoModel => {
            window.dispatch_action(Box::new(super::workspace::OpenAiPreferences), cx);
            let text = match blocked {
                Blocked::Disabled => fl!("ai-blocked-disabled"),
                Blocked::NoProvider => fl!("ai-blocked-no-provider"),
                _ => fl!("ai-blocked-no-model"),
            };
            (fl!("ai-blocked-setup-title"), text)
        }
        Blocked::RepoOff => (fl!("ai-blocked-repo-title"), fl!("ai-blocked-repo-off")),
        Blocked::RemoteRule { pattern, url } => (
            fl!("ai-blocked-repo-title"),
            fl!(
                "ai-blocked-remote",
                url = url.as_str(),
                pattern = pattern.as_str()
            ),
        ),
        // Answered with the consent dialog instead.
        Blocked::NoConsent(_) => return,
    };
    window.push_toast(super::toast::warning(text).title(title), cx);
}

/// What a generation sent, for the "What was sent" view.
pub(super) struct SentReport {
    pub(super) request: Request,
    pub(super) context: CommitContext,
    /// The diff's token budget the request was gathered with.
    pub(super) budget_tokens: u32,
}

/// Staged diffs with more lines than this start folded; the dialog draws every line of an
/// open one.
const OPEN_DIFF_LINES: usize = 400;
/// The most diff lines the dialog draws (one element each); the copy button has them all.
const MAX_DIFF_LINES: usize = 1500;
/// How long "Copied" stays on a button.
const COPIED_FOR: Duration = Duration::from_secs(2);
/// The child of the dialog's scroll area before the first section: the outcome sentences
/// and the heading over the request.
const CHILDREN_BEFORE_SECTIONS: usize = 2;

/// What was copied last, to show it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Copied {
    /// The whole request, this many characters.
    Request(usize),
    /// One section, by its row.
    Section(usize),
}

/// What the dialog keeps between draws.
struct SentState {
    open: RefCell<HashSet<usize>>,
    copied: Cell<Option<Copied>>,
    /// Counts copies, so an older copy's timer does not end a newer one's "Copied".
    epoch: Cell<u32>,
    scroll: ScrollHandle,
    /// A row to scroll into view at the next draw (what Show asked for).
    jump: Cell<Option<usize>>,
}

/// Everything the dialog shows, worked out once.
struct SentView {
    sections: Vec<SentSection>,
    outcomes: Vec<Outcome>,
    facts: Vec<String>,
    diff: Vec<DiffFile>,
    left_out: Vec<LeftOutRow>,
    masked: Vec<MaskedRow>,
    cut: Option<(u32, u32)>,
    /// The whole request as copied.
    whole: String,
}

struct LeftOutRow {
    path: String,
    reason: String,
    kind: LeftOutKind,
    added: u32,
    removed: u32,
}

struct MaskedRow {
    kind: String,
    place: String,
    /// The line as sent, with its placeholder instead of the value.
    excerpt: Option<DiffLine>,
}

impl SentView {
    fn new(report: &SentReport, summary: &RunSummary) -> Self {
        let context = &report.context;
        let sections = crate::ai::sent_sections(&report.request, context);
        let overview = crate::ai::overview(context, &sections, report.budget_tokens);
        let diff = crate::ai::diff_files(context);
        let left_out = context
            .files
            .iter()
            .filter_map(|file| file.left_out.as_ref().map(|left| (file, left)))
            .zip(crate::ai::left_out_lines(context))
            .map(|((file, left), line)| LeftOutRow {
                path: line.subject,
                reason: line.reason,
                kind: LeftOutKind::of(left),
                added: file.added_lines,
                removed: file.removed_lines,
            })
            .collect();
        let masked = context
            .masked
            .iter()
            .zip(crate::ai::masked_lines(context))
            .map(|(secret, line)| MaskedRow {
                excerpt: crate::ai::masked_excerpt(&diff, secret).cloned(),
                kind: line.reason,
                place: line.subject,
            })
            .collect();
        Self {
            outcomes: crate::ai::outcomes(&overview),
            facts: crate::ai::facts(summary, &overview),
            cut: overview.cut.map(|cut| (cut.used, cut.limit)),
            whole: crate::ai::request_plain_text(&report.request),
            sections,
            diff,
            left_out,
            masked,
        }
    }

    /// The rows open when the dialog opens: what was held back, and the diff unless it is
    /// long.
    fn initially_open(&self) -> HashSet<usize> {
        let lines: usize = self.diff.iter().map(|file| file.lines.len()).sum();
        self.sections
            .iter()
            .enumerate()
            .filter(|(_, section)| match section.id {
                SectionId::LeftOut | SectionId::Masked => true,
                SectionId::Request(SectionKind::Change) => lines <= OPEN_DIFF_LINES,
                SectionId::Request(_) => false,
            })
            .map(|(ix, _)| ix)
            .collect()
    }
}

/// What the commit box's "What was sent" opens: the request as it went to the provider,
/// section by section, with what was left out of it or masked in it.
pub(super) fn show_sent(
    report: Rc<SentReport>,
    summary: RunSummary,
    window: &mut Window,
    cx: &mut App,
) {
    let view = Rc::new(SentView::new(&report, &summary));
    let state = Rc::new(SentState {
        open: RefCell::new(view.initially_open()),
        copied: Cell::new(None),
        epoch: Cell::new(0),
        scroll: ScrollHandle::new(),
        jump: Cell::new(None),
    });
    window.open_dialog(cx, move |dialog, window, cx| {
        let metrics = CodeMetrics::new(window, cx);
        if let Some(ix) = state.jump.take() {
            state
                .scroll
                .scroll_to_item(CHILDREN_BEFORE_SECTIONS.saturating_add(ix));
        }
        let muted = cx.theme().muted_foreground;
        let copied = state.copied.get();

        let sentences = v_flex().w_full().gap_1p5().pb_3().children(
            view.outcomes
                .iter()
                .enumerate()
                .map(|(ix, outcome)| outcome_row(ix, outcome, &view, &state, window)),
        );
        let heading = div()
            .pb_1p5()
            .text_xs()
            .font_medium()
            .text_color(muted)
            .child(fl!("ai-sent-request"));
        let last = view.sections.len().saturating_sub(1);
        let rows = view.sections.iter().enumerate().map(|(ix, section)| {
            let edge = match ix {
                _ if last == 0 => FoldEdge::Only,
                0 => FoldEdge::First,
                n if n == last => FoldEdge::Last,
                _ => FoldEdge::Middle,
            };
            section_row(ix, section, edge, &view, &state, metrics, copied, cx)
        });
        let cut_note = view.cut.map(|(used, limit)| {
            div().pt_3().child(
                StatusSentence::new("ai-sent-cut", Ph::Warning, fl!("ai-sent-diff-cut"))
                    .tone(Tone::Warning)
                    .detail(fl!(
                        "ai-sent-diff-cut-why",
                        used = u64::from(used),
                        limit = u64::from(limit)
                    )),
            )
        });

        let facts = h_flex()
            .flex_wrap()
            .items_center()
            .gap_x_2()
            .gap_y_0p5()
            .pb_3()
            .text_xs()
            .text_color(muted)
            .children(view.facts.iter().enumerate().flat_map(|(ix, fact)| {
                let item = if ix == 0 {
                    h_flex()
                        .gap_1()
                        .items_center()
                        .text_color(cx.theme().foreground)
                        .font_semibold()
                        .child(Icon::new(Ph::Sparkle).size(icon::BADGE))
                        .child(fact.clone())
                        .into_any_element()
                } else {
                    div().child(fact.clone()).into_any_element()
                };
                let dot = (ix > 0).then(|| div().child("·").into_any_element());
                dot.into_iter().chain(std::iter::once(item))
            }));

        let copy_all = {
            let (state, view) = (Rc::clone(&state), Rc::clone(&view));
            let done = matches!(copied, Some(Copied::Request(_)));
            ActionButton::outline(
                "ai-sent-copy",
                if done {
                    fl!("ai-sent-copied")
                } else {
                    fl!("ai-sent-copy")
                },
            )
            .icon(if done { Ph::Check } else { Ph::Copy })
            .on_click(move |_, window, cx| {
                let text = view.whole.clone();
                let characters = text.chars().count();
                copy(text, Copied::Request(characters), &state, window, cx);
            })
        };
        let status = match copied {
            Some(Copied::Request(characters)) => Some(
                h_flex()
                    .gap_1()
                    .items_center()
                    .text_xs()
                    .text_color(Tone::Success.color(cx.theme()))
                    .child(Icon::new(Ph::CheckCircle).size(icon::BADGE))
                    .child(fl!(
                        "ai-sent-copied-characters",
                        count = u64::try_from(characters).unwrap_or(u64::MAX)
                    )),
            ),
            _ => None,
        };

        dialog
            .title(DialogHeading::new(fl!("ai-sent-title")))
            .w(super::theme::zoomed(660., cx))
            .child(
                v_flex().w_full().child(facts).child(
                    ScrollArea::new("ai-sent")
                        .track(&state.scroll)
                        .fit()
                        .max_h(rems(32.))
                        .pr_2()
                        .child(sentences)
                        .child(heading)
                        .children(rows)
                        .children(cut_note),
                ),
            )
            .footer(
                DialogFooter::close(fl!("dialog-close"))
                    .primary(true)
                    .secondary(copy_all)
                    .start(div().children(status)),
            )
    });
}

/// Puts `text` on the clipboard and shows what was copied for a moment.
fn copy(text: String, what: Copied, state: &Rc<SentState>, window: &mut Window, cx: &mut App) {
    cx.write_to_clipboard(ClipboardItem::new_string(text));
    state.copied.set(Some(what));
    let epoch = state.epoch.get().wrapping_add(1);
    state.epoch.set(epoch);
    window.refresh();
    let state = Rc::clone(state);
    window
        .spawn(cx, async move |cx| {
            cx.background_executor().timer(COPIED_FOR).await;
            let _ = cx.update(|window, _| {
                if state.epoch.get() == epoch {
                    state.copied.set(None);
                    window.refresh();
                }
            });
        })
        .detach();
}

/// One sentence of the privacy outcome, with a Show link that opens its row.
fn outcome_row(
    ix: usize,
    outcome: &Outcome,
    view: &Rc<SentView>,
    state: &Rc<SentState>,
    _: &Window,
) -> StatusSentence {
    let mark = match outcome.mark {
        OutcomeMark::Shield => Ph::ShieldCheck,
        OutcomeMark::Prohibit => Ph::Prohibit,
        OutcomeMark::EyeSlash => Ph::EyeSlash,
        OutcomeMark::Check => Ph::Check,
    };
    let mut sentence = StatusSentence::new(("ai-sent-outcome", ix), mark, outcome.text.clone())
        .tone(if outcome.warn {
            Tone::Warning
        } else {
            Tone::Success
        });
    if let Some(detail) = &outcome.detail {
        sentence = sentence.detail(detail.clone());
    }
    let target = outcome
        .show
        .and_then(|id| view.sections.iter().position(|section| section.id == id));
    if let Some(target) = target {
        let state = Rc::clone(state);
        sentence = sentence.action(
            Link::new(("ai-sent-show", ix), fl!("ai-sent-show")).on_click(move |_, window, _| {
                state.open.borrow_mut().insert(target);
                state.jump.set(Some(target));
                window.refresh();
            }),
        );
    }
    sentence
}

/// The icon of a row.
fn section_icon(id: SectionId) -> Ph {
    match id {
        SectionId::LeftOut => Ph::Prohibit,
        SectionId::Masked => Ph::EyeSlash,
        SectionId::Request(kind) => match kind {
            SectionKind::System => Ph::TerminalWindow,
            SectionKind::Style => Ph::GitCommit,
            SectionKind::RecentMessages => Ph::Stack,
            SectionKind::RepoInstructions => Ph::FileText,
            SectionKind::UserInstructions => Ph::NotePencil,
            SectionKind::Change => Ph::GitDiff,
            SectionKind::Task => Ph::Sparkle,
            SectionKind::FollowUp => Ph::ArrowsClockwise,
            SectionKind::Answer => Ph::Robot,
            SectionKind::Other => Ph::Info,
        },
    }
}

/// A row of the request: its name, size and copy button, and when open its content.
#[allow(clippy::too_many_arguments)]
fn section_row(
    ix: usize,
    section: &SentSection,
    edge: FoldEdge,
    view: &Rc<SentView>,
    state: &Rc<SentState>,
    metrics: CodeMetrics,
    copied: Option<Copied>,
    cx: &App,
) -> FoldSection {
    let held_back = matches!(section.id, SectionId::LeftOut | SectionId::Masked);
    let open = state.open.borrow().contains(&ix);
    let toggle_state = Rc::clone(state);
    let mut row = FoldSection::new(("ai-sent-section", ix), section.title.clone())
        .icon(section_icon(section.id))
        .tone(if held_back {
            Tone::Warning
        } else {
            Tone::Muted
        })
        .edge(edge)
        .open(open)
        .note(if section.text.is_some() {
            fl!("ai-sent-section-tokens", tokens = u64::from(section.tokens))
        } else {
            fl!("ai-sent-section-not-sent")
        })
        .on_toggle(move |open, window, _| {
            let mut set = toggle_state.open.borrow_mut();
            if open {
                set.insert(ix);
            } else {
                set.remove(&ix);
            }
            drop(set);
            window.refresh();
        });
    if let Some(count) = section.count {
        row = row.count(count);
    }
    if let Some(text) = &section.text {
        let (state, text) = (Rc::clone(state), text.clone());
        row = row.copy(
            fl!("ai-sent-copy-section"),
            copied == Some(Copied::Section(ix)),
            move |window, cx| copy(text.clone(), Copied::Section(ix), &state, window, cx),
        );
    }
    if open {
        row = row.child(match (section.id, &section.text) {
            (SectionId::LeftOut, _) => left_out_body(view, cx),
            (SectionId::Masked, _) => masked_body(view, metrics, cx),
            (SectionId::Request(SectionKind::Change), _) => diff_body(view, metrics, cx),
            (_, Some(text)) => text_body(text, cx),
            _ => div().into_any_element(),
        });
    }
    row
}

/// A section's text as sent, in the code font, line by line.
fn text_body(text: &str, cx: &App) -> AnyElement {
    v_flex()
        .w_full()
        .min_w_0()
        .text_xs()
        .font_family(cx.theme().mono_font_family.clone())
        .children(text.trim_end().lines().map(|line| {
            div().child(if line.is_empty() {
                SharedString::from(" ")
            } else {
                SharedString::from(line.to_owned())
            })
        }))
        .into_any_element()
}

fn file_status(change: ContextChange) -> FileStatus {
    match change {
        ContextChange::Added => FileStatus::Added,
        ContextChange::Modified | ContextChange::TypeChanged => FileStatus::Modified,
        ContextChange::Deleted => FileStatus::Deleted,
        ContextChange::Renamed => FileStatus::Renamed,
        ContextChange::Copied => FileStatus::Copied,
    }
}

/// One diff line, with the masked placeholders marked.
fn diff_line(
    id: impl Into<gpui_kit::ElementId>,
    line: &DiffLine,
    metrics: CodeMetrics,
    cx: &App,
) -> CodeLine {
    let theme = cx.theme();
    let tint = match line.kind {
        DiffLineKind::Added => LineTint::Added,
        DiffLineKind::Removed => LineTint::Removed,
        DiffLineKind::Hunk | DiffLineKind::Context | DiffLineKind::Cut => LineTint::Context,
    };
    let mark = HighlightStyle {
        background_color: Some(Tint::Strong.of(theme.warning)),
        ..HighlightStyle::default()
    };
    let mut row = CodeLine::new(id, line.text.clone())
        .tint(tint)
        .metrics(metrics)
        .syntax(
            line.masks
                .iter()
                .map(|range| (range.clone(), mark))
                .collect(),
        );
    match line.kind {
        DiffLineKind::Hunk => row = row.background(Tint::Subtle.of(theme.info)),
        DiffLineKind::Cut => row = row.background(Tint::Subtle.of(theme.warning)),
        _ => {}
    }
    row
}

/// The staged diff file by file: the file's header with its counts, then its lines, colored.
fn diff_body(view: &SentView, metrics: CodeMetrics, cx: &App) -> AnyElement {
    let theme = cx.theme();
    if view.diff.is_empty() {
        return text::caption(fl!("ai-sent-no-diff-text"), cx).into_any_element();
    }
    let total: usize = view.diff.iter().map(|file| file.lines.len()).sum();
    let mut drawn = 0;
    let mut files = v_flex().w_full().gap_2();
    for (fx, file) in view.diff.iter().enumerate() {
        if drawn >= MAX_DIFF_LINES {
            break;
        }
        let mut header = FileHeader::new(("ai-sent-file", fx), file.path.clone())
            .status(file_status(file.change))
            .stats(file.added as usize, file.removed as usize);
        if let Some(old) = file.old_path.as_ref().filter(|old| **old != file.path) {
            header = header.old_path(old.clone());
        }
        if file.cut {
            header = header.note(fl!("ai-sent-file-cut"));
        }
        let take = file.lines.len().min(MAX_DIFF_LINES - drawn);
        drawn += take;
        files = files.child(
            v_flex()
                .w_full()
                .min_w_0()
                .overflow_hidden()
                .rounded(theme.radius)
                .border_1()
                .border_color(theme.border)
                .bg(theme.background)
                .child(header)
                .children(file.lines.iter().take(take).enumerate().map(|(lx, line)| {
                    diff_line(("ai-sent-line", fx * 1_000_000 + lx), line, metrics, cx)
                })),
        );
    }
    v_flex()
        .w_full()
        .gap_2()
        .child(files)
        .when(total > drawn, |this| {
            this.child(text::caption(
                fl!(
                    "ai-sent-lines-shown",
                    shown = u64::try_from(drawn).unwrap_or(u64::MAX),
                    total = u64::try_from(total).unwrap_or(u64::MAX)
                ),
                cx,
            ))
        })
        .into_any_element()
}

/// The files whose diff was not sent in full: the file, why, and its line counts.
fn left_out_body(view: &SentView, cx: &App) -> AnyElement {
    let theme = cx.theme();
    v_flex()
        .w_full()
        .children(view.left_out.iter().enumerate().map(|(ix, row)| {
            let glyph = match row.kind {
                LeftOutKind::Binary => Ph::File,
                LeftOutKind::Lockfile => Ph::Package,
                _ => Ph::FileText,
            };
            h_flex()
                .w_full()
                .items_start()
                .gap_2()
                .py_1p5()
                .when(ix > 0, |this| this.border_t_1().border_color(theme.border))
                .when(ix == 0, |this| this.pt_0())
                .child(
                    div().flex_none().pt_0p5().child(
                        Icon::new(glyph)
                            .size(icon::DEFAULT)
                            .text_color(theme.muted_foreground),
                    ),
                )
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .child(text::mono(row.path.clone(), cx))
                        .child(text::caption(row.reason.clone(), cx)),
                )
                .when(row.added > 0 || row.removed > 0, |this| {
                    this.child(DiffStats::new(row.added as usize, row.removed as usize))
                })
        }))
        .into_any_element()
}

/// What was masked: the kind of value and where, and the line as sent (never the value).
fn masked_body(view: &SentView, metrics: CodeMetrics, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let well = TenonColors::get(cx).well;
    v_flex()
        .w_full()
        .children(view.masked.iter().enumerate().map(|(ix, row)| {
            v_flex()
                .w_full()
                .gap_1()
                .py_1p5()
                .when(ix > 0, |this| this.border_t_1().border_color(theme.border))
                .when(ix == 0, |this| this.pt_0())
                .child(
                    h_flex()
                        .gap_2()
                        .items_center()
                        .child(Badge::new(row.kind.clone()).tone(Tone::Warning))
                        .child(text::caption(row.place.clone(), cx)),
                )
                .children(row.excerpt.as_ref().map(|line| {
                    div()
                        .w_full()
                        .min_w_0()
                        .overflow_hidden()
                        .rounded(theme.radius)
                        .bg(well)
                        .child(diff_line(("ai-sent-masked-line", ix), line, metrics, cx))
                }))
        }))
        .into_any_element()
}
