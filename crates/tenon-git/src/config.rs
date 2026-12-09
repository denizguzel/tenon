//! Reading git configuration through the CLI, so that values written a moment ago (and
//! includes, conditional includes, environment overrides) are seen exactly as git sees them.

use tenon_model::{ConfigValue, Error, ErrorKind, FlowConfig, Result};

use crate::GitRepo;
use crate::ops::{CancelToken, exec};

impl GitRepo {
    /// The effective and the repository-local value of each key.
    pub fn config(&self, keys: &[String]) -> Result<Vec<ConfigValue>> {
        keys.iter()
            .map(|key| {
                Ok(ConfigValue {
                    key: key.clone(),
                    effective: self.config_get(key, false)?,
                    local: self.config_get(key, true)?,
                })
            })
            .collect()
    }

    /// `git config [--local] --get <key>`; `None` if unset.
    pub(crate) fn config_get(&self, key: &str, local: bool) -> Result<Option<String>> {
        let mut args: Vec<String> = vec!["config".into()];
        if local {
            args.push("--local".into());
        }
        args.extend(["--get".into(), "--".into(), key.to_owned()]);
        let finished = exec(
            self.workdir(),
            &args,
            None,
            &[],
            &CancelToken::default(),
            &mut |_, _| {},
        )?;
        match finished.code {
            Some(0) => Ok(Some(
                String::from_utf8_lossy(&finished.stdout)
                    .trim_end_matches(['\r', '\n'])
                    .to_owned(),
            )),
            // 1: the key is not set.
            Some(1) => Ok(None),
            _ => Err(finished.into_error("config")),
        }
    }

    /// The git-flow settings; `None` if git-flow is not set up.
    pub fn flow_config(&self) -> Result<Option<FlowConfig>> {
        let args = ["config", "-z", "--get-regexp", r"^gitflow\."].map(str::to_owned);
        let finished = exec(
            self.workdir(),
            &args,
            None,
            &[],
            &CancelToken::default(),
            &mut |_, _| {},
        )?;
        match finished.code {
            // `-z`: every entry is `key\nvalue\0`.
            Some(0) => {
                let text = String::from_utf8_lossy(&finished.stdout);
                Ok(FlowConfig::from_pairs(
                    text.split('\0')
                        .filter(|entry| !entry.is_empty())
                        .map(|entry| entry.split_once('\n').unwrap_or((entry, ""))),
                ))
            }
            // 1: no key matches.
            Some(1) => Ok(None),
            _ => Err(finished.into_error("config")),
        }
    }

    /// Like [`Self::flow_config`], failing when git-flow is not set up.
    pub(crate) fn require_flow_config(&self) -> Result<FlowConfig> {
        self.flow_config()?.ok_or_else(|| {
            Error::new(
                ErrorKind::NotFound {
                    what: "git-flow configuration".into(),
                },
                "git-flow is not set up in this repository",
            )
        })
    }
}
