//! What the user chose for AI commit messages, saved with the other settings, and the
//! checks a request passes: AI on, a provider picked, the repository not excluded, the
//! provider consented to.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use tenon_ai::{CliKind, LimitStatus, OpenAiPreset, Usage, UsageLedger, YearMonth};
use tenon_model::AiProvider;

/// The diff budget for cloud models, in tokens.
const CLOUD_BUDGET_TOKENS: u32 = 12_000;
/// Local servers often run with a small context window.
const LOCAL_BUDGET_TOKENS: u32 = 4_000;
/// How many recent commit messages show the model the repository's style.
pub(crate) const RECENT_MESSAGES: u32 = 30;
/// How many months of usage are kept.
const USAGE_MONTHS: usize = 24;

/// Where commit messages are written, in the order Preferences offers them: the coding
/// agent CLIs the user signed in to, then the Claude API with a key, then any
/// OpenAI-compatible server (local ones included).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum ProviderChoice {
    ClaudeCode,
    Codex,
    GeminiCli,
    ClaudeApi,
    OpenAiCompatible,
}

impl ProviderChoice {
    pub(crate) const ALL: [ProviderChoice; 5] = [
        ProviderChoice::ClaudeCode,
        ProviderChoice::Codex,
        ProviderChoice::GeminiCli,
        ProviderChoice::ClaudeApi,
        ProviderChoice::OpenAiCompatible,
    ];

    pub(crate) fn cli(self) -> Option<CliKind> {
        match self {
            ProviderChoice::ClaudeCode => Some(CliKind::ClaudeCode),
            ProviderChoice::Codex => Some(CliKind::Codex),
            ProviderChoice::GeminiCli => Some(CliKind::Gemini),
            ProviderChoice::ClaudeApi | ProviderChoice::OpenAiCompatible => None,
        }
    }

    pub(crate) fn from_cli(kind: CliKind) -> Self {
        match kind {
            CliKind::ClaudeCode => ProviderChoice::ClaudeCode,
            CliKind::Codex => ProviderChoice::Codex,
            CliKind::Gemini => ProviderChoice::GeminiCli,
        }
    }

    pub(crate) fn provider(self) -> AiProvider {
        match self {
            ProviderChoice::ClaudeApi => AiProvider::Anthropic,
            ProviderChoice::OpenAiCompatible => AiProvider::OpenAiCompatible,
            cli => cli.cli().map_or(AiProvider::ClaudeCode, CliKind::provider),
        }
    }

    /// The model used until the user names another; `None` for OpenAI-compatible servers,
    /// where the user picks one of the server's own.
    pub(crate) fn default_model(self) -> Option<&'static str> {
        match self {
            ProviderChoice::ClaudeApi => Some(tenon_ai::ANTHROPIC_DEFAULT_MODEL),
            ProviderChoice::OpenAiCompatible => None,
            cli => cli.cli().map(CliKind::default_model),
        }
    }
}

/// A repository's own AI settings, by its path as opened.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct RepoAi {
    /// AI is not used in this repository.
    pub(crate) off: bool,
    /// Instructions for this repository's messages, on top of the global ones.
    pub(crate) instructions: String,
}

impl RepoAi {
    pub(crate) fn is_empty(&self) -> bool {
        !self.off && self.instructions.trim().is_empty()
    }
}

/// Everything about AI commit messages. Off until the user turns it on, picks a provider
/// and agrees to send changes there.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct AiSettings {
    pub(crate) enabled: bool,
    /// The sparkle button shows in the commit box.
    pub(crate) show_button: bool,
    pub(crate) provider: Option<ProviderChoice>,
    /// Models the user named instead of a provider's default.
    pub(crate) models: BTreeMap<ProviderChoice, String>,
    /// The OpenAI-compatible server, ending in `/v1`.
    pub(crate) base_url: String,
    /// Providers the user agreed to send changes to ([`AiSettings::consent_id`]).
    pub(crate) consented: BTreeSet<String>,
    /// The user's own patterns of files whose content is never sent, beyond the built-in
    /// list.
    pub(crate) never_send: Vec<String>,
    /// AI stays off in repositories with a remote whose URL matches one of these.
    pub(crate) off_remotes: Vec<String>,
    /// Instructions for every repository's messages.
    pub(crate) instructions: String,
    /// Read the repository's own instruction files (`.github/commit-instructions.md`,
    /// `commit.template`, commitlint and commitizen settings).
    pub(crate) read_repo_instructions: bool,
    /// Per repository, by path as opened.
    pub(crate) repos: BTreeMap<String, RepoAi>,
    /// Add an `Assisted-by:` trailer to generated messages.
    pub(crate) assisted_by: bool,
    /// A monthly amount in USD to warn at; `None` for no limit.
    pub(crate) monthly_limit_usd: Option<f64>,
    /// Requests and their estimated cost per month.
    pub(crate) usage: UsageLedger,
}

impl Default for AiSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            show_button: true,
            provider: None,
            models: BTreeMap::new(),
            base_url: OpenAiPreset::Ollama.base_url().to_owned(),
            consented: BTreeSet::new(),
            never_send: Vec::new(),
            off_remotes: Vec::new(),
            instructions: String::new(),
            read_repo_instructions: true,
            repos: BTreeMap::new(),
            assisted_by: false,
            monthly_limit_usd: None,
            usage: UsageLedger::default(),
        }
    }
}

/// Why a request cannot be sent now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Blocked {
    /// AI is turned off in Preferences.
    Disabled,
    NoProvider,
    /// An OpenAI-compatible server is picked but none of its models is.
    NoModel,
    /// Turned off for this repository.
    RepoOff,
    /// A remote of the repository matches an "off for remotes" rule.
    RemoteRule {
        pattern: String,
        url: String,
    },
    /// The user has not yet agreed to send changes to this provider.
    NoConsent(ProviderChoice),
}

impl AiSettings {
    /// The model to ask for: the user's, else the provider's default.
    pub(crate) fn model(&self, provider: ProviderChoice) -> Option<String> {
        self.models
            .get(&provider)
            .map(|model| model.trim().to_owned())
            .filter(|model| !model.is_empty())
            .or_else(|| provider.default_model().map(str::to_owned))
    }

    /// The model the user named for `provider`, empty for its default.
    pub(crate) fn model_override(&self, provider: ProviderChoice) -> String {
        self.models.get(&provider).cloned().unwrap_or_default()
    }

    /// What consent is recorded under: one per CLI, one for the Claude API, one per
    /// OpenAI-compatible host (moving from a local server to a cloud one asks again).
    pub(crate) fn consent_id(&self, provider: ProviderChoice) -> String {
        match provider {
            ProviderChoice::ClaudeCode => "claude-code".into(),
            ProviderChoice::Codex => "codex".into(),
            ProviderChoice::GeminiCli => "gemini-cli".into(),
            ProviderChoice::ClaudeApi => "claude-api".into(),
            ProviderChoice::OpenAiCompatible => format!("openai:{}", host_of(&self.base_url)),
        }
    }

    pub(crate) fn has_consent(&self, provider: ProviderChoice) -> bool {
        self.consented.contains(&self.consent_id(provider))
    }

    pub(crate) fn repo(&self, path: &str) -> RepoAi {
        self.repos.get(path).cloned().unwrap_or_default()
    }

    /// Changes a repository's settings, forgetting them once they are back to the defaults.
    pub(crate) fn set_repo(&mut self, path: &str, change: impl FnOnce(&mut RepoAi)) {
        let entry = self.repos.entry(path.to_owned()).or_default();
        change(entry);
        if entry.is_empty() {
            self.repos.remove(path);
        }
    }

    /// Whether a request for the repository at `path`, with remotes at `remote_urls`, may
    /// be sent, and to which provider.
    pub(crate) fn check(
        &self,
        path: &str,
        remote_urls: &[String],
    ) -> Result<ProviderChoice, Blocked> {
        if !self.enabled {
            return Err(Blocked::Disabled);
        }
        let provider = self.provider.ok_or(Blocked::NoProvider)?;
        if self.model(provider).is_none() {
            return Err(Blocked::NoModel);
        }
        if self.repo(path).off {
            return Err(Blocked::RepoOff);
        }
        for url in remote_urls {
            if let Some(pattern) = self.off_remotes.iter().find(|p| remote_matches(p, url)) {
                return Err(Blocked::RemoteRule {
                    pattern: pattern.clone(),
                    url: url.clone(),
                });
            }
        }
        if !self.has_consent(provider) {
            return Err(Blocked::NoConsent(provider));
        }
        Ok(provider)
    }

    /// The instructions typed in Tenon for the repository at `path`: the global ones, then
    /// the repository's.
    pub(crate) fn instructions_for(&self, path: &str) -> String {
        let repo = self.repo(path);
        [self.instructions.trim(), repo.instructions.trim()]
            .into_iter()
            .filter(|text| !text.is_empty())
            .collect::<Vec<_>>()
            .join("\n\n")
    }

    /// How much diff the model gets, in tokens: less for a server on this machine, whose
    /// context window is often small.
    pub(crate) fn budget_tokens(&self, provider: ProviderChoice) -> u32 {
        if provider == ProviderChoice::OpenAiCompatible && is_local(&self.base_url) {
            LOCAL_BUDGET_TOKENS
        } else {
            CLOUD_BUDGET_TOKENS
        }
    }

    /// What the backend gathers for a commit message.
    pub(crate) fn context_request(
        &self,
        provider: ProviderChoice,
        amend: bool,
    ) -> tenon_model::CommitContextRequest {
        tenon_model::CommitContextRequest {
            amend,
            budget_tokens: self.budget_tokens(provider),
            read_repo_instructions: self.read_repo_instructions,
            never_send: self
                .never_send
                .iter()
                .map(|p| p.trim().to_owned())
                .filter(|p| !p.is_empty())
                .collect(),
            recent_messages: RECENT_MESSAGES,
        }
    }

    /// Adds a finished request to this month's tally.
    pub(crate) fn record_usage(&mut self, usage: &Usage, cost_usd: Option<f64>) {
        self.usage.record(YearMonth::now(), usage, cost_usd);
        self.usage.keep_recent(USAGE_MONTHS);
    }

    /// This month's spending against the soft limit.
    pub(crate) fn limit_status(&self) -> LimitStatus {
        self.usage
            .check_limit(YearMonth::now(), self.monthly_limit_usd)
    }

    /// The name the `Assisted-by:` trailer gives the tool.
    pub(crate) fn tool_name(&self, provider: ProviderChoice) -> String {
        match provider {
            ProviderChoice::ClaudeCode => "Claude Code".into(),
            ProviderChoice::Codex => "Codex".into(),
            ProviderChoice::GeminiCli => "Gemini CLI".into(),
            ProviderChoice::ClaudeApi => "Claude".into(),
            ProviderChoice::OpenAiCompatible => preset_name(&self.base_url)
                .map(str::to_owned)
                .unwrap_or_else(|| host_of(&self.base_url)),
        }
    }
}

/// The name of the well-known server at `base_url`, if it is one.
pub(crate) fn preset_name(base_url: &str) -> Option<&'static str> {
    let wanted = base_url.trim().trim_end_matches('/');
    OpenAiPreset::ALL
        .into_iter()
        .find(|preset| preset.base_url().eq_ignore_ascii_case(wanted))
        .map(|preset| match preset {
            OpenAiPreset::OpenAi => "OpenAI",
            OpenAiPreset::OpenRouter => "OpenRouter",
            OpenAiPreset::Ollama => "Ollama",
            OpenAiPreset::LmStudio => "LM Studio",
            OpenAiPreset::LlamaCpp => "llama.cpp",
        })
}

/// `host[:port]` of a URL, lowercased.
pub(crate) fn host_of(url: &str) -> String {
    let rest = url.trim();
    let rest = rest.split_once("://").map_or(rest, |(_, rest)| rest);
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host = host.rsplit_once('@').map_or(host, |(_, host)| host);
    host.to_ascii_lowercase()
}

/// Whether the server at `url` runs on this machine.
pub(crate) fn is_local(url: &str) -> bool {
    let host = host_of(url);
    let name = if host.starts_with('[') {
        host.split(']')
            .next()
            .map(|h| format!("{h}]"))
            .unwrap_or_default()
    } else {
        host.split(':').next().unwrap_or_default().to_owned()
    };
    matches!(name.as_str(), "localhost" | "127.0.0.1" | "[::1]") || name.ends_with(".localhost")
}

/// Whether the "off for remotes" `pattern` matches a remote's `url`: `*` stands for any
/// text and then the whole URL must match; without one, the pattern only has to appear in
/// it (`github.example.com`). Case does not matter.
pub(crate) fn remote_matches(pattern: &str, url: &str) -> bool {
    let pattern = pattern.trim().to_ascii_lowercase();
    let url = url.trim().to_ascii_lowercase();
    if pattern.is_empty() {
        return false;
    }
    if !pattern.contains('*') {
        return url.contains(&pattern);
    }
    wildcard(pattern.as_bytes(), url.as_bytes())
}

fn wildcard(pattern: &[u8], text: &[u8]) -> bool {
    let (mut p, mut t) = (0, 0);
    let mut star: Option<(usize, usize)> = None;
    while t < text.len() {
        if p < pattern.len() && pattern[p] == b'*' {
            star = Some((p, t));
            p += 1;
        } else if p < pattern.len() && pattern[p] == text[t] {
            p += 1;
            t += 1;
        } else if let Some((sp, st)) = star {
            p = sp + 1;
            t = st + 1;
            star = Some((sp, st + 1));
        } else {
            return false;
        }
    }
    pattern[p..].iter().all(|c| *c == b'*')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ready() -> AiSettings {
        let mut settings = AiSettings {
            enabled: true,
            provider: Some(ProviderChoice::ClaudeApi),
            ..AiSettings::default()
        };
        settings.consented.insert("claude-api".into());
        settings
    }

    #[test]
    fn off_and_unconfigured_by_default() {
        let settings = AiSettings::default();
        assert_eq!(settings.check("/r", &[]), Err(Blocked::Disabled));
        let settings = AiSettings {
            enabled: true,
            ..AiSettings::default()
        };
        assert_eq!(settings.check("/r", &[]), Err(Blocked::NoProvider));
        assert!(settings.read_repo_instructions);
        assert!(!settings.assisted_by);
        let loaded: AiSettings = serde_json::from_str("{}").unwrap();
        assert_eq!(loaded, AiSettings::default());
    }

    #[test]
    fn checks_in_order() {
        let mut settings = ready();
        assert_eq!(settings.check("/r", &[]), Ok(ProviderChoice::ClaudeApi));

        settings.off_remotes = vec!["git.corp.example".into()];
        let remotes = vec!["git@git.corp.example:team/app.git".to_owned()];
        assert_eq!(
            settings.check("/r", &remotes),
            Err(Blocked::RemoteRule {
                pattern: "git.corp.example".into(),
                url: remotes[0].clone()
            })
        );
        settings.set_repo("/r", |repo| repo.off = true);
        assert_eq!(settings.check("/r", &remotes), Err(Blocked::RepoOff));
        settings.set_repo("/r", |repo| repo.off = false);
        assert!(settings.repos.is_empty(), "defaults are forgotten");

        settings.consented.clear();
        assert_eq!(
            settings.check("/other", &[]),
            Err(Blocked::NoConsent(ProviderChoice::ClaudeApi))
        );

        settings.provider = Some(ProviderChoice::OpenAiCompatible);
        assert_eq!(settings.check("/other", &[]), Err(Blocked::NoModel));
        settings
            .models
            .insert(ProviderChoice::OpenAiCompatible, "qwen3:8b".into());
        assert_eq!(
            settings.check("/other", &[]),
            Err(Blocked::NoConsent(ProviderChoice::OpenAiCompatible))
        );
    }

    #[test]
    fn consent_is_per_host_for_openai_compatible_servers() {
        let mut settings = ready();
        settings.base_url = "http://localhost:11434/v1".into();
        assert_eq!(
            settings.consent_id(ProviderChoice::OpenAiCompatible),
            "openai:localhost:11434"
        );
        settings.base_url = "https://user@OpenRouter.ai/api/v1".into();
        assert_eq!(
            settings.consent_id(ProviderChoice::OpenAiCompatible),
            "openai:openrouter.ai"
        );
    }

    #[test]
    fn models_default_per_provider() {
        let mut settings = AiSettings::default();
        assert_eq!(
            settings.model(ProviderChoice::ClaudeApi).as_deref(),
            Some("claude-haiku-5-5")
        );
        assert_eq!(
            settings.model(ProviderChoice::ClaudeCode).as_deref(),
            Some("haiku")
        );
        assert_eq!(
            settings.model(ProviderChoice::Codex).as_deref(),
            Some("gpt-6-luna")
        );
        assert_eq!(
            settings.model(ProviderChoice::GeminiCli).as_deref(),
            Some("gemini-4-hydrogen")
        );
        assert_eq!(settings.model(ProviderChoice::OpenAiCompatible), None);
        settings
            .models
            .insert(ProviderChoice::ClaudeApi, " claude-sonnet-5-5 ".into());
        assert_eq!(
            settings.model(ProviderChoice::ClaudeApi).as_deref(),
            Some("claude-sonnet-5-5")
        );
        settings
            .models
            .insert(ProviderChoice::ClaudeCode, " ".into());
        assert_eq!(
            settings.model(ProviderChoice::ClaudeCode).as_deref(),
            Some("haiku")
        );
    }

    #[test]
    fn remote_patterns() {
        let url = "https://git.Corp.example/team/app.git";
        assert!(remote_matches("git.corp.example", url));
        assert!(remote_matches("*corp.example*", url));
        assert!(remote_matches("https://git.corp.example/*", url));
        assert!(!remote_matches("https://git.corp.example/other/*", url));
        assert!(!remote_matches("github.com", url));
        assert!(!remote_matches("  ", url));
    }

    #[test]
    fn budgets_instructions_and_names() {
        let mut settings = ready();
        settings.instructions = "Use English.".into();
        settings.set_repo("/r", |repo| {
            repo.instructions = "Prefix with the scope.".into()
        });
        assert_eq!(
            settings.instructions_for("/r"),
            "Use English.\n\nPrefix with the scope."
        );
        assert_eq!(settings.instructions_for("/x"), "Use English.");
        assert_eq!(settings.budget_tokens(ProviderChoice::ClaudeApi), 12_000);
        settings.base_url = "http://127.0.0.1:8080/v1".into();
        assert_eq!(
            settings.budget_tokens(ProviderChoice::OpenAiCompatible),
            4_000
        );
        assert_eq!(
            settings.tool_name(ProviderChoice::OpenAiCompatible),
            "127.0.0.1:8080"
        );
        settings.base_url = "http://localhost:11434/v1/".into();
        assert_eq!(
            settings.tool_name(ProviderChoice::OpenAiCompatible),
            "Ollama"
        );
        settings.never_send = vec![" secret/** ".into(), String::new()];
        let request = settings.context_request(ProviderChoice::ClaudeApi, true);
        assert_eq!(request.never_send, ["secret/**"]);
        assert!(request.amend);
    }

    #[test]
    fn usage_and_limits() {
        let mut settings = ready();
        settings.monthly_limit_usd = Some(1.0);
        settings.record_usage(&Usage::default(), Some(0.9));
        assert!(matches!(settings.limit_status(), LimitStatus::Near { .. }));
        settings.record_usage(&Usage::default(), Some(0.2));
        assert!(matches!(
            settings.limit_status(),
            LimitStatus::Reached { .. }
        ));
        settings.monthly_limit_usd = None;
        assert_eq!(settings.limit_status(), LimitStatus::Under);
    }
}
