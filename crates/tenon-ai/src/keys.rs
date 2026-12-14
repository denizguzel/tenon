//! API keys: kept in the system keychain (Windows Credential Manager, macOS Keychain, the
//! Secret Service on Linux), read from an environment variable when none is stored.
//!
//! A key never appears in `Debug` output, logs, settings or error details.

use std::collections::HashMap;
use std::sync::Mutex;

use tenon_model::{AiFailure, AiProvider, Error, Result};

use crate::provider::ai_error;

/// The keychain service every Tenon key is stored under.
pub const KEYCHAIN_SERVICE: &str = "tenon";

/// An API key. Its `Debug` output hides the value; read it with [`ApiKey::expose`] only to
/// send it.
#[derive(Clone, PartialEq, Eq)]
pub struct ApiKey(String);

impl ApiKey {
    pub fn new(key: impl Into<String>) -> Self {
        Self(key.into().trim().to_owned())
    }

    pub fn expose(&self) -> &str {
        &self.0
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl std::fmt::Debug for ApiKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ApiKey(..)")
    }
}

/// Which key: one per service, one per custom endpoint host.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum KeyAccount {
    Anthropic,
    OpenAi,
    /// An OpenAI-compatible endpoint other than OpenAI's, by host (`openrouter.ai`,
    /// `localhost:11434`).
    Custom {
        host: String,
    },
}

impl KeyAccount {
    /// The account name in the keychain: `anthropic`, `openai`, `custom:<host>`.
    pub fn account(&self) -> String {
        match self {
            KeyAccount::Anthropic => "anthropic".into(),
            KeyAccount::OpenAi => "openai".into(),
            KeyAccount::Custom { host } => format!("custom:{host}"),
        }
    }

    /// The environment variable read when the keychain has no key.
    pub fn env_var(&self) -> Option<&'static str> {
        match self {
            KeyAccount::Anthropic => Some("ANTHROPIC_API_KEY"),
            KeyAccount::OpenAi => Some("OPENAI_API_KEY"),
            KeyAccount::Custom { .. } => None,
        }
    }

    fn provider(&self) -> AiProvider {
        match self {
            KeyAccount::Anthropic => AiProvider::Anthropic,
            KeyAccount::OpenAi | KeyAccount::Custom { .. } => AiProvider::OpenAiCompatible,
        }
    }
}

/// Where a key came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeySource {
    Keychain,
    /// The environment variable of that name.
    Environment(&'static str),
}

/// Something that keeps secrets by account name.
pub trait SecretStore: Send + Sync + std::fmt::Debug {
    fn get(&self, account: &str) -> Result<Option<String>>;
    fn set(&self, account: &str, secret: &str) -> Result<()>;
    /// Removes the secret; removing one that is not there is fine.
    fn delete(&self, account: &str) -> Result<()>;
}

/// The operating system's keychain, under [`KEYCHAIN_SERVICE`].
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemKeychain;

impl SystemKeychain {
    /// Whether the keychain can be used at all (on Linux it needs a Secret Service, which
    /// minimal desktops and WSLg may lack).
    pub fn available() -> bool {
        keyring::Entry::store_status().is_ok()
    }

    fn entry(account: &str) -> Result<keyring::Entry> {
        keyring::Entry::new(KEYCHAIN_SERVICE, account).map_err(|err| keychain_error(&err))
    }
}

fn keychain_error(err: &keyring::Error) -> Error {
    // The provider only names whose key it is; the failure is the keychain's.
    ai_error(
        AiProvider::Anthropic,
        AiFailure::KeychainUnavailable,
        format!("keychain: {err}"),
    )
}

impl SecretStore for SystemKeychain {
    fn get(&self, account: &str) -> Result<Option<String>> {
        match Self::entry(account)?.get_password() {
            Ok(secret) => Ok(Some(secret)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(err) => Err(keychain_error(&err)),
        }
    }

    fn set(&self, account: &str, secret: &str) -> Result<()> {
        Self::entry(account)?
            .set_password(secret)
            .map_err(|err| keychain_error(&err))
    }

    fn delete(&self, account: &str) -> Result<()> {
        match Self::entry(account)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(err) => Err(keychain_error(&err)),
        }
    }
}

/// Secrets in memory, for tests and for a session without a keychain.
#[derive(Debug, Default)]
pub struct MemoryStore(Mutex<HashMap<String, String>>);

impl SecretStore for MemoryStore {
    fn get(&self, account: &str) -> Result<Option<String>> {
        Ok(self.lock().get(account).cloned())
    }

    fn set(&self, account: &str, secret: &str) -> Result<()> {
        self.lock().insert(account.to_owned(), secret.to_owned());
        Ok(())
    }

    fn delete(&self, account: &str) -> Result<()> {
        self.lock().remove(account);
        Ok(())
    }
}

impl MemoryStore {
    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, String>> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

/// Stores `key` for `account` (an empty key removes it).
pub fn save_key(store: &dyn SecretStore, account: &KeyAccount, key: &ApiKey) -> Result<()> {
    if key.is_empty() {
        store.delete(&account.account())
    } else {
        store.set(&account.account(), key.expose())
    }
}

/// Removes the stored key of `account`.
pub fn delete_key(store: &dyn SecretStore, account: &KeyAccount) -> Result<()> {
    store.delete(&account.account())
}

/// The key for `account`: the stored one, else the environment variable's. `Ok(None)` when
/// there is neither. A keychain that cannot be read falls back to the environment
/// variable, and is only an error when that is not set either.
pub fn load_key(
    store: &dyn SecretStore,
    account: &KeyAccount,
) -> Result<Option<(ApiKey, KeySource)>> {
    load_key_with_env(store, account, |name| std::env::var(name).ok())
}

/// [`load_key`] with the environment read through `env` (for tests).
pub fn load_key_with_env(
    store: &dyn SecretStore,
    account: &KeyAccount,
    env: impl Fn(&str) -> Option<String>,
) -> Result<Option<(ApiKey, KeySource)>> {
    let stored = store.get(&account.account());
    if let Ok(Some(secret)) = &stored {
        let key = ApiKey::new(secret.as_str());
        if !key.is_empty() {
            return Ok(Some((key, KeySource::Keychain)));
        }
    }
    if let Some(name) = account.env_var()
        && let Some(value) = env(name)
    {
        let key = ApiKey::new(value);
        if !key.is_empty() {
            return Ok(Some((key, KeySource::Environment(name))));
        }
    }
    match stored {
        Err(mut error) => {
            if let tenon_model::ErrorKind::Ai { provider, .. } = &mut error.kind {
                *provider = account.provider();
            }
            Err(error)
        }
        Ok(_) => Ok(None),
    }
}

/// [`load_key`], with no key at all as an [`AiFailure::NoKey`] error.
pub fn require_key(store: &dyn SecretStore, account: &KeyAccount) -> Result<ApiKey> {
    match load_key(store, account)? {
        Some((key, _)) => Ok(key),
        None => Err(ai_error(
            account.provider(),
            AiFailure::NoKey,
            format!("no key stored for {}", account.account()),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_hides_the_key() {
        let key = ApiKey::new("  sk-ant-secret\n");
        assert_eq!(key.expose(), "sk-ant-secret");
        assert_eq!(format!("{key:?}"), "ApiKey(..)");
    }

    #[test]
    fn stored_key_wins_over_the_environment() {
        let store = MemoryStore::default();
        let env = |name: &str| (name == "ANTHROPIC_API_KEY").then(|| "from-env".to_owned());
        let found = load_key_with_env(&store, &KeyAccount::Anthropic, env).unwrap();
        assert_eq!(
            found,
            Some((
                ApiKey::new("from-env"),
                KeySource::Environment("ANTHROPIC_API_KEY")
            ))
        );
        save_key(&store, &KeyAccount::Anthropic, &ApiKey::new("stored")).unwrap();
        let found = load_key_with_env(&store, &KeyAccount::Anthropic, env).unwrap();
        assert_eq!(found, Some((ApiKey::new("stored"), KeySource::Keychain)));
        save_key(&store, &KeyAccount::Anthropic, &ApiKey::new("")).unwrap();
        assert_eq!(store.get("anthropic").unwrap(), None);
    }

    #[test]
    fn custom_hosts_have_no_environment_variable() {
        let store = MemoryStore::default();
        let account = KeyAccount::Custom {
            host: "openrouter.ai".into(),
        };
        assert_eq!(account.account(), "custom:openrouter.ai");
        let found = load_key_with_env(&store, &account, |_| Some("x".into())).unwrap();
        assert_eq!(found, None);
    }

    #[derive(Debug)]
    struct Broken;

    impl SecretStore for Broken {
        fn get(&self, _: &str) -> Result<Option<String>> {
            Err(ai_error(
                AiProvider::Anthropic,
                AiFailure::KeychainUnavailable,
                "no secret service",
            ))
        }
        fn set(&self, _: &str, _: &str) -> Result<()> {
            unreachable!()
        }
        fn delete(&self, _: &str) -> Result<()> {
            unreachable!()
        }
    }

    #[test]
    fn broken_keychain_falls_back_to_the_environment() {
        let env = |_: &str| Some("from-env".to_owned());
        let found = load_key_with_env(&Broken, &KeyAccount::OpenAi, env).unwrap();
        assert_eq!(
            found.map(|(_, source)| source),
            Some(KeySource::Environment("OPENAI_API_KEY"))
        );
        let err = load_key_with_env(&Broken, &KeyAccount::OpenAi, |_| None).unwrap_err();
        assert_eq!(
            err.kind,
            tenon_model::ErrorKind::Ai {
                provider: AiProvider::OpenAiCompatible,
                failure: AiFailure::KeychainUnavailable
            }
        );
    }
}
