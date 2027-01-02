//! The Local Changes screen: unstaged and staged files on the left; the diff of the
//! selected file, with hunk and line staging, and the commit box on the right.
//! See `docs/DESIGN.md` ("Local Changes"). What goes into a partial patch is decided by
//! `crate::patch`.

mod actions;
mod ai;
mod commit_box;
mod conflicts;
mod diff;
mod lists;
mod menus;
#[cfg(test)]
mod tests;

use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

use gpui_kit::component::{
    ActiveTheme as _,
    diff::{DiffEvent, DiffLineRange, DiffState},
    input::{InputEvent, InputState, TextareaState},
    v_flex,
};
use gpui_kit::{
    App, AppContext as _, Context, Entity, FocusHandle, Focusable as _, InteractiveElement as _,
    IntoElement, ParentElement as _, Pixels, Point, Render, SharedString, Styled as _,
    Subscription, Task, UniformListScrollHandle, Window, div,
};
use tenon_kit::layout::{Split, SplitSize};
use tenon_model::{CommitId, Operation, PatchTarget, RefsSnapshot, RepoStatus};

use super::dialogs;
use super::diff_settings;
use super::diff_view;
use super::merge_view;
use super::preview::PreviewView;
use super::repo::RepoHandle;
use crate::changes::{self, ChangeRow, Section};
use crate::i18n::fl;
use crate::latest_load::LatestLoad;
use crate::patch::Patch;
use crate::ref_tree::TreeRow;

gpui_kit::actions!(
    local_changes,
    [
        /// Stage the lines selected in the diff (unstage them in a staged file's diff).
        StageLines,
        /// Stage the hunk under the diff's line cursor (unstage it in a staged file's diff).
        StageHunk,
        /// Discard the files selected in the Unstaged list.
        DiscardFiles,
        /// Discard the lines selected in the diff.
        DiscardLines,
        /// Discard the hunk under the diff's line cursor.
        DiscardHunk,
        /// Write the commit message with AI, or stop writing it.
        GenerateMessage,
    ]
);

/// The key context of the Local Changes screen.
pub(super) const KEY_CONTEXT: &str = "LocalChanges";

/// The key context of the Unstaged list, inside [`KEY_CONTEXT`].
pub(super) const UNSTAGED_KEY_CONTEXT: &str = "UnstagedFiles";

/// The diff's staging keys, the file lists' Space and Enter for lines; with Shift for the
/// whole hunk. They are heard while the diff has the focus. Delete discards what is selected
/// where the focus is: files in the Unstaged list, lines in the diff.
pub(super) fn key_bindings() -> Vec<gpui_kit::KeyBinding> {
    use gpui_kit::KeyBinding;
    let context = Some(diff_view::KEY_CONTEXT);
    // The last binding of an action is the one tooltips show.
    vec![
        KeyBinding::new("enter", StageLines, context),
        KeyBinding::new("space", StageLines, context),
        KeyBinding::new("shift-enter", StageHunk, context),
        KeyBinding::new("shift-space", StageHunk, context),
        KeyBinding::new("delete", DiscardLines, context),
        KeyBinding::new("shift-delete", DiscardHunk, context),
        KeyBinding::new("delete", DiscardFiles, Some(UNSTAGED_KEY_CONTEXT)),
        // Not Ctrl+Alt: that is AltGr on many keyboard layouts (Turkish Q among them).
        KeyBinding::new(
            crate::ui::primary!("shift-m"),
            GenerateMessage,
            Some(KEY_CONTEXT),
        ),
    ]
}

/// What a partial patch does to the repository.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PatchAction {
    Stage,
    Unstage,
    Discard,
}

impl PatchAction {
    /// The direction the patch is applied in and where.
    fn apply(self) -> (PatchTarget, bool) {
        match self {
            Self::Stage => (PatchTarget::Index, false),
            Self::Unstage => (PatchTarget::Index, true),
            Self::Discard => (PatchTarget::Worktree, true),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum OpaqueReason {
    Binary,
    TooLarge,
    Missing,
}

// A line of a file list: a folder (tree view only) or a file, by its index in `rows`.
use crate::changes::TreeLine as Line;

/// One file list (unstaged or staged).
struct FileList {
    /// The files, in the order shown.
    rows: Vec<ChangeRow>,
    /// What the list draws: `rows` with their folders in between in the tree view.
    lines: Vec<Line>,
    /// Whether `lines` is laid out as a tree.
    tree: bool,
    selected: BTreeSet<String>,
    /// Folders selected by clicking them; drawn selected while all their files still are.
    folders: BTreeSet<String>,
    /// Folders of the tree view closed with their caret, by path.
    collapsed: BTreeSet<String>,
    /// Index of the row the last plain or Ctrl click landed on; Shift extends from here.
    anchor: Option<usize>,
    scroll: UniformListScrollHandle,
    focus: FocusHandle,
}

impl FileList {
    fn new(cx: &mut App) -> Self {
        Self {
            rows: Vec::new(),
            lines: Vec::new(),
            tree: false,
            selected: BTreeSet::new(),
            folders: BTreeSet::new(),
            collapsed: BTreeSet::new(),
            anchor: None,
            scroll: UniformListScrollHandle::new(),
            focus: cx.focus_handle(),
        }
    }

    fn index_of(&self, path: &str) -> Option<usize> {
        self.rows.iter().position(|row| row.path == path)
    }

    /// Orders `rows` for the flat or the tree view and lays out `lines`.
    fn arrange(&mut self, tree: bool) {
        self.tree = tree;
        if !tree {
            // The status lists paths in this order.
            self.rows.sort_by(|a, b| a.path.cmp(&b.path));
            self.lines = (0..self.rows.len())
                .map(|ix| Line::File { ix, depth: 0 })
                .collect();
            return;
        }
        let rows = std::mem::take(&mut self.rows);
        let refs: Vec<&ChangeRow> = rows.iter().collect();
        let mut lines = Vec::new();
        for tree_row in crate::ref_tree::rows(&refs, |row| row.path.as_str(), "", 0, true, |_| true)
        {
            match tree_row {
                TreeRow::Folder {
                    key, name, depth, ..
                } => lines.push(Line::Folder {
                    name: name.to_owned(),
                    // Keys are `<prefix>:<path>`, with an empty prefix here.
                    path: key.strip_prefix(':').unwrap_or(&key).to_owned(),
                    depth,
                }),
                TreeRow::Item { item, depth, .. } => {
                    lines.push(Line::File {
                        ix: self.rows.len(),
                        depth,
                    });
                    self.rows.push((*item).clone());
                }
            }
        }
        self.lines =
            crate::changes::hide_collapsed(crate::changes::compact_folders(lines), &self.collapsed);
    }

    /// Opens or closes `folder` in the tree view.
    fn toggle_folder(&mut self, folder: &str) {
        if !self.collapsed.remove(folder) {
            self.collapsed.insert(folder.to_owned());
        }
        self.arrange(true);
    }

    /// The files inside `folder`, at any depth, in the order shown.
    fn folder_files(&self, folder: &str) -> Vec<String> {
        let prefix = format!("{folder}/");
        self.rows
            .iter()
            .filter(|row| row.path.starts_with(&prefix))
            .map(|row| row.path.clone())
            .collect()
    }

    /// Indices in `rows` of the first and last file inside `folder`.
    fn folder_span(&self, folder: &str) -> Option<(usize, usize)> {
        let prefix = format!("{folder}/");
        let first = self
            .rows
            .iter()
            .position(|row| row.path.starts_with(&prefix))?;
        let last = self
            .rows
            .iter()
            .rposition(|row| row.path.starts_with(&prefix))?;
        Some((first, last))
    }

    /// The line showing file `ix`, or the closed folder it is in.
    fn line_of(&self, ix: usize) -> usize {
        if let Some(line) = self
            .lines
            .iter()
            .position(|line| matches!(line, Line::File { ix: i, .. } if *i == ix))
        {
            return line;
        }
        let path = self.rows.get(ix).map(|row| row.path.as_str()).unwrap_or("");
        self.lines
            .iter()
            .rposition(|line| {
                matches!(line, Line::Folder { path: folder, .. }
                    if path.starts_with(&format!("{folder}/")))
            })
            .unwrap_or(ix)
    }
}

/// A diff that is loaded and shown.
struct LoadedDiff {
    section: Section,
    path: String,
    /// The patch text, to skip updating the view when a refresh brings nothing new.
    text: Arc<str>,
    patch: Option<Rc<Patch>>,
    /// The path the diff component knows the file by.
    file_path: SharedString,
    additions: usize,
    deletions: usize,
    /// The file's preview (an SVG's pictures, rendered Markdown…), if it has one.
    preview: Option<PreviewView>,
}

/// A conflicted file shown in the conflict editor.
struct LoadedConflict {
    path: String,
    /// The worktree text, to skip updating the view when a refresh brings nothing new.
    text: String,
    /// The three-way editor; `None` when the text has no conflict markers left.
    view: Option<Entity<merge_view::MergeView>>,
    _observe: Option<gpui_kit::Subscription>,
}

enum DiffPane {
    /// Nothing selected.
    None,
    Text(LoadedDiff),
    /// A conflicted text file, resolved region by region.
    Conflict(LoadedConflict),
    /// A conflicted file that cannot be edited here (binary, too large, or missing in the
    /// worktree); only whole-file choices are offered.
    ConflictOpaque {
        path: String,
        reason: OpaqueReason,
    },
    Binary,
    /// A binary file's preview (an image, before and after).
    Preview(PreviewView),
    TooLarge,
    Unchanged,
    Failed(String),
}

/// Where the hunk buttons go, measured while painting: the diff's right edge and each
/// hunk's marker lane (window coordinates).
#[derive(Default)]
struct HunkOverlay {
    right: Cell<Pixels>,
    lanes: RefCell<HashMap<usize, Pixels>>,
}

/// Emitted after "Commit and push" committed: the repository view pushes.
pub(super) struct PushCommitted;

impl gpui_kit::EventEmitter<PushCommitted> for LocalChangesView {}

pub(super) struct LocalChangesView {
    repo: RepoHandle,
    unstaged: FileList,
    staged: FileList,
    /// The file whose diff is shown, and its row index when it was last seen.
    cursor: Option<(Section, String, usize)>,
    head_commit: Option<CommitId>,

    diff: DiffPane,
    diff_state: Entity<DiffState>,
    /// The keyboard's line cursor in the diff.
    diff_keys: diff_view::DiffKeys,
    /// The diff being read, if any.
    diff_load: LatestLoad<diff::DiffRequest>,
    /// Reads it; replacing the task drops a read that has not started.
    diff_task: Task<()>,
    selected_lines: Option<DiffLineRange>,

    subject: Entity<InputState>,
    description: Entity<TextareaState>,
    amend: bool,
    /// The commit box is open though there may be no message yet: since when, and where the
    /// pointer was then.
    message_open: Option<(Instant, Point<Pixels>)>,
    /// The commit box's height, measured while painting; notifications stay above it.
    commit_box_height: Pixels,
    /// The message put into the inputs by "Amend", to take it out again.
    amend_prefill: Option<(String, String)>,
    committing: bool,
    /// Messages of the latest commits on HEAD, newest first, to reuse one.
    recent_messages: Vec<String>,
    /// Writing the message with AI.
    ai: ai::AiBox,
    /// The URLs of the repository's remotes, for the "off for remotes" rules.
    remote_urls: Vec<String>,

    /// The share of the file column the Unstaged list takes; the Staged list has the rest.
    lists_split: f32,
    /// The hunk under the pointer in the diff, which shows its buttons.
    hovered_hunk: Option<usize>,
    hunk_overlay: Rc<HunkOverlay>,
    /// The row the previous click landed on (a file path, or a folder path with a trailing
    /// `/`). A double click only stages when both clicks hit the same row, so clicking on
    /// quickly after a double click does not stage the file that moved under the mouse.
    last_click: Option<(Section, String)>,
    /// The conflict editor of every conflicted file opened so far, with the worktree text it
    /// was made from, so the picks survive moving to another file and back.
    merge_views: HashMap<String, (String, Entity<merge_view::MergeView>)>,
    /// "Stage resolved" is reading the conflicted files.
    staging_resolved: bool,
    _subscriptions: Vec<Subscription>,
}

impl LocalChangesView {
    /// The panes F6 moves between, in order: Unstaged, Staged, the diff (when a text diff
    /// shows), the commit subject.
    pub(super) fn pane_focuses(&self, cx: &App) -> Vec<FocusHandle> {
        let diff = matches!(self.diff, DiffPane::Text(_)).then(|| self.diff_state.focus_handle(cx));
        // An empty Staged pane folds to its header, with nothing there to focus.
        let staged = (!self.staged.rows.is_empty()).then(|| self.staged.focus.clone());
        [self.unstaged.focus.clone()]
            .into_iter()
            .chain(staged)
            .chain(diff)
            .chain([self.subject.focus_handle(cx)])
            .collect()
    }
}

impl LocalChangesView {
    pub(super) fn new(repo: RepoHandle, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let diff_state = diff_view::new_state(cx);
        let subject =
            cx.new(|cx| InputState::new(window, cx).placeholder(fl!("commit-subject-placeholder")));
        let description = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(3, 8)
                .placeholder(fl!("commit-description-placeholder"))
        });
        let subscriptions = vec![
            cx.observe_global::<diff_settings::DiffSettings>(|this, cx| {
                diff_view::sync_mode(&this.diff_state, cx);
                this.rearrange(cx);
                this.load_diff(cx);
            }),
            cx.subscribe(&diff_state, |this, _, event: &DiffEvent, cx| match event {
                DiffEvent::SelectionChanged(range) => {
                    this.selected_lines = range.clone();
                    // The keyboard's cursor shows its hunk's buttons, as the pointer does.
                    if let Some(hunk) = this.diff_keys.key_hunk(range) {
                        this.hovered_hunk = Some(hunk);
                    }
                    cx.notify();
                }
                DiffEvent::ConflictResolved(..) => cx.notify(),
                _ => {}
            }),
            cx.subscribe_in(
                &subject,
                window,
                |this, _, event: &InputEvent, window, cx| match event {
                    InputEvent::Change => cx.notify(),
                    InputEvent::PressEnter { secondary, .. } => {
                        if *secondary {
                            this.commit(false, window, cx);
                        } else {
                            this.open_message(window, cx);
                            this.description.focus_handle(cx).focus(window, cx);
                        }
                    }
                    _ => {}
                },
            ),
            cx.subscribe_in(
                &description,
                window,
                |this, _, event: &InputEvent, window, cx| match event {
                    InputEvent::Change => cx.notify(),
                    InputEvent::PressEnter {
                        secondary: true, ..
                    } => this.commit(false, window, cx),
                    _ => {}
                },
            ),
        ];
        Self {
            repo,
            unstaged: FileList::new(cx),
            staged: FileList::new(cx),
            cursor: None,
            head_commit: None,
            recent_messages: Vec::new(),
            ai: ai::AiBox::default(),
            remote_urls: Vec::new(),
            diff: DiffPane::None,
            diff_state,
            diff_keys: diff_view::DiffKeys::default(),
            diff_load: LatestLoad::default(),
            diff_task: Task::ready(()),
            selected_lines: None,
            subject,
            description,
            amend: false,
            message_open: None,
            commit_box_height: Pixels::ZERO,
            amend_prefill: None,
            committing: false,
            lists_split: 0.5,
            hovered_hunk: None,
            hunk_overlay: Rc::default(),
            last_click: None,
            merge_views: HashMap::new(),
            staging_resolved: false,
            _subscriptions: subscriptions,
        }
    }

    /// Called whenever the working tree status changes.
    pub(super) fn set_status(&mut self, status: &RepoStatus, cx: &mut Context<Self>) {
        // The first look at the repository, and changes arriving in one that was clean, open
        // the first file. A cursor that went away otherwise (its list ran empty) stays away.
        let was_clean = self.unstaged.rows.is_empty() && self.staged.rows.is_empty();
        self.unstaged.rows = changes::section_rows(status, Section::Unstaged);
        self.staged.rows = changes::section_rows(status, Section::Staged);
        let conflicted: BTreeSet<String> = self.conflicted_paths().map(str::to_owned).collect();
        self.merge_views.retain(|path, _| conflicted.contains(path));
        let tree = diff_settings::get(cx).changes_tree;
        for list in [&mut self.unstaged, &mut self.staged] {
            list.arrange(tree);
            let present: BTreeSet<String> = list.rows.iter().map(|row| row.path.clone()).collect();
            list.selected.retain(|path| present.contains(path));
            list.anchor = list.anchor.filter(|&ix| ix < list.rows.len());
        }

        // Keep the cursor on its file; if the file left its list (it was staged, committed
        // or reverted), move to the file that took its place.
        match self.cursor.clone() {
            Some((section, path, last_ix)) => {
                let list = self.list(section);
                if list.index_of(&path).is_none() {
                    let next = (!list.rows.is_empty())
                        .then(|| last_ix.min(list.rows.len() - 1))
                        .map(|ix| list.rows[ix].path.clone());
                    match next {
                        Some(next) => self.select_only(section, &next),
                        None => {
                            self.cursor = None;
                            self.selected_lines = None;
                        }
                    }
                } else if let Some(ix) = list.index_of(&path) {
                    self.cursor = Some((section, path, ix));
                }
            }
            None if was_clean => {
                if let Some(row) = self.unstaged.rows.first() {
                    let path = row.path.clone();
                    self.select_only(Section::Unstaged, &path);
                } else if let Some(row) = self.staged.rows.first() {
                    let path = row.path.clone();
                    self.select_only(Section::Staged, &path);
                }
            }
            None => {}
        }
        self.load_diff(cx);
        cx.notify();
    }

    /// Switches between the flat list and the tree when the setting changed.
    fn rearrange(&mut self, cx: &mut Context<Self>) {
        let tree = diff_settings::get(cx).changes_tree;
        if self.unstaged.tree == tree && self.staged.tree == tree {
            return;
        }
        self.unstaged.arrange(tree);
        self.staged.arrange(tree);
        self.unstaged.anchor = None;
        self.staged.anchor = None;
        if let Some((section, path, _)) = self.cursor.clone()
            && let Some(ix) = self.list(section).index_of(&path)
        {
            self.cursor = Some((section, path, ix));
        }
        cx.notify();
    }

    /// Files changed without changing the status: the open diff may be stale.
    pub(super) fn files_changed(&mut self, cx: &mut Context<Self>) {
        self.load_diff(cx);
    }

    /// Called whenever branches, tags, stashes or HEAD change.
    pub(super) fn set_refs(&mut self, refs: &RefsSnapshot, cx: &mut Context<Self>) {
        if self.head_commit != refs.head_commit {
            self.head_commit = refs.head_commit.clone();
            self.load_recent_messages(cx);
        }
        self.remote_urls = refs
            .remotes
            .iter()
            .flat_map(|remote| [remote.fetch_url.clone(), remote.push_url.clone()])
            .flatten()
            .collect();
        cx.notify();
    }

    fn list(&self, section: Section) -> &FileList {
        match section {
            Section::Unstaged => &self.unstaged,
            Section::Staged => &self.staged,
        }
    }

    fn list_mut(&mut self, section: Section) -> &mut FileList {
        match section {
            Section::Unstaged => &mut self.unstaged,
            Section::Staged => &mut self.staged,
        }
    }
}

/// Stashes `paths` (every change when it is empty) at once, under git's own "WIP on"
/// message.
pub(super) fn stash_files(repo: RepoHandle, paths: Vec<String>, window: &mut Window, cx: &mut App) {
    let operation = Operation::StashSave {
        message: None,
        include_untracked: true,
        staged_only: false,
        paths,
    };
    repo.run(operation, window, cx).detach();
}

/// Asks for a message and stashes `paths` (every change when it is empty).
pub(super) fn stash_files_with_message(
    repo: RepoHandle,
    paths: Vec<String>,
    window: &mut Window,
    cx: &mut App,
) {
    dialogs::prompt(
        window,
        cx,
        fl!("stash-title"),
        None,
        String::new(),
        fl!("stash-ok"),
        move |message, window, cx| {
            let operation = Operation::StashSave {
                message: Some(message),
                include_untracked: true,
                staged_only: false,
                paths: paths.clone(),
            };
            repo.run(operation, window, cx).detach();
        },
    );
}

impl Render for LocalChangesView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        // The lists have the whole column. A click there closes an empty commit box, which
        // moves nothing under the pointer (the diff would move when it is scrolled down).
        let left = div()
            .size_full()
            .min_w_0()
            .capture_any_mouse_down(cx.listener(|this, _, _, cx| this.close_message(cx)))
            .child(self.render_file_column(cx));
        let header = self.render_diff_header(cx);
        let body = self.render_diff_body(window, cx);
        let right = v_flex()
            .size_full()
            .min_w_0()
            .child(header)
            .child(body)
            .child(self.render_commit_box(cx));
        // The file column's width is kept for every repository tab (`pane_sizes`); the view
        // draws again as it is dragged.
        let files_width = super::pane_sizes::size(super::pane_sizes::Pane::ChangesFiles, 352., cx);
        let remember = super::pane_sizes::remember_split(super::pane_sizes::Pane::ChangesFiles);
        let view = cx.entity().downgrade();
        div()
            .size_full()
            .key_context(KEY_CONTEXT)
            .on_action(
                cx.listener(|this, _: &GenerateMessage, window, cx| this.toggle_ai(window, cx)),
            )
            .bg(theme.background)
            .child(
                Split::horizontal("local-changes-columns", left, right)
                    .size(SplitSize::Pixels(files_width.as_f32()))
                    // 256 to 640 pixels at 100%.
                    .min_first(16.)
                    .max_first(40.)
                    .on_resize(move |size, window, cx| {
                        remember(size, window, cx);
                        let _ = view.update(cx, |_, cx| cx.notify());
                    }),
            )
    }
}
