//! Preferences > AI: the status card (on or off, this month's use, the open repository),
//! then where messages come from (the provider: installed CLIs first, then the Claude API
//! with a key, then any OpenAI-compatible server), what is sent (every privacy rule, the
//! remotes AI stays off for) and how messages are written (instructions, the
//! `Assisted-by:` trailer, the monthly soft limit). API keys go to the system keychain as
//! soon as they are saved and are never shown back.

use std::collections::BTreeSet;

use gpui_kit::component::{
    Disableable as _, Sizable as _, h_flex,
    input::{Input, InputState, Textarea, TextareaState},
    switch::Switch,
};
use gpui_kit::{
    App, AppContext as _, ClickEvent, Context, Entity, IntoElement, ParentElement as _,
    Styled as _, Window, div,
};
use tenon_ai::{ApiKey, Cancel, CliInfo, KeyAccount, KeySource, ModelInfo, OpenAiPreset};
use tenon_backend::commit_context_rules as rules;
use tenon_kit::controls::{ActionButton, Link};
use tenon_kit::foundations::tokens::width;
use tenon_kit::foundations::{Badge, Chip, Tone, text};
use tenon_kit::list::{ChoiceList, ChoiceRow};
use tenon_kit::menu::{DropdownButton, Menu, MenuItem};
use tenon_kit::setting::{GroupRow, LockedValue, SettingRow, SettingsGroup, SettingsPage, WideRow};

use super::{AI_TAB, Preferences, REPO_TAB, Sub};
use crate::ai::{AiSettings, ProviderChoice};
use crate::i18n::{fl, fl_os};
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

/// A provider choice: the provider, its name, a detail and whether it was found here.
type ProviderEntry = (ProviderChoice, String, String, bool);

/// The AI choices being edited that are not kept in an input.
pub(super) struct AiDraft {
    enabled: bool,
    show_button: bool,
    provider: Option<ProviderChoice>,
    openai_model: String,
    consented: BTreeSet<String>,
    read_repo_instructions: bool,
    assisted_by: bool,
    pub(super) repo_off: bool,
    /// The CLIs found on this machine; `None` while looking.
    detected: Option<Vec<CliInfo>>,
    claude_key: KeyStatus,
    openai_key: KeyStatus,
    models: Models,
}

/// Everything Preferences > AI edits. The view observes `draft` and applies its changes.
#[derive(Clone)]
pub(super) struct AiForm {
    pub(super) draft: Entity<AiDraft>,
    /// The model each provider other than OpenAI-compatible servers is asked for.
    models: Vec<(ProviderChoice, Entity<InputState>)>,
    claude_key: Entity<InputState>,
    openai_key: Entity<InputState>,
    base_url: Entity<InputState>,
    never_send: Entity<TextareaState>,
    off_remotes: Entity<TextareaState>,
    instructions: Entity<TextareaState>,
    pub(super) repo_instructions: Entity<TextareaState>,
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
            .auto_grow(4, 12)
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

    /// The one-line inputs whose text is a setting (not the keys, which have Save).
    pub(super) fn inputs(&self) -> Vec<Entity<InputState>> {
        self.models
            .iter()
            .map(|(_, state)| state.clone())
            .chain([self.base_url.clone(), self.limit.clone()])
            .collect()
    }

    /// The text areas, each a setting.
    pub(super) fn textareas(&self) -> Vec<Entity<TextareaState>> {
        vec![
            self.never_send.clone(),
            self.off_remotes.clone(),
            self.instructions.clone(),
            self.repo_instructions.clone(),
        ]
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
        settings.monthly_limit_usd = self.limit_value(cx);
        settings
    }

    fn limit_value(&self, cx: &App) -> Option<f64> {
        self.limit
            .read(cx)
            .value()
            .trim()
            .trim_start_matches('$')
            .replace(',', ".")
            .parse::<f64>()
            .ok()
            .filter(|limit| limit.is_finite() && *limit > 0.0)
    }

    /// Saves what the dialog shows, keeping the usage counted meanwhile.
    pub(super) fn apply(values: &AiSettings, cx: &mut App) {
        crate::ui::ai::update(cx, |settings| {
            let usage = std::mem::take(&mut settings.usage);
            *settings = values.clone();
            settings.usage = usage;
        });
    }

    /// Changes the draft; the view applies it.
    fn edit(&self, cx: &mut App, change: impl FnOnce(&mut AiDraft)) {
        self.draft.update(cx, |draft, cx| {
            change(draft);
            cx.notify();
        });
    }

    /// The model `provider` is asked for: the one named here, or its default.
    fn model_of(&self, provider: ProviderChoice, cx: &App) -> Option<String> {
        let named = match provider {
            ProviderChoice::OpenAiCompatible => self.draft.read(cx).openai_model.clone(),
            provider => self
                .models
                .iter()
                .find(|(p, _)| *p == provider)
                .map(|(_, state)| state.read(cx).value().to_string())
                .unwrap_or_default(),
        };
        Some(named.trim().to_owned())
            .filter(|named| !named.is_empty())
            .or_else(|| provider.default_model().map(str::to_owned))
    }

    /// How many lines of `textarea` hold something.
    fn line_count(textarea: &Entity<TextareaState>, cx: &App) -> usize {
        lines(&textarea.read(cx).value()).len()
    }

    /// A switch bound to one of the draft's flags.
    fn switch(
        &self,
        id: &'static str,
        label: String,
        checked: bool,
        set: fn(&mut AiDraft, bool),
    ) -> Switch {
        let form = self.clone();
        Switch::new(id)
            .checked(checked)
            .accessibility_label(label)
            .on_click(move |checked, _, cx| form.edit(cx, |draft| set(draft, *checked)))
    }

    /// The provider choices: CLIs found here first, then the Claude API, then
    /// OpenAI-compatible servers, as (provider, name, detail, found here); and the CLIs not
    /// found.
    fn provider_entries(&self, cx: &App) -> (Vec<ProviderEntry>, Vec<ProviderChoice>) {
        let draft = self.draft.read(cx);
        let mut entries = Vec::new();
        let mut missing = Vec::new();
        if let Some(found) = &draft.detected {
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
                        entries.push((
                            provider,
                            crate::ui::ai::provider_name(provider),
                            detail,
                            true,
                        ));
                    }
                    None => missing.push(provider),
                }
            }
        }
        entries.push((
            ProviderChoice::ClaudeApi,
            fl!("preferences-ai-claude-api"),
            fl!("preferences-ai-claude-api-detail"),
            false,
        ));
        entries.push((
            ProviderChoice::OpenAiCompatible,
            fl!("preferences-ai-openai"),
            fl!("preferences-ai-openai-detail"),
            false,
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
                    false,
                ),
            );
        }
        (entries, missing)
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

/// Patterns as chips that wrap.
fn chips(id: &'static str, items: impl IntoIterator<Item = String>) -> impl IntoElement {
    h_flex().flex_wrap().gap_1().children(
        items
            .into_iter()
            .enumerate()
            .map(|(ix, item)| Chip::new((id, ix), item)),
    )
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

/// A text area as the only content of a group's row.
fn text_area_row(state: &Entity<TextareaState>) -> GroupRow {
    GroupRow::custom(
        div()
            .flex_1()
            .min_w_0()
            .py_1()
            .child(Textarea::new(state).small()),
    )
}

impl Preferences {
    pub(super) fn ai_page(&mut self, cx: &mut Context<Self>) -> SettingsPage {
        let form = self.ai.clone();
        let draft = form.draft.read(cx);
        let on = draft.enabled;
        let (provider, show_button, assisted_by) =
            (draft.provider, draft.show_button, draft.assisted_by);

        let description = if !on {
            fl!("preferences-ai-enabled-description")
        } else {
            match provider {
                None => fl!("preferences-ai-status-no-provider"),
                Some(provider) => match form.model_of(provider, cx) {
                    Some(model) => fl!(
                        "preferences-ai-status-on",
                        provider = crate::ui::ai::provider_name(provider),
                        model = model
                    ),
                    None => fl!(
                        "preferences-ai-status-on-default",
                        provider = crate::ui::ai::provider_name(provider)
                    ),
                },
            }
        };
        let month = crate::ui::ai::settings(cx)
            .usage
            .month(tenon_ai::YearMonth::now());
        let this_month = fl!(
            "preferences-ai-month-value",
            count = month.requests,
            cost = crate::ai::cost_text(month.cost_usd)
        );

        let provider_value = match provider {
            None => fl!("preferences-ai-provider-none"),
            Some(provider) => match form.model_of(provider, cx) {
                Some(model) => fl!(
                    "preferences-ai-provider-value",
                    provider = crate::ui::ai::provider_name(provider),
                    model = model
                ),
                None => crate::ui::ai::provider_name(provider),
            },
        };
        let patterns = rules::NEVER_SEND.len() + AiForm::line_count(&form.never_send, cx);
        let remotes = AiForm::line_count(&form.off_remotes, cx);
        let instructions = AiForm::line_count(&form.instructions, cx);
        let limit = form
            .limit_value(cx)
            .map(crate::ai::cost_text)
            .unwrap_or_else(|| fl!("preferences-ai-limit-placeholder"));

        let enabled = {
            let toggle = form.clone();
            SettingRow::new("pref-ai-enabled-row", fl!("preferences-ai-enabled"))
                .description(description)
                .control(form.switch(
                    "pref-ai-enabled",
                    fl!("preferences-ai-enabled"),
                    on,
                    |d, on| d.enabled = on,
                ))
                .on_toggle(move |_, _, cx| toggle.edit(cx, |d| d.enabled = !on))
        };
        let button = {
            let toggle = form.clone();
            SettingRow::new("pref-ai-button-row", fl!("preferences-ai-show-button"))
                .description(fl_os!(
                    "preferences-ai-show-button-description",
                    "preferences-ai-show-button-description-macos"
                ))
                .disabled(!on)
                .control(
                    form.switch(
                        "pref-ai-button",
                        fl!("preferences-ai-show-button"),
                        show_button,
                        |d, on| d.show_button = on,
                    )
                    .disabled(!on),
                )
                .on_toggle(move |_, _, cx| toggle.edit(cx, |d| d.show_button = !show_button))
        };
        let trailer = {
            let toggle = form.clone();
            SettingRow::new("pref-ai-assisted-row", fl!("preferences-ai-assisted-by"))
                .description(fl!("preferences-ai-assisted-by-description"))
                .disabled(!on)
                .control(
                    form.switch(
                        "pref-ai-assisted-by",
                        fl!("preferences-ai-assisted-by"),
                        assisted_by,
                        |d, on| d.assisted_by = on,
                    )
                    .disabled(!on),
                )
                .on_toggle(move |_, _, cx| toggle.edit(cx, |d| d.assisted_by = !assisted_by))
        };

        SettingsPage::new()
            .title(self.tab_title(AI_TAB))
            .hint(fl!("preferences-ai-hint"))
            .child(
                SettingsGroup::new()
                    .row(enabled)
                    .row(
                        SettingRow::new("pref-ai-month", fl!("preferences-ai-usage-title"))
                            .value(this_month)
                            .disabled(!on)
                            .on_click(Self::open_sub(Sub::AiLimit, cx)),
                    )
                    .row(
                        SettingRow::new("pref-ai-provider", fl!("preferences-ai-provider"))
                            .value(provider_value)
                            .disabled(!on)
                            .on_click(Self::open_sub(Sub::AiProvider, cx)),
                    )
                    .row(button),
            )
            .child(
                SettingsGroup::new()
                    .title(fl!("preferences-ai-what"))
                    .dimmed(!on)
                    .row(
                        SettingRow::new("pref-ai-privacy", fl!("preferences-ai-privacy"))
                            .description(fl!("preferences-ai-privacy-summary", count = patterns))
                            .disabled(!on)
                            .on_click(Self::open_sub(Sub::AiPrivacy, cx)),
                    )
                    .row(
                        SettingRow::new("pref-ai-remotes", fl!("preferences-ai-off-remotes"))
                            .value(fl!("preferences-ai-patterns-count", count = remotes))
                            .disabled(!on)
                            .on_click(Self::open_sub(Sub::AiRemotes, cx)),
                    ),
            )
            .child(
                SettingsGroup::new()
                    .title(fl!("preferences-ai-how"))
                    .dimmed(!on)
                    .row(
                        SettingRow::new("pref-ai-instructions", fl!("preferences-ai-instructions"))
                            .value(fl!("preferences-ai-lines-count", count = instructions))
                            .disabled(!on)
                            .on_click(Self::open_sub(Sub::AiInstructions, cx)),
                    )
                    .row(trailer)
                    .row(
                        SettingRow::new("pref-ai-limit", fl!("preferences-ai-limit"))
                            .value(limit)
                            .disabled(!on)
                            .on_click(Self::open_sub(Sub::AiLimit, cx)),
                    ),
            )
    }

    /// The providers as radio rows, and the chosen one's key, model and consent.
    pub(super) fn ai_provider_page(&mut self, cx: &mut Context<Self>) -> SettingsPage {
        let form = self.ai.clone();
        let (entries, missing) = form.provider_entries(cx);
        let draft = form.draft.read(cx);
        let (chosen, detecting) = (draft.provider, draft.detected.is_none());
        let providers: Vec<ProviderChoice> = entries.iter().map(|entry| entry.0).collect();
        let mut list = ChoiceList::new("pref-ai-providers")
            .divided(true)
            .selected(providers.iter().position(|p| Some(*p) == chosen))
            .on_change({
                let form = form.clone();
                move |ix, _, cx| {
                    if let Some(provider) = providers.get(ix).copied() {
                        form.edit(cx, |draft| draft.provider = Some(provider));
                    }
                }
            });
        for (_, name, detail, found) in entries {
            let row = ChoiceRow::new(name).description(detail);
            list = list.row(if found {
                row.trailing(Badge::new(fl!("preferences-ai-found")).tone(Tone::Success))
            } else {
                row
            });
        }
        let footer = if detecting {
            Some(
                div()
                    .child(fl!("preferences-ai-detecting"))
                    .into_any_element(),
            )
        } else if missing.is_empty() {
            None
        } else {
            let names = missing
                .iter()
                .map(|p| crate::ui::ai::provider_name(*p))
                .collect::<Vec<_>>()
                .join(", ");
            let again = {
                let form = form.clone();
                move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                    form.edit(cx, |draft| draft.detected = None);
                    form.detect(window, cx);
                }
            };
            Some(
                h_flex()
                    .flex_wrap()
                    .gap_x_1()
                    .child(fl!("preferences-ai-cli-not-found", names = names))
                    .child(
                        Link::new("pref-ai-look-again", fl!("preferences-ai-look-again"))
                            .on_click(again),
                    )
                    .into_any_element(),
            )
        };
        let mut providers_group = SettingsGroup::new().row(GroupRow::bare(list));
        if let Some(footer) = footer {
            providers_group = providers_group.footer(footer);
        }
        let mut page = SettingsPage::new()
            .child(self.subpage_header(Sub::AiProvider, None, cx))
            .child(providers_group);
        if let Some(provider) = chosen {
            page = page.child(self.provider_group(provider, cx));
        }
        page
    }

    /// The chosen provider's settings: key, server and model, and whether changes may be
    /// sent there.
    fn provider_group(&self, provider: ProviderChoice, cx: &mut Context<Self>) -> SettingsGroup {
        let form = &self.ai;
        let mut group = SettingsGroup::new().title(crate::ui::ai::provider_name(provider));
        group = match provider {
            ProviderChoice::ClaudeApi => group
                .row(self.key_row(true, cx))
                .row(self.model_row(provider)),
            ProviderChoice::OpenAiCompatible => {
                let (server, key, model) = self.openai_rows(cx);
                group.row(server).row(key).row(model)
            }
            cli => group.row(self.model_row(cli)).row(
                SettingRow::new("pref-ai-sign-in", fl!("preferences-ai-cli-sign-in")).description(
                    fl!(
                        "preferences-ai-cli-sign-in-description",
                        program = crate::ui::ai::provider_name(cli)
                    ),
                ),
            ),
        };
        group.row(consent_row(form, provider, cx))
    }

    /// The key's input with Save and Remove; the description says whether one is stored.
    fn key_row(&self, anthropic: bool, cx: &mut Context<Self>) -> WideRow {
        let form = &self.ai;
        let draft = form.draft.read(cx);
        let (state, status, label, id) = if anthropic {
            (
                &form.claude_key,
                &draft.claude_key,
                fl!("preferences-ai-key"),
                "pref-ai-key",
            )
        } else {
            (
                &form.openai_key,
                &draft.openai_key,
                fl!("preferences-ai-key-optional"),
                "pref-ai-openai-key",
            )
        };
        let stored = matches!(status, KeyStatus::Keychain);
        let save = {
            let form = form.clone();
            ActionButton::new(
                if anthropic {
                    "pref-ai-key-save"
                } else {
                    "pref-ai-openai-key-save"
                },
                fl!("preferences-ai-key-save"),
            )
            .small()
            .on_click(move |_, window, cx| form.save_key(anthropic, false, window, cx))
        };
        let remove = stored.then(|| {
            let form = form.clone();
            ActionButton::ghost(
                if anthropic {
                    "pref-ai-key-remove"
                } else {
                    "pref-ai-openai-key-remove"
                },
                fl!("preferences-ai-key-remove"),
            )
            .small()
            .on_click(move |_, window, cx| form.save_key(anthropic, true, window, cx))
        });
        WideRow::new(id, label)
            .description(key_status_text(status))
            .control(
                h_flex()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(Input::new(state).small().mask_toggle()),
                    )
                    .child(save)
                    .children(remove),
            )
    }

    /// The model a provider other than an OpenAI-compatible server is asked for.
    fn model_row(&self, provider: ProviderChoice) -> SettingRow {
        let state = self
            .ai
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
        let row =
            SettingRow::new("pref-ai-model", fl!("preferences-ai-model")).description(description);
        match state {
            Some(state) => row.control(super::pages::input(&state)),
            None => row,
        }
    }

    /// The server's address with presets, its optional key, and its model picked from the
    /// models the server lists.
    fn openai_rows(&self, cx: &mut Context<Self>) -> (WideRow, WideRow, SettingRow) {
        let presets = Menu::new().items(OpenAiPreset::ALL.into_iter().map(|preset| {
            let name = crate::ai::preset_name(preset.base_url()).unwrap_or_default();
            MenuItem::new(format!("{name}  {}", preset.base_url())).on_click(cx.listener(
                move |this, _: &ClickEvent, window, cx| {
                    this.ai.base_url.update(cx, |input, cx| {
                        input.set_value(preset.base_url(), window, cx)
                    });
                    this.changed(window, cx);
                },
            ))
        }));
        let server = WideRow::new("pref-ai-server", fl!("preferences-ai-server"))
            .description(fl!("preferences-ai-server-description"))
            .control(
                h_flex()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(Input::new(&self.ai.base_url).small()),
                    )
                    .child(
                        DropdownButton::new("pref-ai-presets", presets)
                            .small()
                            .label(fl!("preferences-ai-presets")),
                    ),
            );
        let key = self.key_row(false, cx);

        let form = self.ai.clone();
        let draft = form.draft.read(cx);
        let chosen = draft.openai_model.trim().to_owned();
        let load = {
            let form = form.clone();
            ActionButton::new("pref-ai-load-models", fl!("preferences-ai-load-models"))
                .small()
                .icon(Ph::ArrowClockwise)
                .loading(matches!(draft.models, Models::Loading))
                .on_click(move |_, window, cx| form.load_models(window, cx))
        };
        let menu = match &draft.models {
            Models::Loaded(models) if models.is_empty() => {
                Menu::new().item(MenuItem::new(fl!("preferences-ai-models-none")).disabled(true))
            }
            Models::Loaded(models) => Menu::new().items(models.iter().map(|model| {
                let label = match &model.details {
                    Some(details) => format!("{}  ({details})", model.id),
                    None => model.id.clone(),
                };
                let (form, id) = (form.clone(), model.id.clone());
                MenuItem::new(label)
                    .checked(model.id == chosen)
                    .on_click(move |_, _, cx| {
                        let id = id.clone();
                        form.edit(cx, |draft| draft.openai_model = id);
                    })
            })),
            _ => Menu::new().item(MenuItem::new(fl!("preferences-ai-models-first")).disabled(true)),
        };
        let picker = DropdownButton::new("pref-ai-model-pick", menu)
            .small()
            .label(if chosen.is_empty() {
                fl!("preferences-ai-pick-model")
            } else {
                chosen
            });
        let note = match &draft.models {
            Models::Failed(error) => error.clone(),
            Models::Loaded(models) => fl!("preferences-ai-models-loaded", count = models.len()),
            _ => fl!("preferences-ai-model-openai"),
        };
        let model = SettingRow::new("pref-ai-openai-model", fl!("preferences-ai-model"))
            .description(note)
            .control(h_flex().gap_2().child(load).child(picker));
        (server, key, model)
    }

    /// Every privacy rule: what always holds, what is never sent, what is named only.
    pub(super) fn ai_privacy_page(&mut self, cx: &mut Context<Self>) -> SettingsPage {
        let always = |id: &'static str| {
            LockedValue::new(id, fl!("preferences-ai-always")).icon(Ph::LockSimple)
        };
        let exceptions = rules::NEVER_SEND_EXCEPTIONS.join(", ");
        SettingsPage::new()
            .child(self.subpage_header(Sub::AiPrivacy, None, cx))
            .child(
                SettingsGroup::new()
                    .row(
                        SettingRow::new("pref-ai-staged-only", fl!("preferences-ai-staged-only"))
                            .description(fl!("preferences-ai-staged-only-description"))
                            .control(always("pref-ai-staged-always")),
                    )
                    .row(
                        SettingRow::new("pref-ai-masking", fl!("preferences-ai-masking"))
                            .description(fl!("preferences-ai-masking-description"))
                            .control(always("pref-ai-masking-always")),
                    ),
            )
            .child(
                SettingsGroup::new()
                    .row(
                        WideRow::new(
                            "pref-ai-never-built-in",
                            fl!("preferences-ai-never-send-built-in"),
                        )
                        .description(fl!(
                            "preferences-ai-never-send-built-in-description",
                            exceptions = exceptions
                        ))
                        .control(chips(
                            "pref-ai-never-chip",
                            rules::NEVER_SEND.iter().map(|p| (*p).to_owned()),
                        )),
                    )
                    .row(
                        WideRow::new("pref-ai-never-send", fl!("preferences-ai-never-send"))
                            .description(fl!("preferences-ai-never-send-description"))
                            .control(Textarea::new(&self.ai.never_send).small()),
                    ),
            )
            .child(
                SettingsGroup::new().row(
                    WideRow::new("pref-ai-names-only", fl!("preferences-ai-names-only"))
                        .description(fl!("preferences-ai-names-only-description"))
                        .control(chips(
                            "pref-ai-names-chip",
                            rules::LOCKFILES
                                .iter()
                                .chain(rules::GENERATED_NAMES)
                                .map(|p| (*p).to_owned()),
                        )),
                ),
            )
    }

    pub(super) fn ai_remotes_page(&mut self, cx: &mut Context<Self>) -> SettingsPage {
        SettingsPage::new()
            .child(self.subpage_header(Sub::AiRemotes, None, cx))
            .child(
                SettingsGroup::new()
                    .row(text_area_row(&self.ai.off_remotes))
                    .footer(fl!("preferences-ai-off-remotes-description")),
            )
    }

    /// The instructions for every repository, the repository's own files, and the way to
    /// the open repository's instructions.
    pub(super) fn ai_instructions_page(&mut self, cx: &mut Context<Self>) -> SettingsPage {
        let form = self.ai.clone();
        let read_files = form.draft.read(cx).read_repo_instructions;
        let mut page = SettingsPage::new()
            .child(self.subpage_header(Sub::AiInstructions, None, cx))
            .child(
                SettingsGroup::new()
                    .title(fl!("preferences-ai-instructions-global"))
                    .row(text_area_row(&form.instructions))
                    .footer(fl!("preferences-ai-instructions-global-description")),
            )
            .child(
                SettingsGroup::new().row(
                    SettingRow::new("pref-ai-repo-files-row", fl!("preferences-ai-repo-files"))
                        .description(fl!(
                            "preferences-ai-repo-files-description",
                            files = rules::INSTRUCTION_FILES.join(", ")
                        ))
                        .control(form.switch(
                            "pref-ai-repo-files",
                            fl!("preferences-ai-repo-files"),
                            read_files,
                            |d, on| d.read_repo_instructions = on,
                        ))
                        .on_toggle({
                            let toggle = form.clone();
                            move |_, _, cx| {
                                toggle.edit(cx, |d| d.read_repo_instructions = !read_files)
                            }
                        }),
                ),
            );
        if self.repo.is_some() {
            let count = AiForm::line_count(&form.repo_instructions, cx);
            page = page.child(
                SettingsGroup::new().row(
                    SettingRow::new(
                        "pref-ai-repo-instructions",
                        fl!("preferences-ai-instructions-repo"),
                    )
                    .description(fl!("preferences-ai-this-repo", name = self.repo_name()))
                    .value(fl!("preferences-ai-lines-count", count = count))
                    .on_click(Self::go_to(
                        REPO_TAB,
                        vec![Sub::RepoInstructions],
                        cx,
                    )),
                ),
            );
        }
        page
    }

    /// The monthly soft limit and this month's estimated cost.
    pub(super) fn ai_limit_page(&mut self, cx: &mut Context<Self>) -> SettingsPage {
        let month = crate::ui::ai::settings(cx)
            .usage
            .month(tenon_ai::YearMonth::now());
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
        SettingsPage::new()
            .child(self.subpage_header(Sub::AiLimit, None, cx))
            .child(
                SettingsGroup::new().row(
                    SettingRow::new("pref-ai-limit-row", fl!("preferences-ai-limit"))
                        .description(fl!("preferences-ai-limit-description"))
                        .control(
                            div()
                                .w(width::FIELD_NARROW)
                                .child(Input::new(&self.ai.limit).small()),
                        ),
                ),
            )
            .child(
                SettingsGroup::new()
                    .title(fl!("preferences-ai-usage-title"))
                    .row(GroupRow::custom(text::body(spent)))
                    .footer(fl!(
                        "preferences-ai-prices",
                        date = tenon_ai::PRICES_CHECKED
                    )),
            )
    }

    /// AI in the open repository: on or off, and its own instructions.
    pub(super) fn repo_ai_group(&self, cx: &mut Context<Self>) -> SettingsGroup {
        let form = &self.ai;
        let repo_off = form.draft.read(cx).repo_off;
        let count = AiForm::line_count(&form.repo_instructions, cx);
        let toggle = form.clone();
        SettingsGroup::new()
            .title(fl!("preferences-tab-ai"))
            .row(
                SettingRow::new("pref-ai-repo-on-row", fl!("preferences-ai-repo-on"))
                    .control(form.switch(
                        "pref-ai-repo-on",
                        fl!("preferences-ai-repo-on"),
                        !repo_off,
                        |d, on| d.repo_off = !on,
                    ))
                    .on_toggle(move |_, _, cx| toggle.edit(cx, |d| d.repo_off = !repo_off)),
            )
            .row(
                SettingRow::new(
                    "pref-repo-instructions",
                    fl!("preferences-ai-instructions-repo"),
                )
                .description(fl!("preferences-ai-instructions-repo-description"))
                .value(fl!("preferences-ai-lines-count", count = count))
                .on_click(Self::open_sub(Sub::RepoInstructions, cx)),
            )
    }

    pub(super) fn repo_instructions_page(&mut self, cx: &mut Context<Self>) -> SettingsPage {
        SettingsPage::new()
            .child(self.subpage_header(Sub::RepoInstructions, None, cx))
            .child(
                SettingsGroup::new()
                    .row(text_area_row(&self.ai.repo_instructions))
                    .footer(fl!("preferences-ai-instructions-repo-description")),
            )
    }
}

/// Whether changes may be sent to the chosen provider, with Revoke.
fn consent_row(form: &AiForm, provider: ProviderChoice, cx: &App) -> SettingRow {
    let draft = form.draft.read(cx);
    let mut probe = form.base.clone();
    probe.base_url = form.base_url.read(cx).value().trim().to_owned();
    let id = probe.consent_id(provider);
    let given = draft.consented.contains(&id);
    let row =
        SettingRow::new("pref-ai-consent", fl!("preferences-ai-consent")).description(if given {
            fl!("preferences-ai-consent-given")
        } else {
            fl!("preferences-ai-consent-ask")
        });
    if !given {
        return row;
    }
    let form = form.clone();
    row.control(
        ActionButton::new("pref-ai-revoke", fl!("preferences-ai-consent-revoke"))
            .small()
            .on_click(move |_, _, cx| {
                let id = id.clone();
                form.edit(cx, |draft| {
                    draft.consented.remove(&id);
                });
            }),
    )
}
