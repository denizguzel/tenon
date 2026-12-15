//! AI commit messages in the window: the settings as a global (saved by the workspace),
//! the one-time consent per provider, the notices when AI cannot run, and the "What was
//! sent" view. The commit box's part is `local_changes/ai.rs`; Preferences > AI is
//! `preferences/ai.rs`.

use std::rc::Rc;

use gpui_kit::component::{
    ActiveTheme as _, WindowExt as _,
    button::{Button, ButtonVariants as _},
    dialog::{DialogClose, DialogFooter},
    h_flex,
    scroll::ScrollableElement as _,
    v_flex,
};
use gpui_kit::{
    App, Global, InteractiveElement as _, ParentElement as _, SharedString, Styled as _, Window,
    div, prelude::FluentBuilder as _, px, rems,
};
use tenon_ai::Request;
use tenon_model::CommitContext;

use super::icons::Ph;
use crate::ai::{AiSettings, Blocked, ProviderChoice};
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
        let theme = cx.theme().clone();
        let point = |text: String| {
            h_flex()
                .items_start()
                .gap_2()
                .child(
                    div()
                        .flex_none()
                        .mt(px(11.))
                        .size_1()
                        .rounded_full()
                        .bg(theme.muted_foreground),
                )
                .child(div().flex_1().min_w_0().text_sm().child(text))
        };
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
                    .child(div().text_sm().child(fl!("ai-consent-what")))
                    .child(point(fl!("ai-consent-diff")))
                    .child(point(fl!("ai-consent-files")))
                    .child(point(fl!("ai-consent-history")))
                    .child(point(fl!("ai-consent-instructions")))
                    .child(
                        div()
                            .pt_1()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(fl!("ai-consent-never")),
                    ),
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
    window.push_notification(super::toast::warning(text).title(title), cx);
}

/// What a generation sent, for the "What was sent" view.
pub(super) struct SentReport {
    pub(super) provider: ProviderChoice,
    pub(super) model: Option<String>,
    pub(super) request: Request,
    pub(super) context: CommitContext,
}

/// The exact request a generation sent, and every rule that left something out of it or
/// masked it.
pub(super) fn show_sent(report: Rc<SentReport>, window: &mut Window, cx: &mut App) {
    let hint = SharedString::from(match &report.model {
        Some(model) => fl!(
            "ai-sent-hint-model",
            provider = provider_name(report.provider),
            model = model.as_str()
        ),
        None => fl!("ai-sent-hint", provider = provider_name(report.provider)),
    });
    window.open_dialog(cx, move |dialog, _, cx| {
        let theme = cx.theme().clone();
        let mono = theme.mono_font_family.clone();
        let rule = |subject: String, reason: String, mono_subject: bool| {
            h_flex()
                .items_start()
                .gap_3()
                .py_1()
                .child(
                    div()
                        .w(rems(16.))
                        .flex_none()
                        .min_w_0()
                        .text_xs()
                        .when(mono_subject, |this| this.font_family(mono.clone()))
                        .child(subject),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(reason),
                )
        };
        let label = |text: String| {
            div()
                .pt_2()
                .text_xs()
                .font_weight(gpui_kit::FontWeight::MEDIUM)
                .text_color(theme.muted_foreground)
                .child(text)
        };
        let mut rules = v_flex()
            .child(rule(
                fl!("ai-sent-rule-staged"),
                fl!("ai-sent-rule-staged-why"),
                false,
            ))
            .child(rule(
                fl!("ai-sent-rule-masking"),
                fl!("ai-sent-rule-masking-why"),
                false,
            ));
        let left_out = crate::ai::left_out_lines(&report.context);
        let masked = crate::ai::masked_lines(&report.context);
        for line in &left_out {
            rules = rules.child(rule(line.subject.clone(), line.reason.clone(), true));
        }
        for line in &masked {
            rules = rules.child(rule(
                line.subject.clone(),
                fl!("ai-sent-masked-why", kind = line.reason.as_str()),
                true,
            ));
        }
        if left_out.is_empty() && masked.is_empty() {
            rules = rules.child(
                div()
                    .py_1()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(fl!("ai-sent-nothing-removed")),
            );
        }
        let mut request = v_flex().gap_1();
        for part in crate::ai::request_parts(&report.request) {
            request = request.child(label(part.label)).child(
                div()
                    .p_2()
                    .rounded(theme.radius)
                    .bg(theme.muted)
                    .text_xs()
                    .font_family(mono.clone())
                    .children(
                        part.text
                            .lines()
                            .map(|line| div().child(SharedString::from(line.to_owned())))
                            .collect::<Vec<_>>(),
                    ),
            );
        }
        let copy_text = crate::ai::request_plain_text(&report.request);
        dialog
            .title(super::dialogs::heading_with(
                Ph::Eye,
                fl!("ai-sent-title"),
                Some(hint.clone()),
                cx,
            ))
            .w(super::theme::zoomed(760., cx))
            .child(
                v_flex()
                    .id("ai-sent")
                    .max_h(rems(34.))
                    .overflow_y_scrollbar()
                    .pr_2()
                    .gap_1()
                    .child(label(fl!("ai-sent-rules")))
                    .child(rules)
                    .child(request),
            )
            .footer(super::dialogs::bar(
                DialogFooter::new()
                    .child(super::dialogs::slot(
                        Button::new("ai-sent-copy")
                            .ghost()
                            .icon(Ph::Copy)
                            .label(fl!("ai-sent-copy"))
                            .on_click(move |_, window, cx| {
                                super::copy_to_clipboard(copy_text.clone(), window, cx);
                            }),
                    ))
                    .child(super::dialogs::slot(DialogClose::new().child(
                        Button::new("close").label(fl!("dialog-close")).primary(),
                    ))),
            ))
    });
}
