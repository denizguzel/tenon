//! The sidebar: the sections for branches,
//! remotes, tags, stashes, submodules and worktrees, the rows they share, and the keyboard
//! cursor that moves through them (Down from the filter goes into the rows).

use crate::ui::icons::Ph;
use gpui_kit::TestSupportExt as _;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _, StyledExt as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    input::Input,
    menu::{ContextMenuExt as _, PopupMenu, PopupMenuItem, ShowContextMenu},
    scroll::Scrollbar,
    tooltip::Tooltip,
    v_flex,
};
use gpui_kit::{
    AnyElement, AppContext as _, ClickEvent, Context, ElementId, Entity, FocusHandle,
    Focusable as _, InteractiveElement as _, IntoElement, KeyBinding, ParentElement as _, Role,
    ScrollHandle, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
    prelude::FluentBuilder as _,
};
use tenon_model::{CommitId, FileChange, Operation, RefsSnapshot, RepoState};

use super::menus::{
    branches_header_menu, remote_menu, stash_menu, submodule_menu, submodules_menu, worktree_menu,
    worktrees_header_menu,
};
use super::{
    DragPreview, DraggedBranch, DropTarget, RepoView, RepoViewEvent, Section, branch_menu,
    branch_view, local_ref, remote_branch_menu, sidebar_width, sync_chip, tag_menu,
};
use crate::i18n::fl;
use crate::ref_selection::{PickedRef, Selection};
use crate::ref_tree::{NavMove, NavRow, TreeRow};
use crate::settings::{BranchMark, BranchView};

gpui_kit::actions!(
    sidebar,
    [
        /// From the filter into the rows.
        FocusRows,
        /// The cursor one row up.
        CursorUp,
        /// The cursor one row down.
        CursorDown,
        /// The cursor on the first row.
        CursorFirst,
        /// The cursor on the last row.
        CursorLast,
        /// Close the cursor's section or folder, or go to the row it is in.
        CursorLeft,
        /// Open the cursor's section or folder, or go to its first row.
        CursorRight,
        /// What a double click on the cursor's row does.
        Activate,
        /// What a click on the cursor's row does.
        Select,
        /// Back to the filter, or first out of a selection of several refs.
        FocusFilter,
        /// The cursor one row up, picking the rows on the way.
        ExtendUp,
        /// The cursor one row down, picking the rows on the way.
        ExtendDown,
        /// Adds the cursor's ref to the picked ones, or takes it out.
        TogglePick,
        /// Picks every branch, remote branch and tag shown.
        PickAll,
    ]
);

const ROWS_CONTEXT: &str = "SidebarRows";
const FILTER_CONTEXT: &str = "SidebarFilter";

/// The sidebar's keys, and the context menu key for every context menu.
pub(in crate::ui) fn key_bindings() -> Vec<KeyBinding> {
    let rows = Some(ROWS_CONTEXT);
    vec![
        // Bound after the kit's input keys, so it wins over the input's own Down.
        KeyBinding::new("down", FocusRows, Some("SidebarFilter > Input")),
        KeyBinding::new("up", CursorUp, rows),
        KeyBinding::new("down", CursorDown, rows),
        KeyBinding::new("home", CursorFirst, rows),
        KeyBinding::new("end", CursorLast, rows),
        KeyBinding::new("left", CursorLeft, rows),
        KeyBinding::new("right", CursorRight, rows),
        KeyBinding::new("enter", Activate, rows),
        KeyBinding::new("space", Select, rows),
        KeyBinding::new("escape", FocusFilter, rows),
        KeyBinding::new("shift-up", ExtendUp, rows),
        KeyBinding::new("shift-down", ExtendDown, rows),
        KeyBinding::new("ctrl-space", TogglePick, rows),
        KeyBinding::new(crate::ui::primary!("a"), PickAll, rows),
        // The keyboard's context menu key does what Shift+F10 (the kit's) does.
        KeyBinding::new("menu", ShowContextMenu, None),
    ]
}

/// The sidebar's keyboard cursor: which row it is on, the rows it can reach (as last drawn)
/// and the focus the cursor's row holds while the rows have the keyboard.
pub(super) struct SidebarKeys {
    focus: FocusHandle,
    scroll: ScrollHandle,
    /// The cursor's row, by its element id (`branch-main`, `section-Tags`, …).
    cursor: Option<SharedString>,
    rows: Vec<NavEntry>,
    /// Whether the rows had the focus when they were drawn.
    focused: bool,
    /// The refs picked with clicks, Ctrl and Shift, for the bulk actions.
    pub(super) selection: Selection,
}

impl SidebarKeys {
    pub(super) fn new(cx: &mut gpui_kit::App) -> Self {
        Self {
            focus: cx.focus_handle(),
            scroll: ScrollHandle::new(),
            cursor: None,
            rows: Vec::new(),
            focused: false,
            selection: Selection::default(),
        }
    }

    /// The cursor's row among the rows last drawn.
    fn cursor_ix(&self) -> Option<usize> {
        let cursor = self.cursor.as_ref()?;
        self.rows.iter().position(|row| &row.id == cursor)
    }

    /// The focus of the rows; F6 counts it as the sidebar's, with the filter.
    pub(super) fn focus(&self) -> &FocusHandle {
        &self.focus
    }
}

/// A row the cursor can stand on.
struct NavEntry {
    id: SharedString,
    nav: NavRow,
    /// Its index among the scroll area's children, to scroll it into view.
    element: usize,
    kind: RowKind,
}

/// What the keys do on a row: Left and Right open and close, Space and Enter do what a click
/// and a double click do.
#[derive(Clone)]
enum RowKind {
    Section(Section),
    Folder(String),
    Remote(String),
    Branch {
        name: String,
        commit: CommitId,
        is_head: bool,
    },
    RemoteBranch {
        remote: String,
        name: String,
        commit: CommitId,
    },
    Tag {
        name: String,
        commit: CommitId,
    },
    /// A stash: a click shows its commit.
    Commit(CommitId),
    Submodule(String),
    Worktree {
        path: String,
        /// The current worktree or a missing one: nothing to switch to.
        inert: bool,
    },
}

impl RowKind {
    /// The ref a row stands for, if it can be picked.
    fn picked(&self) -> Option<PickedRef> {
        match self {
            Self::Branch { name, .. } => Some(PickedRef::Branch(name.clone())),
            Self::RemoteBranch { remote, name, .. } => Some(PickedRef::RemoteBranch {
                remote: remote.clone(),
                name: name.clone(),
            }),
            Self::Tag { name, .. } => Some(PickedRef::Tag(name.clone())),
            _ => None,
        }
    }
}

/// The element id of a picked ref's row.
fn row_id(picked: &PickedRef) -> String {
    match picked {
        PickedRef::Branch(name) => format!("branch-{name}"),
        PickedRef::RemoteBranch { remote, name } => format!("remote-branch-{remote}/{name}"),
        PickedRef::Tag(name) => format!("tag-{name}"),
    }
}

/// The sidebar's rows as they are built: the scroll area's children and the rows of them
/// the cursor can reach.
#[derive(Default)]
struct SidebarOut {
    elements: Vec<AnyElement>,
    rows: Vec<NavEntry>,
}

impl SidebarOut {
    /// A child the cursor skips (the state banner).
    fn plain(&mut self, element: AnyElement) {
        self.elements.push(element);
    }

    fn push(&mut self, row: BuiltRow) {
        self.rows.push(NavEntry {
            id: row.id,
            nav: NavRow {
                depth: row.depth,
                expanded: row.expanded,
            },
            element: self.elements.len(),
            kind: row.kind,
        });
        self.elements.push(row.element);
    }
}

/// A drawn row the cursor can stand on: its element id, depth (section headers at 0),
/// whether it is open (for one that opens) and what the keys do on it.
struct BuiltRow {
    id: SharedString,
    depth: usize,
    expanded: Option<bool>,
    kind: RowKind,
    element: AnyElement,
}

impl RepoView {
    pub(super) fn render_sidebar(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme().clone();
        self.sidebar_keys.focused = self.sidebar_keys.focus.is_focused(window);
        let mut out = self.sidebar_rows(cx);
        // The cursor's row went away (filtered, collapsed, deleted): the row that took its
        // place gets it, drawn again so that it holds the focus.
        if let Some(cursor) = self.sidebar_keys.cursor.clone()
            && !out.rows.iter().any(|row| row.id == cursor)
        {
            let last = self.sidebar_keys.cursor_ix().unwrap_or(0);
            self.sidebar_keys.cursor = crate::ref_tree::nav_step(out.rows.len(), Some(last), 0)
                .map(|ix| out.rows[ix].id.clone());
            if self.sidebar_keys.focused {
                out = self.sidebar_rows(cx);
            }
        }
        let SidebarOut { elements, rows } = out;
        self.sidebar_keys.rows = rows;
        let scroll = self.sidebar_keys.scroll.clone();

        // The split's divider draws the right edge.
        v_flex()
            .size_full()
            .bg(theme.sidebar)
            .text_color(theme.sidebar_foreground)
            .child(
                div()
                    .flex_none()
                    .px_2()
                    .py_1()
                    .key_context(FILTER_CONTEXT)
                    .on_action(cx.listener(|this, _: &FocusRows, window, cx| {
                        this.focus_sidebar_rows(window, cx);
                    }))
                    .child(
                        Input::new(&self.filter).small().cleanable(true).prefix(
                            Icon::new(Ph::MagnifyingGlass)
                                .size_3p5()
                                .text_color(theme.muted_foreground),
                        ),
                    ),
            )
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(
                        v_flex()
                            .id("sidebar-scroll")
                            .size_full()
                            .pb_2()
                            .overflow_y_scroll()
                            .track_scroll(&scroll)
                            .key_context(ROWS_CONTEXT)
                            .role(Role::Tree)
                            .aria_label(fl!("sidebar-tree-label"))
                            .on_action(cx.listener(|this, _: &CursorUp, _, cx| {
                                this.move_sidebar_cursor(-1, cx);
                            }))
                            .on_action(cx.listener(|this, _: &CursorDown, _, cx| {
                                this.move_sidebar_cursor(1, cx);
                            }))
                            .on_action(cx.listener(|this, _: &CursorFirst, _, cx| {
                                this.move_sidebar_cursor(isize::MIN, cx);
                            }))
                            .on_action(cx.listener(|this, _: &CursorLast, _, cx| {
                                this.move_sidebar_cursor(isize::MAX, cx);
                            }))
                            .on_action(cx.listener(|this, _: &CursorLeft, _, cx| {
                                this.sidebar_left_right(false, cx);
                            }))
                            .on_action(cx.listener(|this, _: &CursorRight, _, cx| {
                                this.sidebar_left_right(true, cx);
                            }))
                            .on_action(cx.listener(|this, _: &Activate, window, cx| {
                                this.activate_sidebar_row(true, window, cx);
                            }))
                            .on_action(cx.listener(|this, _: &Select, window, cx| {
                                this.activate_sidebar_row(false, window, cx);
                            }))
                            .on_action(cx.listener(|this, _: &FocusFilter, window, cx| {
                                if this.sidebar_keys.selection.is_multiple() {
                                    this.sidebar_keys.selection.clear();
                                    cx.notify();
                                } else {
                                    this.filter.focus_handle(cx).focus(window, cx);
                                }
                            }))
                            .on_action(cx.listener(|this, _: &ExtendUp, _, cx| {
                                this.extend_sidebar_cursor(-1, cx);
                            }))
                            .on_action(cx.listener(|this, _: &ExtendDown, _, cx| {
                                this.extend_sidebar_cursor(1, cx);
                            }))
                            .on_action(cx.listener(|this, _: &TogglePick, _, cx| {
                                let keys = &mut this.sidebar_keys;
                                if let Some(picked) =
                                    keys.cursor_ix().and_then(|ix| keys.rows[ix].kind.picked())
                                {
                                    keys.selection.toggle(picked);
                                    cx.notify();
                                }
                            }))
                            .on_action(cx.listener(|this, _: &PickAll, _, cx| {
                                let order = this.picked_order();
                                this.sidebar_keys.selection.set(order);
                                cx.notify();
                            }))
                            .children(
                                elements
                                    .into_iter()
                                    .map(|element| div().flex_none().child(element)),
                            ),
                    )
                    .child(Scrollbar::vertical(&scroll)),
            )
            .children(self.render_pick_bar(cx))
    }

    /// The refs of the rows shown, in order: what Shift picks across.
    fn picked_order(&self) -> Vec<PickedRef> {
        self.sidebar_keys
            .rows
            .iter()
            .filter_map(|row| row.kind.picked())
            .collect()
    }

    /// A click on a ref's row. With Ctrl (Cmd) or Shift it only changes the picked refs
    /// and returns true; a plain click picks this ref alone and the row goes on to do what
    /// it does.
    fn pick_clicked(
        &mut self,
        kind: &RowKind,
        id: &SharedString,
        event: &ClickEvent,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(picked) = kind.picked() else {
            return false;
        };
        self.sidebar_keys.cursor = Some(id.clone());
        cx.notify();
        let modifiers = event.modifiers();
        if modifiers.secondary(cx) {
            self.sidebar_keys.selection.toggle(picked);
            true
        } else if modifiers.shift {
            let order = self.picked_order();
            self.sidebar_keys.selection.extend(&order, picked);
            true
        } else {
            if event.click_count() == 1 {
                self.sidebar_keys.selection.click(picked);
            }
            false
        }
    }

    /// Shift+Up and Shift+Down: moves the cursor and picks the refs from where the
    /// picking started to the cursor.
    fn extend_sidebar_cursor(&mut self, delta: isize, cx: &mut Context<Self>) {
        let keys = &mut self.sidebar_keys;
        if keys.selection.len() == 0
            && let Some(from) = keys.cursor_ix().and_then(|ix| keys.rows[ix].kind.picked())
        {
            keys.selection.click(from);
        }
        self.move_sidebar_cursor(delta, cx);
        let keys = &self.sidebar_keys;
        if let Some(to) = keys.cursor_ix().and_then(|ix| keys.rows[ix].kind.picked()) {
            let order = self.picked_order();
            self.sidebar_keys.selection.extend(&order, to);
            cx.notify();
        }
    }

    /// Whether a right click on the row of `picked` opens the bulk menu: it is one of
    /// several picked refs.
    fn bulk_menu_for(view: &Entity<RepoView>, picked: &PickedRef, cx: &gpui_kit::App) -> bool {
        let selection = &view.read(cx).sidebar_keys.selection;
        selection.is_multiple() && selection.contains(picked)
    }

    /// Every row of the sidebar, in the order drawn.
    fn sidebar_rows(&self, cx: &mut Context<Self>) -> SidebarOut {
        let filter = self.filter.read(cx).value().to_lowercase();
        let mut out = SidebarOut::default();
        if let Some(refs) = self.refs.clone() {
            if refs.state != RepoState::Clean {
                out.plain(self.render_state_banner(refs.state, cx));
            }
            self.branches_section(&refs, &filter, &mut out, cx);
            self.remotes_section(&refs, &filter, &mut out, cx);
            self.tags_section(&refs, &filter, &mut out, cx);
            self.stashes_section(&refs, &mut out, cx);
            self.submodules_section(&refs, &filter, &mut out, cx);
            self.worktrees_section(&refs, &filter, &mut out, cx);
        }
        out
    }

    /// Down from the filter: the cursor (on the first row the first time) takes the focus.
    fn focus_sidebar_rows(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let keys = &mut self.sidebar_keys;
        if keys.rows.is_empty() {
            return;
        }
        if keys.cursor_ix().is_none() {
            keys.cursor = Some(keys.rows[0].id.clone());
        }
        keys.focus.focus(window, cx);
        self.scroll_to_sidebar_cursor();
        cx.notify();
    }

    /// Moves the cursor `delta` rows; `isize::MIN` and `isize::MAX` go to the ends.
    fn move_sidebar_cursor(&mut self, delta: isize, cx: &mut Context<Self>) {
        let keys = &mut self.sidebar_keys;
        let len = keys.rows.len();
        let target = match delta {
            isize::MIN => (len > 0).then_some(0),
            isize::MAX => len.checked_sub(1),
            _ => crate::ref_tree::nav_step(len, keys.cursor_ix(), delta),
        };
        if let Some(ix) = target.filter(|ix| *ix < len) {
            keys.cursor = Some(keys.rows[ix].id.clone());
            self.scroll_to_sidebar_cursor();
            cx.notify();
        }
    }

    /// Left closes the cursor's section, remote or folder, or moves to the row it is in;
    /// Right opens it, or moves to its first row.
    fn sidebar_left_right(&mut self, right: bool, cx: &mut Context<Self>) {
        let keys = &self.sidebar_keys;
        let Some(ix) = keys.cursor_ix() else {
            return;
        };
        let nav: Vec<NavRow> = keys.rows.iter().map(|row| row.nav).collect();
        let step = if right {
            crate::ref_tree::nav_right(&nav, ix)
        } else {
            crate::ref_tree::nav_left(&nav, ix)
        };
        match step {
            NavMove::Collapse | NavMove::Expand => {
                let kind = keys.rows[ix].kind.clone();
                self.toggle_sidebar_row(&kind);
            }
            NavMove::Select(target) => {
                self.sidebar_keys.cursor = Some(keys.rows[target].id.clone());
                self.scroll_to_sidebar_cursor();
            }
            NavMove::Stay => return,
        }
        cx.notify();
    }

    /// Opens or closes a section, remote or folder.
    fn toggle_sidebar_row(&mut self, kind: &RowKind) {
        match kind {
            RowKind::Section(section) => {
                if let Some(ix) = self.collapsed.iter().position(|s| s == section) {
                    self.collapsed.remove(ix);
                } else {
                    self.collapsed.push(*section);
                }
            }
            RowKind::Folder(key) => toggle(&mut self.expanded_folders, key),
            RowKind::Remote(name) => toggle(&mut self.collapsed_remotes, name),
            _ => {}
        }
    }

    /// Enter (`double`) does what a double click on the cursor's row does, Space what a
    /// click does.
    fn activate_sidebar_row(&mut self, double: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ix) = self.sidebar_keys.cursor_ix() else {
            return;
        };
        let kind = self.sidebar_keys.rows[ix].kind.clone();
        if !double && let Some(picked) = kind.picked() {
            self.sidebar_keys.selection.click(picked);
        }
        match kind {
            RowKind::Section(_) | RowKind::Folder(_) | RowKind::Remote(_) => {
                self.toggle_sidebar_row(&kind);
                cx.notify();
            }
            RowKind::Branch {
                name,
                commit,
                is_head,
            } => {
                if !double {
                    self.reveal(commit, cx);
                } else if !is_head {
                    self.run(Operation::Checkout { target: name }, window, cx);
                }
            }
            RowKind::RemoteBranch {
                remote,
                name,
                commit,
            } => {
                if double {
                    let target = format!("{remote}/{name}");
                    self.run(Operation::Checkout { target }, window, cx);
                } else {
                    self.reveal(commit, cx);
                }
            }
            RowKind::Tag { commit, .. } | RowKind::Commit(commit) => self.reveal(commit, cx),
            RowKind::Submodule(path) => {
                if double {
                    cx.emit(RepoViewEvent::Open(path));
                }
            }
            RowKind::Worktree { path, inert } => {
                if double && !inert {
                    cx.emit(RepoViewEvent::Switch(path));
                }
            }
        }
    }

    fn scroll_to_sidebar_cursor(&self) {
        let keys = &self.sidebar_keys;
        if let Some(ix) = keys.cursor_ix() {
            keys.scroll.scroll_to_item(keys.rows[ix].element);
        }
    }

    /// Whether the cursor is on the row `id` while the rows have the focus, and so draws
    /// as the cursor and holds the focus.
    fn sidebar_cursor_on(&self, id: &SharedString) -> bool {
        self.sidebar_keys.focused && self.sidebar_keys.cursor.as_ref() == Some(id)
    }

    /// A section header with its context menu.
    fn section_header_with_menu(
        &self,
        section: Section,
        title: String,
        count: usize,
        menu: impl Fn(PopupMenu, &Entity<RepoView>) -> PopupMenu + 'static,
        cx: &mut Context<Self>,
    ) -> BuiltRow {
        let view = cx.entity();
        let mut row = self.section_header(section, title, count, cx);
        row.element = div()
            .child(row.element)
            .context_menu(move |popup, _, _| menu(popup, &view))
            .into_any_element();
        row
    }

    /// Pushes the rows of a folder tree: folders as folder rows, items through `item`.
    fn push_tree<'a, T>(
        &self,
        out: &mut SidebarOut,
        tree: Vec<TreeRow<'a, T>>,
        cx: &mut Context<Self>,
        mut item: impl FnMut(&Self, &'a T, &'a str, usize, &mut Context<Self>) -> BuiltRow,
    ) {
        for tree_row in tree {
            out.push(match tree_row {
                TreeRow::Folder {
                    key,
                    name,
                    depth,
                    expanded,
                    count,
                } => self.folder_row(key, name, depth, expanded, count, cx),
                TreeRow::Item {
                    item: it,
                    label,
                    depth,
                } => item(self, it, label, depth, cx),
            });
        }
    }

    /// The local branches: pinned ones first, then the rest in folders.
    fn branches_section(
        &self,
        refs: &RefsSnapshot,
        filter: &str,
        out: &mut SidebarOut,
        cx: &mut Context<Self>,
    ) {
        let branches: Vec<_> = refs
            .branches
            .iter()
            .filter(|b| matches_filter(filter, &b.name))
            .collect();
        out.push(self.section_header_with_menu(
            Section::Branches,
            fl!("sidebar-branches"),
            branches.len(),
            branches_header_menu,
            cx,
        ));
        if self.collapsed.contains(&Section::Branches) {
            return;
        }
        // Pinned branches come first, by their full name, outside the folders.
        let marks = branch_view(&self.handle.path, cx);
        let (pinned, rest): (Vec<_>, Vec<_>) = branches
            .iter()
            .copied()
            .partition(|b| marks.has(BranchMark::Pinned, &local_ref(&b.name)));
        let tree = crate::ref_tree::rows(
            &rest,
            |b| b.name.as_str(),
            "branch",
            1,
            !filter.is_empty(),
            |key| self.expanded_folders.contains(key),
        );
        for branch in &pinned {
            out.push(self.branch_row(branch, branch.name.clone(), 1, &marks, cx));
        }
        self.push_tree(out, tree, cx, |this, branch, label, depth, cx| {
            this.branch_row(branch, label.to_owned(), depth, &marks, cx)
        });
    }

    /// The remotes, each with its branches in folders.
    fn remotes_section(
        &self,
        refs: &RefsSnapshot,
        filter: &str,
        out: &mut SidebarOut,
        cx: &mut Context<Self>,
    ) {
        out.push(self.section_header_with_menu(
            Section::Remotes,
            fl!("sidebar-remotes"),
            refs.remotes.len(),
            |menu, view| {
                let view = view.clone();
                menu.item(PopupMenuItem::new(fl!("menu-remote-add")).on_click(
                    move |_, window, cx| {
                        view.update(cx, |this, cx| this.add_remote(window, cx));
                    },
                ))
            },
            cx,
        ));
        if self.collapsed.contains(&Section::Remotes) {
            return;
        }
        for remote in &refs.remotes {
            let remote_branches: Vec<_> = refs
                .remote_branches
                .iter()
                .filter(|b| b.remote == remote.name)
                .filter(|b| matches_filter(filter, &format!("{}/{}", b.remote, b.name)))
                .collect();
            // A filter shows the matches even in a collapsed remote, as in folders.
            let expanded = !filter.is_empty() || !self.collapsed_remotes.contains(&remote.name);
            out.push(self.remote_row(remote, remote_branches.len(), expanded, cx));
            if !expanded {
                continue;
            }
            let tree = crate::ref_tree::rows(
                &remote_branches,
                |b| b.name.as_str(),
                &format!("remote-{}", remote.name),
                2,
                !filter.is_empty(),
                |key| self.expanded_folders.contains(key),
            );
            self.push_tree(out, tree, cx, |this, branch, label, depth, cx| {
                this.remote_branch_row(branch, label, depth, cx)
            });
        }
    }

    /// A remote in the sidebar: a click folds its branches, a dropped branch pushes there.
    fn remote_row(
        &self,
        remote: &tenon_model::RemoteInfo,
        branch_count: usize,
        expanded: bool,
        cx: &mut Context<Self>,
    ) -> BuiltRow {
        let target = remote.name.clone();
        let toggle = remote.name.clone();
        let id: SharedString = format!("remote-{}", remote.name).into();
        let row = self
            .ref_row(
                id.clone(),
                Ph::Cloud,
                remote.name.clone(),
                branch_count.to_string(),
                false,
                1,
                cx,
            )
            .role(Role::TreeItem)
            .aria_expanded(expanded)
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                if !this.collapsed_remotes.remove(&toggle) {
                    this.collapsed_remotes.insert(toggle.clone());
                }
                cx.notify();
            }))
            .drag_over::<DraggedBranch>(|style, _, _, cx| style.bg(cx.theme().drop_target))
            .on_drop(cx.listener(move |this, drag: &DraggedBranch, window, cx| {
                this.branch_dropped(&drag.0, DropTarget::Remote(target.clone()), window, cx)
            }));
        let view = cx.entity();
        let menu_remote = remote.clone();
        BuiltRow {
            id,
            depth: 1,
            expanded: Some(expanded),
            kind: RowKind::Remote(remote.name.clone()),
            element: div()
                .child(row.test_support())
                .context_menu(move |menu, _, cx| remote_menu(menu, &view, &menu_remote, cx))
                .into_any_element(),
        }
    }

    /// A remote branch: a click shows its commit, a double click checks it out.
    fn remote_branch_row(
        &self,
        branch: &tenon_model::RemoteBranchInfo,
        label: &str,
        depth: usize,
        cx: &mut Context<Self>,
    ) -> BuiltRow {
        let full = format!("{}/{}", branch.remote, branch.name);
        let target = full.clone();
        let commit = branch.target.clone();
        let menu_remote = branch.remote.clone();
        let menu_branch = branch.name.clone();
        let id: SharedString = format!("remote-branch-{full}").into();
        let kind = RowKind::RemoteBranch {
            remote: branch.remote.clone(),
            name: branch.name.clone(),
            commit: commit.clone(),
        };
        let (click_kind, click_id) = (kind.clone(), id.clone());
        let picked = kind.picked();
        let row = self
            .ref_row(
                id.clone(),
                Ph::GitBranch,
                label.to_owned(),
                String::new(),
                false,
                depth,
                cx,
            )
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                if this.pick_clicked(&click_kind, &click_id, event, cx) {
                    return;
                }
                if event.click_count() == 1 {
                    this.reveal(commit.clone(), cx);
                } else {
                    this.run(
                        Operation::Checkout {
                            target: target.clone(),
                        },
                        window,
                        cx,
                    );
                }
            }));
        let view = cx.entity();
        BuiltRow {
            id,
            depth,
            expanded: None,
            kind,
            element: div()
                .child(row.test_support())
                .context_menu(move |menu, window, cx| {
                    if let Some(picked) = &picked
                        && Self::bulk_menu_for(&view, picked, cx)
                    {
                        return super::bulk::bulk_menu(menu, &view, window, cx);
                    }
                    remote_branch_menu(menu, &view, &menu_remote, &menu_branch, cx)
                })
                .into_any_element(),
        }
    }

    fn tags_section(
        &self,
        refs: &RefsSnapshot,
        filter: &str,
        out: &mut SidebarOut,
        cx: &mut Context<Self>,
    ) {
        // A repository without tags has no use for the section.
        if refs.tags.is_empty() {
            return;
        }
        let tags: Vec<_> = refs
            .tags
            .iter()
            .filter(|t| matches_filter(filter, &t.name))
            .collect();
        out.push(self.section_header(Section::Tags, fl!("sidebar-tags"), tags.len(), cx));
        // A filter shows its matches even while the section is closed.
        if self.collapsed.contains(&Section::Tags) && filter.is_empty() {
            return;
        }
        let remotes: Vec<String> = refs.remotes.iter().map(|r| r.name.clone()).collect();
        for tag in tags {
            let menu_name = tag.name.clone();
            let commit = tag.target.clone();
            let id: SharedString = format!("tag-{}", tag.name).into();
            let kind = RowKind::Tag {
                name: tag.name.clone(),
                commit: commit.clone(),
            };
            let (click_kind, click_id) = (kind.clone(), id.clone());
            let picked = PickedRef::Tag(tag.name.clone());
            let row = self
                .ref_row(
                    id.clone(),
                    Ph::Tag,
                    tag.name.clone(),
                    String::new(),
                    false,
                    1,
                    cx,
                )
                .when(crate::commits::tag_local_only(tag), |row| {
                    row.text_color(local_only_text(cx))
                        .child(local_only_mark(format!("{id}-local"), cx))
                })
                .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                    if !this.pick_clicked(&click_kind, &click_id, event, cx) {
                        this.reveal(commit.clone(), cx);
                    }
                }));
            let view = cx.entity();
            let remotes = remotes.clone();
            out.push(BuiltRow {
                id,
                depth: 1,
                expanded: None,
                kind,
                element: div()
                    .child(row.test_support())
                    .context_menu(move |menu, window, cx| {
                        if Self::bulk_menu_for(&view, &picked, cx) {
                            return super::bulk::bulk_menu(menu, &view, window, cx);
                        }
                        tag_menu(menu, &view, &menu_name, &remotes)
                    })
                    .into_any_element(),
            });
        }
    }

    fn stashes_section(&self, refs: &RefsSnapshot, out: &mut SidebarOut, cx: &mut Context<Self>) {
        if refs.stashes.is_empty() {
            return;
        }
        out.push(self.section_header(
            Section::Stashes,
            fl!("sidebar-stashes"),
            refs.stashes.len(),
            cx,
        ));
        if self.collapsed.contains(&Section::Stashes) {
            return;
        }
        for stash in &refs.stashes {
            let index = stash.index;
            let commit = stash.id.clone();
            let id: SharedString = format!("stash-{}", stash.id).into();
            let kind = RowKind::Commit(commit.clone());
            let row = self
                .ref_row(
                    id.clone(),
                    Ph::Archive,
                    stash.message.clone(),
                    String::new(),
                    false,
                    1,
                    cx,
                )
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.reveal(commit.clone(), cx);
                }));
            let view = cx.entity();
            out.push(BuiltRow {
                id,
                depth: 1,
                expanded: None,
                kind,
                element: div()
                    .child(row.test_support())
                    .context_menu(move |menu, _, _| stash_menu(menu, &view, index))
                    .into_any_element(),
            });
        }
    }

    /// The section only exists in repositories with submodules.
    fn submodules_section(
        &self,
        refs: &RefsSnapshot,
        filter: &str,
        out: &mut SidebarOut,
        cx: &mut Context<Self>,
    ) {
        if refs.submodules.is_empty() {
            return;
        }
        let submodules: Vec<_> = refs
            .submodules
            .iter()
            .filter(|s| matches_filter(filter, &s.path))
            .collect();
        out.push(self.section_header_with_menu(
            Section::Submodules,
            fl!("sidebar-submodules"),
            submodules.len(),
            submodules_menu,
            cx,
        ));
        if self.collapsed.contains(&Section::Submodules) {
            return;
        }
        for submodule in submodules {
            out.push(self.submodule_row(submodule, cx));
        }
    }

    /// A submodule: a double click opens it in a tab.
    fn submodule_row(
        &self,
        submodule: &tenon_model::SubmoduleInfo,
        cx: &mut Context<Self>,
    ) -> BuiltRow {
        let suffix = if submodule.checked_out.is_none() {
            fl!("submodule-not-initialized")
        } else if submodule.is_modified() {
            fl!("submodule-modified")
        } else {
            String::new()
        };
        let path = submodule_path(&self.handle.path, &submodule.path);
        let open_path = path.clone();
        let id: SharedString = format!("submodule-{}", submodule.path).into();
        let kind = RowKind::Submodule(path.clone());
        let row = self
            .ref_row(
                id.clone(),
                Ph::Package,
                submodule.path.clone(),
                suffix,
                false,
                1,
                cx,
            )
            .on_click(cx.listener(move |_, event: &ClickEvent, _, cx| {
                if event.click_count() == 2 {
                    cx.emit(RepoViewEvent::Open(open_path.clone()));
                }
            }));
        let view = cx.entity();
        let relative = submodule.path.clone();
        BuiltRow {
            id,
            depth: 1,
            expanded: None,
            kind,
            element: div()
                .child(row.test_support())
                .context_menu(move |menu, _, _| submodule_menu(menu, &view, &path, &relative))
                .into_any_element(),
        }
    }

    /// Only once there is more than the main worktree, so most repositories never see
    /// the section; "New worktree…" lives in the branch menus too.
    fn worktrees_section(
        &self,
        refs: &RefsSnapshot,
        filter: &str,
        out: &mut SidebarOut,
        cx: &mut Context<Self>,
    ) {
        if refs.worktrees.len() <= 1 {
            return;
        }
        let worktrees: Vec<_> = refs
            .worktrees
            .iter()
            .filter(|w| {
                matches_filter(filter, &w.path)
                    || w.branch
                        .as_deref()
                        .is_some_and(|b| matches_filter(filter, b))
            })
            .collect();
        out.push(self.section_header_with_menu(
            Section::Worktrees,
            fl!("sidebar-worktrees"),
            worktrees.len(),
            worktrees_header_menu,
            cx,
        ));
        if self.collapsed.contains(&Section::Worktrees) {
            return;
        }
        for worktree in worktrees {
            out.push(self.worktree_row(worktree, cx));
        }
    }

    /// A worktree: a double click opens it in a tab.
    fn worktree_row(
        &self,
        worktree: &tenon_model::WorktreeInfo,
        cx: &mut Context<Self>,
    ) -> BuiltRow {
        let name = worktree
            .path
            .rsplit(['/', '\\'])
            .find(|part| !part.is_empty())
            .unwrap_or(&worktree.path)
            .to_owned();
        let suffix = match (&worktree.branch, &worktree.head) {
            _ if worktree.missing => fl!("worktree-missing"),
            (Some(branch), _) => branch.clone(),
            (None, Some(head)) => head.short(7).to_owned(),
            (None, None) => String::new(),
        };
        let ui_path = crate::paths::from_backend(self.handle.distro.as_deref(), &worktree.path);
        let open_path = ui_path.clone();
        let is_current = worktree.is_current;
        let missing = worktree.missing;
        let id: SharedString = format!("worktree-{}", worktree.path).into();
        let kind = RowKind::Worktree {
            path: ui_path.clone(),
            inert: is_current || missing,
        };
        let row = self
            .ref_row(
                id.clone(),
                if is_current {
                    Ph::Check
                } else if missing {
                    Ph::FolderDashed
                } else if worktree.locked {
                    Ph::FolderLock
                } else {
                    Ph::FolderNotch
                },
                name,
                suffix,
                is_current,
                1,
                cx,
            )
            .on_click(cx.listener(move |_, event: &ClickEvent, _, cx| {
                if event.click_count() == 2 && !is_current && !missing {
                    cx.emit(RepoViewEvent::Switch(open_path.clone()));
                }
            }));
        let view = cx.entity();
        let menu_worktree = worktree.clone();
        BuiltRow {
            id,
            depth: 1,
            expanded: None,
            kind,
            element: div()
                .child(row.test_support())
                .context_menu(move |menu, _, _| {
                    worktree_menu(menu, &view, &menu_worktree, &ui_path)
                })
                .into_any_element(),
        }
    }

    fn section_header(
        &self,
        section: Section,
        title: String,
        count: usize,
        cx: &mut Context<Self>,
    ) -> BuiltRow {
        let theme = cx.theme().clone();
        let collapsed = self.collapsed.contains(&section);
        let empty = count == 0;
        let id: SharedString = format!("section-{section:?}").into();
        let cursor = self.sidebar_cursor_on(&id);
        let element = h_flex()
            .id(ElementId::Name(id.clone()))
            .test_support()
            .role(Role::TreeItem)
            .aria_label(title.clone())
            .when(!empty, |this| this.aria_expanded(!collapsed))
            .when(cursor, |this| {
                this.track_focus(&self.sidebar_keys.focus)
                    .aria_selected(true)
                    .rounded(theme.radius)
                    .bg(theme.list_active)
            })
            .mt_2()
            .mx_1()
            .h_6()
            .px_1()
            .gap_1()
            .text_xs()
            .font_medium()
            .text_color(theme.muted_foreground)
            // An empty section has nothing to open: no caret (its slot stays) and a quieter
            // title.
            .when(empty, |this| this.opacity(0.6))
            .child(div().flex_none().size_3p5().when(!empty, |this| {
                this.child(
                    Icon::new(if collapsed {
                        Ph::CaretRight
                    } else {
                        Ph::CaretDown
                    })
                    .size_3p5(),
                )
            }))
            .child(div().flex_1().child(title))
            // A closed section always says how much it holds.
            .when(
                count > 0 && (collapsed || crate::ui::diff_settings::get(cx).sidebar_counts),
                |this| this.child(count.to_string()),
            )
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                if let Some(ix) = this.collapsed.iter().position(|s| *s == section) {
                    this.collapsed.remove(ix);
                } else {
                    this.collapsed.push(section);
                }
                cx.notify();
            }))
            .into_any_element();
        BuiltRow {
            id,
            depth: 0,
            expanded: (!empty).then_some(!collapsed),
            kind: RowKind::Section(section),
            element,
        }
    }

    /// A branch folder; a click opens or closes it.
    fn folder_row(
        &self,
        key: String,
        name: &str,
        depth: usize,
        expanded: bool,
        count: usize,
        cx: &mut Context<Self>,
    ) -> BuiltRow {
        let id: SharedString = format!("folder-{key}").into();
        let kind = RowKind::Folder(key.clone());
        let element = self
            .ref_row(
                id.clone(),
                if expanded { Ph::FolderOpen } else { Ph::Folder },
                name.to_owned(),
                count.to_string(),
                false,
                depth,
                cx,
            )
            .role(Role::TreeItem)
            .aria_expanded(expanded)
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                if !this.expanded_folders.remove(&key) {
                    this.expanded_folders.insert(key.clone());
                }
                cx.notify();
            }))
            .test_support()
            .into_any_element();
        BuiltRow {
            id,
            depth,
            expanded: Some(expanded),
            kind,
            element,
        }
    }

    /// A local branch in the sidebar, with its marks (pinned, filtered, hidden) and menu.
    fn branch_row(
        &self,
        branch: &tenon_model::BranchInfo,
        label: String,
        depth: usize,
        marks: &BranchView,
        cx: &mut Context<Self>,
    ) -> BuiltRow {
        let theme = cx.theme().clone();
        let name = branch.name.clone();
        // How far the branch is from its upstream.
        let counts = branch
            .upstream
            .as_ref()
            .map(|upstream| {
                [
                    (Ph::ArrowUp, upstream.ahead.unwrap_or(0), theme.success),
                    (Ph::ArrowDown, upstream.behind.unwrap_or(0), theme.warning),
                ]
            })
            .into_iter()
            .flatten()
            .filter(|(_, n, _)| *n > 0)
            .map(|(icon, n, color)| sync_chip(icon, n, color, &theme));
        let icon = if branch.is_head {
            Ph::Check
        } else {
            Ph::GitBranch
        };
        let full = local_ref(&name);
        let shown: Vec<Ph> = [
            (BranchMark::Pinned, Ph::PushPin),
            (BranchMark::Filtered, Ph::Funnel),
            (BranchMark::Hidden, Ph::EyeSlash),
        ]
        .into_iter()
        .filter(|(mark, _)| marks.has(*mark, &full))
        .map(|(_, icon)| icon)
        .collect();
        let is_head = branch.is_head;
        let commit = branch.target.clone();
        let menu_name = name.clone();
        let id: SharedString = format!("branch-{name}").into();
        let kind = RowKind::Branch {
            name: name.clone(),
            commit: commit.clone(),
            is_head,
        };
        let (click_kind, click_id) = (kind.clone(), id.clone());
        let picked = PickedRef::Branch(name.clone());
        let local_only = self
            .refs
            .as_ref()
            .is_some_and(|refs| !crate::commits::branch_on_remote(branch, refs));
        let row = self
            .ref_row(id.clone(), icon, label, String::new(), is_head, depth, cx)
            .when(local_only, |row| {
                row.text_color(local_only_text(cx))
                    .child(local_only_mark(format!("{id}-local"), cx))
            })
            .children(counts)
            .children(shown.into_iter().map(|icon| {
                Icon::new(icon)
                    .size_3()
                    .flex_none()
                    .text_color(theme.muted_foreground)
            }))
            .on_drag(DraggedBranch(name.clone()), move |drag, _, window, cx| {
                // The sidebar's width less the row's margins.
                let width = gpui_kit::rems(sidebar_width(cx)).to_pixels(window.rem_size())
                    - gpui_kit::px(8.);
                cx.new(|_| DragPreview {
                    name: drag.0.clone().into(),
                    icon,
                    width,
                })
            })
            .drag_over::<DraggedBranch>(|style, _, _, cx| style.bg(cx.theme().drop_target))
            .on_drop(cx.listener({
                let target = name.clone();
                move |this, drag: &DraggedBranch, window, cx| {
                    this.branch_dropped(&drag.0, DropTarget::Branch(target.clone()), window, cx)
                }
            }))
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                if this.pick_clicked(&click_kind, &click_id, event, cx) {
                    return;
                }
                if event.click_count() == 1 {
                    this.reveal(commit.clone(), cx);
                } else if !is_head {
                    this.run(
                        Operation::Checkout {
                            target: name.clone(),
                        },
                        window,
                        cx,
                    );
                }
            }));
        let view = cx.entity();
        BuiltRow {
            id,
            depth,
            expanded: None,
            kind,
            element: div()
                .child(row.test_support())
                .context_menu(move |menu, window, cx| {
                    if Self::bulk_menu_for(&view, &picked, cx) {
                        return super::bulk::bulk_menu(menu, &view, window, cx);
                    }
                    branch_menu(menu, &view, &menu_name, is_head, window, cx)
                })
                .into_any_element(),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn ref_row(
        &self,
        id: SharedString,
        icon: Ph,
        label: String,
        suffix: String,
        emphasized: bool,
        depth: usize,
        cx: &mut Context<Self>,
    ) -> gpui_kit::Stateful<gpui_kit::Div> {
        let theme = cx.theme().clone();
        // Only names too long for the sidebar get a tooltip; a short one would just cover
        // the rows below.
        let tooltip: Option<SharedString> =
            (label.chars().count() + 2 * depth > 30).then(|| label.clone().into());
        let cursor = self.sidebar_cursor_on(&id);
        let selection = &self.sidebar_keys.selection;
        let picked = selection
            .picked()
            .iter()
            .any(|picked| row_id(picked) == id.as_ref());
        // Among several picked rows, the cursor is the one with the ring.
        let ring = cursor && selection.is_multiple();
        h_flex()
            .id(ElementId::Name(id))
            .role(Role::ListItem)
            .aria_label(label.clone())
            // The keyboard's cursor holds the focus while the rows have it, so a screen
            // reader names the row and Shift+F10 opens its menu.
            .when(cursor, |this| {
                this.track_focus(&self.sidebar_keys.focus)
                    .aria_selected(true)
                    .bg(theme.list_active)
            })
            .when(picked, |this| {
                this.aria_selected(true).bg(theme.list_active)
            })
            .when(ring, |this| this.border_1().border_color(theme.ring))
            .mx_1()
            .h_6()
            .pr_2()
            .pl_1()
            .gap_1p5()
            .rounded(theme.radius)
            .text_sm()
            .when(!cursor && !picked, |this| {
                this.hover(|this| this.bg(theme.list_hover))
            })
            .when(emphasized, |this| this.font_medium())
            // One `w_4` column per level below the first, with a guide line, as in the file
            // trees.
            .child(crate::ui::local_changes::indent_guides(
                depth.saturating_sub(1),
                theme.border,
            ))
            .child(Icon::new(icon).size_3p5().text_color(if emphasized {
                theme.primary
            } else {
                theme.muted_foreground
            }))
            .child(div().flex_1().min_w_0().truncate().child(label))
            .when(!suffix.is_empty(), |this| {
                // At most half the row, so a long suffix (a worktree's branch) never
                // squeezes the name away.
                this.child(
                    div()
                        .flex_shrink(1.)
                        .min_w_0()
                        .max_w_1_2()
                        .truncate()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(suffix),
                )
            })
            .when_some(tooltip, |this, tooltip| {
                this.tooltip(move |window, cx| Tooltip::new(tooltip.clone()).build(window, cx))
            })
    }

    fn render_state_banner(&self, state: RepoState, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let label = match state {
            RepoState::Merging => fl!("state-merging"),
            RepoState::Rebasing => fl!("state-rebasing"),
            RepoState::CherryPicking => fl!("state-cherry-picking"),
            RepoState::Reverting => fl!("state-reverting"),
            RepoState::Bisecting => fl!("state-bisecting"),
            RepoState::ApplyingPatches => fl!("state-applying-patches"),
            RepoState::Clean => return div().into_any_element(),
        };
        let can_continue = !matches!(state, RepoState::Bisecting);
        // What to do next: resolve conflicts, or (a rebase stopped without any) amend the
        // commit it stopped at.
        let conflicted = self.status.entries.iter().any(|entry| {
            matches!(entry.unstaged, Some(FileChange::Conflicted(_)))
                || matches!(entry.staged, Some(FileChange::Conflicted(_)))
        });
        let hint = if conflicted {
            Some(fl!("state-hint-conflicts"))
        } else if state == RepoState::Rebasing {
            self.refs
                .as_ref()
                .and_then(|refs| refs.head_commit.as_ref())
                .map(|id| fl!("state-hint-rebase-stopped", commit = id.short(7)))
        } else {
            None
        };
        v_flex()
            .m_2()
            .p_2()
            .gap_2()
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.warning)
            .text_sm()
            .child(
                h_flex()
                    .gap_1p5()
                    .child(Icon::new(Ph::Warning).size_4().text_color(theme.warning))
                    .child(label),
            )
            .children(hint.map(|hint| {
                div()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(hint)
            }))
            .child(
                h_flex()
                    .gap_1()
                    .when(can_continue, |this| {
                        this.child(
                            Button::new("state-continue")
                                .xsmall()
                                .outline()
                                .label(fl!("state-continue"))
                                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                                    this.run(Operation::Continue, window, cx)
                                })),
                        )
                    })
                    .child(
                        Button::new("state-abort")
                            .xsmall()
                            .ghost()
                            .label(fl!("state-abort"))
                            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                                this.run(Operation::Abort, window, cx)
                            })),
                    ),
            )
            .into_any_element()
    }
}

/// The path of submodule `relative` (with `/`) inside the repository at `repo`, in the
/// syntax of `repo`.
pub(super) fn submodule_path(repo: &str, relative: &str) -> String {
    if repo.contains('\\') {
        crate::paths::join(repo, &relative.replace('/', "\\"))
    } else {
        crate::paths::join(repo, relative)
    }
}

/// Takes `item` out of `set`, or puts it in.
fn toggle(set: &mut std::collections::HashSet<String>, item: &str) {
    if !set.remove(item) {
        set.insert(item.to_owned());
    }
}

/// Whether `name` shows with the sidebar filter (already lower case); everything does
/// while it is empty.
fn matches_filter(filter: &str, name: &str) -> bool {
    filter.is_empty() || name.to_lowercase().contains(filter)
}

/// The faded color of the name of a branch or tag that no remote has.
fn local_only_text(cx: &gpui_kit::App) -> gpui_kit::Hsla {
    cx.theme()
        .foreground
        .opacity(crate::ui::style::LOCAL_ONLY_OPACITY)
}

/// The crossed-out cloud after the name of a branch or tag that no remote has.
fn local_only_mark(id: String, cx: &gpui_kit::App) -> impl IntoElement {
    let theme = cx.theme();
    div()
        .id(ElementId::Name(id.into()))
        .flex_none()
        .opacity(crate::ui::style::LOCAL_ONLY_OPACITY)
        .child(
            Icon::new(Ph::CloudSlash)
                .size_3()
                .text_color(theme.muted_foreground),
        )
        .tooltip(|window, cx| Tooltip::new(fl!("sidebar-local-only")).build(window, cx))
}
