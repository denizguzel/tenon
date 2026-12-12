//! The Local Changes screen: unstaged and staged files on the left; the diff of the
//! selected file, with hunk and line staging, and the commit box on the right.
//! See `docs/DESIGN.md` ("Local Changes"). What goes into a partial patch is decided by
//! `crate::patch`.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, HashMap};
use std::ops::Range;
use std::rc::Rc;

use crate::ui::icons::Ph;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, Sizable as _, StyledExt as _, WindowExt as _,
    button::{Button, ButtonVariants as _},
    checkbox::Checkbox,
    diff::{
        Diff, DiffEvent, DiffFile, DiffGutterMarker, DiffLinePosition, DiffLineRange, DiffSide,
        DiffState,
    },
    h_flex,
    input::{Input, InputEvent, InputState, Textarea, TextareaState},
    menu::{ContextMenuExt as _, DropdownMenu as _, PopupMenu, PopupMenuItem},
    resizable::{ResizableState, h_resizable, resizable_panel},
    scroll::Scrollbar,
    tooltip::Tooltip,
    v_flex,
};
use gpui_kit::{
    Anchor, AnyElement, App, AppContext as _, ClickEvent, Context, ElementId, Entity, FocusHandle,
    Focusable as _, InteractiveElement as _, IntoElement, KeyDownEvent, MouseButton,
    MouseDownEvent, ParentElement as _, Pixels, Render, Role, ScrollStrategy, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, UniformListScrollHandle, Window,
    anchored, canvas, deferred, div, point, prelude::FluentBuilder as _, px, rems, uniform_list,
};
use tenon_model::{
    CommitId, ConflictResolution, DiffContent, DiffTarget, FileContent, LfsCommand, Operation,
    PatchTarget, RefsSnapshot, RepoStatus,
};

use super::dialogs;
use super::diff_settings;
use super::diff_view;
use super::file_view::{self, FileTab};
use super::image_diff::{self, ImagePreview};
use super::merge_view;
use super::repo::RepoHandle;
use super::theme::TenonColors;
use crate::changes::{self, ChangeRow, IgnoreRule, Section};
use crate::i18n::fl;
use crate::patch::{LineId, Patch, Side};
use crate::ref_tree::TreeRow;
use crate::text;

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

/// The tree's indentation: one column per level, each with a thin line down its middle,
/// under the caret of the folder above.
pub(super) fn indent_guides(depth: usize, color: gpui_kit::Hsla) -> impl IntoElement {
    h_flex()
        .flex_none()
        .h_full()
        .children((0..depth).map(move |_| {
            div()
                .flex_none()
                .w_4()
                .h_full()
                .flex()
                .justify_center()
                .child(div().w(gpui_kit::px(1.)).h_full().bg(color))
        }))
}

/// A diff that is loaded and shown.
struct LoadedDiff {
    section: Section,
    path: String,
    /// The patch text, to skip updating the view when a refresh brings nothing new.
    text: String,
    patch: Option<Rc<Patch>>,
    /// The path the diff component knows the file by.
    file_path: SharedString,
    conflicted: bool,
    additions: usize,
    deletions: usize,
    /// An SVG's pictures, shown above its text diff.
    image: Option<ImagePreview>,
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
    /// An image, before and after.
    Image(ImagePreview),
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

pub(super) struct LocalChangesView {
    repo: RepoHandle,
    unstaged: FileList,
    staged: FileList,
    /// The file whose diff is shown, and its row index when it was last seen.
    cursor: Option<(Section, String, usize)>,
    initialized: bool,
    head_commit: Option<CommitId>,

    diff: DiffPane,
    diff_state: Entity<DiffState>,
    /// Bumped for every diff request; older answers are dropped.
    diff_revision: u64,
    selected_lines: Option<DiffLineRange>,

    subject: Entity<InputState>,
    description: Entity<TextareaState>,
    amend: bool,
    /// The message put into the inputs by "Amend", to take it out again.
    amend_prefill: Option<(String, String)>,
    committing: bool,
    /// Messages of the latest commits on HEAD, newest first, to reuse one.
    recent_messages: Vec<String>,

    columns: Entity<ResizableState>,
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
    /// The panes F6 moves between, in order: Unstaged, Staged, the commit subject.
    pub(super) fn pane_focuses(&self, cx: &App) -> Vec<FocusHandle> {
        vec![
            self.unstaged.focus.clone(),
            self.staged.focus.clone(),
            self.subject.focus_handle(cx),
        ]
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
                            this.commit(window, cx);
                        } else {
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
                    } => this.commit(window, cx),
                    _ => {}
                },
            ),
        ];
        Self {
            repo,
            unstaged: FileList::new(cx),
            staged: FileList::new(cx),
            cursor: None,
            initialized: false,
            head_commit: None,
            recent_messages: Vec::new(),
            diff: DiffPane::None,
            diff_state,
            diff_revision: 0,
            selected_lines: None,
            subject,
            description,
            amend: false,
            amend_prefill: None,
            committing: false,
            columns: cx.new(|_| ResizableState::default()),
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
            None if !self.initialized => {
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
        self.initialized = true;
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

    /// Makes `path` the only selected file, clearing the other list's selection.
    fn select_only(&mut self, section: Section, path: &str) {
        let other = match section {
            Section::Unstaged => Section::Staged,
            Section::Staged => Section::Unstaged,
        };
        self.list_mut(other).selected.clear();
        self.list_mut(other).folders.clear();
        let list = self.list_mut(section);
        let ix = list.index_of(path);
        list.selected.clear();
        list.folders.clear();
        list.selected.insert(path.to_owned());
        list.anchor = ix;
        if let Some(ix) = ix {
            list.scroll
                .scroll_to_item(list.line_of(ix), ScrollStrategy::Nearest);
            self.cursor = Some((section, path.to_owned(), ix));
        }
    }

    // ----- Selection and file actions -------------------------------------------------

    fn row_clicked(
        &mut self,
        section: Section,
        path: &str,
        event: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let focus = self.list(section).focus.clone();
        focus.focus(window, cx);
        let modifiers = event.modifiers();
        let Some(ix) = self.list(section).index_of(path) else {
            return;
        };
        let row = (section, path.to_owned());
        let repeated = self.last_click.as_ref() == Some(&row);
        self.last_click = Some(row);
        // Only the second click of a double click on the same row stages: a third click, or
        // a second one on a file that moved under the mouse, is a plain click.
        if event.click_count() == 2 && repeated && !modifiers.control && !modifiers.shift {
            self.select_only(section, path);
            self.toggle_stage(section, vec![path.to_owned()], window, cx);
            return;
        }
        let other = match section {
            Section::Unstaged => Section::Staged,
            Section::Staged => Section::Unstaged,
        };
        self.list_mut(other).selected.clear();
        self.list_mut(other).folders.clear();
        if modifiers.shift
            && let Some(anchor) = self.list(section).anchor
        {
            let list = self.list_mut(section);
            list.folders.clear();
            let (from, to) = (anchor.min(ix), anchor.max(ix));
            list.selected = list.rows[from..=to]
                .iter()
                .map(|row| row.path.clone())
                .collect();
        } else if modifiers.control {
            let list = self.list_mut(section);
            if !list.selected.remove(path) {
                list.selected.insert(path.to_owned());
            }
            list.anchor = Some(ix);
        } else {
            self.select_only(section, path);
        }
        self.cursor = Some((section, path.to_owned(), ix));
        self.load_diff(cx);
        cx.notify();
    }

    fn row_right_clicked(&mut self, section: Section, path: &str, cx: &mut Context<Self>) {
        if !self.list(section).selected.contains(path) {
            self.select_only(section, path);
            self.load_diff(cx);
            cx.notify();
        }
    }

    /// A click on a folder of the tree selects every file inside it (Ctrl adds them to the
    /// selection or takes them out, Shift extends it); a double click stages them.
    fn folder_clicked(
        &mut self,
        section: Section,
        folder: &str,
        event: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let focus = self.list(section).focus.clone();
        focus.focus(window, cx);
        let modifiers = event.modifiers();
        let row = (section, format!("{folder}/"));
        let repeated = self.last_click.as_ref() == Some(&row);
        self.last_click = Some(row);
        let files = self.list(section).folder_files(folder);
        let Some((first, last)) = self.list(section).folder_span(folder) else {
            return;
        };
        if event.click_count() == 2 && repeated && !modifiers.control && !modifiers.shift {
            self.toggle_stage(section, files, window, cx);
            return;
        }
        let other = match section {
            Section::Unstaged => Section::Staged,
            Section::Staged => Section::Unstaged,
        };
        self.list_mut(other).selected.clear();
        self.list_mut(other).folders.clear();
        let list = self.list_mut(section);
        if modifiers.shift
            && let Some(anchor) = list.anchor
        {
            list.folders.clear();
            let (from, to) = (anchor.min(first), anchor.max(last));
            list.selected = list.rows[from..=to]
                .iter()
                .map(|row| row.path.clone())
                .collect();
        } else if modifiers.control {
            if list.folders.remove(folder) {
                for path in &files {
                    list.selected.remove(path);
                }
            } else {
                list.selected.extend(files.iter().cloned());
                list.folders.insert(folder.to_owned());
            }
            list.anchor = Some(first);
        } else {
            list.selected = files.iter().cloned().collect();
            list.folders = BTreeSet::from([folder.to_owned()]);
            list.anchor = Some(first);
        }
        // The diff shows the folder's first file.
        self.cursor = Some((section, files[0].clone(), first));
        self.load_diff(cx);
        cx.notify();
    }

    fn folder_right_clicked(&mut self, section: Section, folder: &str, cx: &mut Context<Self>) {
        let list = self.list(section);
        let files = list.folder_files(folder);
        if list.folders.contains(folder) && files.iter().all(|path| list.selected.contains(path)) {
            return;
        }
        let Some((first, _)) = list.folder_span(folder) else {
            return;
        };
        let other = match section {
            Section::Unstaged => Section::Staged,
            Section::Staged => Section::Unstaged,
        };
        self.list_mut(other).selected.clear();
        self.list_mut(other).folders.clear();
        let list = self.list_mut(section);
        list.selected = files.iter().cloned().collect();
        list.folders = BTreeSet::from([folder.to_owned()]);
        list.anchor = Some(first);
        self.cursor = Some((section, files[0].clone(), first));
        self.load_diff(cx);
        cx.notify();
    }

    /// The files of the section that are selected, in the order shown.
    fn selected_files(&self, section: Section) -> Vec<String> {
        let list = self.list(section);
        list.rows
            .iter()
            .filter(|row| list.selected.contains(&row.path))
            .map(|row| row.path.clone())
            .collect()
    }

    /// The files an action on `path` applies to: the selection if it contains `path`.
    fn targets(&self, section: Section, path: &str) -> Vec<String> {
        let list = self.list(section);
        if list.selected.contains(path) {
            list.rows
                .iter()
                .filter(|row| list.selected.contains(&row.path))
                .map(|row| row.path.clone())
                .collect()
        } else {
            vec![path.to_owned()]
        }
    }

    fn key_down(
        &mut self,
        section: Section,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let keystroke = &event.keystroke;
        let len = self.list(section).rows.len();
        let current = self
            .cursor
            .as_ref()
            .filter(|(cursor_section, _, _)| *cursor_section == section)
            .map(|(_, _, ix)| *ix);
        match keystroke.key.as_str() {
            "down" | "up" if len > 0 => {
                let ix = match (keystroke.key.as_str(), current) {
                    ("down", Some(ix)) => (ix + 1).min(len - 1),
                    ("up", Some(ix)) => ix.saturating_sub(1),
                    _ => 0,
                };
                let path = self.list(section).rows[ix].path.clone();
                if keystroke.modifiers.shift {
                    let anchor = self.list(section).anchor.unwrap_or(ix);
                    let list = self.list_mut(section);
                    list.folders.clear();
                    let (from, to) = (anchor.min(ix), anchor.max(ix));
                    list.selected = list.rows[from..=to]
                        .iter()
                        .map(|row| row.path.clone())
                        .collect();
                    list.scroll
                        .scroll_to_item(list.line_of(ix), ScrollStrategy::Nearest);
                    self.cursor = Some((section, path, ix));
                } else {
                    self.select_only(section, &path);
                }
                self.load_diff(cx);
                cx.notify();
            }
            "enter" | "space" => {
                let paths = self.selected_files(section);
                self.toggle_stage(section, paths, window, cx);
            }
            "a" if keystroke.modifiers.control => {
                let list = self.list_mut(section);
                list.selected = list.rows.iter().map(|row| row.path.clone()).collect();
                cx.notify();
            }
            _ => {}
        }
    }

    /// Stages the files of the unstaged list, or unstages those of the staged one.
    fn toggle_stage(
        &mut self,
        section: Section,
        paths: Vec<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if paths.is_empty() {
            return;
        }
        let operation = match section {
            Section::Unstaged => Operation::Stage { paths },
            Section::Staged => Operation::Unstage { paths },
        };
        self.repo.run(operation, window, cx).detach();
    }

    /// The pane header's buttons: every file in `section`, or the selected ones.
    fn stage_from_header(
        &mut self,
        section: Section,
        all: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let paths = if all {
            self.list(section)
                .rows
                .iter()
                .map(|row| row.path.clone())
                .collect()
        } else {
            self.selected_files(section)
        };
        if !paths.is_empty() {
            self.toggle_stage(section, paths, window, cx);
        }
    }

    fn discard_files(&mut self, paths: Vec<String>, window: &mut Window, cx: &mut Context<Self>) {
        let repo = self.repo.clone();
        dialogs::confirm(
            window,
            cx,
            fl!("changes-discard-title"),
            fl!("changes-discard-description", count = paths.len()),
            fl!("changes-discard-ok"),
            true,
            move |window, cx| {
                repo.run(
                    Operation::Discard {
                        paths: paths.clone(),
                    },
                    window,
                    cx,
                )
                .detach();
            },
        );
    }

    fn full_path(&self, path: &str) -> String {
        let root = self.repo.path.trim_end_matches(['\\', '/']);
        let separator = if root.contains('\\') { '\\' } else { '/' };
        let relative = path.replace('/', &separator.to_string());
        format!("{root}{separator}{relative}")
    }

    /// Opens the file with its default application.
    fn open_file(&self, path: &str, window: &mut Window, cx: &mut App) {
        let full = self.full_path(path);
        super::launch(
            std::process::Command::new("explorer.exe").arg(full),
            window,
            cx,
        );
    }

    fn show_in_explorer(&self, path: &str, window: &mut Window, cx: &mut App) {
        use std::os::windows::process::CommandExt as _;
        let full = self.full_path(path);
        super::launch(
            std::process::Command::new("explorer.exe").raw_arg(format!("/select,\"{full}\"")),
            window,
            cx,
        );
    }

    // ----- The diff -------------------------------------------------------------------

    /// Fetches the diff of the cursor file. The old diff stays on screen until the new one
    /// is there, so refreshes do not flicker.
    fn load_diff(&mut self, cx: &mut Context<Self>) {
        self.diff_revision += 1;
        let revision = self.diff_revision;
        let Some((section, path, _)) = self.cursor.clone() else {
            self.set_diff_pane(DiffPane::None, cx);
            return;
        };
        let conflicted = self
            .list(section)
            .rows
            .iter()
            .any(|row| row.path == path && row.code == "U");
        if conflicted {
            let task = self.repo.call(cx, {
                let path = path.clone();
                move |backend, id| backend.worktree_file(id, path)
            });
            cx.spawn(async move |this, cx| {
                let result = task.await;
                let _ = this.update(cx, |this, cx| {
                    if this.diff_revision == revision {
                        this.conflict_loaded(path, result, cx);
                    }
                });
            })
            .detach();
            return;
        }
        let target = match section {
            Section::Unstaged => DiffTarget::Unstaged { path: path.clone() },
            Section::Staged => DiffTarget::Staged { path: path.clone() },
        };
        let options = diff_settings::options(cx);
        let task = self.repo.call(cx, move |backend, id| {
            image_diff::diff(backend, id, target, options)
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                if this.diff_revision == revision {
                    this.diff_loaded(section, path, conflicted, result, cx);
                }
            });
        })
        .detach();
    }

    fn conflict_loaded(
        &mut self,
        path: String,
        result: tenon_model::Result<FileContent>,
        cx: &mut Context<Self>,
    ) {
        let text = match result {
            Ok(FileContent::Text(text)) => text,
            Ok(FileContent::Binary { .. }) => {
                return self.set_diff_pane(
                    DiffPane::ConflictOpaque {
                        path,
                        reason: OpaqueReason::Binary,
                    },
                    cx,
                );
            }
            Ok(FileContent::TooLarge { .. }) => {
                return self.set_diff_pane(
                    DiffPane::ConflictOpaque {
                        path,
                        reason: OpaqueReason::TooLarge,
                    },
                    cx,
                );
            }
            Err(error) => {
                // E.g. the file is deleted on one side: there is no text to merge.
                tracing::debug!("no worktree text for {path}: {error}");
                return self.set_diff_pane(
                    DiffPane::ConflictOpaque {
                        path,
                        reason: OpaqueReason::Missing,
                    },
                    cx,
                );
            }
        };
        if let DiffPane::Conflict(current) = &self.diff
            && current.path == path
            && current.text == text
        {
            return; // Nothing new; keep the picks, scroll position and selection.
        }
        // A file seen before keeps its editor: picks, scroll position and all. When its text
        // changed on disk, the editor takes the new text and keeps the picks if it can.
        let view = match (
            self.merge_views.get_mut(&path),
            crate::merge::Merge::parse(&text),
        ) {
            (_, None) => {
                self.merge_views.remove(&path);
                None
            }
            (Some((seen, view)), Some(merge)) => {
                if *seen != text {
                    view.update(cx, |view, cx| view.replace(merge, cx));
                    *seen = text.clone();
                }
                Some(view.clone())
            }
            (None, Some(merge)) => {
                let view = cx.new(|cx| merge_view::MergeView::new(path.clone(), merge, cx));
                self.merge_views
                    .insert(path.clone(), (text.clone(), view.clone()));
                Some(view)
            }
        };
        if let DiffPane::Conflict(current) = &mut self.diff
            && current.path == path
            && current.view == view
        {
            current.text = text;
            cx.notify();
            return;
        }
        let observe = view
            .as_ref()
            .map(|view| cx.observe(view, |_, _, cx| cx.notify()));
        self.selected_lines = None;
        self.diff = DiffPane::Conflict(LoadedConflict {
            path,
            text,
            view,
            _observe: observe,
        });
        cx.notify();
    }

    /// How many conflicts the shown file has, and how many of them are resolved.
    fn conflict_progress(&self, cx: &App) -> (usize, usize) {
        match &self.diff {
            DiffPane::Conflict(LoadedConflict {
                view: Some(view), ..
            }) => {
                let view = view.read(cx);
                (view.count(), view.resolved())
            }
            _ => (0, 0),
        }
    }

    /// Resolves every file in `paths` with the same whole-file choice.
    fn resolve_files(
        &mut self,
        paths: Vec<String>,
        resolution: ConflictResolution,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        for path in paths {
            let operation = Operation::ResolveConflict {
                path,
                resolution: resolution.clone(),
            };
            self.repo.run(operation, window, cx).detach();
        }
    }

    /// The files still in conflict.
    fn conflicted_paths(&self) -> impl Iterator<Item = &str> {
        self.unstaged
            .rows
            .iter()
            .filter(|row| row.code == "U")
            .map(|row| row.path.as_str())
    }

    /// Stages every conflicted file that is resolved: with the picked text when every
    /// conflict in it has a pick in the conflict editor (and the file did not change on disk
    /// since), or as it is when no conflict marker is left in it. Binary files and files
    /// deleted on one side need a whole-file choice and stay.
    fn stage_resolved(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.staging_resolved {
            return;
        }
        let picked: HashMap<String, (String, Option<String>)> = self
            .merge_views
            .iter()
            .map(|(path, (text, view))| (path.clone(), (text.clone(), view.read(cx).merged())))
            .collect();
        // A file deleted on one side has no markers to go by: it needs a whole-file choice.
        let paths: Vec<String> = self
            .unstaged
            .rows
            .iter()
            .filter(|row| row.text_conflict)
            .map(|row| row.path.clone())
            .collect();
        let task = self.repo.call(cx, move |backend, id| {
            let mut operations = Vec::new();
            let mut stage = Vec::new();
            for path in paths {
                let Ok(FileContent::Text(text)) = backend.worktree_file(id, path.clone()) else {
                    continue;
                };
                match picked.get(&path) {
                    Some((seen, Some(merged))) if *seen == text => {
                        operations.push(Operation::ResolveConflict {
                            path,
                            resolution: ConflictResolution::Content(merged.clone()),
                        });
                    }
                    _ if !crate::merge::has_markers(&text) => stage.push(path),
                    _ => {}
                }
            }
            if !stage.is_empty() {
                operations.push(Operation::Stage { paths: stage });
            }
            Ok(operations)
        });
        self.staging_resolved = true;
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let operations = task.await.unwrap_or_default();
            let _ = this.update_in(cx, |this, window, cx| {
                this.staging_resolved = false;
                cx.notify();
                if operations.is_empty() {
                    window.push_notification(
                        super::toast::warning(fl!("conflict-stage-resolved-none")),
                        cx,
                    );
                }
                for operation in operations {
                    this.repo.run(operation, window, cx).detach();
                }
            });
        })
        .detach();
    }

    /// Marks `path` resolved: with the picked text if it is the open conflict file and every
    /// region has a pick, otherwise by staging it as it is.
    fn mark_resolved(&mut self, path: String, window: &mut Window, cx: &mut Context<Self>) {
        let merged = match &self.diff {
            DiffPane::Conflict(loaded) if loaded.path == path => {
                loaded.view.as_ref().and_then(|view| view.read(cx).merged())
            }
            _ => None,
        };
        let operation = match merged {
            Some(text) => Operation::ResolveConflict {
                path,
                resolution: ConflictResolution::Content(text),
            },
            None => Operation::Stage { paths: vec![path] },
        };
        self.repo.run(operation, window, cx).detach();
    }

    fn diff_loaded(
        &mut self,
        section: Section,
        path: String,
        conflicted: bool,
        result: tenon_model::Result<(tenon_model::FileDiff, Option<ImagePreview>)>,
        cx: &mut Context<Self>,
    ) {
        let (diff, image) = match result {
            Err(error) => {
                tracing::warn!("diff of {path} failed: {error}");
                self.set_diff_pane(DiffPane::Failed(text::error(&error)), cx);
                return;
            }
            Ok(loaded) => loaded,
        };
        let patch_text = match diff.content {
            DiffContent::Binary => {
                let pane = image.map_or(DiffPane::Binary, DiffPane::Image);
                return self.set_diff_pane(pane, cx);
            }
            DiffContent::TooLarge { .. } => return self.set_diff_pane(DiffPane::TooLarge, cx),
            DiffContent::Unchanged => return self.set_diff_pane(DiffPane::Unchanged, cx),
            DiffContent::Text { patch } => patch,
        };
        if let DiffPane::Text(current) = &self.diff
            && current.section == section
            && current.path == path
            && current.text == patch_text
            && current.conflicted == conflicted
        {
            return; // Nothing new; keep the view (and its scroll position and selection).
        }
        let files = match DiffFile::parse(&patch_text) {
            Ok(files) => files,
            Err(error) => {
                tracing::warn!("cannot parse the diff of {path}: {error}");
                self.set_diff_pane(DiffPane::Failed(error.to_string()), cx);
                return;
            }
        };
        let Some(file) = files.into_iter().next() else {
            return self.set_diff_pane(DiffPane::Unchanged, cx);
        };
        let same_file = matches!(&self.diff, DiffPane::Text(current)
            if current.section == section && current.path == path);
        let loaded = LoadedDiff {
            section,
            path,
            patch: Patch::parse(&patch_text).map(Rc::new),
            text: patch_text,
            file_path: file.path().clone(),
            conflicted,
            additions: file.additions(),
            deletions: file.deletions(),
            image,
        };
        self.diff_state.update(cx, |state, cx| {
            // A live update of the same file keeps the line at the top of the viewport
            // (`set_files` scrolls back to the start).
            let top = same_file
                .then(|| {
                    state
                        .top_visible_line(DiffSide::Modified)
                        .or_else(|| state.top_visible_line(DiffSide::Original))
                })
                .flatten();
            state.set_files([file], cx);
            if !same_file {
                state.set_selected_lines(None, cx);
            }
            if let Some(top) = top.filter(|top| state.has_line(top)) {
                state.scroll_to_line(top, cx);
            }
        });
        if !same_file {
            self.selected_lines = None;
        }
        self.hovered_hunk = None;
        self.diff = DiffPane::Text(loaded);
        cx.notify();
    }

    fn set_diff_pane(&mut self, pane: DiffPane, cx: &mut Context<Self>) {
        if !matches!(pane, DiffPane::Text(_)) {
            self.diff_state
                .update(cx, |state, cx| state.set_files(Vec::<DiffFile>::new(), cx));
            self.selected_lines = None;
        }
        self.diff = pane;
        cx.notify();
    }

    /// The lines of the current patch the diff selection covers.
    fn selected_line_ids(&self) -> Vec<LineId> {
        let (DiffPane::Text(loaded), Some(range)) = (&self.diff, &self.selected_lines) else {
            return Vec::new();
        };
        let Some(patch) = &loaded.patch else {
            return Vec::new();
        };
        let side = |side: DiffSide| match side {
            DiffSide::Original => Side::Old,
            DiffSide::Modified => Side::New,
        };
        patch.changed_lines_between(
            (side(range.side()), range.start()),
            (side(range.end_side()), range.end()),
        )
    }

    /// Applies `action` to hunk `hunk` of the shown diff.
    fn patch_hunk(
        &mut self,
        action: PatchAction,
        hunk: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let DiffPane::Text(loaded) = &self.diff else {
            return;
        };
        let Some(patch) = loaded.patch.clone() else {
            return;
        };
        let (target, reverse) = action.apply();
        if let Some(text) = patch.select_hunk(hunk, reverse) {
            self.run_patch(action, text, target, reverse, window, cx);
        }
    }

    /// Applies `action` to the lines selected in the diff.
    fn patch_selected_lines(
        &mut self,
        action: PatchAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ids = self.selected_line_ids();
        let DiffPane::Text(loaded) = &self.diff else {
            return;
        };
        let Some(patch) = loaded.patch.clone() else {
            return;
        };
        let (target, reverse) = action.apply();
        if let Some(text) = patch.select(&ids, reverse) {
            self.run_patch(action, text, target, reverse, window, cx);
        }
    }

    fn run_patch(
        &mut self,
        action: PatchAction,
        patch: String,
        target: PatchTarget,
        reverse: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let operation = Operation::ApplyPatch {
            patch,
            target,
            reverse,
        };
        let repo = self.repo.clone();
        if action == PatchAction::Discard {
            let (title, description) = if self.selected_line_ids().is_empty() {
                (
                    fl!("diff-discard-hunk-title"),
                    fl!("diff-discard-hunk-description"),
                )
            } else {
                (
                    fl!("diff-discard-lines-title"),
                    fl!("diff-discard-lines-description"),
                )
            };
            dialogs::confirm(
                window,
                cx,
                title,
                description,
                fl!("diff-discard-ok"),
                true,
                move |window, cx| repo.run(operation.clone(), window, cx).detach(),
            );
        } else {
            repo.run(operation, window, cx).detach();
        }
    }

    // ----- Commit ---------------------------------------------------------------------

    fn commit_message(&self, cx: &App) -> String {
        let subject = self.subject.read(cx).value();
        let description = self.description.read(cx).value();
        let (subject, description) = (subject.trim(), description.trim());
        if description.is_empty() {
            subject.to_owned()
        } else {
            format!("{subject}\n\n{description}")
        }
    }

    fn can_commit(&self, cx: &App) -> Result<(), String> {
        if self.subject.read(cx).value().trim().is_empty() {
            return Err(fl!("commit-disabled-no-subject"));
        }
        if self.staged.rows.is_empty() && !self.amend {
            return Err(fl!("commit-disabled-nothing-staged"));
        }
        Ok(())
    }

    fn commit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.committing || self.can_commit(cx).is_err() {
            return;
        }
        self.committing = true;
        cx.notify();
        let operation = Operation::Commit {
            message: self.commit_message(cx),
            amend: self.amend,
        };
        let task = self.repo.run(operation, window, cx);
        cx.spawn_in(window, async move |this, cx| {
            let succeeded = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.committing = false;
                if succeeded {
                    this.amend = false;
                    this.amend_prefill = None;
                    this.subject
                        .update(cx, |input, cx| input.set_value("", window, cx));
                    this.description
                        .update(cx, |input, cx| input.set_value("", window, cx));
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn load_recent_messages(&mut self, cx: &mut Context<Self>) {
        if self.head_commit.is_none() {
            self.recent_messages.clear();
            return;
        }
        let args = ["log", "-n", "20", "--format=%B%x1e", "HEAD"]
            .map(str::to_owned)
            .to_vec();
        let op = super::repo::next_op_id();
        let task = self
            .repo
            .call(cx, move |backend, repo| backend.run_git(repo, op, args));
        cx.spawn(async move |this, cx| {
            let Ok(log) = task.await else { return };
            let mut messages: Vec<String> = Vec::new();
            for message in log.split('\u{1e}').map(str::trim) {
                if !message.is_empty() && !messages.iter().any(|m| m == message) {
                    messages.push(message.to_owned());
                }
            }
            let _ = this.update(cx, |this, cx| {
                this.recent_messages = messages;
                cx.notify();
            });
        })
        .detach();
    }

    /// Puts a recent message into the subject and description.
    fn use_message(&mut self, message: &str, window: &mut Window, cx: &mut Context<Self>) {
        let (subject, body) = message.split_once('\n').unwrap_or((message, ""));
        self.subject
            .update(cx, |input, cx| input.set_value(subject.trim(), window, cx));
        self.description
            .update(cx, |input, cx| input.set_value(body.trim(), window, cx));
        cx.notify();
    }

    fn set_amend(&mut self, amend: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.amend = amend;
        if amend {
            let inputs_empty = self.subject.read(cx).value().trim().is_empty()
                && self.description.read(cx).value().trim().is_empty();
            if let (true, Some(head)) = (inputs_empty, self.head_commit.clone()) {
                let task = self
                    .repo
                    .call(cx, move |backend, id| backend.commit_details(id, head));
                cx.spawn_in(window, async move |this, cx| {
                    let Ok(details) = task.await else { return };
                    let _ = this.update_in(cx, |this, window, cx| {
                        // The user may have toggled it off or typed in the meantime.
                        if !this.amend
                            || !this.subject.read(cx).value().trim().is_empty()
                            || !this.description.read(cx).value().trim().is_empty()
                        {
                            return;
                        }
                        let message = details.message.trim_end().to_owned();
                        let (subject, body) = match message.split_once('\n') {
                            Some((subject, body)) => {
                                (subject.trim().to_owned(), body.trim().to_owned())
                            }
                            None => (message, String::new()),
                        };
                        this.subject.update(cx, |input, cx| {
                            input.set_value(subject.as_str(), window, cx)
                        });
                        this.description
                            .update(cx, |input, cx| input.set_value(body.as_str(), window, cx));
                        this.amend_prefill = Some((subject, body));
                        cx.notify();
                    });
                })
                .detach();
            }
        } else if let Some((subject, body)) = self.amend_prefill.take() {
            // Take the prefilled message out again, unless the user edited it.
            let unchanged = self.subject.read(cx).value().as_ref() == subject
                && self.description.read(cx).value().as_ref() == body;
            if unchanged {
                self.subject
                    .update(cx, |input, cx| input.set_value("", window, cx));
                self.description
                    .update(cx, |input, cx| input.set_value("", window, cx));
            }
        }
        cx.notify();
    }
}

// ----- Rendering ----------------------------------------------------------------------

fn status_color(code: &str, colors: &TenonColors) -> gpui_kit::Hsla {
    match code {
        "A" => colors.added,
        "D" => colors.deleted,
        "R" | "C" => colors.renamed,
        "U" => colors.conflict,
        "?" => colors.untracked,
        _ => colors.modified,
    }
}

impl LocalChangesView {
    fn render_pane_header(&self, section: Section, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let count = self.list(section).rows.len();
        // "All" is always there as an icon; the selection gets a button of its own.
        let selected = self.list(section).selected.len() as i64;
        let conflicts = match section {
            Section::Unstaged => self.conflicted_paths().count(),
            Section::Staged => 0,
        };
        let (title, all_label, selected_label) = match section {
            Section::Unstaged => (
                fl!("changes-unstaged"),
                fl!("changes-stage-all"),
                fl!("changes-stage-selected", count = selected),
            ),
            Section::Staged => (
                fl!("changes-staged"),
                fl!("changes-unstage-all"),
                fl!("changes-unstage-selected", count = selected),
            ),
        };
        // As tall as the diff header beside it, so the two hairlines line up.
        h_flex()
            .flex_none()
            .h_7()
            .px_2()
            .gap_1p5()
            .border_b_1()
            .border_color(theme.border)
            .bg(theme.background)
            .text_xs()
            .font_medium()
            .text_color(theme.muted_foreground)
            .child(div().child(title))
            .child(div().child(count.to_string()))
            .child(div().flex_1())
            .when(section == Section::Unstaged, |this| {
                let tree = diff_settings::get(cx).changes_tree;
                this.child(
                    Button::new("changes-tree")
                        .ghost()
                        .xsmall()
                        .icon(if tree { Ph::TreeStructure } else { Ph::List })
                        .accessibility_label(if tree {
                            fl!("changes-view-list")
                        } else {
                            fl!("changes-view-tree")
                        })
                        .tooltip(if tree {
                            fl!("changes-view-list")
                        } else {
                            fl!("changes-view-tree")
                        })
                        .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                            diff_settings::update(cx, |p| p.changes_tree = !tree);
                        })),
                )
            })
            .when(conflicts > 0, |this| {
                this.child(
                    Button::new("stage-resolved")
                        .ghost()
                        .xsmall()
                        .icon(Ph::CheckCircle)
                        .label(fl!("conflict-stage-resolved"))
                        .loading(self.staging_resolved)
                        .tooltip(fl!("conflict-stage-resolved-tooltip"))
                        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                            this.stage_resolved(window, cx)
                        })),
                )
            })
            .when(selected > 0, |this| {
                this.child(
                    Button::new(("stage-selected", section as usize))
                        .outline()
                        .xsmall()
                        .label(selected_label)
                        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                            this.stage_from_header(section, false, window, cx)
                        })),
                )
            })
            .when(count > 0, |this| {
                this.child(
                    Button::new(("stage-all", section as usize))
                        .ghost()
                        .xsmall()
                        .label(all_label)
                        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                            this.stage_from_header(section, true, window, cx)
                        })),
                )
            })
    }

    fn render_list(
        &mut self,
        section: Section,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let list = self.list(section);
        let scroll = list.scroll.clone();
        let focus = list.focus.clone();
        let theme = cx.theme().clone();
        let id = match section {
            Section::Unstaged => "unstaged-list",
            Section::Staged => "staged-list",
        };
        let _ = window;
        // An empty pane says so, quietly, instead of showing a blank area.
        let empty = list.lines.is_empty().then(|| {
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .text_xs()
                .text_color(theme.muted_foreground)
                .child(match section {
                    Section::Unstaged => fl!("changes-unstaged-empty"),
                    Section::Staged => fl!("changes-staged-empty"),
                })
        });
        v_flex()
            .size_full()
            .min_h_0()
            .child(self.render_pane_header(section, cx))
            .child(
                div()
                    .id(match section {
                        Section::Unstaged => "unstaged-body",
                        Section::Staged => "staged-body",
                    })
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .bg(theme.background)
                    .track_focus(&focus)
                    .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                        this.key_down(section, event, window, cx);
                    }))
                    .child(
                        uniform_list(
                            id,
                            list.lines.len(),
                            cx.processor(
                                move |this, range: Range<usize>, window, cx| -> Vec<AnyElement> {
                                    range
                                        .map(|line| this.render_line(section, line, window, cx))
                                        .collect()
                                },
                            ),
                        )
                        .track_scroll(&scroll)
                        .size_full(),
                    )
                    .child(Scrollbar::vertical(&scroll))
                    .children(empty),
            )
            .into_any_element()
    }

    fn render_line(
        &self,
        section: Section,
        line: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        match self.list(section).lines.get(line) {
            Some(Line::File { ix, depth }) => {
                let (ix, depth) = (*ix, *depth);
                self.render_row(section, ix, depth, window, cx)
            }
            Some(Line::Folder { name, path, depth }) => {
                self.render_folder(section, name, path, *depth, window, cx)
            }
            None => div().into_any_element(),
        }
    }

    /// A folder of the tree view: selects, stages and offers a menu for the files inside.
    fn render_folder(
        &self,
        section: Section,
        name: &str,
        folder: &str,
        depth: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let list = self.list(section);
        let files = list.folder_files(folder);
        let selected = list.folders.contains(folder)
            && !files.is_empty()
            && files.iter().all(|path| list.selected.contains(path));
        let focused = list.focus.contains_focused(window, cx);
        let prefix = match section {
            Section::Unstaged => "u",
            Section::Staged => "s",
        };
        let (button_icon, tooltip) = match section {
            Section::Unstaged => (Ph::Plus, fl!("changes-stage-tooltip")),
            Section::Staged => (Ph::Minus, fl!("changes-unstage-tooltip")),
        };
        let group: SharedString = format!("folder-{prefix}-{folder}").into();
        let view = cx.entity();
        let (click, right, button, menu_folder) = (
            folder.to_owned(),
            folder.to_owned(),
            folder.to_owned(),
            folder.to_owned(),
        );
        let collapsed = list.collapsed.contains(folder);
        let toggle = folder.to_owned();
        let element = h_flex()
            .id(ElementId::Name(format!("{prefix}-dir:{folder}").into()))
            .role(Role::TreeItem)
            .aria_label(name.to_owned())
            .aria_selected(selected)
            .aria_expanded(!collapsed)
            .group(group.clone())
            .h_6()
            .w_full()
            .pl_2()
            .pr_3p5()
            .text_sm()
            .when(selected, |this| {
                this.bg(if focused {
                    theme.list_active
                } else {
                    theme.sidebar_accent
                })
            })
            .when(!selected, |this| {
                this.hover(|style| style.bg(theme.list_hover))
            })
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                this.folder_clicked(section, &click, event, window, cx);
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                    this.folder_right_clicked(section, &right, cx);
                }),
            )
            .child(indent_guides(depth, theme.border))
            .child(
                div()
                    .id(ElementId::Name(
                        format!("{prefix}-dir-caret:{folder}").into(),
                    ))
                    .flex_none()
                    .w_4()
                    .h_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .child(
                        Icon::new(if collapsed {
                            Ph::CaretRight
                        } else {
                            Ph::CaretDown
                        })
                        .size_3()
                        .text_color(theme.muted_foreground),
                    )
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        cx.stop_propagation();
                        this.list_mut(section).toggle_folder(&toggle);
                        cx.notify();
                    })),
            )
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_1p5()
                    .child(
                        Icon::new(if collapsed {
                            Ph::Folder
                        } else {
                            Ph::FolderOpen
                        })
                        .size_3p5()
                        .text_color(theme.muted_foreground),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_color(theme.muted_foreground)
                            .child(name.to_owned()),
                    ),
            )
            .child(
                div()
                    .flex_none()
                    .w_6()
                    .when(!selected, |this| {
                        this.invisible()
                            .group_hover(group.clone(), |style| style.visible())
                    })
                    .child(
                        Button::new(ElementId::Name(format!("{prefix}-dir-btn:{folder}").into()))
                            .ghost()
                            .small()
                            .icon(button_icon)
                            .accessibility_label(tooltip.clone())
                            .tooltip(tooltip)
                            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                                cx.stop_propagation();
                                let paths = this.list(section).folder_files(&button);
                                this.toggle_stage(section, paths, window, cx);
                            })),
                    ),
            )
            // How many changed files are inside, in the status badges' column.
            .child(
                div()
                    .flex_none()
                    .min_w_5()
                    .ml_1()
                    .text_xs()
                    .text_center()
                    .text_color(theme.muted_foreground)
                    .child(files.len().to_string()),
            );
        div()
            .h_6()
            .w_full()
            .child(element)
            .context_menu(move |menu, _, cx| folder_menu(menu, &view, section, &menu_folder, cx))
            .into_any_element()
    }

    fn render_row(
        &self,
        section: Section,
        ix: usize,
        depth: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let list = self.list(section);
        let Some(row) = list.rows.get(ix) else {
            return div().into_any_element();
        };
        let theme = cx.theme().clone();
        let colors = TenonColors::get(cx);
        let selected = list.selected.contains(&row.path);
        let focused = list.focus.contains_focused(window, cx);
        let path = row.path.clone();
        let prefix = match section {
            Section::Unstaged => "u",
            Section::Staged => "s",
        };
        let letter_color = status_color(row.code, &colors);
        let deleted = row.code == "D";
        let conflicted = row.code == "U";
        let untracked = row.code == "?";
        let letter = if conflicted { "!" } else { row.code };
        let tree = diff_settings::get(cx).changes_tree;
        let (button_icon, tooltip) = match section {
            Section::Unstaged => (Ph::Plus, fl!("changes-stage-tooltip")),
            Section::Staged => (Ph::Minus, fl!("changes-unstage-tooltip")),
        };
        let row_id = ElementId::Name(format!("{prefix}:{path}").into());
        let group: SharedString = format!("row-{prefix}-{ix}").into();
        let view = cx.entity();
        let click_path = path.clone();
        let right_path = path.clone();
        let button_path = path.clone();
        let menu_path = path.clone();

        let element = h_flex()
            .id(row_id)
            .role(if tree { Role::TreeItem } else { Role::ListItem })
            .aria_label(path.clone())
            .aria_selected(selected)
            .group(group.clone())
            .h_6()
            .w_full()
            .pl_2()
            .pr_3p5()
            .text_sm()
            .when(selected, |this| {
                this.bg(if focused {
                    theme.list_active
                } else {
                    theme.sidebar_accent
                })
            })
            .when(!selected, |this| {
                this.hover(|style| style.bg(theme.list_hover))
            })
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                this.row_clicked(section, &click_path, event, window, cx);
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                    this.row_right_clicked(section, &right_path, cx);
                }),
            )
            // In the tree, the caret's place stays empty so names line up with folders'.
            .when(tree, |this| {
                this.child(indent_guides(depth, theme.border))
                    .child(div().flex_none().w_4())
            })
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .gap_1p5()
                    .child(
                        Icon::new(Ph::File)
                            .size_3p5()
                            .text_color(theme.muted_foreground),
                    )
                    .child(
                        div()
                            .flex_none()
                            .whitespace_nowrap()
                            .when(deleted, |this| {
                                this.line_through().text_color(theme.muted_foreground)
                            })
                            .when(conflicted, |this| this.text_color(colors.conflict))
                            .child(row.file_name.clone()),
                    )
                    .when(!tree && !row.directory.is_empty(), |this| {
                        this.child(
                            div()
                                .min_w_0()
                                .truncate()
                                .text_xs()
                                .text_color(theme.muted_foreground)
                                .child(row.directory.clone()),
                        )
                    }),
            )
            .child(
                div()
                    .flex_none()
                    .w_6()
                    .when(!selected, |this| {
                        this.invisible()
                            .group_hover(group.clone(), |style| style.visible())
                    })
                    .child(
                        Button::new(ElementId::Name(format!("{prefix}-btn:{path}").into()))
                            .ghost()
                            .small()
                            .icon(button_icon)
                            .accessibility_label(tooltip.clone())
                            .tooltip(tooltip)
                            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                                cx.stop_propagation();
                                let paths = this.targets(section, &button_path);
                                this.toggle_stage(section, paths, window, cx);
                            })),
                    ),
            )
            .child(
                // The status explains itself on hover ("Renamed (was old.rs)").
                div()
                    .id(ElementId::Name(format!("{prefix}-code:{path}").into()))
                    .flex_none()
                    .min_w_5()
                    .h_4()
                    .ml_1()
                    .px_1()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(gpui_kit::px(4.))
                    .bg(letter_color.opacity(if untracked { 0.24 } else { 0.16 }))
                    .text_xs()
                    .font_semibold()
                    .text_color(letter_color)
                    .tooltip({
                        let label: SharedString = row.label.clone().into();
                        move |window, cx| Tooltip::new(label.clone()).build(window, cx)
                    })
                    .child(letter),
            );
        div()
            .h_6()
            .w_full()
            .child(element)
            .context_menu(move |menu, window, cx| {
                let row = MenuRow {
                    section,
                    path: &menu_path,
                    conflicted,
                    untracked,
                };
                change_menu(menu, &view, row, window, cx)
            })
            .into_any_element()
    }

    fn render_file_column(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let unstaged = self.render_list(Section::Unstaged, window, cx);
        // Nothing staged: the Staged pane folds to its header instead of taking half
        // the column with an empty area.
        if self.staged.rows.is_empty() {
            return v_flex()
                .size_full()
                .child(div().flex_1().min_h_0().child(unstaged))
                .child(
                    div()
                        .border_t_1()
                        .border_color(cx.theme().border)
                        .child(self.render_pane_header(Section::Staged, cx)),
                )
                .into_any_element();
        }
        let staged = self.render_list(Section::Staged, window, cx);
        // The divider snaps to the middle while it is dragged.
        super::split::vertical(
            super::split::Vertical {
                id: "local-changes-lists",
                fraction: Some(self.lists_split),
                min_rems: 4.,
                snap_middle: true,
            },
            unstaged,
            staged,
            |this: &mut Self, split| this.lists_split = split,
            cx,
        )
        .into_any_element()
    }

    fn empty_state(
        &self,
        icon: Ph,
        title: String,
        description: Option<String>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        v_flex()
            .size_full()
            .items_center()
            .justify_center()
            .gap_1()
            .bg(theme.background)
            .child(
                Icon::new(icon)
                    .size_8()
                    .text_color(theme.muted_foreground.opacity(0.6)),
            )
            .child(div().text_sm().child(title))
            .children(description.map(|text| {
                div()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child(text)
            }))
            .into_any_element()
    }

    fn render_diff_body(&mut self, cx: &mut Context<Self>) -> AnyElement {
        match &self.diff {
            DiffPane::None => {
                if self.unstaged.rows.is_empty() && self.staged.rows.is_empty() {
                    self.empty_state(
                        Ph::GitDiff,
                        fl!("changes-empty-title"),
                        Some(fl!("changes-empty-description")),
                        cx,
                    )
                } else {
                    self.empty_state(
                        Ph::GitDiff,
                        fl!("changes-select-title"),
                        Some(fl!("changes-select-description")),
                        cx,
                    )
                }
            }
            DiffPane::Image(preview) => preview.render(cx),
            DiffPane::Binary => self.empty_state(
                Ph::File,
                fl!("diff-binary-title"),
                Some(fl!("diff-binary-description")),
                cx,
            ),
            DiffPane::TooLarge => self.empty_state(
                Ph::File,
                fl!("diff-too-large-title"),
                Some(fl!("diff-too-large-description")),
                cx,
            ),
            DiffPane::Conflict(loaded) => match &loaded.view {
                Some(view) => div()
                    .flex_1()
                    .min_h_0()
                    .child(view.clone())
                    .into_any_element(),
                None => self.empty_state(
                    Ph::CheckCircle,
                    fl!("conflict-none-left"),
                    Some(fl!("conflict-none-left-description")),
                    cx,
                ),
            },
            DiffPane::ConflictOpaque { reason, .. } => {
                let (title, description) = match reason {
                    OpaqueReason::Binary => (
                        fl!("conflict-binary-title"),
                        fl!("conflict-opaque-description"),
                    ),
                    OpaqueReason::TooLarge => (
                        fl!("conflict-too-large-title"),
                        fl!("conflict-opaque-description"),
                    ),
                    OpaqueReason::Missing => (
                        fl!("conflict-missing-title"),
                        fl!("conflict-missing-description"),
                    ),
                };
                self.empty_state(Ph::Warning, title, Some(description), cx)
            }
            DiffPane::Unchanged => self.empty_state(
                Ph::GitDiff,
                fl!("diff-unchanged-title"),
                Some(fl!("diff-unchanged-description")),
                cx,
            ),
            DiffPane::Failed(message) => {
                let message = message.clone();
                self.empty_state(Ph::Warning, fl!("diff-error-title"), Some(message), cx)
            }
            DiffPane::Text(loaded) => {
                let image = loaded.image.clone();
                let actions_allowed = !loaded.conflicted;
                let section = loaded.section;
                let mut diff = diff_view::diff(&self.diff_state, cx);
                let patch = loaded.patch.clone().filter(|_| actions_allowed);
                let hovered = self.hovered_hunk.filter(|_| patch.is_some());
                if let Some(patch) = &patch {
                    diff = self.hunk_actions(diff, patch, &loaded.file_path, section, hovered, cx);
                }
                let overlay = Rc::clone(&self.hunk_overlay);
                let diff = div()
                    .id("local-changes-diff")
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .bg(cx.theme().background)
                    .child(diff)
                    // Where the hunk buttons line up: the diff's right edge.
                    .child(
                        canvas(
                            move |bounds, _, _| overlay.right.set(bounds.right()),
                            |_, _, _, _| {},
                        )
                        .absolute()
                        .size_full(),
                    )
                    .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                        if !*hovered && this.hovered_hunk.take().is_some() {
                            cx.notify();
                        }
                    }))
                    // Right-click on a hunk: its menu (the kit skips an empty one).
                    .context_menu({
                        let view = cx.entity();
                        move |menu, _, cx| match view.read(cx).hovered_hunk {
                            Some(hunk) => hunk_menu(menu, &view, section, hunk),
                            None => menu,
                        }
                    })
                    .into_any_element();
                image_diff::with_band(image.as_ref(), diff, cx)
            }
        }
    }

    /// Hunk actions: the hunk under the pointer is tinted and gets Stage and
    /// Discard… (or Unstage) buttons at its top right.
    fn hunk_actions(
        &self,
        diff: Diff,
        patch: &Rc<Patch>,
        path: &SharedString,
        section: Section,
        hovered: Option<usize>,
        cx: &mut Context<Self>,
    ) -> Diff {
        let theme = cx.theme().clone();
        let to_diff_side = |side: Side| match side {
            Side::Old => DiffSide::Original,
            Side::New => DiffSide::Modified,
        };
        // A marker at each hunk's first line carries its buttons when hovered; the hovered
        // hunk gets one on every line, which draw a bar beside it. A tinted background
        // would make the red and green lines harder to read.
        let markers: Vec<DiffGutterMarker> = (0..patch.hunk_count())
            .flat_map(|hunk| {
                let rows = if hovered == Some(hunk) {
                    patch.hunk_rows(hunk)
                } else {
                    patch.hunk_start(hunk).into_iter().collect()
                };
                let path = path.clone();
                rows.into_iter()
                    .enumerate()
                    .map(move |(row, (side, line))| {
                        DiffGutterMarker::new(
                            ElementId::NamedInteger(
                                format!("hunk-{hunk}").into(),
                                u64::try_from(row).unwrap_or(u64::MAX),
                            ),
                            DiffLinePosition::new(path.clone(), to_diff_side(side), line),
                        )
                    })
            })
            .collect();
        let view = cx.entity();
        let overlay = Rc::clone(&self.hunk_overlay);
        let hover_patch = Rc::clone(patch);
        let hover_view = view.clone();
        let patch = Rc::clone(patch);
        diff.gutter_markers(markers)
            .on_line_hover(move |position, _, cx| {
                // Leaving a line for the buttons or a gap keeps the hunk; leaving the diff
                // clears it (`on_hover` on the diff's container).
                let Some(position) = position else {
                    return;
                };
                let side = match position.side() {
                    DiffSide::Original => Side::Old,
                    DiffSide::Modified => Side::New,
                };
                let hunk = hover_patch.hunk_of(side, position.line());
                hover_view.update(cx, |this, cx| {
                    if this.hovered_hunk != hunk {
                        this.hovered_hunk = hunk;
                        cx.notify();
                    }
                });
            })
            .render_gutter_marker(move |marker, window, _| {
                let side = match marker.position().side() {
                    DiffSide::Original => Side::Old,
                    DiffSide::Modified => Side::New,
                };
                let Some(hunk) = patch.hunk_of(side, marker.position().line()) else {
                    return div().into_any_element();
                };
                let lanes = Rc::clone(&overlay);
                let lane = div().size_full().relative().child(
                    canvas(
                        move |bounds, _, _| {
                            lanes.lanes.borrow_mut().insert(hunk, bounds.left());
                        },
                        |_, _, _, _| {},
                    )
                    .absolute()
                    .size_full(),
                );
                if hovered != Some(hunk) {
                    return lane.into_any_element();
                }
                let lane = lane.child(
                    h_flex()
                        .absolute()
                        .inset_0()
                        .justify_center()
                        .child(div().w(px(2.)).h_full().bg(theme.primary)),
                );
                let start = patch
                    .hunk_start(hunk)
                    .map(|(side, line)| (to_diff_side(side), line));
                if start != Some((marker.position().side(), marker.position().line())) {
                    return lane.into_any_element();
                }
                let Some(left) = overlay.lanes.borrow().get(&hunk).copied() else {
                    return lane.into_any_element();
                };
                let rem = window.rem_size();
                // Clear of the vertical scrollbar.
                let x = overlay.right.get() - rem * 1.25 - left;
                let button = |id: &'static str, label: String, action: PatchAction| {
                    let view = view.clone();
                    Button::new(ElementId::named_usize(id, hunk))
                        .small()
                        .label(label)
                        .on_click(move |_, window, cx| {
                            view.update(cx, |this, cx| this.patch_hunk(action, hunk, window, cx));
                        })
                };
                let buttons = h_flex().gap_1().map(|this| match section {
                    Section::Unstaged => this
                        .child(button(
                            "hunk-stage",
                            fl!("diff-hunk-stage"),
                            PatchAction::Stage,
                        ))
                        .child(button(
                            "hunk-discard",
                            fl!("diff-hunk-discard"),
                            PatchAction::Discard,
                        )),
                    Section::Staged => this.child(button(
                        "hunk-unstage",
                        fl!("diff-hunk-unstage"),
                        PatchAction::Unstage,
                    )),
                });
                lane.child(deferred(
                    anchored()
                        .anchor(Anchor::TopRight)
                        .offset(point(x, px(2.)))
                        .child(buttons),
                ))
                .into_any_element()
            })
    }

    fn render_diff_header(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let colors = TenonColors::get(cx);
        let conflict_path = match &self.diff {
            DiffPane::Conflict(loaded) => Some(loaded.path.clone()),
            DiffPane::ConflictOpaque { path, .. } => Some(path.clone()),
            _ => None,
        };
        if let Some(path) = conflict_path {
            let editable = matches!(self.diff, DiffPane::Conflict(_));
            let (count, resolved) = self.conflict_progress(cx);
            return self.render_conflict_header(path, editable, count, resolved, cx);
        }
        let DiffPane::Text(loaded) = &self.diff else {
            return h_flex()
                .flex_none()
                .h_7()
                .border_b_1()
                .border_color(theme.border)
                .into_any_element();
        };
        let has_selection = !self.selected_line_ids().is_empty();
        let section = loaded.section;
        let can_patch = loaded.patch.is_some() && !loaded.conflicted;
        let line_action = |id: &'static str,
                           icon: Ph,
                           label: String,
                           action: PatchAction,
                           cx: &mut Context<Self>| {
            Button::new(id)
                .ghost()
                .xsmall()
                .icon(icon)
                .disabled(!(can_patch && has_selection))
                .accessibility_label(label.clone())
                .tooltip(if has_selection {
                    label
                } else {
                    fl!("diff-select-lines-first")
                })
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.patch_selected_lines(action, window, cx);
                }))
        };
        let title = h_flex()
            .min_w_0()
            .gap_1p5()
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_sm()
                    .child(loaded.path.clone()),
            )
            .child(
                h_flex()
                    .flex_none()
                    .gap_1()
                    .text_xs()
                    .child(
                        div()
                            .text_color(colors.added)
                            .child(format!("+{}", loaded.additions)),
                    )
                    .child(
                        div()
                            .text_color(colors.deleted)
                            .child(format!("\u{2212}{}", loaded.deletions)),
                    ),
            );
        let actions = match section {
            Section::Unstaged => h_flex()
                .gap_0p5()
                .child(line_action(
                    "stage-lines",
                    Ph::Plus,
                    fl!("diff-stage-lines"),
                    PatchAction::Stage,
                    cx,
                ))
                .child(line_action(
                    "discard-lines",
                    Ph::ArrowCounterClockwise,
                    fl!("diff-discard-lines"),
                    PatchAction::Discard,
                    cx,
                ))
                .into_any_element(),
            Section::Staged => line_action(
                "unstage-lines",
                Ph::Minus,
                fl!("diff-unstage-lines"),
                PatchAction::Unstage,
                cx,
            )
            .into_any_element(),
        };
        diff_view::header(title, Some(actions), &self.diff_state, cx).into_any_element()
    }

    fn render_conflict_header(
        &mut self,
        path: String,
        editable: bool,
        count: usize,
        resolved: usize,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let colors = TenonColors::get(cx);
        let ready = match &self.diff {
            DiffPane::Conflict(loaded) => loaded
                .view
                .as_ref()
                .is_none_or(|view| merge_view::ready(view, cx)),
            _ => false,
        };
        let summary = if !editable {
            None
        } else if count == 0 {
            Some(fl!("conflict-none-left"))
        } else {
            Some(fl!("conflict-summary", count = count, resolved = resolved))
        };
        let whole_file = |id: &'static str,
                          label: String,
                          tooltip: String,
                          side: ConflictResolution,
                          path: String,
                          cx: &mut Context<Self>| {
            Button::new(id)
                .ghost()
                .xsmall()
                .label(label)
                .tooltip(tooltip)
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.resolve_files(vec![path.clone()], side.clone(), window, cx);
                }))
        };
        h_flex()
            .flex_none()
            .h_7()
            .px_2()
            .gap_1p5()
            .border_b_1()
            .border_color(theme.border)
            .bg(theme.background)
            .child(div().min_w_0().truncate().text_sm().child(path.clone()))
            .children(summary.map(|summary| {
                div()
                    .flex_none()
                    .text_xs()
                    .text_color(if ready { colors.added } else { colors.conflict })
                    .child(summary)
            }))
            .when(count > 0, |this| {
                let step = |id: &'static str, icon: Ph, tooltip: String, forward: bool| {
                    Button::new(id)
                        .icon(icon)
                        .ghost()
                        .xsmall()
                        .accessibility_label(tooltip.clone())
                        .tooltip(tooltip)
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            if let DiffPane::Conflict(LoadedConflict {
                                view: Some(view), ..
                            }) = &this.diff
                            {
                                view.update(cx, |view, cx| view.go(forward, cx));
                            }
                        }))
                };
                this.child(step(
                    "merge-previous",
                    Ph::ArrowUp,
                    fl!("merge-previous"),
                    false,
                ))
                .child(step("merge-next", Ph::ArrowDown, fl!("merge-next"), true))
            })
            .child(div().flex_1())
            .child(whole_file(
                "take-ours",
                fl!("conflict-take-ours"),
                fl!("conflict-take-ours-tooltip"),
                ConflictResolution::Ours,
                path.clone(),
                cx,
            ))
            .child(whole_file(
                "take-theirs",
                fl!("conflict-take-theirs"),
                fl!("conflict-take-theirs-tooltip"),
                ConflictResolution::Theirs,
                path.clone(),
                cx,
            ))
            .when(editable, |this| {
                this.child(
                    Button::new("mark-resolved")
                        .primary()
                        .xsmall()
                        .label(fl!("conflict-mark-resolved"))
                        .disabled(!ready)
                        .tooltip(if ready {
                            fl!("conflict-mark-resolved-tooltip")
                        } else {
                            fl!("conflict-resolve-all-first")
                        })
                        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                            this.mark_resolved(path.clone(), window, cx);
                        })),
                )
            })
            .into_any_element()
    }

    fn render_commit_box(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let staged = self.staged.rows.len();
        let verdict = self.can_commit(cx);
        // Why Commit is off is its tooltip; the line beside it only counts what goes in.
        let hint = (staged > 0).then(|| fl!("commit-staged-hint", count = staged));
        // Git's convention keeps a subject within 50 characters, 72 at most.
        let subject_length = self.subject.read(cx).value().chars().count();
        let length = (subject_length > 0).then(|| {
            div()
                .text_xs()
                .text_color(if subject_length > 72 {
                    theme.danger
                } else if subject_length > 50 {
                    theme.warning
                } else {
                    theme.muted_foreground
                })
                .child(subject_length.to_string())
        });
        let content =
            v_flex()
                .w_full()
                .max_w(rems(48.))
                .gap_2()
                .child(Input::new(&self.subject).small().suffix(
                    h_flex().gap_1().children(length).when(
                        !self.recent_messages.is_empty(),
                        |input| {
                            let view = cx.entity();
                            let messages = self.recent_messages.clone();
                            input.child(
                                Button::new("recent-messages")
                                    .ghost()
                                    .xsmall()
                                    .icon(Ph::ClockCounterClockwise)
                                    .accessibility_label(fl!("commit-recent-messages"))
                                    .tooltip(fl!("commit-recent-messages"))
                                    .dropdown_menu(move |menu, _, _| {
                                        messages.iter().fold(menu, |menu, message| {
                                            let subject =
                                                message.lines().next().unwrap_or_default();
                                            let label: String = if subject.chars().count() > 72 {
                                                subject.chars().take(71).chain(['…']).collect()
                                            } else {
                                                subject.to_owned()
                                            };
                                            let (view, message) = (view.clone(), message.clone());
                                            menu.item(PopupMenuItem::new(label).on_click(
                                                move |_, window, cx| {
                                                    view.update(cx, |this, cx| {
                                                        this.use_message(&message, window, cx)
                                                    });
                                                },
                                            ))
                                        })
                                    }),
                            )
                        },
                    ),
                ))
                .child(Textarea::new(&self.description).small())
                .child(
                    h_flex()
                        .gap_3()
                        .child(
                            Checkbox::new("amend")
                                .label(fl!("commit-amend"))
                                .checked(self.amend)
                                .on_click(cx.listener(|this, checked: &bool, window, cx| {
                                    this.set_amend(*checked, window, cx);
                                })),
                        )
                        .child(
                            div()
                                .flex_1()
                                .text_xs()
                                .text_color(theme.muted_foreground)
                                .children(hint),
                        )
                        .child(
                            // Always the primary action; faded while it cannot commit, and
                            // `commit` refuses then. Not `disabled`, which would also drop the
                            // tooltip that says why.
                            Button::new("commit")
                                .primary()
                                .small()
                                .label(fl!("commit-button"))
                                .loading(self.committing)
                                .when(verdict.is_err(), |button| button.opacity(0.4))
                                .tooltip(match &verdict {
                                    Ok(()) => fl!("commit-tooltip"),
                                    Err(reason) => reason.clone(),
                                })
                                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                                    this.commit(window, cx);
                                })),
                        ),
                );
        div()
            .flex_none()
            .p_2()
            .border_t_1()
            .border_color(theme.border)
            .bg(theme.background)
            .child(content)
            .into_any_element()
    }
}

/// The file row a context menu is for.
#[derive(Clone, Copy)]
struct MenuRow<'a> {
    section: Section,
    path: &'a str,
    conflicted: bool,
    untracked: bool,
}

fn change_menu(
    menu: PopupMenu,
    view: &Entity<LocalChangesView>,
    row: MenuRow<'_>,
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    let MenuRow {
        section,
        path,
        conflicted,
        untracked,
    } = row;
    if conflicted {
        return conflict_menu(menu, view, section, path);
    }
    let stage_label = match section {
        Section::Unstaged => fl!("changes-menu-stage"),
        Section::Staged => fl!("changes-menu-unstage"),
    };
    let stage = {
        let (view, path) = (view.clone(), path.to_owned());
        PopupMenuItem::new(stage_label).on_click(move |_, window, cx| {
            view.update(cx, |this, cx| {
                let paths = this.targets(section, &path);
                this.toggle_stage(section, paths, window, cx);
            });
        })
    };
    let copy = {
        let path = path.to_owned();
        PopupMenuItem::new(fl!("changes-menu-copy-path")).on_click(move |_, window, cx| {
            super::copy_to_clipboard(path.clone(), window, cx);
        })
    };
    let explorer = {
        let (view, path) = (view.clone(), path.to_owned());
        PopupMenuItem::new(fl!("changes-menu-show-in-explorer")).on_click(move |_, window, cx| {
            view.update(cx, |view, cx| view.show_in_explorer(&path, window, cx));
        })
    };
    let open = {
        let (view, path) = (view.clone(), path.to_owned());
        PopupMenuItem::new(fl!("changes-menu-open")).on_click(move |_, window, cx| {
            view.update(cx, |view, cx| view.open_file(&path, window, cx))
        })
    };
    let file_item = |label: String, tab: FileTab| {
        let (view, path) = (view.clone(), path.to_owned());
        PopupMenuItem::new(label).on_click(move |_, window, cx| {
            let repo = view.read(cx).repo.clone();
            file_view::open(repo, path.clone(), tab, None, window, cx);
        })
    };
    let stash = {
        let (view, path) = (view.clone(), path.to_owned());
        PopupMenuItem::new(fl!("changes-menu-stash")).on_click(move |_, window, cx| {
            let paths = view.read(cx).targets(section, &path);
            let repo = view.read(cx).repo.clone();
            stash_files(repo, paths, window, cx);
        })
    };
    let mut menu = menu.item(stage).item(stash).separator();
    // An untracked file has no history to show.
    if !untracked {
        menu = menu
            .item(file_item(fl!("file-menu-history"), FileTab::History))
            .item(file_item(fl!("file-menu-blame"), FileTab::Blame))
            .separator();
    }
    menu = menu.item(open).item(copy).item(explorer);
    if untracked {
        let rules = changes::ignore_rules(path);
        let view = view.clone();
        menu = menu.submenu(fl!("changes-menu-ignore"), window, cx, move |sub, _, _| {
            rules.iter().fold(sub, |sub, rule| {
                let label = match rule {
                    IgnoreRule::File(_) => fl!("changes-ignore-file"),
                    IgnoreRule::Extension(pattern) => {
                        fl!("changes-ignore-extension", pattern = pattern.as_str())
                    }
                    IgnoreRule::Folder(pattern) => {
                        fl!("changes-ignore-folder", folder = pattern.trim_matches('/'))
                    }
                };
                let view = view.clone();
                let pattern = rule.pattern().to_owned();
                sub.item(PopupMenuItem::new(label).on_click(move |_, window, cx| {
                    let operation = Operation::Ignore {
                        pattern: pattern.clone(),
                    };
                    view.read(cx).repo.run(operation, window, cx).detach();
                }))
            })
        });
    }
    {
        // Git LFS: this file, or every file with its extension.
        let mut patterns = vec![(fl!("changes-lfs-file"), path.to_owned())];
        patterns.extend(
            changes::ignore_rules(path)
                .into_iter()
                .find_map(|rule| match rule {
                    IgnoreRule::Extension(pattern) => Some((
                        fl!("changes-lfs-extension", pattern = pattern.as_str()),
                        pattern,
                    )),
                    _ => None,
                }),
        );
        let (view, file) = (view.clone(), path.to_owned());
        menu = menu.submenu(fl!("changes-menu-lfs"), window, cx, move |sub, _, _| {
            let run = |label: String, command: LfsCommand| {
                let view = view.clone();
                PopupMenuItem::new(label).on_click(move |_, window, cx| {
                    let operation = Operation::Lfs(command.clone());
                    view.read(cx).repo.run(operation, window, cx).detach();
                })
            };
            let sub = patterns.iter().fold(sub, |sub, (label, pattern)| {
                sub.item(run(
                    label.clone(),
                    LfsCommand::Track {
                        pattern: pattern.clone(),
                    },
                ))
            });
            sub.separator()
                .item(run(
                    fl!("changes-lfs-lock"),
                    LfsCommand::Lock { path: file.clone() },
                ))
                .item(run(
                    fl!("changes-lfs-unlock"),
                    LfsCommand::Unlock {
                        path: file.clone(),
                        force: false,
                    },
                ))
                .item(run(
                    fl!("changes-lfs-unlock-force"),
                    LfsCommand::Unlock {
                        path: file.clone(),
                        force: true,
                    },
                ))
        });
    }
    if section == Section::Unstaged {
        let (view, path) = (view.clone(), path.to_owned());
        menu = menu.separator().item(
            PopupMenuItem::new(fl!("changes-menu-discard"))
                .danger()
                .on_click(move |_, window, cx| {
                    view.update(cx, |this, cx| {
                        let paths = this.targets(Section::Unstaged, &path);
                        this.discard_files(paths, window, cx);
                    });
                }),
        );
    }
    menu
}

/// Asks for a message and stashes `paths`.
fn stash_files(repo: RepoHandle, paths: Vec<String>, window: &mut Window, cx: &mut App) {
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

/// The menu of a folder of the tree: the actions that make sense for all files inside.
fn folder_menu(
    menu: PopupMenu,
    view: &Entity<LocalChangesView>,
    section: Section,
    folder: &str,
    _cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    let files = {
        let (view, folder) = (view.clone(), folder.to_owned());
        move |cx: &App| view.read(cx).list(section).folder_files(&folder)
    };
    let stage_label = match section {
        Section::Unstaged => fl!("changes-menu-stage"),
        Section::Staged => fl!("changes-menu-unstage"),
    };
    let stage = {
        let (view, files) = (view.clone(), files.clone());
        PopupMenuItem::new(stage_label).on_click(move |_, window, cx| {
            let paths = files(cx);
            view.update(cx, |this, cx| this.toggle_stage(section, paths, window, cx));
        })
    };
    let stash = {
        let (view, files) = (view.clone(), files.clone());
        PopupMenuItem::new(fl!("changes-menu-stash")).on_click(move |_, window, cx| {
            let paths = files(cx);
            let repo = view.read(cx).repo.clone();
            stash_files(repo, paths, window, cx);
        })
    };
    let copy = {
        let folder = folder.to_owned();
        PopupMenuItem::new(fl!("changes-menu-copy-path")).on_click(move |_, window, cx| {
            super::copy_to_clipboard(folder.clone(), window, cx);
        })
    };
    let explorer = {
        let (view, folder) = (view.clone(), folder.to_owned());
        PopupMenuItem::new(fl!("changes-menu-show-in-explorer")).on_click(move |_, window, cx| {
            view.update(cx, |view, cx| view.show_in_explorer(&folder, window, cx));
        })
    };
    let mut menu = menu
        .item(stage)
        .item(stash)
        .separator()
        .item(copy)
        .item(explorer);
    if section == Section::Unstaged {
        let view = view.clone();
        menu = menu.separator().item(
            PopupMenuItem::new(fl!("changes-menu-discard"))
                .danger()
                .on_click(move |_, window, cx| {
                    let paths = files(cx);
                    view.update(cx, |this, cx| this.discard_files(paths, window, cx));
                }),
        );
    }
    menu
}

/// The menu of a conflicted file row: whole-file choices instead of staging.
fn conflict_menu(
    menu: PopupMenu,
    view: &Entity<LocalChangesView>,
    section: Section,
    path: &str,
) -> PopupMenu {
    let choice = |label: String, resolution: ConflictResolution| {
        let (view, path) = (view.clone(), path.to_owned());
        PopupMenuItem::new(label).on_click(move |_, window, cx| {
            view.update(cx, |this, cx| {
                let paths = this.targets(section, &path);
                this.resolve_files(paths, resolution.clone(), window, cx);
            });
        })
    };
    let mark = {
        let (view, path) = (view.clone(), path.to_owned());
        PopupMenuItem::new(fl!("conflict-mark-resolved")).on_click(move |_, window, cx| {
            view.update(cx, |this, cx| {
                for path in this.targets(section, &path) {
                    this.mark_resolved(path, window, cx);
                }
            });
        })
    };
    let copy = {
        let path = path.to_owned();
        PopupMenuItem::new(fl!("changes-menu-copy-path")).on_click(move |_, window, cx| {
            super::copy_to_clipboard(path.clone(), window, cx);
        })
    };
    let explorer = {
        let (view, path) = (view.clone(), path.to_owned());
        PopupMenuItem::new(fl!("changes-menu-show-in-explorer")).on_click(move |_, window, cx| {
            view.update(cx, |view, cx| view.show_in_explorer(&path, window, cx));
        })
    };
    menu.item(choice(fl!("conflict-take-ours"), ConflictResolution::Ours))
        .item(choice(
            fl!("conflict-take-theirs"),
            ConflictResolution::Theirs,
        ))
        .item(mark)
        .separator()
        .item(copy)
        .item(explorer)
}

fn hunk_menu(
    menu: PopupMenu,
    view: &Entity<LocalChangesView>,
    section: Section,
    hunk: usize,
) -> PopupMenu {
    let (action, label) = match section {
        Section::Unstaged => (PatchAction::Stage, fl!("diff-stage-hunk")),
        Section::Staged => (PatchAction::Unstage, fl!("diff-unstage-hunk")),
    };
    let stage = {
        let view = view.clone();
        PopupMenuItem::new(label).on_click(move |_, window, cx| {
            view.update(cx, |this, cx| this.patch_hunk(action, hunk, window, cx));
        })
    };
    let menu = menu.item(stage);
    if section == Section::Unstaged {
        let view = view.clone();
        menu.separator().item(
            PopupMenuItem::new(fl!("diff-discard-hunk"))
                .danger()
                .on_click(move |_, window, cx| {
                    view.update(cx, |this, cx| {
                        this.patch_hunk(PatchAction::Discard, hunk, window, cx);
                    });
                }),
        )
    } else {
        menu
    }
}

impl Render for LocalChangesView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let files = self.render_file_column(window, cx);
        let header = self.render_diff_header(cx);
        let body = self.render_diff_body(cx);
        let commit = self.render_commit_box(cx);
        let right = v_flex()
            .size_full()
            .min_w_0()
            .child(header)
            .child(body)
            .child(commit);
        div().size_full().bg(theme.background).child(
            h_resizable("local-changes-columns")
                .with_state(&self.columns)
                .child(
                    resizable_panel()
                        .size(super::theme::zoomed(352., cx))
                        .size_range(super::theme::zoomed(256., cx)..super::theme::zoomed(640., cx))
                        .child(files),
                )
                .child(resizable_panel().child(right)),
        )
    }
}
