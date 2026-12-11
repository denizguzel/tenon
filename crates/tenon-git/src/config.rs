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

    /// Every entry of the repository's own config (`.git/config`), in file order. A key
    /// set more than once (such as `remote.origin.fetch`) appears once per value.
    pub fn local_config(&self) -> Result<Vec<(String, String)>> {
        let args = ["config", "--local", "-z", "--list"].map(str::to_owned);
        let finished = exec(
            self.workdir(),
            &args,
            None,
            &[],
            &CancelToken::default(),
            &mut |_, _| {},
        )?;
        if finished.code != Some(0) {
            return Err(finished.into_error("config"));
        }
        // `-z`: every entry is `key\nvalue\0`; a key without a value has no `\n`.
        Ok(String::from_utf8_lossy(&finished.stdout)
            .split('\0')
            .filter(|entry| !entry.is_empty())
            .map(|entry| {
                let (key, value) = entry.split_once('\n').unwrap_or((entry, ""));
                (key.to_owned(), value.to_owned())
            })
            .collect())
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

/// The user's global (`~/.gitconfig`) value of each key, as `effective`; `local` is `None`.
pub fn global_config(keys: &[String]) -> Result<Vec<ConfigValue>> {
    global_config_env(keys, &[])
}

/// Sets a key in the user's global git config; `None` removes it.
pub fn set_global_config(key: &str, value: Option<&str>) -> Result<()> {
    set_global_config_env(key, value, &[])
}

fn global_config_env(keys: &[String], env: &[(String, String)]) -> Result<Vec<ConfigValue>> {
    keys.iter()
        .map(|key| {
            let finished = global_git(&["--get", "--", key], env)?;
            let effective = match finished.code {
                Some(0) => Some(
                    String::from_utf8_lossy(&finished.stdout)
                        .trim_end_matches(['\r', '\n'])
                        .to_owned(),
                ),
                Some(1) => None,
                _ => return Err(finished.into_error("config")),
            };
            Ok(ConfigValue {
                key: key.clone(),
                effective,
                local: None,
            })
        })
        .collect()
}

fn set_global_config_env(key: &str, value: Option<&str>, env: &[(String, String)]) -> Result<()> {
    if key.starts_with('-') || key.is_empty() {
        return Err(Error::internal(format!("invalid config key {key:?}")));
    }
    let finished = match value {
        Some(value) => global_git(&["--", key, value], env)?,
        None => global_git(&["--unset-all", "--", key], env)?,
    };
    match finished.code {
        // 5: unsetting a key that is not set.
        Some(0) => Ok(()),
        Some(5) if value.is_none() => Ok(()),
        _ => Err(finished.into_error("config")),
    }
}

/// `git config --global <args>`, run outside any repository.
fn global_git(args: &[&str], env: &[(String, String)]) -> Result<crate::ops::Finished> {
    let mut all: Vec<String> = vec!["config".into(), "--global".into()];
    all.extend(args.iter().map(|arg| (*arg).to_owned()));
    exec(
        &std::env::temp_dir(),
        &all,
        None,
        env,
        &CancelToken::default(),
        &mut |_, _| {},
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn global_config_round_trip() {
        let dir = tempfile::tempdir().expect("temp dir");
        let file = dir.path().join("gitconfig");
        let env = [(
            "GIT_CONFIG_GLOBAL".to_owned(),
            file.to_string_lossy().into_owned(),
        )];
        let keys = ["user.name".to_owned(), "user.email".to_owned()];
        let read = |env: &[(String, String)]| {
            global_config_env(&keys, env)
                .expect("read")
                .into_iter()
                .map(|value| value.effective)
                .collect::<Vec<_>>()
        };
        assert_eq!(read(&env), [None, None]);
        set_global_config_env("user.name", Some("Ada Lovelace"), &env).expect("set");
        set_global_config_env("user.email", Some("ada@example.com"), &env).expect("set");
        assert_eq!(
            read(&env),
            [
                Some("Ada Lovelace".to_owned()),
                Some("ada@example.com".to_owned())
            ]
        );
        set_global_config_env("user.email", None, &env).expect("unset");
        set_global_config_env("user.email", None, &env).expect("unset again");
        assert_eq!(read(&env), [Some("Ada Lovelace".to_owned()), None]);
        assert!(set_global_config_env("--evil", Some("x"), &env).is_err());
    }
}
