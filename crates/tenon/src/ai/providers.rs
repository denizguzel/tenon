//! Turns the settings into a provider ready to send a request. Blocks (keychain, finding
//! a CLI, Codex's model list); call it off the UI thread.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use tenon_ai::{
    AnthropicProvider, Cancel, CliKind, CliProvider, KeyAccount, OpenAiProvider, Provider,
    SystemKeychain,
};
use tenon_model::{AiFailure, Error, ErrorKind, Result};

use super::settings::{AiSettings, ProviderChoice};

/// The provider `choice` stands for, with its model and key.
pub(crate) fn build_provider(
    settings: &AiSettings,
    choice: ProviderChoice,
) -> Result<Arc<dyn Provider>> {
    let model = settings.model(choice);
    match choice {
        ProviderChoice::ClaudeApi => {
            let key = tenon_ai::require_key(&SystemKeychain, &KeyAccount::Anthropic)?;
            Ok(Arc::new(AnthropicProvider::new(
                key,
                model.unwrap_or_else(|| tenon_ai::ANTHROPIC_DEFAULT_MODEL.to_owned()),
            )))
        }
        ProviderChoice::OpenAiCompatible => {
            let base_url = settings.base_url.trim().to_owned();
            let key = openai_key(&base_url);
            Ok(Arc::new(OpenAiProvider::new(
                base_url,
                key,
                model.unwrap_or_default(),
            )))
        }
        cli => {
            let kind = cli.cli().unwrap_or(CliKind::ClaudeCode);
            let Some(program) = tenon_ai::locate(kind) else {
                return Err(Error::new(
                    ErrorKind::Ai {
                        provider: kind.provider(),
                        failure: AiFailure::CliMissing {
                            program: kind.program_name().to_owned(),
                        },
                    },
                    format!("{} is not on PATH", kind.program_name()),
                ));
            };
            let model = match (kind, model) {
                // Codex's default may not be in the user's catalog yet; the program's own
                // default is better than a failure then. A model the user named is kept.
                (CliKind::Codex, Some(model)) if settings.model_override(cli).trim().is_empty() => {
                    codex_default(&program, &model)
                }
                (_, model) => model,
            };
            Ok(Arc::new(CliProvider::new(kind, program, model)))
        }
    }
}

/// The key for an OpenAI-compatible server, if one is stored or set in the environment.
/// Local servers need none, so a keychain that cannot be read is no failure here.
pub(crate) fn openai_key(base_url: &str) -> Option<tenon_ai::ApiKey> {
    match tenon_ai::load_key(&SystemKeychain, &tenon_ai::key_account_for(base_url)) {
        Ok(found) => found.map(|(key, _)| key),
        Err(error) => {
            tracing::warn!("cannot read the key for {base_url}: {error}");
            None
        }
    }
}

/// `requested` if Codex's catalog has it, else `None` (the program's default). The
/// catalog is read once per program.
fn codex_default(program: &Path, requested: &str) -> Option<String> {
    static CATALOGS: Mutex<Option<HashMap<PathBuf, Vec<tenon_ai::ModelInfo>>>> = Mutex::new(None);
    let mut catalogs = CATALOGS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let catalogs = catalogs.get_or_insert_with(HashMap::new);
    if !catalogs.contains_key(program) {
        match tenon_ai::codex_models(program, &Cancel::new()) {
            Ok(models) => {
                catalogs.insert(program.to_path_buf(), models);
            }
            // Without a catalog the requested model is tried as it is.
            Err(error) => {
                tracing::warn!("cannot read Codex's models: {error}");
                return Some(requested.to_owned());
            }
        }
    }
    let catalog = catalogs.get(program).map(Vec::as_slice).unwrap_or_default();
    tenon_ai::codex_model_or_default(requested, catalog)
}
