//! Searching Preferences: every setting by its title (in the language Tenon runs in) and a
//! few technical words that name it in any language (`user.name`, `git.exe`, `CLAUDE.md`).
//! Hits are grouped by the page they live on, under a breadcrumb with Show.

use gpui_kit::{
    AnyElement, Context, IntoElement, ParentElement as _, SharedString, Styled as _, div,
};
use tenon_kit::feedback::EmptyState;
use tenon_kit::navigation::SearchResultHeader;
use tenon_kit::setting::{SettingRow, SettingsGroup, SettingsPage, match_ranges};

use super::{AI_TAB, APPEARANCE, GENERAL, GIT, INTEGRATIONS_TAB, Preferences, REPO_TAB, Sub};
use crate::i18n::fl;

/// One setting search can find.
struct Entry {
    /// Names the result row (`pref-hit-<id>`).
    id: &'static str,
    tab: usize,
    /// The subpage it lives on, if not the tab's own page.
    sub: Option<Sub>,
    title: String,
    /// Lower-case words that find it besides its title.
    keywords: &'static str,
}

/// A setting on a tab's own page.
fn on(tab: usize, id: &'static str, title: String, keywords: &'static str) -> Entry {
    Entry {
        id,
        tab,
        sub: None,
        title,
        keywords,
    }
}

/// A setting on a subpage.
fn under(sub: Sub, id: &'static str, title: String, keywords: &'static str) -> Entry {
    Entry {
        id,
        tab: sub.tab(),
        sub: Some(sub),
        title,
        keywords,
    }
}

impl Preferences {
    /// Every setting, in the order the pages show them, so hits on one page stay together.
    fn entries(&self) -> Vec<Entry> {
        let mut entries = vec![
            on(
                GENERAL,
                "language",
                fl!("preferences-language"),
                "locale english türkçe",
            ),
            on(
                GENERAL,
                "fetch",
                fl!("preferences-fetch"),
                "fetch remote background",
            ),
            on(
                GENERAL,
                "folders",
                fl!("preferences-folders"),
                "repositories palette",
            ),
            under(
                Sub::Folders,
                "folders-add",
                fl!("preferences-folders-add"),
                "",
            ),
            on(
                APPEARANCE,
                "theme",
                fl!("preferences-theme"),
                "dark light system",
            ),
            on(
                APPEARANCE,
                "views",
                fl!("preferences-views"),
                "toolbar sidebar rail switch",
            ),
            on(
                APPEARANCE,
                "sidebar-counts",
                fl!("preferences-sidebar-counts"),
                "sidebar",
            ),
            on(
                APPEARANCE,
                "font-size",
                fl!("preferences-code-font-size"),
                "font zoom",
            ),
            on(
                APPEARANCE,
                "syntax",
                fl!("preferences-syntax-highlight"),
                "highlight tree-sitter",
            ),
            on(
                APPEARANCE,
                "signs",
                fl!("preferences-change-signs"),
                "diff + -",
            ),
            on(
                APPEARANCE,
                "commit-order",
                fl!("preferences-commit-order"),
                "topological date log sort",
            ),
            on(
                APPEARANCE,
                "date-format",
                fl!("preferences-date-format"),
                "clock 24h 12h",
            ),
            on(
                APPEARANCE,
                "gravatar",
                fl!("preferences-gravatar"),
                "gravatar github avatar",
            ),
            on(
                APPEARANCE,
                "avatar-style",
                fl!("preferences-avatar-style"),
                "dicebear initials avatar",
            ),
            on(
                GIT,
                "identity",
                fl!("preferences-identity"),
                "user.name user.email global",
            ),
            on(
                GIT,
                "pull-mode",
                fl!("preferences-pull-mode"),
                "pull merge rebase",
            ),
            on(
                GIT,
                "autostash",
                fl!("preferences-pull-autostash"),
                "autostash stash",
            ),
            on(
                GIT,
                "git-program",
                fl!("preferences-git-program"),
                "git.exe path",
            ),
            on(
                INTEGRATIONS_TAB,
                "commands",
                fl!("preferences-commands"),
                "custom commands",
            ),
            on(
                INTEGRATIONS_TAB,
                "hosting",
                fl!("preferences-hosting"),
                "gitlab bitbucket gitea github self-hosted",
            ),
            on(
                AI_TAB,
                "ai-enabled",
                fl!("preferences-ai-enabled"),
                "ai llm",
            ),
            on(
                AI_TAB,
                "ai-button",
                fl!("preferences-ai-show-button"),
                "ai button",
            ),
            on(
                AI_TAB,
                "ai-assisted-by",
                fl!("preferences-ai-assisted-by"),
                "assisted-by trailer",
            ),
            under(
                Sub::AiProvider,
                "ai-provider",
                fl!("preferences-ai-provider"),
                "claude codex gemini openai openrouter ollama lm studio llama.cpp",
            ),
            under(
                Sub::AiProvider,
                "ai-key",
                fl!("preferences-ai-key"),
                "api key keychain anthropic",
            ),
            under(
                Sub::AiProvider,
                "ai-model",
                fl!("preferences-ai-model"),
                "haiku sonnet opus",
            ),
            under(
                Sub::AiProvider,
                "ai-server",
                fl!("preferences-ai-server"),
                "url /v1 base",
            ),
            under(
                Sub::AiProvider,
                "ai-consent",
                fl!("preferences-ai-consent"),
                "consent",
            ),
            under(
                Sub::AiPrivacy,
                "ai-staged-only",
                fl!("preferences-ai-staged-only"),
                "staged",
            ),
            under(
                Sub::AiPrivacy,
                "ai-masking",
                fl!("preferences-ai-masking"),
                "secrets token password",
            ),
            under(
                Sub::AiPrivacy,
                "ai-never-built-in",
                fl!("preferences-ai-never-send-built-in"),
                ".env .pem id_rsa",
            ),
            under(
                Sub::AiPrivacy,
                "ai-never-send",
                fl!("preferences-ai-never-send"),
                ".gitignore pattern",
            ),
            under(
                Sub::AiPrivacy,
                "ai-names-only",
                fl!("preferences-ai-names-only"),
                "lockfile generated minified binary",
            ),
            under(
                Sub::AiRemotes,
                "ai-remotes",
                fl!("preferences-ai-off-remotes"),
                "remote url",
            ),
            under(
                Sub::AiInstructions,
                "ai-instructions",
                fl!("preferences-ai-instructions-global"),
                "prompt",
            ),
            under(
                Sub::AiInstructions,
                "ai-repo-files",
                fl!("preferences-ai-repo-files"),
                "claude.md agents.md copilot",
            ),
            under(
                Sub::AiLimit,
                "ai-limit",
                fl!("preferences-ai-limit"),
                "usd cost budget",
            ),
            under(
                Sub::AiLimit,
                "ai-usage",
                fl!("preferences-ai-usage-title"),
                "cost usage",
            ),
        ];
        if self.repo.is_some() {
            entries.extend([
                on(
                    REPO_TAB,
                    "repo-name",
                    fl!("repo-settings-name"),
                    "user.name",
                ),
                on(
                    REPO_TAB,
                    "repo-email",
                    fl!("repo-settings-email"),
                    "user.email",
                ),
                on(REPO_TAB, "repo-ai", fl!("preferences-ai-repo-on"), "ai"),
                under(
                    Sub::RepoInstructions,
                    "repo-instructions",
                    fl!("preferences-ai-instructions-repo"),
                    "prompt",
                ),
                under(
                    Sub::RepoConfig,
                    "repo-config",
                    fl!("repo-config-entries"),
                    "git config .git/config",
                ),
            ]);
        }
        entries
    }

    /// The settings `query` finds: titles that contain it, or keywords.
    fn hits(&self, query: &SharedString) -> Vec<Entry> {
        let lower = query.to_lowercase();
        self.entries()
            .into_iter()
            .filter(|entry| {
                !match_ranges(&entry.title, query).is_empty()
                    || entry.keywords.contains(lower.as_str())
            })
            .collect()
    }

    /// How many settings `query` finds on each tab, by tab number.
    pub(super) fn hit_counts(&self, query: &SharedString) -> [usize; REPO_TAB + 1] {
        let mut counts = [0; REPO_TAB + 1];
        for hit in self.hits(query) {
            counts[hit.tab] += 1;
        }
        counts
    }

    /// The search results: one group per page, its header a breadcrumb with Show.
    pub(super) fn results(&mut self, query: &SharedString, cx: &mut Context<Self>) -> AnyElement {
        let hits = self.hits(query);
        let mut groups: Vec<(usize, Option<Sub>, Vec<Entry>)> = Vec::new();
        for hit in hits {
            match groups.last_mut() {
                Some((tab, sub, rows)) if *tab == hit.tab && *sub == hit.sub => rows.push(hit),
                _ => groups.push((hit.tab, hit.sub, vec![hit])),
            }
        }
        if groups.is_empty() {
            return div()
                .h_64()
                .child(EmptyState::line(
                    "pref-no-results",
                    fl!("preferences-search-none", query = query.to_string()),
                ))
                .into_any_element();
        }
        let mut page = SettingsPage::new().title(fl!("preferences-search-results"));
        for (ix, (tab, sub, rows)) in groups.into_iter().enumerate() {
            let path = std::iter::once(self.tab_title(tab)).chain(sub.map(Sub::title));
            let pages: Vec<Sub> = sub.into_iter().collect();
            let header = SearchResultHeader::new(("pref-show", ix), Self::tab_icon(tab), path)
                .show_label(fl!("preferences-search-show"))
                .on_show(Self::go_to(tab, pages.clone(), cx));
            let rows = rows.into_iter().map(|entry| {
                SettingRow::new(
                    SharedString::from(format!("pref-hit-{}", entry.id)),
                    entry.title,
                )
                .highlight_matches(query.clone())
                .on_click(Self::go_to(tab, pages.clone(), cx))
            });
            page = page.child(SettingsGroup::new().title_element(header).rows(rows));
        }
        page.into_any_element()
    }
}
