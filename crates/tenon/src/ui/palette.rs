//! the command palette (Ctrl+K): open a repository from the recent list or the source folders, or
//! run a command, by typing a few letters. Without a prefix it has two sections, Actions and
//! Go to; a prefix (`>`, `b:`, `t:`, `#`, `@`, `/`, see `palette_query`) narrows it to one
//! kind of thing.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use crate::ui::icons::Ph;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _, WindowExt as _,
    command::{Command, CommandGroup, CommandItem, CommandState},
    h_flex,
    kbd::Kbd,
    v_flex,
};
use gpui_kit::{
    Action, AnyElement, App, AppContext as _, Focusable as _, IntoElement, ParentElement as _,
    SharedString, Styled as _, WeakEntity, Window, div,
};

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
    /// Somewhere in the active repository.
    Go(Nav),
}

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

/// The shortcut shown beside a command: the action its key binding runs.
fn command_action(command: PaletteCommand) -> Option<Box<dyn Action>> {
    use super::app_menu as menu;
    use super::workspace as ws;
    Some(match command {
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
        _ => return None,
    })
}

/// A palette row: an icon, the label, an optional muted detail (a repository's folder)
/// and, at the end, the command's shortcut.
fn row(
    icon: Ph,
    label: SharedString,
    detail: Option<SharedString>,
    action: Option<Rc<dyn Action>>,
    long_label: bool,
) -> impl Fn(&mut Window, &mut App) -> AnyElement + 'static {
    move |window, cx| {
        let theme = cx.theme();
        let shortcut = action
            .as_ref()
            .and_then(|action| Kbd::binding_for_action(action.as_ref(), Some("Workspace"), window));
        h_flex()
            .flex_1()
            .min_w_0()
            .gap_2()
            .child(
                Icon::new(icon)
                    .size_4()
                    .flex_none()
                    .text_color(theme.muted_foreground),
            )
            .child(if long_label {
                div().min_w_0().truncate().child(label.clone())
            } else {
                div().flex_none().child(label.clone())
            })
            .children(detail.clone().map(|detail| {
                let detail = div()
                    .min_w_0()
                    .truncate()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child(detail);
                // Next to a long label (a commit's subject) the detail keeps its size.
                if long_label {
                    detail.flex_none()
                } else {
                    detail
                }
            }))
            .child(div().flex_1())
            .children(shortcut)
            .into_any_element()
    }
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
    custom: Vec<CustomCommand>,
    context: Option<RepoContext>,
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
    fn command_candidates(&self, navigation: bool) -> Vec<Candidate> {
        self.commands
            .iter()
            .filter(|(command, _, _)| is_navigation(*command) == navigation)
            .map(|(command, label, icon)| {
                let mut candidate = Candidate::new(Entry::Command(*command), *icon, label.clone());
                candidate.action = command_action(*command).map(Rc::from);
                candidate
            })
            .collect()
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

/// The sections the query asks for.
fn sections(data: &Data, query: &str) -> Vec<Section> {
    let parsed = palette_query::parse(query);
    let text = parsed.text;
    let in_repo = data.context.is_some();
    let limited = |mut rows: Vec<Candidate>| {
        rows.truncate(SCOPED_ROWS);
        rows
    };
    match parsed.scope {
        Scope::All => {
            let mut actions = data.command_candidates(false);
            actions.extend(data.custom_candidates());
            let mut places = data.command_candidates(true);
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
            let actions = section(fl!("palette-actions"), ranked(actions, text));
            let places = section(fl!("palette-go-to"), places);
            let (first, second) = if in_repo {
                (actions, places)
            } else {
                (places, actions)
            };
            first.into_iter().chain(second).collect()
        }
        Scope::Commands => {
            let mut commands = data.command_candidates(false);
            commands.extend(data.command_candidates(true));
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
    recent: &[String],
    found: &[String],
    custom: Vec<CustomCommand>,
    context: Option<RepoContext>,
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
            Ph::SquaresFour,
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

    let handle = context.as_ref().map(|context| context.handle.clone());
    let data = Rc::new(Data {
        repos,
        commands,
        custom,
        context,
        commits: RefCell::new(None),
    });
    let state = cx.new(|cx| CommandState::new(window, cx));

    // The newest commits for `#` and `@`, read in the background; the palette is usable
    // meanwhile and shows a spinner when a prefix needs them.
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
        let state = state.clone();
        window
            .spawn(cx, async move |cx| {
                let commits = task.await.map(|page| page.commits).unwrap_or_default();
                *data.commits.borrow_mut() = Some(commits);
                let _ = cx.update(|window, cx| {
                    state.update(cx, |state, cx| state.set_loading(false, window, cx));
                    window.refresh();
                });
            })
            .detach();
    }

    let focus_on_mount = Rc::new(Cell::new(true));
    // A little above the middle, where the eye already is.
    let top = window.viewport_size().height * 0.18;
    let window_rem = window.rem_size();
    window.open_dialog(cx, move |dialog, _, _| {
        let state = state.clone();
        let workspace = workspace.clone();
        let focus_on_mount = Rc::clone(&focus_on_mount);
        let data = Rc::clone(&data);
        dialog
            .close_button(false)
            .p_0()
            .w(window_rem * 40.)
            .margin_top(top)
            .content(move |content, window, cx| {
                if focus_on_mount.replace(false) {
                    let state = state.clone();
                    window.defer(cx, move |window, cx| {
                        state.read(cx).focus_handle(cx).focus(window, cx);
                    });
                }
                let query = state.read(cx).query(cx);
                let waiting = data.commits.borrow().is_none()
                    && data.context.is_some()
                    && matches!(
                        palette_query::parse(&query).scope,
                        Scope::Commits | Scope::Authors
                    );
                if waiting != state.read(cx).is_loading() {
                    let state = state.clone();
                    window.defer(cx, move |window, cx| {
                        state.update(cx, |state, cx| state.set_loading(waiting, window, cx));
                    });
                }
                let mut shown = sections(&data, &query);
                let at_rest = query.trim().is_empty();
                let workspace = workspace.clone();
                let theme = cx.theme().clone();
                let mut palette = Command::new(&state)
                    .large()
                    .bordered(false)
                    .rounded(theme.radius_lg)
                    .filterable(false)
                    .placeholder(fl!("palette-placeholder"))
                    .on_query(|_, window, _| window.refresh())
                    .footer(move |_, _, _| {
                        let keys = h_flex()
                            .h_8()
                            .px_3()
                            .gap_4()
                            .child(fl!("palette-hint-move"))
                            .child(fl!("palette-hint-run"))
                            .child(fl!("palette-hint-close"));
                        let prefixes = at_rest.then(|| {
                            h_flex()
                                .h_8()
                                .px_3()
                                .border_b_1()
                                .border_color(theme.border)
                                .child(fl!("palette-hint-prefixes"))
                        });
                        v_flex()
                            .border_t_1()
                            .border_color(theme.border)
                            .bg(theme.muted.opacity(0.5))
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .children(prefixes)
                            .child(keys)
                    });
                let mut entries: Vec<Vec<Entry>> = Vec::new();
                for Section { label, rows } in shown.drain(..) {
                    let mut group_entries = Vec::new();
                    let mut items = Vec::new();
                    for candidate in rows {
                        let Candidate {
                            entry,
                            icon,
                            label,
                            detail,
                            keywords,
                            action,
                            long_label,
                        } = candidate;
                        group_entries.push(entry);
                        items.push(
                            CommandItem::new()
                                .label(label.clone())
                                .keywords(keywords)
                                .child(row(icon, label, detail, action, long_label)),
                        );
                    }
                    entries.push(group_entries);
                    palette = palette.group(CommandGroup::new().label(label).items(items));
                }
                content.child(palette.on_confirm(move |index, window, cx| {
                    let Some(entry) = entries
                        .get(index.section)
                        .and_then(|group| group.get(index.row))
                        .cloned()
                    else {
                        return;
                    };
                    window.close_dialog(cx);
                    let _ = workspace.update(cx, |workspace, cx| {
                        workspace.palette(entry, window, cx);
                    });
                }))
            })
    });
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
}
