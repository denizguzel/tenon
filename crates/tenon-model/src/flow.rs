//! git-flow: long-lived `main` and `develop` branches, plus feature, release and hotfix
//! branches that are started from one of them and merged back when finished. The settings
//! live under `gitflow.*` in the repository config, where the git-flow tools keep them.

use serde::{Deserialize, Serialize};

use crate::ConfigValue;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FlowKind {
    /// Starts from `develop`, merged back into `develop`.
    Feature,
    /// Starts from `develop`, merged into `main` (tagged) and `develop`.
    Release,
    /// Starts from `main`, merged into `main` (tagged) and `develop`.
    Hotfix,
}

impl FlowKind {
    pub const ALL: [FlowKind; 3] = [FlowKind::Feature, FlowKind::Release, FlowKind::Hotfix];

    /// Release and hotfix branches are merged into `main` and tagged.
    pub fn is_tagged(self) -> bool {
        !matches!(self, FlowKind::Feature)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FlowConfig {
    /// The production branch, e.g. `main` or `master`.
    pub main: String,
    pub develop: String,
    pub feature_prefix: String,
    pub release_prefix: String,
    pub hotfix_prefix: String,
    /// Put in front of release and hotfix names to make the tag, e.g. `v`.
    pub tag_prefix: String,
}

impl FlowConfig {
    /// The config keys, in the order of [`Self::values`].
    pub const KEYS: [&'static str; 6] = [
        "gitflow.branch.master",
        "gitflow.branch.develop",
        "gitflow.prefix.feature",
        "gitflow.prefix.release",
        "gitflow.prefix.hotfix",
        "gitflow.prefix.versiontag",
    ];

    /// The usual settings for a repository whose production branch is `main`.
    pub fn defaults(main: &str) -> Self {
        Self {
            main: main.to_owned(),
            develop: "develop".into(),
            feature_prefix: "feature/".into(),
            release_prefix: "release/".into(),
            hotfix_prefix: "hotfix/".into(),
            tag_prefix: String::new(),
        }
    }

    /// The values for [`Self::KEYS`].
    pub fn values(&self) -> [&str; 6] {
        [
            &self.main,
            &self.develop,
            &self.feature_prefix,
            &self.release_prefix,
            &self.hotfix_prefix,
            &self.tag_prefix,
        ]
    }

    /// Reads the settings from `key`/`value` pairs (unknown keys are ignored). `None` when
    /// git-flow is not set up, i.e. the main or develop branch is not configured.
    pub fn from_pairs<'a>(pairs: impl IntoIterator<Item = (&'a str, &'a str)>) -> Option<Self> {
        let mut config = Self::defaults("");
        config.develop.clear();
        for (key, value) in pairs {
            let field = match key {
                "gitflow.branch.master" => &mut config.main,
                "gitflow.branch.develop" => &mut config.develop,
                "gitflow.prefix.feature" => &mut config.feature_prefix,
                "gitflow.prefix.release" => &mut config.release_prefix,
                "gitflow.prefix.hotfix" => &mut config.hotfix_prefix,
                "gitflow.prefix.versiontag" => &mut config.tag_prefix,
                _ => continue,
            };
            value.clone_into(field);
        }
        (!config.main.is_empty() && !config.develop.is_empty()).then_some(config)
    }

    /// Like [`Self::from_pairs`], from the effective values of a config lookup.
    pub fn from_values(values: &[ConfigValue]) -> Option<Self> {
        Self::from_pairs(
            values
                .iter()
                .filter_map(|v| Some((v.key.as_str(), v.effective.as_deref()?))),
        )
    }

    pub fn prefix(&self, kind: FlowKind) -> &str {
        match kind {
            FlowKind::Feature => &self.feature_prefix,
            FlowKind::Release => &self.release_prefix,
            FlowKind::Hotfix => &self.hotfix_prefix,
        }
    }

    /// The branch for `name`, e.g. `feature/login`.
    pub fn branch(&self, kind: FlowKind, name: &str) -> String {
        format!("{}{name}", self.prefix(kind))
    }

    /// The branch a new `kind` branch starts from.
    pub fn base(&self, kind: FlowKind) -> &str {
        match kind {
            FlowKind::Feature | FlowKind::Release => &self.develop,
            FlowKind::Hotfix => &self.main,
        }
    }

    /// The kind and name of a git-flow branch: `feature/login` is `(Feature, "login")`.
    pub fn classify<'b>(&self, branch: &'b str) -> Option<(FlowKind, &'b str)> {
        FlowKind::ALL.into_iter().find_map(|kind| {
            let prefix = self.prefix(kind);
            let name = branch.strip_prefix(prefix)?;
            (!prefix.is_empty() && !name.is_empty()).then_some((kind, name))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_and_classifies() {
        assert_eq!(FlowConfig::from_pairs([]), None);
        let config = FlowConfig::from_pairs([
            ("gitflow.branch.master", "main"),
            ("gitflow.branch.develop", "dev"),
            ("gitflow.prefix.feature", "feat/"),
            ("gitflow.prefix.versiontag", "v"),
            ("user.name", "x"),
        ])
        .unwrap();
        assert_eq!(config.develop, "dev");
        assert_eq!(config.release_prefix, "release/");
        assert_eq!(config.tag_prefix, "v");
        assert_eq!(config.branch(FlowKind::Feature, "a"), "feat/a");
        assert_eq!(config.base(FlowKind::Hotfix), "main");
        assert_eq!(
            config.classify("release/1.2"),
            Some((FlowKind::Release, "1.2"))
        );
        assert_eq!(config.classify("feat/"), None);
        assert_eq!(config.classify("main"), None);
    }
}
