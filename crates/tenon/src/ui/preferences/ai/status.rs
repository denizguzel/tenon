//! The state of the chosen provider, as its row says it: found, ready, connected, or what
//! is missing.

use tenon_ai::{CliInfo, CliKind};
use tenon_kit::foundations::Tone;

use super::{KeyStatus, Models};
use crate::i18n::fl;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Status {
    /// Still looking for the CLIs.
    Detecting,
    Found {
        path: String,
        version: Option<String>,
    },
    NotFound,
    CheckingKey,
    NeedsKey,
    /// The Claude API has a key.
    Ready,
    KeyFailed(String),
    /// An OpenAI-compatible server without one of its models picked.
    NoModel,
    Connecting,
    /// The server answered with this many models, none of them picked yet.
    PickOne(usize),
    /// The server listed this many models.
    Connected(usize),
    Unreachable(String),
    /// A model is picked, but the server was not asked since the dialog opened.
    Untested,
}

impl Status {
    /// A CLI provider: whether it was found on this computer.
    pub(super) fn cli(detected: Option<&[CliInfo]>, kind: CliKind) -> Self {
        let Some(found) = detected else {
            return Status::Detecting;
        };
        match found.iter().find(|info| info.kind == kind) {
            Some(info) => Status::Found {
                path: info.program.display().to_string(),
                version: info.version.clone(),
            },
            None => Status::NotFound,
        }
    }

    /// The Claude API: whether there is a key to use.
    pub(super) fn api(key: &KeyStatus) -> Self {
        match key {
            KeyStatus::Checking => Status::CheckingKey,
            KeyStatus::Missing => Status::NeedsKey,
            KeyStatus::Keychain | KeyStatus::Environment(_) => Status::Ready,
            KeyStatus::Failed(error) => Status::KeyFailed(error.clone()),
        }
    }

    /// An OpenAI-compatible server: `models` is what the server at the address shown
    /// answered. A request in flight or a failure says more than the missing model.
    pub(super) fn server(models: &Models, has_model: bool) -> Self {
        match models {
            Models::Loading(_) => Status::Connecting,
            Models::Failed(_, error) => Status::Unreachable(error.clone()),
            Models::Loaded(_, models) if !has_model => Status::PickOne(models.len()),
            _ if !has_model => Status::NoModel,
            Models::Loaded(_, models) => Status::Connected(models.len()),
            Models::NotLoaded => Status::Untested,
        }
    }

    pub(super) fn tone(&self) -> Tone {
        match self {
            Status::Found { .. } | Status::Ready | Status::Connected(_) => Tone::Success,
            Status::NeedsKey | Status::NoModel | Status::PickOne(_) => Tone::Warning,
            Status::NotFound | Status::KeyFailed(_) | Status::Unreachable(_) => Tone::Danger,
            Status::Detecting | Status::CheckingKey | Status::Connecting | Status::Untested => {
                Tone::Muted
            }
        }
    }

    pub(super) fn text(&self) -> String {
        match self {
            Status::Detecting => fl!("preferences-ai-detecting"),
            Status::Found {
                path,
                version: Some(version),
            } => fl!(
                "preferences-ai-cli-found-version",
                version = version.as_str(),
                path = path.as_str()
            ),
            Status::Found {
                path,
                version: None,
            } => fl!("preferences-ai-cli-found", path = path.as_str()),
            Status::NotFound => fl!("preferences-ai-cli-missing"),
            Status::CheckingKey => fl!("preferences-ai-key-checking"),
            Status::NeedsKey => fl!("preferences-ai-state-needs-key"),
            Status::Ready => fl!("preferences-ai-state-ready"),
            Status::KeyFailed(error) | Status::Unreachable(error) => error.clone(),
            Status::NoModel => fl!("preferences-ai-state-no-model"),
            Status::Connecting => fl!("preferences-ai-state-connecting"),
            Status::Connected(count) => {
                fl!("preferences-ai-state-connected", count = (*count as u64))
            }
            Status::PickOne(count) => {
                fl!("preferences-ai-state-pick-one", count = (*count as u64))
            }
            Status::Untested => fl!("preferences-ai-state-untested"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{KeyStatus, Models, Status};

    const URL: &str = "http://localhost:11434/v1";

    #[test]
    fn a_server_says_what_is_missing_before_it_says_connected() {
        let loaded = Models::Loaded(URL.into(), Vec::new());
        let failed = Models::Failed(URL.into(), "down".into());
        assert_eq!(Status::server(&Models::NotLoaded, false), Status::NoModel);
        assert_eq!(Status::server(&Models::NotLoaded, true), Status::Untested);
        assert_eq!(Status::server(&loaded, false), Status::PickOne(0));
        assert_eq!(Status::server(&loaded, true), Status::Connected(0));
        assert_eq!(
            Status::server(&failed, false),
            Status::Unreachable("down".into())
        );
        assert_eq!(
            Status::server(&Models::Loading(URL.into()), true),
            Status::Connecting
        );
    }

    #[test]
    fn an_answer_from_another_address_does_not_count() {
        let loaded = Models::Loaded(URL.into(), Vec::new());
        assert!(matches!(loaded.at(URL), Models::Loaded(..)));
        assert!(matches!(
            loaded.at("https://api.openai.com/v1"),
            Models::NotLoaded
        ));
        assert!(matches!(Models::NotLoaded.at(URL), Models::NotLoaded));
    }

    #[test]
    fn the_api_needs_a_key() {
        assert_eq!(Status::api(&KeyStatus::Missing), Status::NeedsKey);
        assert_eq!(Status::api(&KeyStatus::Keychain), Status::Ready);
        assert_eq!(
            Status::api(&KeyStatus::Environment("ANTHROPIC_API_KEY")),
            Status::Ready
        );
    }
}
