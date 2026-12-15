//! Preferences > AI: turning AI commit messages on, the provider (installed CLIs first,
//! then the Claude API with a key, then any OpenAI-compatible server), every privacy rule,
//! instructions, the `Assisted-by:` trailer and cost. API keys go to the system keychain
//! as soon as they are saved and are never shown back.

use std::collections::BTreeSet;

use gpui_kit::TestSupportExt as _;
use gpui_kit::component::{
    ActiveTheme as _, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    input::{Input, InputState, Textarea, TextareaState},
    menu::{DropdownMenu as _, PopupMenuItem},
    switch::Switch,
    v_flex,
};
use gpui_kit::{
    AnyElement, App, AppContext as _, ClickEvent, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Role, StatefulInteractiveElement as _, Styled as _, Window, div,
    prelude::FluentBuilder as _, rems,
};
use tenon_ai::{ApiKey, Cancel, CliInfo, KeyAccount, KeySource, ModelInfo, OpenAiPreset};
use tenon_backend::commit_context_rules as rules;

use super::pages::{group, row, wide_row};
use crate::ai::{AiSettings, ProviderChoice};
use crate::i18n::fl;
use crate::ui::icons::Ph;

/// Whether a key is stored, as far as Tenon may tell (never the key itself).
#[derive(Clone)]
enum KeyStatus {
    Checking,
    Missing,
    Keychain,
    Environment(&'static str),
    Failed(String),
}

/// The models an OpenAI-compatible server lists.
#[derive(Clone)]
enum Models {
    NotLoaded,
    Loading,
    Loaded(Vec<ModelInfo>),
    Failed(String),
}

/// The AI choices being edited that are not kept in an input.
pub(super) struct AiDraft {
    enabled: bool,
    show_button: bool,
    provider: Option<ProviderChoice>,
    openai_model: String,
    consented: BTreeSet<String>,
    read_repo_instructions: bool,
    assisted_by: bool,
    repo_off: bool,
    /// The CLIs found on this machine; `None` while looking.
    detected: Option<Vec<CliInfo>>,
    claude_key: KeyStatus,
    openai_key: KeyStatus,
    models: Models,
}

/// Everything Preferences > AI edits.
#[derive(Clone)]
pub(super) struct AiForm {
    draft: Entity<AiDraft>,
    /// The model each provider other than OpenAI-compatible servers is asked for.
    models: Vec<(ProviderChoice, Entity<InputState>)>,
    claude_key: Entity<InputState>,
    openai_key: Entity<InputState>,
    base_url: Entity<InputState>,
    never_send: Entity<TextareaState>,
    off_remotes: Entity<TextareaState>,
    instructions: Entity<TextareaState>,
    repo_instructions: Entity<TextareaState>,
    limit: Entity<InputState>,
    /// The repository of the active tab, whose own settings show.
    repo: Option<String>,
    /// The settings when the dialog opened, for what the form does not edit.
    base: AiSettings,
}

fn input(
    value: String,
    placeholder: String,
    window: &mut Window,
    cx: &mut App,
) -> Entity<InputState> {
    cx.new(|cx| {
        InputState::new(window, cx)
            .placeholder(placeholder)
            .default_value(value)
    })
}

fn textarea(
    value: String,
    placeholder: String,
    window: &mut Window,
    cx: &mut App,
) -> Entity<TextareaState> {
    cx.new(|cx| {
        TextareaState::new(window, cx)
            .auto_grow(2, 8)
            .placeholder(placeholder)
            .default_value(value)
    })
}

impl AiForm {
    pub(super) fn new(
        settings: &AiSettings,
        repo: Option<String>,
        window: &mut Window,
        cx: &mut App,
    ) -> Self {
        let repo_settings = repo
            .as_deref()
            .map(|path| settings.repo(path))
            .unwrap_or_default();
        let draft = cx.new(|_| AiDraft {
            enabled: settings.enabled,
            show_button: settings.show_button,
            provider: settings.provider,
            openai_model: settings.model_override(ProviderChoice::OpenAiCompatible),
            consented: settings.consented.clone(),
            read_repo_instructions: settings.read_repo_instructions,
            assisted_by: settings.assisted_by,
            repo_off: repo_settings.off,
            detected: None,
            claude_key: KeyStatus::Checking,
            openai_key: KeyStatus::Checking,
            models: Models::NotLoaded,
        });
        let models = ProviderChoice::ALL
            .into_iter()
            .filter(|p| *p != ProviderChoice::OpenAiCompatible)
            .map(|provider| {
                let state = input(
                    settings.model_override(provider),
                    provider.default_model().unwrap_or_default().to_owned(),
                    window,
                    cx,
                );
                (provider, state)
            })
            .collect();
        let masked = |window: &mut Window, cx: &mut App| {
            cx.new(|cx| {
                InputState::new(window, cx)
                    .masked(true)
                    .placeholder(fl!("preferences-ai-key-placeholder"))
            })
        };
        let form = Self {
            models,
            claude_key: masked(window, cx),
            openai_key: masked(window, cx),
            base_url: input(
                settings.base_url.clone(),
                OpenAiPreset::Ollama.base_url().to_owned(),
                window,
                cx,
            ),
            never_send: textarea(
                settings.never_send.join("\n"),
                fl!("preferences-ai-never-send-placeholder"),
                window,
                cx,
            ),
            off_remotes: textarea(
                settings.off_remotes.join("\n"),
                fl!("preferences-ai-off-remotes-placeholder"),
                window,
                cx,
            ),
            instructions: textarea(
                settings.instructions.clone(),
                fl!("preferences-ai-instructions-placeholder"),
                window,
                cx,
            ),
            repo_instructions: textarea(
                repo_settings.instructions,
                fl!("preferences-ai-instructions-placeholder"),
                window,
                cx,
            ),
            limit: input(
                settings
                    .monthly_limit_usd
                    .map(|limit| limit.to_string())
                    .unwrap_or_default(),
                fl!("preferences-ai-limit-placeholder"),
                window,
                cx,
            ),
            draft,
            repo,
            base: settings.clone(),
        };
        form.detect(window, cx);
        form.check_key(KeyAccount::Anthropic, window, cx);
        form.check_key(tenon_ai::key_account_for(&settings.base_url), window, cx);
        form
    }

    /// Looks for the CLIs in the background.
    fn detect(&self, window: &mut Window, cx: &mut App) {
        let draft = self.draft.clone();
        window
            .spawn(cx, async move |cx| {
                let found = cx.background_spawn(async { tenon_ai::detect_all() }).await;
                let _ = cx.update(|_, cx| {
                    draft.update(cx, |draft, cx| {
                        draft.detected = Some(found);
                        cx.notify();
                    })
                });
            })
            .detach();
    }

    /// Finds out whether a key is stored for `account`, in the background (the keychain
    /// may take a moment or ask the user).
    fn check_key(&self, account: KeyAccount, window: &mut Window, cx: &mut App) {
        let draft = self.draft.clone();
        let anthropic = account == KeyAccount::Anthropic;
        window
            .spawn(cx, async move |cx| {
                let status = cx
                    .background_spawn(async move {
                        match tenon_ai::load_key(&tenon_ai::SystemKeychain, &account) {
                            Ok(Some((_, KeySource::Keychain))) => KeyStatus::Keychain,
                            Ok(Some((_, KeySource::Environment(name)))) => {
                                KeyStatus::Environment(name)
                            }
                            Ok(None) => KeyStatus::Missing,
                            Err(error) => KeyStatus::Failed(crate::text::error(&error)),
                        }
                    })
                    .await;
                let _ = cx.update(|_, cx| {
                    draft.update(cx, |draft, cx| {
                        if anthropic {
                            draft.claude_key = status;
                        } else {
                            draft.openai_key = status;
                        }
                        cx.notify();
                    })
                });
            })
            .detach();
    }

    /// Stores the typed key in the keychain at once, or removes the stored one, and
    /// empties the input.
    fn save_key(&self, anthropic: bool, remove: bool, window: &mut Window, cx: &mut App) {
        let (state, account) = if anthropic {
            (self.claude_key.clone(), KeyAccount::Anthropic)
        } else {
            let base_url = self.base_url.read(cx).value().trim().to_owned();
            (
                self.openai_key.clone(),
                tenon_ai::key_account_for(&base_url),
            )
        };
        let key = ApiKey::new(state.read(cx).value().to_string());
        if !remove && key.is_empty() {
            return;
        }
        state.update(cx, |state, cx| state.set_value("", window, cx));
        let draft = self.draft.clone();
        let check = self.clone();
        window
            .spawn(cx, async move |cx| {
                let saved = cx
                    .background_spawn(async move {
                        let store = tenon_ai::SystemKeychain;
                        if remove {
                            tenon_ai::delete_key(&store, &account)
                        } else {
                            tenon_ai::save_key(&store, &account, &key)
                        }
                        .map(|()| account)
                    })
                    .await;
                let _ = cx.update(|window, cx| match saved {
                    Ok(account) => check.check_key(account, window, cx),
                    Err(error) => draft.update(cx, |draft, cx| {
                        let status = KeyStatus::Failed(crate::text::error(&error));
                        if anthropic {
                            draft.claude_key = status;
                        } else {
                            draft.openai_key = status;
                        }
                        cx.notify();
                    }),
                });
            })
            .detach();
    }

    /// Asks the OpenAI-compatible server for its models.
    fn load_models(&self, window: &mut Window, cx: &mut App) {
        let base_url = self.base_url.read(cx).value().trim().to_owned();
        if base_url.is_empty() {
            return;
        }
        let typed = ApiKey::new(self.openai_key.read(cx).value().to_string());
        self.draft.update(cx, |draft, cx| {
            draft.models = Models::Loading;
            cx.notify();
        });
        self.check_key(tenon_ai::key_account_for(&base_url), window, cx);
        let draft = self.draft.clone();
        window
            .spawn(cx, async move |cx| {
                let listed = cx
                    .background_spawn(async move {
                        let key = if typed.is_empty() {
                            crate::ai::openai_key(&base_url)
                        } else {
                            Some(typed)
                        };
                        tenon_ai::list_models(&base_url, key.as_ref(), &Cancel::new())
                    })
                    .await;
                let _ = cx.update(|_, cx| {
                    draft.update(cx, |draft, cx| {
                        draft.models = match listed {
                            Ok(models) => Models::Loaded(models),
                            Err(error) => Models::Failed(crate::text::error(&error)),
                        };
                        cx.notify();
                    })
                });
            })
            .detach();
    }

    /// The settings as the dialog shows them (usage left out: it changes on its own).
    pub(super) fn values(&self, cx: &App) -> AiSettings {
        let draft = self.draft.read(cx);
        let mut settings = self.base.clone();
        settings.usage = Default::default();
        settings.enabled = draft.enabled;
        settings.show_button = draft.show_button;
        settings.provider = draft.provider;
        for (provider, state) in &self.models {
            set_model(&mut settings, *provider, &state.read(cx).value());
        }
        set_model(
            &mut settings,
            ProviderChoice::OpenAiCompatible,
            &draft.openai_model,
        );
        settings.base_url = self.base_url.read(cx).value().trim().to_owned();
        settings.consented = draft.consented.clone();
        settings.never_send = lines(&self.never_send.read(cx).value());
        settings.off_remotes = lines(&self.off_remotes.read(cx).value());
        settings.instructions = self.instructions.read(cx).value().trim().to_owned();
        settings.read_repo_instructions = draft.read_repo_instructions;
        settings.assisted_by = draft.assisted_by;
        if let Some(repo) = &self.repo {
            let instructions = self.repo_instructions.read(cx).value().trim().to_owned();
            let off = draft.repo_off;
            settings.set_repo(repo, |settings| {
                settings.off = off;
                settings.instructions = instructions;
            });
        }
        settings.monthly_limit_usd = self
            .limit
            .read(cx)
            .value()
            .trim()
            .trim_start_matches('$')
            .replace(',', ".")
            .parse::<f64>()
            .ok()
            .filter(|limit| limit.is_finite() && *limit > 0.0);
        settings
    }

    /// Saves what the dialog shows, keeping the usage counted meanwhile.
    pub(super) fn apply(values: &AiSettings, cx: &mut App) {
        crate::ui::ai::update(cx, |settings| {
            let usage = std::mem::take(&mut settings.usage);
            *settings = values.clone();
            settings.usage = usage;
        });
    }
}

fn set_model(settings: &mut AiSettings, provider: ProviderChoice, value: &str) {
    let value = value.trim();
    if value.is_empty() {
        settings.models.remove(&provider);
    } else {
        settings.models.insert(provider, value.to_owned());
    }
}

/// One entry per non-empty line.
fn lines(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect()
}

/// A switch bound to one of the draft's flags.
fn switch(form: &AiForm, id: &'static str, checked: bool, set: fn(&mut AiDraft, bool)) -> Switch {
    let draft = form.draft.clone();
    Switch::new(id)
        .checked(checked)
        .on_click(move |checked, _, cx| {
            draft.update(cx, |draft, cx| {
                set(draft, *checked);
                cx.notify();
            });
        })
}

/// A setting that only explains a rule, without a control.
fn info_row(label: String, description: String, cx: &App) -> AnyElement {
    row(label, Some(description), div(), cx)
}

/// Patterns as small monospaced chips.
fn chips(items: impl IntoIterator<Item = String>, cx: &App) -> AnyElement {
    let theme = cx.theme();
    h_flex()
        .flex_wrap()
        .gap_1()
        .children(items.into_iter().map(|item| {
            div()
                .px_1p5()
                .rounded(theme.radius)
                .bg(theme.muted)
                .text_xs()
                .font_family(theme.mono_font_family.clone())
                .text_color(theme.muted_foreground)
                .child(item)
        }))
        .into_any_element()
}

/// The provider choices: CLIs found here first, then the Claude API, then OpenAI-compatible
/// servers; CLIs not found are named at the end.
fn provider_list(form: &AiForm, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let draft = form.draft.read(cx);
    let mut entries: Vec<(ProviderChoice, String, String)> = Vec::new();
    let mut missing = Vec::new();
    match &draft.detected {
        None => {}
        Some(found) => {
            for kind in tenon_ai::CliKind::ALL {
                let provider = ProviderChoice::from_cli(kind);
                match found.iter().find(|info| info.kind == kind) {
                    Some(info) => {
                        let detail = match &info.version {
                            Some(version) => fl!(
                                "preferences-ai-cli-found-version",
                                version = version.as_str(),
                                path = info.program.display().to_string()
                            ),
                            None => fl!(
                                "preferences-ai-cli-found",
                                path = info.program.display().to_string()
                            ),
                        };
                        entries.push((provider, crate::ui::ai::provider_name(provider), detail));
                    }
                    None => missing.push(provider),
                }
            }
        }
    }
    entries.push((
        ProviderChoice::ClaudeApi,
        fl!("preferences-ai-claude-api"),
        fl!("preferences-ai-claude-api-detail"),
    ));
    entries.push((
        ProviderChoice::OpenAiCompatible,
        fl!("preferences-ai-openai"),
        fl!("preferences-ai-openai-detail"),
    ));
    // A CLI chosen earlier stays listed even when it is no longer found.
    if let Some(chosen) = draft.provider
        && missing.contains(&chosen)
    {
        missing.retain(|p| *p != chosen);
        entries.insert(
            0,
            (
                chosen,
                crate::ui::ai::provider_name(chosen),
                fl!("preferences-ai-cli-missing"),
            ),
        );
    }
    let mut list = v_flex().gap_0p5();
    if draft.detected.is_none() {
        list = list.child(
            div()
                .px_2()
                .py_1()
                .text_xs()
                .text_color(theme.muted_foreground)
                .child(fl!("preferences-ai-detecting")),
        );
    }
    for (ix, (provider, name, detail)) in entries.into_iter().enumerate() {
        let selected = draft.provider == Some(provider);
        let target = form.draft.clone();
        list = list.child(
            h_flex()
                .id(("pref-ai-provider", ix))
                .test_support()
                .role(Role::RadioButton)
                .aria_label(name.clone())
                .aria_selected(selected)
                .px_2()
                .py_1p5()
                .gap_3()
                .rounded(theme.radius)
                .cursor_pointer()
                .when(selected, |this| this.bg(theme.primary.opacity(0.10)))
                .when(!selected, |this| this.hover(|this| this.bg(theme.muted)))
                .child(radio(selected, cx))
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .child(div().text_sm().child(name))
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.muted_foreground)
                                .truncate()
                                .child(detail),
                        ),
                )
                .on_click(move |_: &ClickEvent, _, cx| {
                    target.update(cx, |draft, cx| {
                        draft.provider = Some(provider);
                        cx.notify();
                    });
                }),
        );
    }
    if !missing.is_empty() {
        let names = missing
            .iter()
            .map(|p| crate::ui::ai::provider_name(*p))
            .collect::<Vec<_>>()
            .join(", ");
        list = list.child(
            div()
                .px_2()
                .pt_1()
                .text_xs()
                .text_color(theme.muted_foreground)
                .child(fl!("preferences-ai-cli-not-found", names = names)),
        );
    }
    list.into_any_element()
}

/// A radio button's circle.
fn radio(selected: bool, cx: &App) -> impl IntoElement {
    let theme = cx.theme();
    div()
        .flex_none()
        .size_4()
        .rounded_full()
        .border_1()
        .border_color(if selected { theme.primary } else { theme.input })
        .flex()
        .items_center()
        .justify_center()
        .when(selected, |this| {
            this.child(div().size_2().rounded_full().bg(theme.primary))
        })
}

fn key_status_text(status: &KeyStatus) -> String {
    match status {
        KeyStatus::Checking => fl!("preferences-ai-key-checking"),
        KeyStatus::Missing => fl!("preferences-ai-key-missing"),
        KeyStatus::Keychain => fl!("preferences-ai-key-stored"),
        KeyStatus::Environment(name) => {
            fl!("preferences-ai-key-environment", name = name.to_string())
        }
        KeyStatus::Failed(error) => error.clone(),
    }
}

/// The key's input with Save and Remove; the status says whether one is stored.
fn key_row(form: &AiForm, anthropic: bool, cx: &App) -> AnyElement {
    let draft = form.draft.read(cx);
    let (state, status, label) = if anthropic {
        (
            &form.claude_key,
            &draft.claude_key,
            fl!("preferences-ai-key"),
        )
    } else {
        (
            &form.openai_key,
            &draft.openai_key,
            fl!("preferences-ai-key-optional"),
        )
    };
    let stored = matches!(status, KeyStatus::Keychain);
    let save = {
        let form = form.clone();
        Button::new(if anthropic {
            "pref-ai-key-save"
        } else {
            "pref-ai-openai-key-save"
        })
        .small()
        .outline()
        .label(fl!("preferences-ai-key-save"))
        .on_click(move |_, window, cx| form.save_key(anthropic, false, window, cx))
    };
    let remove = stored.then(|| {
        let form = form.clone();
        Button::new(if anthropic {
            "pref-ai-key-remove"
        } else {
            "pref-ai-openai-key-remove"
        })
        .small()
        .ghost()
        .label(fl!("preferences-ai-key-remove"))
        .on_click(move |_, window, cx| form.save_key(anthropic, true, window, cx))
    });
    wide_row(
        label,
        Some(key_status_text(status)),
        h_flex()
            .gap_2()
            .child(
                div()
                    .flex_1()
                    .child(Input::new(state).small().mask_toggle()),
            )
            .child(save)
            .children(remove),
        cx,
    )
}

fn model_input(form: &AiForm, provider: ProviderChoice, cx: &App) -> AnyElement {
    let state = form
        .models
        .iter()
        .find(|(p, _)| *p == provider)
        .map(|(_, state)| state.clone());
    let default = provider.default_model().unwrap_or_default();
    let description = match provider.cli() {
        Some(kind) => fl!(
            "preferences-ai-model-cli",
            model = default,
            program = kind.program_name()
        ),
        None => {
            let cost = tenon_ai::price(default).map(|price| {
                // A typical commit message: ~6k tokens in, ~500 out.
                crate::ai::cost_text(price.input * 0.006 + price.output * 0.0005)
            });
            match cost {
                Some(cost) => fl!("preferences-ai-model-api", model = default, cost = cost),
                None => fl!("preferences-ai-model-default", model = default),
            }
        }
    };
    row(
        fl!("preferences-ai-model"),
        Some(description),
        div()
            .w(rems(14.))
            .children(state.map(|state| Input::new(&state).small())),
        cx,
    )
}

/// The server's address with presets, its optional key and its model, picked from the
/// models the server lists.
fn openai_rows(form: &AiForm, cx: &App) -> Vec<AnyElement> {
    let presets = {
        let base_url = form.base_url.clone();
        Button::new("pref-ai-presets")
            .small()
            .outline()
            .label(fl!("preferences-ai-presets"))
            .dropdown_menu(move |menu, _, _| {
                OpenAiPreset::ALL.into_iter().fold(menu, |menu, preset| {
                    let base_url = base_url.clone();
                    let name = crate::ai::preset_name(preset.base_url()).unwrap_or_default();
                    menu.item(
                        PopupMenuItem::new(format!("{name}  {}", preset.base_url())).on_click(
                            move |_, window, cx| {
                                base_url.update(cx, |input, cx| {
                                    input.set_value(preset.base_url(), window, cx)
                                });
                            },
                        ),
                    )
                })
            })
    };
    let draft = form.draft.read(cx);
    let load = {
        let form = form.clone();
        Button::new("pref-ai-load-models")
            .small()
            .outline()
            .icon(Ph::ArrowClockwise)
            .label(fl!("preferences-ai-load-models"))
            .loading(matches!(draft.models, Models::Loading))
            .on_click(move |_, window, cx| form.load_models(window, cx))
    };
    let chosen = draft.openai_model.trim().to_owned();
    let listed = match &draft.models {
        Models::Loaded(models) => Some(models.clone()),
        _ => None,
    };
    let picker = {
        let target = form.draft.clone();
        Button::new("pref-ai-model-pick")
            .small()
            .outline()
            .label(if chosen.is_empty() {
                fl!("preferences-ai-pick-model")
            } else {
                chosen.clone()
            })
            .dropdown_menu(move |menu, _, _| match &listed {
                None => {
                    menu.item(PopupMenuItem::new(fl!("preferences-ai-models-first")).disabled(true))
                }
                Some(models) if models.is_empty() => {
                    menu.item(PopupMenuItem::new(fl!("preferences-ai-models-none")).disabled(true))
                }
                Some(models) => models.iter().fold(menu, |menu, model| {
                    let label = match &model.details {
                        Some(details) => format!("{}  ({details})", model.id),
                        None => model.id.clone(),
                    };
                    let (target, id) = (target.clone(), model.id.clone());
                    menu.item(PopupMenuItem::new(label).checked(id == chosen).on_click(
                        move |_, _, cx| {
                            target.update(cx, |draft, cx| {
                                draft.openai_model = id.clone();
                                cx.notify();
                            });
                        },
                    ))
                }),
            })
    };
    let models_note = match &draft.models {
        Models::Failed(error) => error.clone(),
        Models::Loaded(models) => fl!("preferences-ai-models-loaded", count = models.len()),
        _ => fl!("preferences-ai-model-openai"),
    };
    vec![
        wide_row(
            fl!("preferences-ai-server"),
            Some(fl!("preferences-ai-server-description")),
            h_flex()
                .gap_2()
                .child(div().flex_1().child(Input::new(&form.base_url).small()))
                .child(presets),
            cx,
        ),
        key_row(form, false, cx),
        row(
            fl!("preferences-ai-model"),
            Some(models_note),
            h_flex().gap_2().child(load).child(picker),
            cx,
        ),
    ]
}

/// Whether changes may be sent to the chosen provider, with Revoke.
fn consent_row(form: &AiForm, provider: ProviderChoice, cx: &App) -> AnyElement {
    let draft = form.draft.read(cx);
    let mut probe = form.base.clone();
    probe.base_url = form.base_url.read(cx).value().trim().to_owned();
    let id = probe.consent_id(provider);
    let given = draft.consented.contains(&id);
    let revoke = given.then(|| {
        let target = form.draft.clone();
        Button::new("pref-ai-revoke")
            .small()
            .ghost()
            .label(fl!("preferences-ai-consent-revoke"))
            .on_click(move |_, _, cx| {
                let id = id.clone();
                target.update(cx, |draft, cx| {
                    draft.consented.remove(&id);
                    cx.notify();
                });
            })
    });
    row(
        fl!("preferences-ai-consent"),
        Some(if given {
            fl!("preferences-ai-consent-given")
        } else {
            fl!("preferences-ai-consent-ask")
        }),
        div().children(revoke),
        cx,
    )
}

/// The cards of Preferences > AI.
pub(super) fn page(form: &AiForm, cx: &App) -> Vec<AnyElement> {
    let draft = form.draft.read(cx);
    let mut page = vec![group(
        None,
        vec![
            row(
                fl!("preferences-ai-enabled"),
                Some(fl!("preferences-ai-enabled-description")),
                switch(form, "pref-ai-enabled", draft.enabled, |d, on| {
                    d.enabled = on
                }),
                cx,
            ),
            row(
                fl!("preferences-ai-show-button"),
                Some(crate::i18n::fl_os!(
                    "preferences-ai-show-button-description",
                    "preferences-ai-show-button-description-macos"
                )),
                switch(form, "pref-ai-button", draft.show_button, |d, on| {
                    d.show_button = on
                }),
                cx,
            ),
        ],
        cx,
    )];

    page.push(group(
        Some(fl!("preferences-ai-provider")),
        vec![
            div()
                .p_1()
                .child(provider_list(form, cx))
                .into_any_element(),
        ],
        cx,
    ));

    if let Some(provider) = draft.provider {
        let mut rows = match provider {
            ProviderChoice::ClaudeApi => {
                vec![key_row(form, true, cx), model_input(form, provider, cx)]
            }
            ProviderChoice::OpenAiCompatible => openai_rows(form, cx),
            cli => vec![
                model_input(form, cli, cx),
                info_row(
                    fl!("preferences-ai-cli-sign-in"),
                    fl!(
                        "preferences-ai-cli-sign-in-description",
                        program = crate::ui::ai::provider_name(cli)
                    ),
                    cx,
                ),
            ],
        };
        rows.push(consent_row(form, provider, cx));
        page.push(group(
            Some(crate::ui::ai::provider_name(provider)),
            rows,
            cx,
        ));
    }

    let exceptions = rules::NEVER_SEND_EXCEPTIONS.join(", ");
    page.push(group(
        Some(fl!("preferences-ai-privacy")),
        vec![
            info_row(
                fl!("preferences-ai-staged-only"),
                fl!("preferences-ai-staged-only-description"),
                cx,
            ),
            info_row(
                fl!("preferences-ai-masking"),
                fl!("preferences-ai-masking-description"),
                cx,
            ),
            wide_row(
                fl!("preferences-ai-never-send-built-in"),
                Some(fl!(
                    "preferences-ai-never-send-built-in-description",
                    exceptions = exceptions
                )),
                chips(rules::NEVER_SEND.iter().map(|p| (*p).to_owned()), cx),
                cx,
            ),
            wide_row(
                fl!("preferences-ai-never-send"),
                Some(fl!("preferences-ai-never-send-description")),
                Textarea::new(&form.never_send).small(),
                cx,
            ),
            wide_row(
                fl!("preferences-ai-names-only"),
                Some(fl!("preferences-ai-names-only-description")),
                chips(
                    rules::LOCKFILES
                        .iter()
                        .chain(rules::GENERATED_NAMES)
                        .map(|p| (*p).to_owned()),
                    cx,
                ),
                cx,
            ),
            wide_row(
                fl!("preferences-ai-off-remotes"),
                Some(fl!("preferences-ai-off-remotes-description")),
                Textarea::new(&form.off_remotes).small(),
                cx,
            ),
        ],
        cx,
    ));

    page.push(group(
        Some(fl!("preferences-ai-instructions")),
        vec![
            wide_row(
                fl!("preferences-ai-instructions-global"),
                Some(fl!("preferences-ai-instructions-global-description")),
                Textarea::new(&form.instructions).small(),
                cx,
            ),
            row(
                fl!("preferences-ai-repo-files"),
                Some(fl!(
                    "preferences-ai-repo-files-description",
                    files = rules::INSTRUCTION_FILES.join(", ")
                )),
                switch(
                    form,
                    "pref-ai-repo-files",
                    draft.read_repo_instructions,
                    |d, on| d.read_repo_instructions = on,
                ),
                cx,
            ),
        ],
        cx,
    ));

    if let Some(repo) = &form.repo {
        let name = repo
            .trim_end_matches(['/', '\\'])
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or(repo)
            .to_owned();
        page.push(group(
            Some(fl!("preferences-ai-this-repo", name = name)),
            vec![
                row(
                    fl!("preferences-ai-repo-on"),
                    Some(repo.clone()),
                    switch(form, "pref-ai-repo-on", !draft.repo_off, |d, on| {
                        d.repo_off = !on
                    }),
                    cx,
                ),
                wide_row(
                    fl!("preferences-ai-instructions-repo"),
                    Some(fl!("preferences-ai-instructions-repo-description")),
                    Textarea::new(&form.repo_instructions).small(),
                    cx,
                ),
            ],
            cx,
        ));
    }

    page.push(group(
        Some(fl!("preferences-ai-disclosure")),
        vec![row(
            fl!("preferences-ai-assisted-by"),
            Some(fl!("preferences-ai-assisted-by-description")),
            switch(form, "pref-ai-assisted-by", draft.assisted_by, |d, on| {
                d.assisted_by = on
            }),
            cx,
        )],
        cx,
    ));

    let month = form.base.usage.month(tenon_ai::YearMonth::now());
    let spent = if month.requests == 0 {
        fl!("preferences-ai-usage-none")
    } else {
        fl!(
            "preferences-ai-usage",
            cost = crate::ai::cost_text(month.cost_usd),
            requests = month.requests,
            unpriced = month.unpriced_requests
        )
    };
    page.push(group(
        Some(fl!("preferences-ai-cost")),
        vec![
            row(
                fl!("preferences-ai-limit"),
                Some(fl!("preferences-ai-limit-description")),
                div().w(rems(8.)).child(Input::new(&form.limit).small()),
                cx,
            ),
            info_row(
                fl!("preferences-ai-usage-title"),
                format!(
                    "{spent} {}",
                    fl!("preferences-ai-prices", date = tenon_ai::PRICES_CHECKED)
                ),
                cx,
            ),
        ],
        cx,
    ));
    page
}
