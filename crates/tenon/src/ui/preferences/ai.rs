//! Preferences > AI: what the tab edits ([`AiForm`]), with the key, model and CLI lookups
//! it runs in the background. `page` draws the tab, `provider` the chosen provider's
//! settings, `privacy` the subpages about what is sent and followed, `status` words the
//! provider's state. API keys go to the system keychain as soon as they are saved and are
//! never shown back.

use std::collections::BTreeSet;

use gpui_kit::component::input::{InputState, TextareaState};
use gpui_kit::{App, AppContext as _, Entity, Window};
use tenon_ai::{ApiKey, Cancel, CliInfo, KeyAccount, KeySource, ModelInfo, OpenAiPreset};

use crate::ai::{AiSettings, ProviderChoice};
use crate::i18n::fl;

mod page;
mod privacy;
mod provider;
mod status;

/// Whether a key is stored, as far as Tenon may tell (never the key itself).
#[derive(Clone)]
enum KeyStatus {
    Checking,
    Missing,
    Keychain,
    Environment(&'static str),
    Failed(String),
}

/// The models an OpenAI-compatible server lists, with the address that was asked.
#[derive(Clone)]
enum Models {
    NotLoaded,
    Loading(String),
    Loaded(String, Vec<ModelInfo>),
    Failed(String, String),
}

impl Models {
    /// What is known about the server at `url`: an answer from another address says nothing.
    fn at(&self, url: &str) -> &Models {
        match self {
            Models::Loading(asked) | Models::Loaded(asked, _) | Models::Failed(asked, _)
                if asked == url =>
            {
                self
            }
            _ => &Models::NotLoaded,
        }
    }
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
        // The server's answer was to the old key.
        if !anthropic {
            self.edit(cx, |draft| draft.models = Models::NotLoaded);
        }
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
            draft.models = Models::Loading(base_url.clone());
            cx.notify();
        });
        self.check_key(tenon_ai::key_account_for(&base_url), window, cx);
        let draft = self.draft.clone();
        window
            .spawn(cx, async move |cx| {
                let url = base_url.clone();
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
                            Ok(models) => Models::Loaded(url, models),
                            Err(error) => Models::Failed(url, crate::text::error(&error)),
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

    /// The server's address as typed.
    fn server(&self, cx: &App) -> String {
        self.base_url.read(cx).value().trim().to_owned()
    }

    /// Changes the draft; the view applies it.
    fn edit(&self, cx: &mut App, change: impl FnOnce(&mut AiDraft)) {
        self.draft.update(cx, |draft, cx| {
            change(draft);
            cx.notify();
        });
    }

    /// How many lines of `textarea` hold something.
    fn line_count(textarea: &Entity<TextareaState>, cx: &App) -> usize {
        lines(&textarea.read(cx).value()).len()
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
