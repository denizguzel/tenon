//! Reading git configuration through the CLI, so that values written a moment ago (and
//! includes, conditional includes, environment overrides) are seen exactly as git sees them.

use tenon_model::{ConfigValue, Error, ErrorKind, FlowConfig, Result};

use crate::GitRepo;
use crate::ops::{CancelToken, exec, exec_quiet};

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
        let finished = exec_quiet(self.workdir(), &args)?;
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
        let finished = exec_quiet(self.workdir(), &args)?;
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
        let finished = exec_quiet(self.workdir(), &args)?;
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

/// The user's global value of each key (`~/.gitconfig` and the files it includes), as
/// `effective`; `local` is `None`.
pub fn global_config(keys: &[String]) -> Result<Vec<ConfigValue>> {
    global_config_env(keys, &[])
}

/// Sets a key in the user's global git config; `None` removes it. A value that comes from a
/// file the global config includes (such as a per-machine `~/.config/git/macos.conf`) is
/// changed in that file: written to `~/.gitconfig` it would be overridden by the include.
pub fn set_global_config(key: &str, value: Option<&str>) -> Result<()> {
    set_global_config_env(key, value, &[])
}

fn global_config_env(keys: &[String], env: &[(String, String)]) -> Result<Vec<ConfigValue>> {
    keys.iter()
        .map(|key| {
            // `--includes`: an explicit scope such as `--global` skips includes by default,
            // but git itself (a commit, for one) reads them.
            let finished = global_git(&["--includes", "--get", "--", key], env)?;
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
    let included = included_origin(key, env)?;
    match value {
        Some(value) => match &included {
            Some(file) => config_result(config_git(Some(file), &["--", key, value], env)?, false),
            None => config_result(global_git(&["--", key, value], env)?, false),
        },
        // Removed everywhere it is set, or the other file's value would show through.
        None => {
            if let Some(file) = &included {
                config_result(
                    config_git(Some(file), &["--unset-all", "--", key], env)?,
                    true,
                )?;
            }
            config_result(global_git(&["--unset-all", "--", key], env)?, true)
        }
    }
}

fn config_result(finished: crate::ops::Finished, unsetting: bool) -> Result<()> {
    match finished.code {
        // 5: unsetting a key that is not set.
        Some(0) => Ok(()),
        Some(5) if unsetting => Ok(()),
        _ => Err(finished.into_error("config")),
    }
}

/// The file an included global value of `key` comes from, if the effective value is not in
/// the global config file itself.
fn included_origin(key: &str, env: &[(String, String)]) -> Result<Option<String>> {
    let origin = |includes: bool| -> Result<Option<String>> {
        let mut args = vec!["--show-origin", "-z", "--get", "--", key];
        if includes {
            args.insert(0, "--includes");
        }
        let finished = global_git(&args, env)?;
        match finished.code {
            // `-z`: `file:<path>\0<value>\0`.
            Some(0) => Ok(String::from_utf8_lossy(&finished.stdout)
                .split('\0')
                .next()
                .and_then(|origin| origin.strip_prefix("file:"))
                .map(str::to_owned)),
            Some(1) => Ok(None),
            _ => Err(finished.into_error("config")),
        }
    };
    let effective = origin(true)?;
    Ok(match effective {
        Some(file) if Some(&file) != origin(false)?.as_ref() => Some(file),
        _ => None,
    })
}

/// `git config --global <args>`, run outside any repository.
fn global_git(args: &[&str], env: &[(String, String)]) -> Result<crate::ops::Finished> {
    config_git(None, args, env)
}

/// `git config --global <args>`, or `git config --file <file> <args>` for a file the global
/// config includes; run outside any repository.
fn config_git(
    file: Option<&str>,
    args: &[&str],
    env: &[(String, String)],
) -> Result<crate::ops::Finished> {
    let mut all: Vec<String> = vec!["config".into()];
    match file {
        Some(file) => all.extend(["--file".into(), file.to_owned()]),
        None => all.push("--global".into()),
    }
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

    /// An identity kept in a file the global config includes (a per-machine file of a shared
    /// dotfiles setup) is read, and changed where it lives rather than shadowed.
    #[test]
    fn global_config_follows_includes() {
        let dir = tempfile::tempdir().expect("temp dir");
        let global = dir.path().join("gitconfig");
        let machine = dir.path().join("machine.conf");
        std::fs::write(&machine, "[user]\n\tname = Ada\n").expect("write include");
        std::fs::write(
            &global,
            format!(
                "[user]\n\temail = shared@example.com\n[include]\n\tpath = {}\n",
                machine.to_string_lossy().replace('\\', "/")
            ),
        )
        .expect("write global");
        let env = [(
            "GIT_CONFIG_GLOBAL".to_owned(),
            global.to_string_lossy().into_owned(),
        )];
        let keys = ["user.name".to_owned(), "user.email".to_owned()];
        let read = || {
            global_config_env(&keys, &env)
                .expect("read")
                .into_iter()
                .map(|value| value.effective)
                .collect::<Vec<_>>()
        };
        assert_eq!(
            read(),
            [
                Some("Ada".to_owned()),
                Some("shared@example.com".to_owned())
            ]
        );

        // The included value changes in its own file; the global file gains no copy.
        set_global_config_env("user.name", Some("Ada Lovelace"), &env).expect("set");
        assert_eq!(read()[0], Some("Ada Lovelace".to_owned()));
        let machine_text = std::fs::read_to_string(&machine).expect("read include");
        assert!(machine_text.contains("Ada Lovelace"), "{machine_text}");
        let global_text = std::fs::read_to_string(&global).expect("read global");
        assert!(!global_text.contains("name"), "{global_text}");

        // A value in the global file itself stays there.
        set_global_config_env("user.email", Some("ada@example.com"), &env).expect("set");
        let global_text = std::fs::read_to_string(&global).expect("read global");
        assert!(global_text.contains("ada@example.com"), "{global_text}");

        // Removing clears it from both, so nothing shows through.
        std::fs::write(
            &machine,
            "[user]\n\tname = Ada Lovelace\n\temail = machine@example.com\n",
        )
        .expect("write include");
        assert_eq!(read()[1], Some("machine@example.com".to_owned()));
        set_global_config_env("user.email", None, &env).expect("unset");
        assert_eq!(read()[1], None);
    }
}
