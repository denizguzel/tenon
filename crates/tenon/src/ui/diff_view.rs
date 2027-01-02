//! The one diff component: every diff in the window (Local Changes, History's Changes
//! tab, file history, Compare) is drawn by [`diff`] with the shared preferences applied,
//! and offers the same [`toolbar`]: previous/next change, whitespace, context lines,
//! entire file, wrapping and side by side. The options live in [`diff_settings`], so a
//! change in one view shows in all of them. [`keyboard`] adds the keyboard's line cursor
//! ([`DiffKeys`]).

use std::cell::RefCell;
use std::rc::Rc;

use gpui_kit::component::{
    ActiveTheme as _,
    diff::{
        Diff, DiffEvent, DiffFile, DiffFileStatus, DiffLinePosition, DiffLineRange, DiffMode,
        DiffSide, DiffState,
    },
    h_flex,
};
use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Div, ElementId, Entity, Focusable as _,
    InteractiveElement as _, IntoElement, KeyBinding, ParentElement as _, Pixels, Stateful,
    Styled as _, Window, canvas, div, prelude::FluentBuilder as _, px,
};
use tenon_backend::Backend;
use tenon_kit::chrome::ToolbarSeparator;
use tenon_kit::code::{CodeMetrics, FileHeader};
use tenon_kit::foundations::tokens::height;
use tenon_model::{DiffContent, DiffOptions, DiffTarget, RepoId};

use super::preview::{self, Preview};
use super::{diff_settings, diff_syntax};
use crate::diff_cursor::{DiffLines, LineCursor};
use crate::i18n::fl;
use crate::patch::Side;

gpui_kit::actions!(
    tenon_diff,
    [
        /// The line cursor one line up.
        LineUp,
        /// The line cursor one line down.
        LineDown,
        /// The line selection one line further up.
        ExtendUp,
        /// The line selection one line further down.
        ExtendDown,
        /// The line cursor a page up.
        PageUp,
        /// The line cursor a page down.
        PageDown,
        /// The line cursor on the first line.
        FirstLine,
        /// The line cursor on the last line.
        LastLine,
        /// The line cursor on the next hunk's first change.
        NextChange,
        /// The line cursor on the previous hunk's first change.
        PreviousChange,
    ]
);

/// The key context of the kit's diff body, which holds the focus.
pub(super) const KEY_CONTEXT: &str = "Diff";

/// The diff's keys. Bound after the kit's own (`gpui_kit::init`), so they win over its
/// scrolling keys; a view without [`keyboard`] leaves the actions unhandled and the kit's
/// keys work as before.
pub(super) fn key_bindings() -> Vec<KeyBinding> {
    let context = Some(KEY_CONTEXT);
    vec![
        KeyBinding::new("up", LineUp, context),
        KeyBinding::new("down", LineDown, context),
        KeyBinding::new("shift-up", ExtendUp, context),
        KeyBinding::new("shift-down", ExtendDown, context),
        KeyBinding::new("pageup", PageUp, context),
        KeyBinding::new("pagedown", PageDown, context),
        KeyBinding::new("home", FirstLine, context),
        KeyBinding::new("end", LastLine, context),
        KeyBinding::new("f7", NextChange, context),
        KeyBinding::new("shift-f7", PreviousChange, context),
    ]
}

/// A diff of `state` with the preferences applied: change signs, syntax highlighting
/// and wrapping. File headers are hidden; the views name the file themselves.
pub(super) fn diff(state: &Entity<DiffState>, cx: &App) -> Diff {
    let preferences = diff_settings::get(cx);
    let toggle_state = state.clone();
    Diff::new(state)
        .change_indicator(diff_settings::change_indicator(cx))
        .syntax_highlight(preferences.syntax_highlight)
        .soft_wrap(preferences.wrap_lines)
        .header_visible(false)
        // Views with several files show the headers; the whole row opens and folds its
        // file, not only the kit's chevron.
        .render_header(move |file, _, cx| file_header(file, &toggle_state, cx))
        .size_full()
}

/// The content of a file's header in the kit's diff, which keeps the shell (height,
/// hairline, caret): the path with its folder muted and its name strong (a rename shows
/// `old → new`), the line counts and a note. The whole row opens and folds its file.
fn file_header(file: &DiffFile, state: &Entity<DiffState>, _: &App) -> AnyElement {
    let key = file.path().clone();
    let state = state.clone();
    let mut header = FileHeader::new(
        ElementId::Name(format!("file-header:{key}").into()),
        file.path().to_string(),
    )
    .bare(true)
    .on_copy(fl!("file-header-copy-path"), {
        let path = file.path().to_string();
        move |_, window, cx| crate::ui::copy_to_clipboard(path.clone(), window, cx)
    })
    .on_toggle({
        let key = key.clone();
        move |_, _, cx| {
            state.update(cx, |state, cx| {
                let collapsed = state.is_file_collapsed(&key);
                state.set_file_collapsed(&key, !collapsed, cx);
            });
        }
    });
    if let (Some(old), Some(new)) = (file.original_path(), file.modified_path())
        && old != new
    {
        header = header.old_path(old.to_string());
    }
    // A whole file shown for reference or with conflict markers has no counts.
    if !matches!(
        file.status(),
        DiffFileStatus::Unchanged | DiffFileStatus::Conflicted
    ) {
        header = header.stats(file.additions(), file.deletions());
    }
    match file.status() {
        DiffFileStatus::Added => header = header.note(fl!("change-added")),
        DiffFileStatus::Deleted => header = header.note(fl!("change-deleted")),
        _ => {}
    }
    header.into_any_element()
}

/// The display mode the preferences ask for.
pub(super) fn mode(cx: &App) -> DiffMode {
    if diff_settings::get(cx).side_by_side {
        DiffMode::Split
    } else {
        DiffMode::Unified
    }
}

/// A new, empty diff state in the preferred mode, showing every line git supplies.
pub(super) fn new_state<V: 'static>(cx: &mut Context<V>) -> Entity<DiffState> {
    let mode = mode(cx);
    let context = diff_settings::shown_context();
    cx.new(|cx| {
        let state = DiffState::new(Vec::<DiffFile>::new(), cx)
            .with_mode(mode)
            // Diffs arrive with the whole file as context; the kit folds what is farther
            // from a change than the preference and offers "show N unchanged lines" and
            // 20 lines up or down on each fold.
            .with_context_lines(context);
        diff_syntax::with_kept_highlighters(state, cx)
    })
}

/// A patch read for the diff and its keys. Reading one takes time in a large file, so it
/// is done where the patch is loaded, off the UI thread.
pub(super) struct ParsedPatch {
    pub(super) files: Vec<DiffFile>,
    pub(super) lines: PatchLines,
}

impl ParsedPatch {
    /// Reads `patch`, the output of `git diff`; the error is for the "details" of a failure.
    pub(super) fn parse(patch: String) -> Result<Self, String> {
        let files = DiffFile::parse(&patch).map_err(|error| error.to_string())?;
        let lines = PatchLines::new(patch, diff_settings::shown_context());
        Ok(Self { files, lines })
    }
}

/// The lines the keys move over.
#[derive(Default)]
pub(super) struct PatchLines {
    /// The patch as the view loaded it, with the whole file as context.
    patch: String,
    /// The context `lines` were cut to; the lines are cut again when the preference moves.
    context: Option<usize>,
    lines: DiffLines,
}

impl PatchLines {
    /// The lines of `patch` as the diff shows them around its changes: cut to `context`
    /// lines (all of them for `None`).
    fn new(patch: String, context: Option<usize>) -> Self {
        match context {
            Some(context) => {
                let cut = crate::patch::trim_context(&patch, context);
                Self::cut(patch, Some(context), &cut)
            }
            None => {
                let lines = DiffLines::parse(&patch);
                Self {
                    patch,
                    context,
                    lines,
                }
            }
        }
    }

    /// Like [`Self::new`] where `patch` is already cut to `context`, as `cut`.
    pub(super) fn cut(patch: String, context: Option<usize>, cut: &str) -> Self {
        Self {
            patch,
            context,
            lines: DiffLines::parse(cut),
        }
    }
}

/// What a file's diff turned out to be.
pub(super) enum DiffBody {
    Text(Result<ParsedPatch, String>),
    Binary,
    TooLarge { old_size: u64, new_size: u64 },
    Unchanged,
}

/// Loads a file's diff ready to be shown. Blocking; run it on a background thread.
pub(super) fn load(
    backend: &dyn Backend,
    repo: RepoId,
    target: DiffTarget,
    options: DiffOptions,
) -> tenon_model::Result<(DiffBody, Option<Preview>)> {
    let (diff, preview) = preview::diff(backend, repo, None, target, options)?;
    let body = match diff.content {
        DiffContent::Text { patch } => DiffBody::Text(ParsedPatch::parse(patch)),
        DiffContent::Binary => DiffBody::Binary,
        DiffContent::TooLarge { old_size, new_size } => DiffBody::TooLarge { old_size, new_size },
        DiffContent::Unchanged => DiffBody::Unchanged,
    };
    Ok((body, preview))
}

/// Follows a preference change: switches the display mode in place, and returns whether
/// the diff has to be loaded again because the options git diffs with changed.
pub(super) fn follow_settings(
    state: &Entity<DiffState>,
    options: &mut DiffOptions,
    cx: &mut App,
) -> bool {
    sync_mode(state, cx);
    let current = diff_settings::options(cx);
    if current == *options {
        return false;
    }
    *options = current;
    true
}

/// Switches `state` to the preferred display mode and context if it is not in them.
pub(super) fn sync_mode(state: &Entity<DiffState>, cx: &mut App) {
    let mode = mode(cx);
    if state.read(cx).mode() != mode {
        state.update(cx, |state, cx| state.set_mode(mode, cx));
    }
    let context = diff_settings::shown_context();
    if state.read(cx).context_lines() != context {
        state.update(cx, |state, cx| state.set_context_lines(context, cx));
    }
}

/// The header row above a diff: `title` on the left, then the groups of `toolbar`, each set
/// apart by a divider.
pub(super) fn header<V: 'static>(
    title: impl IntoElement,
    toolbar: super::diff_toolbar::DiffToolbar,
    keys: &DiffKeys,
    cx: &mut Context<V>,
) -> impl IntoElement {
    let theme = cx.theme();
    let border = theme.border;
    let mut groups = h_flex().flex_none().gap_1();
    for (ix, group) in toolbar.groups(cx).into_iter().enumerate() {
        if ix > 0 {
            groups = groups.child(ToolbarSeparator);
        }
        groups = groups.child(h_flex().gap_0p5().child(group));
    }
    super::diff_toolbar::measured(
        keys,
        h_flex()
            .flex_none()
            .h(height::TOOLBAR)
            .px_2()
            .gap_2()
            .border_b_1()
            .border_color(border)
            .bg(cx.theme().background)
            .child(h_flex().flex_1().min_w_0().gap_1p5().child(title))
            .child(groups),
    )
}

/// The keyboard's line cursor over a diff, shared by the view that shows it and the
/// handlers [`keyboard`] installs. The view hands it every patch it shows
/// ([`DiffKeys::set_patch`]); the cursor is the end of the diff's line selection, so the
/// kit draws it, and the mouse and the keys work on the same selection.
#[derive(Clone, Default)]
pub(super) struct DiffKeys(Rc<RefCell<KeysState>>);

#[derive(Default)]
pub(super) struct KeysState {
    patch: PatchLines,
    cursor: Option<LineCursor>,
    /// The selection the diff showed when the keys last looked; a different one was made
    /// with the mouse and moves the cursor there.
    shown: Option<DiffLineRange>,
    /// The cursor was last placed by a key (not adopted from a mouse selection).
    by_key: bool,
    /// The diff's height and the height of one line, as last painted.
    viewport: Pixels,
    row_height: Pixels,
    /// The diff's size as last painted, to notice when it changes.
    size: gpui_kit::Size<Pixels>,
    /// The width of the header above the diff as last painted, which decides how much of
    /// the toolbar fits.
    header_width: Pixels,
    /// The change position's view, made when the toolbar is first drawn.
    nav: Option<Entity<super::diff_toolbar::DiffNav>>,
}

/// Where a key moves the cursor.
#[derive(Clone, Copy)]
enum Move {
    Step(isize),
    Page(isize),
    First,
    Last,
    Change { forward: bool },
}

fn to_side(side: DiffSide) -> Side {
    match side {
        DiffSide::Original => Side::Old,
        DiffSide::Modified => Side::New,
    }
}

fn to_diff_side(side: Side) -> DiffSide {
    match side {
        Side::Old => DiffSide::Original,
        Side::New => DiffSide::Modified,
    }
}

impl DiffKeys {
    /// A handle that does not keep the keys alive (the change position's view holds the
    /// keys it reads, which in turn hold the view).
    pub(super) fn downgrade(&self) -> std::rc::Weak<RefCell<KeysState>> {
        Rc::downgrade(&self.0)
    }

    pub(super) fn upgrade(weak: &std::rc::Weak<RefCell<KeysState>>) -> Option<Self> {
        weak.upgrade().map(Self)
    }

    /// The width of the header above the diff in pixels, 0 before it was painted.
    pub(super) fn header_width(&self) -> f32 {
        self.0.borrow().header_width.as_f32()
    }

    /// Records the header's width; a change that crosses a breakpoint of the toolbar draws
    /// the window again.
    pub(super) fn set_header_width(&self, width: Pixels, window: &mut Window) {
        let before = crate::diff_toolbar::Density::of(self.header_width());
        self.0.borrow_mut().header_width = width;
        if crate::diff_toolbar::Density::of(width.as_f32()) != before {
            window.on_next_frame(|window, _| window.refresh());
        }
    }

    /// The change position's view, made once.
    pub(super) fn nav(
        &self,
        state: &Entity<DiffState>,
        cx: &mut App,
    ) -> Entity<super::diff_toolbar::DiffNav> {
        if let Some(nav) = self.0.borrow().nav.clone() {
            return nav;
        }
        let nav = cx.new(|cx| super::diff_toolbar::DiffNav::new(state, self, cx));
        self.0.borrow_mut().nav = Some(nav.clone());
        nav
    }

    /// Which change the cursor (or the top of the view) is at, and how many there are.
    pub(super) fn position(&self, state: &DiffState) -> Option<(usize, usize)> {
        if !self.usable(state) {
            return None;
        }
        self.sync(state);
        let keys = self.0.borrow();
        let at = keys
            .cursor
            .map(|cursor| cursor.cursor)
            .or_else(|| keys.top(state))
            .unwrap_or(0);
        keys.patch.lines.change_position(at)
    }

    /// Moves the cursor to the next or previous change, as F7 and Shift+F7 do.
    pub(super) fn step_change(
        &self,
        forward: bool,
        state: &Entity<DiffState>,
        window: &mut Window,
        cx: &mut App,
    ) {
        if !self.usable(state.read(cx)) {
            return;
        }
        gpui_kit::base::TextSelection::clear(window, cx);
        state.update(cx, |state, cx| {
            self.act(Move::Change { forward }, false, state, cx)
        });
    }

    /// The diff now shows `patch` (the text the kit's files were parsed from). With `keep`
    /// (the same file again, e.g. after staging a hunk of it) a cursor placed with the keys
    /// stays at its place; [`DiffKeys::restore`] shows it again once the files are set.
    pub(super) fn set_patch(&self, patch: PatchLines, keep: bool) {
        let mut keys = self.0.borrow_mut();
        keys.patch = patch;
        keys.shown = None;
        let len = keys.patch.lines.len();
        keys.cursor = keys
            .cursor
            .filter(|_| keep && keys.by_key && len > 0)
            .map(|cursor| LineCursor::at(cursor.cursor.min(len - 1)));
    }

    /// No patch is shown.
    pub(super) fn clear(&self) {
        self.set_patch(PatchLines::default(), false);
    }

    /// Selects the cursor line again after `set_files` cleared the selection.
    pub(super) fn restore(&self, state: &mut DiffState, cx: &mut Context<DiffState>) {
        let cursor = self.0.borrow().cursor;
        if let Some(cursor) = cursor
            && self.usable(state)
        {
            self.apply(cursor, state, cx);
        }
    }

    /// The hunk (of the first file) under the cursor, or at the top of the view without
    /// one.
    pub(super) fn hunk(&self, state: &DiffState) -> Option<usize> {
        if !self.usable(state) {
            return None;
        }
        self.sync(state);
        let keys = self.0.borrow();
        let ix = keys
            .cursor
            .map(|cursor| cursor.cursor)
            .or_else(|| keys.top(state))?;
        keys.patch.lines.get(ix).map(|line| line.hunk)
    }

    /// The hunk (of the first file) under the cursor, if the keys just made `selection`.
    pub(super) fn key_hunk(&self, selection: &Option<DiffLineRange>) -> Option<usize> {
        let keys = self.0.borrow();
        let cursor = keys
            .cursor
            .filter(|_| keys.by_key && keys.shown == *selection)?;
        keys.patch.lines.get(cursor.cursor).map(|line| line.hunk)
    }

    /// Whether the patch matches the files on screen (an unreadable patch has no lines).
    fn usable(&self, state: &DiffState) -> bool {
        self.follow_context();
        let keys = self.0.borrow();
        !keys.patch.lines.is_empty() && keys.patch.lines.files() == state.files().len()
    }

    /// Cuts the lines to the context the preferences ask for now, keeping the cursor.
    fn follow_context(&self) {
        let wanted = diff_settings::shown_context();
        let mut keys = self.0.borrow_mut();
        if keys.patch.context == wanted {
            return;
        }
        let patch = std::mem::take(&mut keys.patch.patch);
        keys.patch = PatchLines::new(patch, wanted);
        keys.shown = None;
        let len = keys.patch.lines.len();
        keys.cursor = keys
            .cursor
            .filter(|_| len > 0)
            .map(|cursor| LineCursor::at(cursor.cursor.min(len - 1)));
    }

    /// Takes over a selection made with the mouse since the keys last looked.
    fn sync(&self, state: &DiffState) {
        let mut keys = self.0.borrow_mut();
        let current = state.selected_lines();
        if current == keys.shown {
            return;
        }
        keys.shown = current.clone();
        let Some(range) = current else {
            return; // Cleared: the cursor stays where it was.
        };
        let Some(file) = state
            .files()
            .iter()
            .position(|file| file.path() == range.path())
        else {
            return;
        };
        let anchor = keys
            .patch
            .lines
            .find(file, to_side(range.side()), range.start());
        let cursor = keys
            .patch
            .lines
            .find(file, to_side(range.end_side()), range.end());
        if let (Some(anchor), Some(cursor)) = (anchor, cursor) {
            keys.cursor = Some(LineCursor { anchor, cursor });
            keys.by_key = false;
        }
    }

    /// Moves the cursor (the caller checked [`DiffKeys::usable`]).
    fn act(&self, how: Move, extend: bool, state: &mut DiffState, cx: &mut Context<DiffState>) {
        self.sync(state);
        let (target, top, visible, cursor) = {
            let keys = self.0.borrow();
            let lines = &keys.patch.lines;
            let top = keys.top(state);
            let visible = keys.visible_lines();
            let current = keys.cursor.map(|cursor| cursor.cursor);
            let start = current.or(top).unwrap_or(0);
            let page = visible.saturating_sub(1).max(1) as isize;
            let target = match how {
                // The first key shows the cursor where the view is, without moving it.
                Move::Step(_) | Move::Page(_) if current.is_none() => Some(start),
                Move::Step(delta) => Some(lines.step(start, delta)),
                Move::Page(pages) => Some(lines.step(start, pages * page)),
                Move::First => Some(0),
                Move::Last => Some(lines.len() - 1),
                Move::Change { forward } => {
                    // Without a cursor, the hunks from the top of the view on.
                    let from = match (current, top) {
                        (Some(current), _) => Some(current),
                        (None, Some(top)) if top > 0 => Some(if forward { top - 1 } else { top }),
                        _ => None,
                    };
                    lines.next_change(from, forward)
                }
            };
            let Some(target) = target else {
                return;
            };
            let cursor = match (keys.cursor, extend && current.is_some()) {
                (Some(cursor), true) => cursor.moved(lines, target, true),
                _ => LineCursor::at(target),
            };
            (cursor.cursor, top, visible, cursor)
        };
        self.apply(cursor, state, cx);
        self.reveal(target, top, visible, state, cx);
    }

    /// Selects from the cursor's anchor to the cursor.
    fn apply(&self, cursor: LineCursor, state: &mut DiffState, cx: &mut Context<DiffState>) {
        let range = {
            let keys = self.0.borrow();
            let (Some(anchor), Some(end)) = (
                keys.patch.lines.get(cursor.anchor),
                keys.patch.lines.get(cursor.cursor),
            ) else {
                return;
            };
            let Some(path) = state
                .files()
                .get(anchor.file)
                .map(|file| file.path().clone())
            else {
                return;
            };
            let (from, to) = (
                cursor.anchor.min(cursor.cursor),
                cursor.anchor.max(cursor.cursor),
            );
            let crosses = (from..=to).any(|ix| {
                keys.patch
                    .lines
                    .get(ix)
                    .is_some_and(|line| line.side != anchor.side)
            });
            let side = to_diff_side;
            // A range over both sides follows the unified order: with lines of the other
            // side between the ends, a context line at an end counts on the old side, so
            // the selection covers them as staging does.
            let flipped = (anchor.side == end.side && crosses)
                .then(|| {
                    match (
                        keys.patch.lines.old_number(cursor.anchor),
                        keys.patch.lines.old_number(cursor.cursor),
                    ) {
                        (Some(old), _) => Some(((Side::Old, old), (end.side, end.number))),
                        (None, Some(old)) => Some(((anchor.side, anchor.number), (Side::Old, old))),
                        (None, None) => None,
                    }
                })
                .flatten();
            if let Some(((start_side, start), (end_side, end))) = flipped {
                DiffLineRange::new(path, side(start_side), start, end).with_end_side(side(end_side))
            } else if anchor.side == end.side {
                DiffLineRange::new(
                    path,
                    side(anchor.side),
                    anchor.number.min(end.number),
                    anchor.number.max(end.number),
                )
            } else {
                DiffLineRange::new(path, side(anchor.side), anchor.number, end.number)
                    .with_end_side(side(end.side))
            }
        };
        state.set_selected_lines(Some(range), cx);
        let shown = state.selected_lines();
        {
            let mut keys = self.0.borrow_mut();
            keys.cursor = Some(cursor);
            keys.shown = shown.clone();
            keys.by_key = true;
        }
        cx.emit(DiffEvent::SelectionChanged(shown));
    }

    /// Scrolls `target` into view if it is out of it.
    fn reveal(
        &self,
        target: usize,
        top: Option<usize>,
        visible: usize,
        state: &mut DiffState,
        cx: &mut Context<DiffState>,
    ) {
        let new_top = match top {
            Some(top) => crate::diff_cursor::scroll_for(target, top, visible),
            None => Some(target),
        };
        let Some(new_top) = new_top else {
            return;
        };
        let position = {
            let keys = self.0.borrow();
            let Some(line) = keys.patch.lines.get(new_top) else {
                return;
            };
            let Some(path) = state.files().get(line.file).map(|file| file.path().clone()) else {
                return;
            };
            DiffLinePosition::new(path, to_diff_side(line.side), line.number)
        };
        state.scroll_to_line(position, cx);
    }
}

impl KeysState {
    /// The first line in view: of the two sides' top lines the kit reports, the one that is
    /// on screen (the other side's may be a line above the view, when the view starts in a
    /// run of added or removed lines).
    fn top(&self, state: &DiffState) -> Option<usize> {
        let find = |side: DiffSide| {
            let position = state.top_visible_line(side)?;
            let file = state
                .files()
                .iter()
                .position(|file| file.path() == position.path())?;
            self.patch.lines.find(file, to_side(side), position.line())
        };
        match (find(DiffSide::Original), find(DiffSide::Modified)) {
            (Some(old), Some(new)) => {
                let (first, second) = (old.min(new), old.max(new));
                let second_side = self.patch.lines.get(second).map(|line| line.side);
                // Lines of the second one's side between the two were skipped as out of
                // view, so the first one is above the view too.
                let skipped = (first + 1..second)
                    .any(|ix| self.patch.lines.get(ix).map(|line| line.side) == second_side);
                Some(if skipped { second } else { first })
            }
            (old, new) => old.or(new),
        }
    }

    /// How many lines fit in the view, one less to stay clear of hunk headings.
    fn visible_lines(&self) -> usize {
        if self.row_height <= px(0.) {
            return 20;
        }
        ((self.viewport / self.row_height).floor() as usize)
            .saturating_sub(1)
            .max(1)
    }
}

/// `body` (a diff of `state`) with the keyboard's line cursor: Up/Down move it, Shift
/// with them selects, Page Up/Down and Home/End jump, F7/Shift+F7 go to the next or
/// previous hunk. While the diff has the keyboard focus a ring shows around it.
pub(super) fn keyboard<V: 'static>(
    body: impl IntoElement,
    keys: &DiffKeys,
    state: &Entity<DiffState>,
    window: &Window,
    cx: &mut Context<V>,
) -> Stateful<Div> {
    let focused =
        state.read(cx).focus_handle(cx).is_focused(window) && window.last_input_was_keyboard();
    let ring = cx.theme().ring;
    let measured = keys.clone();
    let resized = state.clone();
    let on = |how: Move, extend: bool| {
        let (keys, state) = (keys.clone(), state.clone());
        move |window: &mut Window, cx: &mut App| {
            if !keys.usable(state.read(cx)) {
                // Not a diff the cursor knows: the kit's own keys scroll it.
                cx.propagate();
                return;
            }
            gpui_kit::base::TextSelection::clear(window, cx);
            state.update(cx, |state, cx| keys.act(how, extend, state, cx));
        }
    };
    let (up, down, extend_up, extend_down) = (
        on(Move::Step(-1), false),
        on(Move::Step(1), false),
        on(Move::Step(-1), true),
        on(Move::Step(1), true),
    );
    let (page_up, page_down, first, last) = (
        on(Move::Page(-1), false),
        on(Move::Page(1), false),
        on(Move::First, false),
        on(Move::Last, false),
    );
    let (next, previous) = (
        on(Move::Change { forward: true }, false),
        on(Move::Change { forward: false }, false),
    );
    div()
        .id("diff-keyboard")
        .relative()
        .size_full()
        .child(body)
        .child(
            canvas(
                move |bounds, window, cx| {
                    let metrics = CodeMetrics::new(window, cx);
                    let mut keys = measured.0.borrow_mut();
                    keys.viewport = bounds.size.height;
                    // The kit's line height.
                    keys.row_height = metrics.line_height;
                    // The kit learns its new size while it paints and asks for a new layout
                    // then, which GPUI drops in the middle of a frame: its rows would keep
                    // their old width until something else redraws the window. One more
                    // frame after a resize lays them out at the new width.
                    if keys.size != bounds.size {
                        keys.size = bounds.size;
                        let state = resized.clone();
                        window.on_next_frame(move |_, cx| state.update(cx, |_, cx| cx.notify()));
                    }
                },
                |_, _, _, _| {},
            )
            .absolute()
            .size_full(),
        )
        .when(focused, |this| {
            this.child(div().absolute().inset_0().border_1().border_color(ring))
        })
        .on_action(move |_: &LineUp, window, cx| up(window, cx))
        .on_action(move |_: &LineDown, window, cx| down(window, cx))
        .on_action(move |_: &ExtendUp, window, cx| extend_up(window, cx))
        .on_action(move |_: &ExtendDown, window, cx| extend_down(window, cx))
        .on_action(move |_: &PageUp, window, cx| page_up(window, cx))
        .on_action(move |_: &PageDown, window, cx| page_down(window, cx))
        .on_action(move |_: &FirstLine, window, cx| first(window, cx))
        .on_action(move |_: &LastLine, window, cx| last(window, cx))
        .on_action(move |_: &NextChange, window, cx| next(window, cx))
        .on_action(move |_: &PreviousChange, window, cx| previous(window, cx))
}
