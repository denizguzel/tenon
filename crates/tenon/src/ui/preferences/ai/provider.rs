//! The chosen provider: which one, its state, what it needs (key, server, model) and
//! whether changes may be sent there.

use gpui_kit::component::{Sizable as _, h_flex, input::Input, v_flex};
use gpui_kit::{
    App, ClickEvent, Context, IntoElement as _, ParentElement as _, Styled as _, Window, div,
};
use tenon_ai::OpenAiPreset;
use tenon_kit::controls::{ActionButton, Link};
use tenon_kit::foundations::{Badge, StatusDot, Tone};
use tenon_kit::list::{ChoiceList, ChoiceRow};
use tenon_kit::menu::{DropdownButton, Menu, MenuItem};
use tenon_kit::setting::{GroupRow, SettingRow, SettingsGroup, WideRow};

use super::status::Status;
use super::{AiForm, KeyStatus, Models, key_status_text};
use crate::ai::ProviderChoice;
use crate::i18n::fl;
use crate::ui::icons::Ph;
use crate::ui::preferences::Preferences;
use crate::ui::preferences::pages::input;

/// A provider choice: the provider, its name, a detail and whether it was found here.
type ProviderEntry = (ProviderChoice, String, String, bool);

impl AiForm {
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

impl Preferences {
    /// Before a provider is picked: every choice with what it takes.
    pub(super) fn ai_setup_group(&self) -> ProviderSetup {
        ProviderSetup(self.ai.clone())
    }

    /// The chosen provider: the picker with its state, then its key, server and model, and
    /// whether changes may be sent there.
    pub(super) fn ai_provider_group(
        &self,
        provider: ProviderChoice,
        cx: &mut Context<Self>,
    ) -> SettingsGroup {
        let form = &self.ai;
        let (entries, missing) = form.provider_entries(cx);
        let draft = form.draft.read(cx);
        let providers: Vec<ProviderChoice> = entries.iter().map(|entry| entry.0).collect();
        let selected = providers.iter().position(|p| *p == provider).unwrap_or(0);
        // The button reads as the menu's item does.
        let name = entries
            .get(selected)
            .map(|entry| entry.1.clone())
            .unwrap_or_default();
        let status = match provider {
            ProviderChoice::ClaudeApi => Status::api(&draft.claude_key),
            ProviderChoice::OpenAiCompatible => Status::server(
                draft.models.at(&form.server(cx)),
                !draft.openai_model.trim().is_empty(),
            ),
            cli => match cli.cli() {
                Some(kind) => Status::cli(draft.detected.as_deref(), kind),
                None => Status::Detecting,
            },
        };
        let picker = {
            let form = form.clone();
            let menu = Menu::new().radio_group(
                entries.iter().map(|entry| entry.1.clone()),
                selected,
                move |ix, _, cx| {
                    if let Some(provider) = providers.get(ix).copied() {
                        form.edit(cx, |draft| draft.provider = Some(provider));
                    }
                },
            );
            DropdownButton::new("pref-ai-provider-pick", menu)
                .small()
                .label(name)
                .accessible_label(fl!("preferences-ai-provider"))
        };
        let mut group = SettingsGroup::new().title(fl!("preferences-ai-where")).row(
            SettingRow::new("pref-ai-provider", fl!("preferences-ai-provider"))
                .rich_description(StatusDot::new(status.tone(), status.text()).wrap(true))
                .control(picker),
        );
        group = match provider {
            ProviderChoice::ClaudeApi => group
                .row(self.key_row(true, cx))
                .row(self.model_row(provider)),
            ProviderChoice::OpenAiCompatible => {
                let (server, key, model) = self.openai_rows(cx);
                group.row(server).row(key).row(model)
            }
            cli => group.row(self.model_row(cli)),
        };
        // How Tenon runs a CLI, and which of them are not here.
        let sign_in = provider.cli().map(|_| {
            div()
                .child(fl!(
                    "preferences-ai-cli-sign-in-description",
                    program = crate::ui::ai::provider_name(provider)
                ))
                .into_any_element()
        });
        let notes: Vec<_> = sign_in
            .into_iter()
            .chain(provider.cli().and_then(|_| missing_note(form, &missing)))
            .collect();
        group = group.row(consent_row(form, provider, cx));
        if !notes.is_empty() {
            group = group.footer(v_flex().gap_1().children(notes));
        }
        group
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
            Some(state) => row.control(input(&state)),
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
                .loading(matches!(
                    draft.models.at(&form.server(cx)),
                    Models::Loading(_)
                ))
                .on_click(move |_, window, cx| form.load_models(window, cx))
        };
        let listed = draft.models.at(&form.server(cx));
        let menu = match listed {
            Models::Loaded(_, models) if models.is_empty() => {
                Menu::new().item(MenuItem::new(fl!("preferences-ai-models-none")).disabled(true))
            }
            Models::Loaded(_, models) => Menu::new().items(models.iter().map(|model| {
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
        let model = SettingRow::new("pref-ai-openai-model", fl!("preferences-ai-model"))
            .control(h_flex().gap_2().child(load).child(picker));
        let model = if draft.openai_model.trim().is_empty() {
            model.description(fl!("preferences-ai-model-openai"))
        } else {
            model
        };
        (server, key, model)
    }
}

/// The choices before one is picked: CLIs found here first, each with what it takes.
pub(super) struct ProviderSetup(AiForm);

impl ProviderSetup {
    pub(super) fn group(self, cx: &App) -> SettingsGroup {
        let form = self.0;
        let (entries, missing) = form.provider_entries(cx);
        let detecting = form.draft.read(cx).detected.is_none();
        let providers: Vec<ProviderChoice> = entries.iter().map(|entry| entry.0).collect();
        let mut list = ChoiceList::new("pref-ai-providers")
            .divided(true)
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
        let note = if detecting {
            Some(
                div()
                    .child(fl!("preferences-ai-detecting"))
                    .into_any_element(),
            )
        } else {
            missing_note(&form, &missing)
        };
        let group = SettingsGroup::new()
            .title(fl!("preferences-ai-choose"))
            .row(GroupRow::bare(list));
        match note {
            Some(note) => group.footer(note),
            None => group,
        }
    }
}

/// The CLIs not found on this computer, with a way to look again.
fn missing_note(form: &AiForm, missing: &[ProviderChoice]) -> Option<gpui_kit::AnyElement> {
    if missing.is_empty() {
        return None;
    }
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
                Link::new("pref-ai-look-again", fl!("preferences-ai-look-again")).on_click(again),
            )
            .into_any_element(),
    )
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
