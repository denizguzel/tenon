//! the command palette (Ctrl+K): open a repository from the recent list or the source folders, or
//! run a command, by typing a few letters. Without a prefix it has two sections, Actions and
//! Go to; a prefix (`>`, `b:`, `t:`, `#`, `@`, `/`, see `palette_query`) narrows it to one
//! kind of thing.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use crate::ui::icons::Ph;
use gpui_kit::component::{
    WindowExt as _,
    input::{Input, InputEvent, InputState},
    kbd::Kbd,
};
use gpui_kit::{
    Action, App, AppContext as _, Context, Entity, Focusable as _, InteractiveElement as _,
    IntoElement, KeyContext, KeyDownEvent, Keystroke, ParentElement as _, Point, Render,
    ScrollHandle, SharedString, Styled as _, Subscription, WeakEntity, Window, div,
};
use tenon_kit::menu::{PaletteFrame, PaletteRow, PaletteSection, subsequence_ranges};

use super::app_menu::MenuCommand;
use super::repo::RepoHandle;
use super::repo_view::repo_title;
use super::workspace::Workspace;
use crate::custom::CustomCommand;
use crate::i18n::fl;
use crate::palette_query::{self, Scope};
use tenon_model::{CommitId, CommitSummary, LogQuery, RefsSnapshot};

/// What a Command palette entry does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Entry {
    Open(String),
    Command(PaletteCommand),
    Custom(CustomCommand),
    /// A command of the menu bar the palette has no entry of its own for.
    Menu(MenuAction),
    /// Somewhere in the active repository.
    Go(Nav),
}

/// A menu bar command's action.
#[derive(Clone)]
pub(super) struct MenuAction(pub(super) Rc<dyn Action>);

impl std::fmt::Debug for MenuAction {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0.name())
    }
}

impl PartialEq for MenuAction {
    fn eq(&self, other: &Self) -> bool {
        self.0.partial_eq(other.0.as_ref())
    }
}

impl Eq for MenuAction {}

/// Where a "Go to" entry leads in the active repository.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Nav {
    /// All Commits, with this commit selected.
    Commit(CommitId),
    /// Local Changes.
    LocalChanges,
}

/// What the palette lists about the active repository.
pub(super) struct RepoContext {
    pub(super) handle: RepoHandle,
    pub(super) refs: Option<RefsSnapshot>,
    /// Paths of the files with changes.
    pub(super) files: Vec<String>,
}

/// How many commits `#` and `@` look through (the newest ones).
const COMMIT_LIMIT: u32 = 3000;
/// How many rows a prefix lists at most.
const SCOPED_ROWS: usize = 60;
/// How many branches, tags and files the plain search adds to "Go to".
const EXTRA_ROWS: usize = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PaletteCommand {
    OpenRepository,
    CloneRepository,
    InitRepository,
    Fetch,
    Pull,
    Push,
    ApplyPatch,
    LfsFetch,
    LfsPull,
    LfsPush,
    LfsPrune,
    LfsInstall,
    LocalChanges,
    History,
    Worktrees,
    CheckpointChanges,
    SetCheckpoint,
    Preferences,
    CheckForUpdates,
}

/// How many repositories the palette lists before anything is typed; typing searches
/// all of them.
const REPOS_AT_REST: usize = 6;

/// The menu bar action that does the same as a command: its key binding is the shortcut
/// shown, and the menu's own entry is left out of the palette.
fn command_action(command: PaletteCommand) -> Box<dyn Action> {
    use super::app_menu as menu;
    use super::workspace as ws;
    match command {
        PaletteCommand::OpenRepository => Box::new(ws::OpenRepository),
        PaletteCommand::CloneRepository => Box::new(ws::CloneRepository),
        PaletteCommand::InitRepository => Box::new(ws::InitRepository),
        PaletteCommand::Fetch => Box::new(menu::Fetch),
        PaletteCommand::Pull => Box::new(menu::Pull),
        PaletteCommand::Push => Box::new(menu::Push),
        PaletteCommand::LocalChanges => Box::new(ws::ShowLocalChanges),
        PaletteCommand::History => Box::new(ws::ShowHistory),
        PaletteCommand::Worktrees => Box::new(menu::ShowWorktrees),
        PaletteCommand::CheckpointChanges => Box::new(menu::ShowCheckpointChanges),
        PaletteCommand::SetCheckpoint => Box::new(menu::SetCheckpoint),
        PaletteCommand::Preferences => Box::new(ws::OpenPreferences),
        PaletteCommand::ApplyPatch => Box::new(menu::ApplyPatch),
        PaletteCommand::LfsFetch => Box::new(menu::LfsFetch),
        PaletteCommand::LfsPull => Box::new(menu::LfsPull),
        PaletteCommand::LfsPush => Box::new(menu::LfsPush),
        PaletteCommand::LfsPrune => Box::new(menu::LfsPrune),
        PaletteCommand::LfsInstall => Box::new(menu::LfsInstall),
        PaletteCommand::CheckForUpdates => Box::new(menu::CheckForUpdates),
    }
}

/// Whether a command does nothing without an open repository.
fn needs_repo(command: PaletteCommand) -> bool {
    !matches!(
        command,
        PaletteCommand::OpenRepository
            | PaletteCommand::CloneRepository
            | PaletteCommand::InitRepository
            | PaletteCommand::Preferences
            | PaletteCommand::CheckForUpdates
    )
}

/// Whether a command is listed only once something is typed: the rest are too many to read.
fn only_when_searched(command: PaletteCommand) -> bool {
    matches!(
        command,
        PaletteCommand::ApplyPatch
            | PaletteCommand::LfsFetch
            | PaletteCommand::LfsPull
            | PaletteCommand::LfsPush
            | PaletteCommand::LfsPrune
            | PaletteCommand::LfsInstall
    )
}

/// The icon of a menu bar command, and whether it is listed before anything is typed.
fn menu_look(action: &dyn Action) -> (Ph, bool) {
    use super::app_menu as menu;
    use super::workspace as ws;
    let any = action.as_any();
    if any.is::<menu::Stash>() {
        (Ph::Archive, true)
    } else if any.is::<menu::NewBranch>() {
        (Ph::GitBranch, true)
    } else if any.is::<menu::NewTag>() {
        (Ph::Tag, true)
    } else if any.is::<menu::NewWorktree>() {
        (Ph::Folders, true)
    } else if any.is::<ws::ShowReferences>() {
        (Ph::GitBranch, true)
    } else if any.is::<menu::OpenInExplorer>() {
        (Ph::FolderOpen, false)
    } else if any.is::<menu::OpenInConsole>() {
        (Ph::TerminalWindow, false)
    } else if any.is::<menu::RepositorySettings>() {
        (Ph::Wrench, false)
    } else if any.is::<menu::ConfigureSshKeys>() {
        (Ph::Key, false)
    } else if any.is::<menu::MeasurePerformance>() {
        (Ph::Gauge, false)
    } else if any.is::<menu::ShowAbout>() {
        (Ph::Info, false)
    } else {
        (Ph::CursorClick, false)
    }
}

/// The shortcut written for the platform ("Ctrl+Shift+N") of the action's key binding.
pub(super) fn shortcut_text(action: &dyn Action, window: &Window) -> Option<SharedString> {
    shortcut_in("Workspace", action, window)
}

/// [`shortcut_text`] for a binding of another key context.
pub(super) fn shortcut_in(
    context: &str,
    action: &dyn Action,
    window: &Window,
) -> Option<SharedString> {
    let context = KeyContext::parse(context).ok()?;
    let binding = window.highest_precedence_binding_for_action_in_context(action, context)?;
    let key = binding.keystrokes().first()?;
    let stroke = Keystroke {
        modifiers: *key.modifiers(),
        key: key.key().into(),
        key_char: None,
    };
    Some(Kbd::format(&stroke).into())
}

/// Where a repository's palette row says it lives: its environment's logo and its parent
/// folder.
fn repo_place(path: &str) -> (Ph, SharedString) {
    // A WSL repository shows its Linux path, the way the shell there writes it.
    let (icon, path) = match tenon_backend::locate(path) {
        tenon_backend::Location::Wsl { path, .. } => (Ph::FaLinux, path),
        tenon_backend::Location::Local(path) => (super::icons::LOCAL_LOGO, path),
    };
    let trimmed = path.trim_end_matches(['/', '\\']);
    let parent = trimmed
        .rsplit_once(['/', '\\'])
        .map_or("", |(parent, _)| parent);
    (icon, SharedString::from(parent.to_owned()))
}

/// A palette entry before it becomes a row: what it does, what it looks like and the
/// texts a query is matched against.
struct Candidate {
    entry: Entry,
    icon: Ph,
    label: SharedString,
    detail: Option<SharedString>,
    keywords: Vec<String>,
    action: Option<Rc<dyn Action>>,
    long_label: bool,
}

impl Candidate {
    fn new(entry: Entry, icon: Ph, label: impl Into<SharedString>) -> Self {
        Self {
            entry,
            icon,
            label: label.into(),
            detail: None,
            keywords: Vec::new(),
            action: None,
            long_label: false,
        }
    }

    fn detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    fn keywords(mut self, keywords: impl IntoIterator<Item = String>) -> Self {
        self.keywords = keywords.into_iter().collect();
        self
    }

    fn long(mut self) -> Self {
        self.long_label = true;
        self
    }

    fn score(&self, query: &str) -> Option<i32> {
        let texts =
            std::iter::once(self.label.as_ref()).chain(self.keywords.iter().map(String::as_str));
        palette_query::fuzzy_any(texts, query)
    }
}

/// One headed block of rows.
struct Section {
    label: SharedString,
    rows: Vec<Candidate>,
}

/// Everything the palette can list, fixed when it opens (except the commits, which arrive
/// a moment later).
struct Data {
    repos: Vec<String>,
    commands: Vec<(PaletteCommand, SharedString, Ph)>,
    /// The menu bar's commands that are not among `commands`.
    menu: Vec<MenuCommand>,
    custom: Vec<CustomCommand>,
    context: Option<RepoContext>,
    /// The WSL distribution of the active tab's repository.
    distro: Option<String>,
    /// The newest commits once read; `None` while they load.
    commits: RefCell<Option<Vec<CommitSummary>>>,
}

/// Whether a command takes you somewhere instead of doing something.
fn is_navigation(command: PaletteCommand) -> bool {
    matches!(
        command,
        PaletteCommand::LocalChanges
            | PaletteCommand::History
            | PaletteCommand::Worktrees
            | PaletteCommand::CheckpointChanges
    )
}

impl Data {
    /// The commands that go somewhere (`navigation`) or do something; `at_rest`, before
    /// anything is typed, only the everyday ones.
    fn command_candidates(&self, navigation: bool, at_rest: bool) -> Vec<Candidate> {
        let mut candidates: Vec<Candidate> = self
            .commands
            .iter()
            .filter(|(command, _, _)| {
                is_navigation(*command) == navigation
                    && (self.context.is_some() || !needs_repo(*command))
                    && !(at_rest && only_when_searched(*command))
            })
            .map(|(command, label, icon)| {
                let mut candidate = Candidate::new(Entry::Command(*command), *icon, label.clone());
                candidate.action = Some(Rc::from(command_action(*command)));
                candidate
            })
            .collect();
        let menu = self.menu.iter().filter_map(|command| {
            let action = command.action.as_ref();
            let (icon, everyday) = menu_look(action);
            let goes = action.as_any().is::<super::workspace::ShowReferences>();
            if goes != navigation
                || (command.needs_repo && self.context.is_none())
                || (at_rest && !everyday)
            {
                return None;
            }
            let action: Rc<dyn Action> = Rc::from(action.boxed_clone());
            let label = if goes {
                fl!("references-view").into()
            } else {
                command.label.clone()
            };
            let mut candidate =
                Candidate::new(Entry::Menu(MenuAction(Rc::clone(&action))), icon, label);
            if command.checked {
                candidate = candidate.detail(fl!("palette-toggle-on"));
            }
            candidate.action = Some(action);
            Some(candidate)
        });
        // The everyday ones follow Fetch, Pull and Push instead of ending the list.
        let after_sync = candidates
            .iter()
            .position(|candidate| candidate.entry == Entry::Command(PaletteCommand::Push))
            .map_or(candidates.len(), |ix| ix + 1);
        candidates.splice(after_sync..after_sync, menu);
        candidates
    }

    /// The folder typed or pasted as the query, to open it. A Linux path belongs to the
    /// active tab's WSL distribution.
    fn path_candidate(&self, query: &str) -> Option<Candidate> {
        let typed = palette_query::typed_path(query)?;
        let path = match &self.distro {
            Some(distro) if typed.starts_with('/') => {
                crate::paths::from_backend(Some(distro), typed)
            }
            _ if typed.starts_with('/') && cfg!(windows) => return None,
            _ => typed.to_owned(),
        };
        Some(
            Candidate::new(Entry::Open(path), Ph::FolderOpen, fl!("palette-open-path"))
                .detail(typed.to_owned()),
        )
    }

    fn custom_candidates(&self) -> Vec<Candidate> {
        self.custom
            .iter()
            .map(|command| {
                Candidate::new(
                    Entry::Custom(command.clone()),
                    Ph::TerminalWindow,
                    command.name.clone(),
                )
                .keywords([command.command.clone()])
            })
            .collect()
    }

    fn repo_candidates(&self, limit: usize) -> Vec<Candidate> {
        self.repos
            .iter()
            .take(limit)
            .map(|path| {
                let (icon, parent) = repo_place(path);
                Candidate::new(Entry::Open(path.clone()), icon, repo_title(path))
                    .detail(parent)
                    .keywords([path.clone()])
            })
            .collect()
    }

    fn branch_candidates(&self) -> Vec<Candidate> {
        let Some(refs) = self.context.as_ref().and_then(|c| c.refs.as_ref()) else {
            return Vec::new();
        };
        let local = refs.branches.iter().map(|branch| {
            let mut candidate = Candidate::new(
                Entry::Go(Nav::Commit(branch.target.clone())),
                Ph::GitBranch,
                branch.name.clone(),
            );
            if branch.is_head {
                candidate = candidate.detail(fl!("palette-branch-current"));
            }
            candidate
        });
        let remote = refs.remote_branches.iter().map(|branch| {
            Candidate::new(
                Entry::Go(Nav::Commit(branch.target.clone())),
                Ph::Cloud,
                format!("{}/{}", branch.remote, branch.name),
            )
        });
        local.chain(remote).collect()
    }

    fn tag_candidates(&self) -> Vec<Candidate> {
        let Some(refs) = self.context.as_ref().and_then(|c| c.refs.as_ref()) else {
            return Vec::new();
        };
        refs.tags
            .iter()
            .map(|tag| {
                Candidate::new(
                    Entry::Go(Nav::Commit(tag.target.clone())),
                    Ph::Tag,
                    tag.name.clone(),
                )
            })
            .collect()
    }

    fn file_candidates(&self) -> Vec<Candidate> {
        let Some(context) = &self.context else {
            return Vec::new();
        };
        context
            .files
            .iter()
            .map(|path| {
                let (name, folder) = match path.rsplit_once('/') {
                    Some((folder, name)) => (name, Some(folder)),
                    None => (path.as_str(), None),
                };
                let mut candidate =
                    Candidate::new(Entry::Go(Nav::LocalChanges), Ph::File, name.to_owned())
                        .keywords([path.clone()]);
                if let Some(folder) = folder {
                    candidate = candidate.detail(folder.to_owned());
                }
                candidate
            })
            .collect()
    }

    fn commit_candidates(&self, text: &str) -> Vec<Candidate> {
        let commits = self.commits.borrow();
        let Some(commits) = commits.as_ref() else {
            return Vec::new();
        };
        let id_text = text.to_lowercase();
        let by_id = palette_query::is_id_prefix(text);
        let all = commits.iter().map(|commit| {
            let detail = fl!(
                "palette-commit-detail",
                id = commit.id.short(7),
                author = commit.author.name.as_str()
            );
            let candidate = Candidate::new(
                Entry::Go(Nav::Commit(commit.id.clone())),
                Ph::GitCommit,
                commit.summary.clone(),
            )
            .detail(detail)
            .long();
            (candidate, commit.id.0.clone())
        });
        // The id counts above everything else a fuzzy match can reach.
        let mut scored: Vec<(i32, Candidate)> = all
            .filter_map(|(candidate, id)| {
                if by_id && id.starts_with(&id_text) {
                    return Some((10_000, candidate));
                }
                candidate.score(text).map(|score| (score, candidate))
            })
            .collect();
        scored.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
        scored.into_iter().map(|(_, candidate)| candidate).collect()
    }

    /// The authors among the loaded commits, the most active first, each pointing at their
    /// newest commit.
    fn author_candidates(&self) -> Vec<Candidate> {
        let commits = self.commits.borrow();
        let Some(commits) = commits.as_ref() else {
            return Vec::new();
        };
        // The log is newest first, so the first commit seen is the newest.
        let mut order: Vec<String> = Vec::new();
        let mut seen: HashMap<String, (String, CommitId, u32)> = HashMap::new();
        for commit in commits {
            let key = commit.author.email.to_lowercase();
            match seen.get_mut(&key) {
                Some(entry) => entry.2 += 1,
                None => {
                    order.push(key.clone());
                    seen.insert(key, (commit.author.name.clone(), commit.id.clone(), 1));
                }
            }
        }
        let mut authors: Vec<(String, (String, CommitId, u32))> = order
            .into_iter()
            .filter_map(|key| seen.remove(&key).map(|value| (key, value)))
            .collect();
        authors.sort_by_key(|(_, (_, _, count))| std::cmp::Reverse(*count));
        authors
            .into_iter()
            .map(|(email, (name, newest, count))| {
                Candidate::new(Entry::Go(Nav::Commit(newest)), Ph::User, name)
                    .detail(fl!(
                        "palette-author-detail",
                        email = email.as_str(),
                        count = count
                    ))
                    .keywords([email])
            })
            .collect()
    }
}

/// Matches and orders candidates by the query; an empty query keeps them as they are.
fn ranked(candidates: Vec<Candidate>, text: &str) -> Vec<Candidate> {
    palette_query::rank(candidates, text, |candidate, query| candidate.score(query))
}

fn section(label: String, rows: Vec<Candidate>) -> Option<Section> {
    (!rows.is_empty()).then_some(Section {
        label: label.into(),
        rows,
    })
}

/// The sections the query asks for, after the folder it names if it is a path.
fn sections(data: &Data, query: &str) -> Vec<Section> {
    let path = data
        .path_candidate(query)
        .and_then(|candidate| section(fl!("palette-go-to"), vec![candidate]));
    path.into_iter().chain(found(data, query)).collect()
}

fn found(data: &Data, query: &str) -> Vec<Section> {
    let parsed = palette_query::parse(query);
    let text = parsed.text;
    let in_repo = data.context.is_some();
    let limited = |mut rows: Vec<Candidate>| {
        rows.truncate(SCOPED_ROWS);
        rows
    };
    match parsed.scope {
        Scope::All => {
            let at_rest = text.is_empty();
            let mut actions = data.command_candidates(false, at_rest);
            actions.extend(data.custom_candidates());
            let mut places = data.command_candidates(true, at_rest);
            places.extend(data.repo_candidates(if text.is_empty() {
                REPOS_AT_REST
            } else {
                usize::MAX
            }));
            let mut places = ranked(places, text);
            if !text.is_empty() {
                for extra in [
                    data.branch_candidates(),
                    data.tag_candidates(),
                    data.file_candidates(),
                ] {
                    places.extend(ranked(extra, text).into_iter().take(EXTRA_ROWS));
                }
            }
            let actions = ranked(actions, text);
            // The section with the better match comes first, so Enter runs what the query
            // names; with nothing typed (or a tie) a repository's tab starts with actions.
            let best = |rows: &[Candidate]| rows.iter().filter_map(|row| row.score(text)).max();
            let actions_first = match best(&actions).cmp(&best(&places)) {
                std::cmp::Ordering::Greater => true,
                std::cmp::Ordering::Less => false,
                std::cmp::Ordering::Equal => in_repo,
            };
            let actions = section(fl!("palette-actions"), actions);
            let places = section(fl!("palette-go-to"), places);
            let (first, second) = if actions_first {
                (actions, places)
            } else {
                (places, actions)
            };
            first.into_iter().chain(second).collect()
        }
        Scope::Commands => {
            let mut commands = data.command_candidates(false, false);
            commands.extend(data.command_candidates(true, false));
            commands.extend(data.custom_candidates());
            section(fl!("palette-commands"), ranked(commands, text))
                .into_iter()
                .collect()
        }
        Scope::Branches => section(
            fl!("sidebar-branches"),
            limited(ranked(data.branch_candidates(), text)),
        )
        .into_iter()
        .collect(),
        Scope::Tags => section(
            fl!("sidebar-tags"),
            limited(ranked(data.tag_candidates(), text)),
        )
        .into_iter()
        .collect(),
        Scope::Commits => section(
            fl!("palette-commits"),
            limited(data.commit_candidates(text)),
        )
        .into_iter()
        .collect(),
        Scope::Authors => section(
            fl!("palette-authors"),
            limited(ranked(data.author_candidates(), text)),
        )
        .into_iter()
        .collect(),
        Scope::Files => section(
            fl!("palette-files"),
            limited(ranked(data.file_candidates(), text)),
        )
        .into_iter()
        .collect(),
    }
}

/// Opens the palette. `recent` and `found` are repository paths; `found` comes from the
/// source folders and may overlap with `recent`. In a repository's tab (`context`) the
/// actions come first and the repository's refs, commits and files can be searched.
pub(super) fn open(
    workspace: WeakEntity<Workspace>,
    (recent, found): (&[String], &[String]),
    custom: Vec<CustomCommand>,
    context: Option<RepoContext>,
    distro: Option<String>,
    window: &mut Window,
    cx: &mut App,
) {
    let mut repos: Vec<String> = recent.to_vec();
    for path in found {
        if !repos.contains(path) {
            repos.push(path.clone());
        }
    }
    let commands = vec![
        (
            PaletteCommand::OpenRepository,
            fl!("open-dialog-title").into(),
            Ph::FolderOpen,
        ),
        (
            PaletteCommand::CloneRepository,
            fl!("clone-title").into(),
            Ph::DownloadSimple,
        ),
        (
            PaletteCommand::InitRepository,
            fl!("init-title").into(),
            Ph::Plus,
        ),
        (
            PaletteCommand::Fetch,
            fl!("toolbar-fetch").into(),
            Ph::ArrowClockwise,
        ),
        (
            PaletteCommand::Pull,
            fl!("toolbar-pull").into(),
            Ph::ArrowLineDown,
        ),
        (
            PaletteCommand::Push,
            fl!("toolbar-push").into(),
            Ph::ArrowLineUp,
        ),
        (
            PaletteCommand::ApplyPatch,
            fl!("patch-apply-title").into(),
            Ph::GitDiff,
        ),
        (
            PaletteCommand::LfsFetch,
            fl!("lfs-fetch").into(),
            Ph::ArrowClockwise,
        ),
        (
            PaletteCommand::LfsPull,
            fl!("lfs-pull").into(),
            Ph::ArrowLineDown,
        ),
        (
            PaletteCommand::LfsPush,
            fl!("lfs-push").into(),
            Ph::ArrowLineUp,
        ),
        (
            PaletteCommand::LfsPrune,
            fl!("lfs-prune").into(),
            Ph::Archive,
        ),
        (
            PaletteCommand::LfsInstall,
            fl!("lfs-install").into(),
            Ph::Package,
        ),
        (
            PaletteCommand::LocalChanges,
            fl!("sidebar-local-changes").into(),
            Ph::GitDiff,
        ),
        (
            PaletteCommand::History,
            fl!("sidebar-all-commits").into(),
            Ph::GitCommit,
        ),
        (
            PaletteCommand::Worktrees,
            fl!("worktrees-title").into(),
            Ph::Folders,
        ),
        (
            PaletteCommand::CheckpointChanges,
            fl!("checkpoint-show").into(),
            Ph::Flag,
        ),
        (
            PaletteCommand::SetCheckpoint,
            fl!("menu-checkpoint-set").into(),
            Ph::Flag,
        ),
        (
            PaletteCommand::Preferences,
            fl!("preferences-title").into(),
            Ph::Gear,
        ),
        (
            PaletteCommand::CheckForUpdates,
            fl!("update-check").into(),
            Ph::DownloadSimple,
        ),
    ];

    // What the menu bar has beyond these, so everything it does can be found here.
    let menu = super::app_menu::commands(super::view_options(cx))
        .into_iter()
        .filter(|item| {
            !item
                .action
                .as_any()
                .is::<super::workspace::CommandPalette>()
                && !commands
                    .iter()
                    .any(|(command, _, _)| command_action(*command).partial_eq(&*item.action))
        })
        .collect();

    let handle = context.as_ref().map(|context| context.handle.clone());
    let data = Rc::new(Data {
        repos,
        commands,
        menu,
        custom,
        context,
        distro,
        commits: RefCell::new(None),
    });
    let input = cx.new(|cx| InputState::new(window, cx).placeholder(fl!("palette-placeholder")));
    let view =
        cx.new(|cx| PaletteView::new(input.clone(), Rc::clone(&data), workspace, window, cx));

    // The newest commits for `#` and `@`, read in the background; the palette is usable
    // meanwhile and says so when a prefix needs them.
    if let Some(handle) = handle {
        let task = handle.call(cx, |backend, repo| {
            backend.log(
                repo,
                LogQuery {
                    limit: COMMIT_LIMIT,
                    ..LogQuery::default()
                },
            )
        });
        let data = Rc::clone(&data);
        let view = view.clone();
        window
            .spawn(cx, async move |cx| {
                let commits = task.await.map(|page| page.commits).unwrap_or_default();
                *data.commits.borrow_mut() = Some(commits);
                let _ = cx.update(|_, cx| view.update(cx, |_, cx| cx.notify()));
            })
            .detach();
    }

    let focus_on_mount = Rc::new(Cell::new(true));
    // A little above the middle, where the eye already is.
    let top = window.viewport_size().height * 0.18;
    let window_rem = window.rem_size();
    window.open_dialog(cx, move |dialog, _, _| {
        let view = view.clone();
        let input = input.clone();
        let focus_on_mount = Rc::clone(&focus_on_mount);
        // The frame draws the palette's own surface, so the dialog's is made invisible.
        dialog
            .close_button(false)
            .p_0()
            .w(window_rem * 40.)
            .margin_top(top)
            .bg(gpui_kit::transparent_black())
            .border_0()
            .shadow(Vec::new())
            .content(move |content, window, cx| {
                if focus_on_mount.replace(false) {
                    let input = input.clone();
                    window.defer(cx, move |window, cx| {
                        input.read(cx).focus_handle(cx).focus(window, cx);
                    });
                }
                content.child(view.clone())
            })
    });
}

/// The palette's view: the query field, the rows it finds and the selected one. The
/// selection, its keys and the prefixes are the app's; the look is the kit's
/// `PaletteFrame`.
struct PaletteView {
    input: Entity<InputState>,
    data: Rc<Data>,
    workspace: WeakEntity<Workspace>,
    /// What each row (over all sections) does, as of the last draw.
    entries: Vec<Entry>,
    selected: usize,
    /// The results' scroll position.
    scroll: ScrollHandle,
    /// Whether the next draw has to bring the selected row into view.
    reveal: bool,
    _subscription: Subscription,
}

impl PaletteView {
    fn new(
        input: Entity<InputState>,
        data: Rc<Data>,
        workspace: WeakEntity<Workspace>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let _subscription = cx.subscribe_in(
            &input,
            window,
            |this, _, event: &InputEvent, window, cx| match event {
                InputEvent::Change => {
                    this.selected = 0;
                    this.scroll.set_offset(Point::default());
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => this.confirm(this.selected, window, cx),
                _ => {}
            },
        );
        Self {
            input,
            data,
            workspace,
            entries: Vec::new(),
            selected: 0,
            scroll: ScrollHandle::new(),
            reveal: false,
            _subscription,
        }
    }

    /// Moves the selection by `delta` rows, around the ends.
    fn step(&mut self, delta: isize, cx: &mut Context<Self>) {
        let count = self.entries.len();
        if count == 0 {
            return;
        }
        self.selected = (self.selected as isize + delta).rem_euclid(count as isize) as usize;
        self.reveal = true;
        cx.notify();
    }

    /// Runs the row's entry and closes the palette.
    fn confirm(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(entry) = self.entries.get(index).cloned() else {
            return;
        };
        window.close_dialog(cx);
        let _ = self.workspace.update(cx, |workspace, cx| {
            workspace.palette(entry, window, cx);
        });
    }
}

impl Render for PaletteView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let query = self.input.read(cx).value().to_string();
        let parsed = palette_query::parse(&query);
        let text = parsed.text.to_owned();
        let waiting = self.data.commits.borrow().is_none()
            && self.data.context.is_some()
            && matches!(parsed.scope, Scope::Commits | Scope::Authors);
        let at_rest = query.trim().is_empty();
        let shown = sections(&self.data, &query);

        let total: usize = shown.iter().map(|section| section.rows.len()).sum();
        self.selected = self.selected.min(total.saturating_sub(1));
        let reveal = std::mem::take(&mut self.reveal);

        let mut entries = Vec::with_capacity(total);
        let mut frame = PaletteFrame::new(
            Input::new(&self.input)
                .id("palette-input")
                .appearance(false)
                .cleanable(false),
        )
        .scroll(&self.scroll)
        .empty(if waiting {
            fl!("palette-loading")
        } else {
            fl!("palette-empty")
        });
        if reveal {
            frame = frame.reveal(self.selected);
        }
        let mut flat = 0;
        for Section { label, rows } in shown {
            let mut section = PaletteSection::new(label);
            for candidate in rows {
                let index = flat;
                flat += 1;
                let Candidate {
                    entry,
                    icon,
                    label,
                    detail,
                    action,
                    long_label,
                    ..
                } = candidate;
                let open = matches!(entry, Entry::Open(_));
                let mut row = PaletteRow::new(("palette-row", index), label.clone())
                    .highlights(subsequence_ranges(&label, &text))
                    .long_title(long_label)
                    .selected(index == self.selected)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.selected = index;
                        this.confirm(index, window, cx);
                    }));
                row = if open { row.logo(icon) } else { row.icon(icon) };
                if let Some(detail) = detail {
                    row = row.detail(detail);
                }
                if let Some(shortcut) = action
                    .as_ref()
                    .and_then(|action| shortcut_text(action.as_ref(), window))
                {
                    row = row.shortcut(shortcut);
                }
                section = section.row(row);
                entries.push(entry);
            }
            frame = frame.section(section);
        }
        self.entries = entries;
        if at_rest {
            frame = frame.hint_line(fl!("palette-hint-prefixes"));
        }
        let frame = frame
            .hint(fl!("palette-hint-move"))
            .hint(fl!("palette-hint-run"))
            .hint(fl!("palette-hint-close"));

        div()
            .key_context("Palette")
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                let modifiers = event.keystroke.modifiers;
                if modifiers.control || modifiers.alt || modifiers.platform {
                    return;
                }
                match event.keystroke.key.as_str() {
                    "up" => this.step(-1, cx),
                    "down" => this.step(1, cx),
                    _ => return,
                }
                cx.stop_propagation();
            }))
            .child(frame)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn navigation_commands_are_the_ones_that_show_a_page() {
        assert!(is_navigation(PaletteCommand::History));
        assert!(is_navigation(PaletteCommand::LocalChanges));
        assert!(!is_navigation(PaletteCommand::Fetch));
    }

    #[test]
    fn a_menu_action_equals_only_itself() {
        let action = |action: Box<dyn Action>| MenuAction(Rc::from(action));
        let stash = action(Box::new(crate::ui::app_menu::Stash));
        assert_eq!(stash, action(Box::new(crate::ui::app_menu::Stash)));
        assert_ne!(stash, action(Box::new(crate::ui::app_menu::Fetch)));
    }

    fn data(distro: Option<&str>) -> Data {
        Data {
            repos: vec!["/work/scratch".into()],
            commands: Vec::new(),
            menu: crate::ui::app_menu::commands(Default::default()),
            custom: Vec::new(),
            context: None,
            distro: distro.map(str::to_owned),
            commits: RefCell::new(None),
        }
    }

    #[test]
    fn a_pasted_linux_path_opens_in_the_active_tabs_distribution() {
        let entry =
            |data: &Data, query: &str| data.path_candidate(query).map(|candidate| candidate.entry);
        assert_eq!(
            entry(&data(Some("Ubuntu")), "/home/me/repo"),
            Some(Entry::Open(
                "\\\\wsl.localhost\\Ubuntu\\home\\me\\repo".into()
            ))
        );
        assert_eq!(
            entry(&data(None), "C:\\src"),
            Some(Entry::Open("C:\\src".into()))
        );
        assert_eq!(entry(&data(None), "scratch"), None);
    }

    #[test]
    fn commands_that_need_a_repository_wait_for_one() {
        let candidates = data(None).command_candidates(false, false);
        let has = |action: &dyn Action| {
            candidates
                .iter()
                .any(|c| c.action.as_ref().is_some_and(|a| a.partial_eq(action)))
        };
        assert!(has(&crate::ui::app_menu::ZoomIn));
        assert!(!has(&crate::ui::app_menu::Stash));
    }
}
