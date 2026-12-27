//! Arranging Tenon's tabs from the command line: `tenon tabs`, `tenon group …` and
//! `tenon close …`, made for coding agents and scripts. An open window does what is asked
//! right away (see `handoff`), without coming to the front or switching tabs; while none is
//! open the same change is made to the saved settings, which the next window starts with.
//! Both follow [`apply`]. GPUI-free.

use std::path::Path;
use std::process::ExitCode;

use serde::{Deserialize, Serialize};

use crate::handoff::{self, Answer};
use crate::i18n::fl;
use crate::settings::{LabelColor, Settings, TabGroup};

/// What to do with the tabs. Repositories are absolute paths, as tabs keep them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Command {
    /// Only tell what is open.
    List,
    /// Put `repos` in the group `name`, opening those that are not open yet. The group is
    /// created when it is new; `color` of `None` keeps (or picks) its color.
    GroupAdd {
        name: String,
        color: Option<LabelColor>,
        repos: Vec<String>,
    },
    /// Take `repos` out of their groups; their tabs stay open.
    GroupRemove {
        repos: Vec<String>,
    },
    GroupRename {
        from: String,
        to: String,
    },
    GroupColor {
        name: String,
        color: Option<LabelColor>,
    },
    GroupCollapse {
        name: String,
        collapsed: bool,
    },
    /// Close the tabs of `repos`.
    Close {
        repos: Vec<String>,
    },
}

/// Why a command was not carried out; nothing has changed then.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum CommandError {
    UnknownGroup(String),
    UnknownRepo(String),
}

/// What `--json` prints. Scripts rely on these names: add to them, never rename.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct State {
    /// Whether a window is open; otherwise this is what the next one starts with.
    pub(crate) running: bool,
    /// In the order of the tab strip.
    pub(crate) tabs: Vec<TabState>,
    pub(crate) groups: Vec<GroupState>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct TabState {
    pub(crate) path: String,
    pub(crate) name: Option<String>,
    pub(crate) group: Option<String>,
    pub(crate) color: Option<LabelColor>,
    pub(crate) active: bool,
    pub(crate) pinned: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct GroupState {
    pub(crate) name: String,
    pub(crate) color: Option<LabelColor>,
    pub(crate) collapsed: bool,
    /// Its repositories, open or not.
    pub(crate) repos: Vec<String>,
}

/// Carries out `command` on the saved state. Leaves `settings` alone when it fails.
pub(crate) fn apply(settings: &mut Settings, command: &Command) -> Result<(), CommandError> {
    let mut next = settings.clone();
    match command {
        Command::List => return Ok(()),
        Command::GroupAdd { name, color, repos } => {
            for repo in repos {
                if !next.open_tabs.contains(repo) {
                    next.open_tabs.push(repo.clone());
                    next.remember(repo);
                }
                next.repo_labels.entry(repo.clone()).or_default().group = Some(name.clone());
            }
            if !next.tab_groups.contains_key(name) {
                let used: Vec<_> = next.tab_groups.values().filter_map(|g| g.color).collect();
                let group = TabGroup {
                    color: Some(crate::tab_groups::free_color(&used)),
                    collapsed: false,
                };
                next.tab_groups.insert(name.clone(), group);
            }
            if color.is_some() {
                next.tab_groups.entry(name.clone()).or_default().color = *color;
            }
        }
        Command::GroupRemove { repos } => {
            for repo in repos {
                if let Some(label) = next.repo_labels.get_mut(repo) {
                    label.group = None;
                } else if !next.open_tabs.contains(repo) {
                    return Err(CommandError::UnknownRepo(repo.clone()));
                }
            }
        }
        Command::GroupRename { from, to } => {
            require_group(&next, from)?;
            for label in next.repo_labels.values_mut() {
                if label.group.as_ref() == Some(from) {
                    label.group = Some(to.clone());
                }
            }
            // Renamed to a group that exists, it joins that one and takes its look.
            if let Some(group) = next.tab_groups.remove(from) {
                next.tab_groups.entry(to.clone()).or_insert(group);
            }
        }
        Command::GroupColor { name, color } => {
            require_group(&next, name)?;
            next.tab_groups.entry(name.clone()).or_default().color = *color;
        }
        Command::GroupCollapse { name, collapsed } => {
            require_group(&next, name)?;
            next.tab_groups.entry(name.clone()).or_default().collapsed = *collapsed;
        }
        Command::Close { repos } => {
            let active = next.open_tabs.get(next.active_tab).cloned();
            for repo in repos {
                let Some(ix) = next.open_tabs.iter().position(|tab| tab == repo) else {
                    return Err(CommandError::UnknownRepo(repo.clone()));
                };
                next.open_tabs.remove(ix);
            }
            next.active_tab = active
                .and_then(|active| next.open_tabs.iter().position(|tab| *tab == active))
                .unwrap_or_else(|| next.active_tab.min(next.open_tabs.len().saturating_sub(1)));
        }
    }
    next.repo_labels.retain(|_, label| !label.is_empty());
    let labels = &next.repo_labels;
    next.tab_groups
        .retain(|name, _| labels.values().any(|l| l.group.as_ref() == Some(name)));
    *settings = next;
    Ok(())
}

fn require_group(settings: &Settings, name: &str) -> Result<(), CommandError> {
    let known = |label: &crate::settings::RepoLabel| label.group.as_deref() == Some(name);
    if settings.repo_labels.values().any(known) {
        Ok(())
    } else {
        Err(CommandError::UnknownGroup(name.to_owned()))
    }
}

pub(crate) fn state(settings: &Settings, running: bool) -> State {
    let tabs = settings
        .open_tabs
        .iter()
        .enumerate()
        .map(|(ix, path)| {
            let label = settings.repo_labels.get(path).cloned().unwrap_or_default();
            TabState {
                path: path.clone(),
                name: label.name,
                group: label.group,
                color: label.color,
                active: ix == settings.active_tab && !settings.start_page_active,
                pinned: label.pinned,
            }
        })
        .collect();
    let mut groups: Vec<GroupState> = Vec::new();
    for (path, label) in &settings.repo_labels {
        let Some(name) = &label.group else {
            continue;
        };
        if let Some(group) = groups.iter_mut().find(|group| group.name == *name) {
            group.repos.push(path.clone());
            continue;
        }
        let look = settings.tab_groups.get(name).cloned().unwrap_or_default();
        groups.push(GroupState {
            name: name.clone(),
            color: look.color,
            collapsed: look.collapsed,
            repos: vec![path.clone()],
        });
    }
    groups.sort_by(|a, b| a.name.cmp(&b.name));
    State {
        running,
        tabs,
        groups,
    }
}

/// A command line of this module.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Invocation {
    pub(crate) command: Command,
    pub(crate) json: bool,
}

/// Reads `tabs`, `group …` and `close …`; `None` when `args` start with none of them. (A
/// repository in a folder of that name opens as `./tabs`.)
pub(crate) fn parse(args: &[String]) -> Option<Result<Invocation, handoff::UsageError>> {
    let (first, rest) = args.split_first()?;
    match first.as_str() {
        "tabs" | "group" | "close" => Some(parse_command(first, rest)),
        _ => None,
    }
}

fn parse_command(first: &str, args: &[String]) -> Result<Invocation, handoff::UsageError> {
    let usage = handoff::UsageError;
    let mut json = false;
    let mut color = None;
    let mut words: Vec<&str> = Vec::new();
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--json" => json = true,
            "--color" if color.is_none() => {
                color = Some(parse_color(args.next().ok_or(usage)?)?);
            }
            flag if flag.starts_with('-') => return Err(usage),
            word if word.trim().is_empty() => return Err(usage),
            word => words.push(word),
        }
    }
    let command = match (first, words.as_slice()) {
        ("tabs", []) => Command::List,
        ("close", repos @ [_, ..]) => Command::Close {
            repos: paths(repos),
        },
        ("group", ["add", name, repos @ ..]) if !repos.is_empty() => Command::GroupAdd {
            name: name.trim().to_owned(),
            // `--color none` says nothing a new group could follow.
            color: match color.take() {
                Some(None) => return Err(usage),
                color => color.flatten(),
            },
            repos: paths(repos),
        },
        ("group", ["remove", repos @ ..]) if !repos.is_empty() => Command::GroupRemove {
            repos: paths(repos),
        },
        ("group", ["rename", from, to]) => Command::GroupRename {
            from: from.trim().to_owned(),
            to: to.trim().to_owned(),
        },
        ("group", ["color", name, color]) => Command::GroupColor {
            name: name.trim().to_owned(),
            color: parse_color(color)?,
        },
        ("group", [verb @ ("collapse" | "expand"), name]) => Command::GroupCollapse {
            name: name.trim().to_owned(),
            collapsed: *verb == "collapse",
        },
        _ => return Err(usage),
    };
    // `--color` belongs to `group add`, which took it.
    if color.is_some() {
        return Err(usage);
    }
    Ok(Invocation { command, json })
}

fn parse_color(name: &str) -> Result<Option<LabelColor>, handoff::UsageError> {
    if name == "none" {
        return Ok(None);
    }
    serde_json::from_value(name.into())
        .map(Some)
        .map_err(|_| handoff::UsageError)
}

/// Absolute paths as tabs keep them: without a separator at the end, each once.
fn paths(repos: &[&str]) -> Vec<String> {
    let mut paths: Vec<String> = Vec::new();
    for repo in repos {
        let path = handoff::absolute(repo);
        let trimmed = path.trim_end_matches(std::path::is_separator);
        // `/` and `C:\` are their separator.
        let path = if trimmed.is_empty() || trimmed.ends_with(':') {
            path
        } else {
            trimmed.to_owned()
        };
        if !paths.contains(&path) {
            paths.push(path);
        }
    }
    paths
}

/// Carries out a command line and prints its outcome.
pub(crate) fn run(invocation: &Invocation, settings_path: Option<&Path>) -> ExitCode {
    match carry_out(&invocation.command, settings_path) {
        Ok(state) => {
            if invocation.json {
                match serde_json::to_string_pretty(&state) {
                    Ok(json) => println!("{json}"),
                    Err(error) => return fail(&error.to_string()),
                }
            } else if invocation.command == Command::List {
                print!("{}", listing(&state));
            }
            ExitCode::SUCCESS
        }
        Err(message) => fail(&message),
    }
}

fn fail(message: &str) -> ExitCode {
    eprintln!("{message}");
    ExitCode::FAILURE
}

fn carry_out(command: &Command, settings_path: Option<&Path>) -> Result<State, String> {
    if let Command::GroupAdd { repos, .. } = command
        && let Some(missing) = repos.iter().find(|repo| !Path::new(repo).is_dir())
    {
        return Err(fl!("cli-no-folder", path = missing.as_str()));
    }
    let path = settings_path.ok_or_else(|| fl!("cli-no-settings"))?;
    let config_dir = path.parent().unwrap_or(path);
    let result = match handoff::command(config_dir, command) {
        Answer::Done(result) => result,
        // Writing the settings now would be undone by the open window.
        Answer::Nothing => return Err(fl!("cli-no-answer")),
        Answer::NotRunning => {
            let mut settings = Settings::read(path).map_err(|error| error.to_string())?;
            match apply(&mut settings, command) {
                Ok(()) => {
                    if *command != Command::List {
                        settings.save(path).map_err(|error| error.to_string())?;
                    }
                    Ok(state(&settings, false))
                }
                Err(error) => Err(error),
            }
        }
    };
    result.map_err(|error| match error {
        CommandError::UnknownGroup(name) => fl!("cli-unknown-group", name = name),
        CommandError::UnknownRepo(path) => fl!("cli-unknown-repo", path = path),
    })
}

/// One line per tab, the active one marked: `* PATH  [GROUP]`.
fn listing(state: &State) -> String {
    let mut out = String::new();
    for tab in &state.tabs {
        out.push_str(if tab.active { "* " } else { "  " });
        out.push_str(&tab.path);
        if let Some(group) = &tab.group {
            out.push_str("  [");
            out.push_str(group);
            out.push(']');
        }
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(args: &[&str]) -> Option<Result<Command, handoff::UsageError>> {
        let args: Vec<String> = args.iter().map(|arg| (*arg).to_owned()).collect();
        parse(&args).map(|result| result.map(|invocation| invocation.command))
    }

    fn strings(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| (*item).to_owned()).collect()
    }

    fn add(name: &str, repos: &[&str]) -> Command {
        Command::GroupAdd {
            name: name.into(),
            color: None,
            repos: strings(repos),
        }
    }

    fn open(tabs: &[&str], active_tab: usize) -> Settings {
        Settings {
            open_tabs: strings(tabs),
            active_tab,
            ..Settings::default()
        }
    }

    #[test]
    fn reads_the_command_line() {
        assert_eq!(parsed(&[]), None);
        assert_eq!(parsed(&["some/repo"]), None);
        assert_eq!(parsed(&["./tabs"]), None);
        assert_eq!(parsed(&["tabs"]), Some(Ok(Command::List)));
        let json = parse(&strings(&["tabs", "--json"])).unwrap().unwrap();
        assert!(json.json);

        let here = handoff::absolute(".");
        let here = here.trim_end_matches(std::path::is_separator);
        let sub = Path::new(here).join("sub").to_string_lossy().into_owned();
        assert_eq!(
            parsed(&[
                "group", "add", "work", ".", "sub/", "sub", "--color", "blue"
            ]),
            Some(Ok(Command::GroupAdd {
                name: "work".into(),
                color: Some(LabelColor::Blue),
                repos: vec![here.to_owned(), sub.clone()],
            }))
        );
        assert_eq!(
            parsed(&["group", "remove", "sub"]),
            Some(Ok(Command::GroupRemove {
                repos: vec![sub.clone()]
            }))
        );
        assert_eq!(
            parsed(&["group", "color", "work", "none"]),
            Some(Ok(Command::GroupColor {
                name: "work".into(),
                color: None
            }))
        );
        assert_eq!(
            parsed(&["group", "expand", "work"]),
            Some(Ok(Command::GroupCollapse {
                name: "work".into(),
                collapsed: false
            }))
        );
        assert_eq!(
            parsed(&["close", "sub"]),
            Some(Ok(Command::Close { repos: vec![sub] }))
        );
    }

    #[test]
    fn refuses_what_it_does_not_understand() {
        for args in [
            &["tabs", "extra"][..],
            &["tabs", "--color", "red"],
            &["group"],
            &["group", "add", "work"],
            &["group", "add", " ", "repo"],
            &["group", "add", "work", "repo", "--color"],
            &["group", "add", "work", "repo", "--color", "pink"],
            &["group", "add", "work", "repo", "--color", "none"],
            &["group", "rename", "work"],
            &["group", "color", "work", "Red"],
            &["group", "unknown", "work"],
            &["close"],
            &["close", "--all"],
        ] {
            assert_eq!(parsed(args), Some(Err(handoff::UsageError)), "{args:?}");
        }
    }

    #[test]
    fn adding_opens_and_groups_repositories() {
        let mut settings = open(&["/a", "/b"], 1);
        apply(&mut settings, &add("work", &["/a", "/c"])).unwrap();
        assert_eq!(settings.open_tabs, strings(&["/a", "/b", "/c"]));
        assert_eq!(settings.active_tab, 1);
        assert_eq!(settings.recent, strings(&["/c"]));
        assert_eq!(settings.tab_groups["work"].color, Some(LabelColor::Red));

        // The next group gets a color of its own; adding again changes nothing.
        apply(&mut settings, &add("other", &["/b"])).unwrap();
        assert_eq!(settings.tab_groups["other"].color, Some(LabelColor::Orange));
        let before = settings.clone();
        apply(&mut settings, &add("other", &["/b"])).unwrap();
        assert_eq!(settings, before);
    }

    #[test]
    fn groups_are_renamed_recolored_and_emptied() {
        let mut settings = open(&["/a", "/b"], 0);
        apply(&mut settings, &add("work", &["/a", "/b"])).unwrap();
        let commands = [
            Command::GroupRename {
                from: "work".into(),
                to: "tools".into(),
            },
            Command::GroupColor {
                name: "tools".into(),
                color: Some(LabelColor::Green),
            },
            Command::GroupCollapse {
                name: "tools".into(),
                collapsed: true,
            },
        ];
        for command in &commands {
            apply(&mut settings, command).unwrap();
        }
        let state = state(&settings, true);
        assert_eq!(
            state.groups,
            [GroupState {
                name: "tools".into(),
                color: Some(LabelColor::Green),
                collapsed: true,
                repos: strings(&["/a", "/b"]),
            }]
        );
        // Out of the group, the tabs stay; the empty group is forgotten.
        let repos = strings(&["/a", "/b"]);
        apply(&mut settings, &Command::GroupRemove { repos }).unwrap();
        assert_eq!(settings, open(&["/a", "/b"], 0));
    }

    #[test]
    fn closing_keeps_the_active_tab_and_the_group() {
        let mut settings = open(&["/a", "/b", "/c"], 2);
        apply(&mut settings, &add("work", &["/a"])).unwrap();
        let close = |repo: &str| Command::Close {
            repos: strings(&[repo]),
        };
        apply(&mut settings, &close("/a")).unwrap();
        assert_eq!((settings.open_tabs.len(), settings.active_tab), (2, 1));
        assert_eq!(state(&settings, false).groups[0].repos, strings(&["/a"]));
        apply(&mut settings, &close("/c")).unwrap();
        assert_eq!(settings.active_tab, 0);
    }

    #[test]
    fn a_failing_command_changes_nothing() {
        let mut settings = open(&["/a"], 0);
        apply(&mut settings, &add("work", &["/a"])).unwrap();
        let before = settings.clone();
        let repos = strings(&["/a", "/nowhere"]);
        let unknown_repo = Err(CommandError::UnknownRepo("/nowhere".into()));
        for command in [
            Command::Close {
                repos: repos.clone(),
            },
            Command::GroupRemove { repos },
        ] {
            assert_eq!(apply(&mut settings, &command), unknown_repo);
        }
        let rename = Command::GroupRename {
            from: "nothing".into(),
            to: "work".into(),
        };
        assert_eq!(
            apply(&mut settings, &rename),
            Err(CommandError::UnknownGroup("nothing".into()))
        );
        assert_eq!(settings, before);
    }

    #[test]
    fn without_a_window_the_settings_change() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let repo = dir.path().to_string_lossy().into_owned();
        let state = carry_out(&add("work", &[&repo]), Some(&path)).unwrap();
        assert!(!state.running);
        assert_eq!(Settings::load(&path).open_tabs, std::slice::from_ref(&repo));
        assert_eq!(listing(&state), format!("* {repo}  [work]\n"));

        // A folder that is not there is a typo, and unreadable settings are not replaced.
        assert!(carry_out(&add("work", &["/no/such/folder"]), Some(&path)).is_err());
        std::fs::write(&path, "{ broken").unwrap();
        assert!(carry_out(&add("work", &[&repo]), Some(&path)).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{ broken");
    }

    #[test]
    fn the_json_names_stay() {
        let mut settings = open(&["/a"], 0);
        apply(&mut settings, &add("work", &["/a"])).unwrap();
        assert_eq!(
            serde_json::to_value(state(&settings, true)).unwrap(),
            serde_json::json!({
                "running": true,
                "tabs": [{
                    "path": "/a", "name": null, "group": "work", "color": null,
                    "active": true, "pinned": false,
                }],
                "groups": [{
                    "name": "work", "color": "red", "collapsed": false, "repos": ["/a"],
                }],
            })
        );
    }
}
