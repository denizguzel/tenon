//! The diff of the selected file: loading it, the hunk and line patches, and the pane that
//! shows it.

use std::rc::Rc;
use tenon_kit::menu::ContextMenuExt as _;

use crate::ui::icons::Ph;
use gpui_kit::component::{
    ActiveTheme as _,
    diff::{Diff, DiffFile, DiffGutterMarker, DiffLinePosition, DiffSide},
    h_flex,
};
use gpui_kit::{
    Anchor, AnyElement, ClickEvent, Context, ElementId, InteractiveElement as _, IntoElement,
    ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _, Window,
    anchored, canvas, deferred, div, point, prelude::FluentBuilder as _, px,
};
use tenon_kit::code::{BinaryFilePlaceholder, FileHeader, LargeFileNotice};
use tenon_kit::controls::ActionButton;
use tenon_kit::feedback::EmptyState;
use tenon_kit::foundations::FileStatus;
use tenon_kit::foundations::tokens::stroke;
use tenon_kit::list::PaneBar;
use tenon_model::{DiffContent, DiffTarget, Operation, PatchTarget};

use super::menus::{file_actions_menu, hunk_menu};
use super::{
    DiffPane, DiscardHunk, DiscardLines, LoadedDiff, LocalChangesView, OpaqueReason, PatchAction,
    StageHunk, StageLines,
};
use crate::changes::Section;
use crate::diff_toolbar::PaneKind;
use crate::i18n::fl;
use crate::patch::{LineId, Patch, Side};
use crate::text;
use crate::ui::dialogs;
use crate::ui::diff_settings;
use crate::ui::diff_toolbar::{Click, DiffToolbar, StageSpec, measured};
use crate::ui::diff_view;
use crate::ui::preview::{self, Preview, PreviewView};

impl LocalChangesView {
    /// Fetches the diff of the cursor file. The old diff stays on screen until the new one
    /// is there, so refreshes do not flicker.
    pub(super) fn load_diff(&mut self, cx: &mut Context<Self>) {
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
            preview::diff(backend, id, target, options)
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

    pub(super) fn diff_loaded(
        &mut self,
        section: Section,
        path: String,
        conflicted: bool,
        result: tenon_model::Result<(tenon_model::FileDiff, Option<Preview>)>,
        cx: &mut Context<Self>,
    ) {
        let (diff, preview) = match result {
            Err(error) => {
                tracing::warn!("diff of {path} failed: {error}");
                self.set_diff_pane(DiffPane::Failed(text::error(&error)), cx);
                return;
            }
            Ok(loaded) => loaded,
        };
        let patch_text = match diff.content {
            DiffContent::Binary => {
                let pane = match preview {
                    None => DiffPane::Binary,
                    Some(preview) => DiffPane::Preview(self.preview_view(preview, cx)),
                };
                return self.set_diff_pane(pane, cx);
            }
            DiffContent::TooLarge { .. } => return self.set_diff_pane(DiffPane::TooLarge, cx),
            DiffContent::Unchanged => return self.set_diff_pane(DiffPane::Unchanged, cx),
            DiffContent::Text { patch } => patch,
        };
        // The diff has the whole file as context (the view folds it and expands it on
        // request); staging works on the hunks git would have cut with the preferred
        // context. With the entire file shown, the diff is a single hunk.
        let full_text = patch_text;
        let patch_text = match diff_settings::shown_context() {
            Some(context) => crate::patch::trim_context(&full_text, context),
            None => full_text.clone(),
        };
        if let DiffPane::Text(current) = &self.diff
            && current.section == section
            && current.path == path
            && current.text == patch_text
            && current.conflicted == conflicted
        {
            return; // Nothing new; keep the view (and its scroll position and selection).
        }
        let files = match DiffFile::parse(&full_text) {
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
        let preview = preview.map(|preview| self.preview_view(preview, cx));
        self.diff_keys.set_patch(&full_text, same_file);
        let keys = self.diff_keys.clone();
        let loaded = LoadedDiff {
            section,
            path,
            patch: Patch::parse(&patch_text).map(Rc::new),
            text: patch_text,
            file_path: file.path().clone(),
            conflicted,
            additions: file.additions(),
            deletions: file.deletions(),
            preview,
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
            if same_file {
                keys.restore(state, cx);
            }
        });
        if !same_file {
            self.selected_lines = None;
        }
        self.hovered_hunk = None;
        self.diff = DiffPane::Text(loaded);
        cx.notify();
    }

    /// The view for `preview`, keeping the one on screen when it can (a refresh keeps its
    /// zoom and handles).
    fn preview_view(&self, preview: Preview, cx: &mut Context<Self>) -> PreviewView {
        let current = match &self.diff {
            DiffPane::Preview(view) => Some(view),
            DiffPane::Text(loaded) => loaded.preview.as_ref(),
            _ => None,
        };
        preview.into_view(&self.repo.path, current, cx)
    }

    pub(super) fn set_diff_pane(&mut self, pane: DiffPane, cx: &mut Context<Self>) {
        if !matches!(pane, DiffPane::Text(_)) {
            self.diff_state
                .update(cx, |state, cx| state.set_files(Vec::<DiffFile>::new(), cx));
            self.diff_keys.clear();
            self.selected_lines = None;
        }
        self.diff = pane;
        cx.notify();
    }

    /// The lines of the current patch the diff selection covers.
    pub(super) fn selected_line_ids(&self) -> Vec<LineId> {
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
    pub(super) fn patch_hunk(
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
            self.run_patch(action, text, target, reverse, true, window, cx);
        }
    }

    /// Applies `action` to the lines selected in the diff.
    pub(super) fn patch_selected_lines(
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
            self.run_patch(action, text, target, reverse, false, window, cx);
        }
    }

    /// The staging keys of the diff: `action` on the selected lines, or with `hunk` on the
    /// hunk under the line cursor. Discarding is for unstaged changes only; a staged file's
    /// diff unstages where an unstaged one stages.
    fn patch_by_key(
        &mut self,
        action: PatchAction,
        hunk: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let DiffPane::Text(loaded) = &self.diff else {
            return;
        };
        if loaded.conflicted || loaded.patch.is_none() {
            return;
        }
        let action = match (action, loaded.section) {
            (PatchAction::Discard, Section::Staged) => return,
            (PatchAction::Discard, Section::Unstaged) => PatchAction::Discard,
            (_, Section::Unstaged) => PatchAction::Stage,
            (_, Section::Staged) => PatchAction::Unstage,
        };
        if hunk {
            if let Some(hunk) = self.diff_keys.hunk(self.diff_state.read(cx)) {
                self.patch_hunk(action, hunk, window, cx);
            }
        } else if !self.selected_line_ids().is_empty() {
            self.patch_selected_lines(action, window, cx);
        }
    }

    /// Applies `patch`, of a whole hunk with `hunk` (a discard asks first, naming what
    /// goes).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn run_patch(
        &mut self,
        action: PatchAction,
        patch: String,
        target: PatchTarget,
        reverse: bool,
        hunk: bool,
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
            let (title, description) = if hunk {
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

    pub(super) fn render_diff_body(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        match &self.diff {
            DiffPane::None => {
                if self.unstaged.rows.is_empty() && self.staged.rows.is_empty() {
                    empty_state(
                        "changes-empty",
                        Ph::GitDiff,
                        fl!("changes-empty-title"),
                        fl!("changes-empty-description"),
                    )
                } else {
                    empty_state(
                        "changes-select",
                        Ph::GitDiff,
                        fl!("changes-select-title"),
                        fl!("changes-select-description"),
                    )
                }
            }
            DiffPane::Preview(view) => preview::alone(view, cx),
            DiffPane::Binary => BinaryFilePlaceholder::new("diff-binary", fl!("diff-binary-title"))
                .description(fl!("diff-binary-description"))
                .into_any_element(),
            DiffPane::TooLarge => {
                LargeFileNotice::new("diff-too-large", fl!("diff-too-large-title"))
                    .description(fl!("diff-too-large-description"))
                    .into_any_element()
            }
            DiffPane::Conflict(loaded) => match &loaded.view {
                Some(view) => div()
                    .flex_1()
                    .min_h_0()
                    .child(view.clone())
                    .into_any_element(),
                None => empty_state(
                    "conflict-none-left",
                    Ph::CheckCircle,
                    fl!("conflict-none-left"),
                    fl!("conflict-none-left-description"),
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
                empty_state("conflict-opaque", Ph::Warning, title, description)
            }
            DiffPane::Unchanged => empty_state(
                "diff-unchanged",
                Ph::GitDiff,
                fl!("diff-unchanged-title"),
                fl!("diff-unchanged-description"),
            ),
            DiffPane::Failed(message) => empty_state(
                "diff-failed",
                Ph::Warning,
                fl!("diff-error-title"),
                message.clone(),
            ),
            DiffPane::Text(loaded) => {
                let file_preview = loaded.preview.clone();
                let actions_allowed = !loaded.conflicted;
                let section = loaded.section;
                let mut diff = diff_view::diff(&self.diff_state, cx);
                let patch = loaded.patch.clone().filter(|_| actions_allowed);
                let hovered = self.hovered_hunk.filter(|_| patch.is_some());
                if let Some(patch) = &patch {
                    diff = self.hunk_actions(diff, patch, &loaded.file_path, section, hovered, cx);
                }
                let overlay = Rc::clone(&self.hunk_overlay);
                let diff = diff_view::keyboard(diff, &self.diff_keys, &self.diff_state, window, cx);
                let diff = div()
                    .id("local-changes-diff")
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .bg(cx.theme().background)
                    .child(diff)
                    .on_action(cx.listener(|this, _: &StageLines, window, cx| {
                        this.patch_by_key(PatchAction::Stage, false, window, cx);
                    }))
                    .on_action(cx.listener(|this, _: &StageHunk, window, cx| {
                        this.patch_by_key(PatchAction::Stage, true, window, cx);
                    }))
                    .on_action(cx.listener(|this, _: &DiscardLines, window, cx| {
                        this.patch_by_key(PatchAction::Discard, false, window, cx);
                    }))
                    .on_action(cx.listener(|this, _: &DiscardHunk, window, cx| {
                        this.patch_by_key(PatchAction::Discard, true, window, cx);
                    }))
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
                        move |menu, window, cx| {
                            let hovered = view.read(cx).hovered_hunk;
                            match hovered {
                                Some(hunk) => {
                                    hunk_menu(&view, section, hunk).build(menu, window, cx)
                                }
                                None => menu,
                            }
                        }
                    })
                    .into_any_element();
                preview::with_diff(file_preview.as_ref(), diff, cx)
            }
        }
    }

    /// Hunk actions: the hunk under the pointer is tinted and gets Stage and
    /// Discard… (or Unstage) buttons at its top right.
    pub(super) fn hunk_actions(
        &self,
        diff: Diff,
        patch: &Rc<Patch>,
        path: &SharedString,
        section: Section,
        hovered: Option<usize>,
        cx: &mut Context<Self>,
    ) -> Diff {
        let theme = cx.theme().clone();
        // The buttons sit inside the diff, whose text is mono.
        let font = theme.font_family.clone();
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
                        .child(div().w(stroke::MARKER).h_full().bg(theme.primary)),
                );
                if !patch.starts_at(hunk, side, marker.position().line()) {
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
                    let (tooltip, key): (String, &dyn gpui_kit::Action) = match action {
                        PatchAction::Stage => (fl!("diff-stage-hunk"), &StageHunk),
                        PatchAction::Unstage => (fl!("diff-unstage-hunk"), &StageHunk),
                        PatchAction::Discard => (fl!("diff-discard-hunk"), &DiscardHunk),
                    };
                    ActionButton::new(ElementId::named_usize(id, hunk), label)
                        .small()
                        .tooltip_action(tooltip, key, Some(diff_view::KEY_CONTEXT))
                        .on_click(move |_, window, cx| {
                            view.update(cx, |this, cx| this.patch_hunk(action, hunk, window, cx));
                        })
                };
                let buttons =
                    h_flex()
                        .gap_1()
                        .font_family(font.clone())
                        .map(|this| match section {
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

    pub(super) fn render_diff_header(&mut self, cx: &mut Context<Self>) -> AnyElement {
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
        // A binary file or an image has no lines: only the file-level buttons and the file's
        // menu apply. Anything else has nothing to name, and the bar keeps its place so the
        // hairline meets the lists'.
        let (section, path, counts, text, can_patch) = match &self.diff {
            DiffPane::Text(loaded) => (
                loaded.section,
                loaded.path.clone(),
                Some((loaded.additions, loaded.deletions)),
                true,
                !loaded.conflicted,
            ),
            DiffPane::Binary | DiffPane::Preview(_) => match &self.cursor {
                Some((section, path, _)) => (*section, path.clone(), None, false, true),
                None => return PaneBar::new().into_any_element(),
            },
            _ => return PaneBar::new().into_any_element(),
        };
        let selected = if text {
            self.selected_line_ids().len()
        } else {
            0
        };
        let row = self.list(section).rows.iter().find(|row| row.path == path);
        let status = row.and_then(|row| FileStatus::from_code(row.code));
        let untracked = row.is_some_and(|row| row.code == "?");
        let view = cx.entity();
        let on_stage: Click = {
            let (view, path) = (view.clone(), path.clone());
            Rc::new(move |_, window, cx| {
                view.update(cx, |this, cx| {
                    if selected > 0 {
                        let action = match section {
                            Section::Unstaged => PatchAction::Stage,
                            Section::Staged => PatchAction::Unstage,
                        };
                        this.patch_selected_lines(action, window, cx);
                    } else {
                        this.toggle_stage(section, vec![path.clone()], window, cx);
                    }
                });
            })
        };
        let on_discard: Option<Click> = (section == Section::Unstaged).then(|| {
            let (view, path) = (view.clone(), path.clone());
            Rc::new(
                move |_: &ClickEvent, window: &mut Window, cx: &mut gpui_kit::App| {
                    view.update(cx, |this, cx| {
                        if selected > 0 {
                            this.patch_selected_lines(PatchAction::Discard, window, cx);
                        } else {
                            this.discard_files(vec![path.clone()], window, cx);
                        }
                    });
                },
            ) as Rc<dyn Fn(&ClickEvent, &mut Window, &mut gpui_kit::App)>
        });
        let mut toolbar = DiffToolbar::new(&self.diff_state, &self.diff_keys)
            .kind(if text {
                PaneKind::Text
            } else {
                PaneKind::Opaque
            })
            .menu({
                let (view, path) = (view.clone(), path.clone());
                move || file_actions_menu(&view, &path, untracked)
            });
        if can_patch {
            toolbar = toolbar.stage(StageSpec {
                staged: section == Section::Staged,
                selected,
                on_stage,
                on_discard,
            });
        }
        let copied = path.to_string();
        let mut header = FileHeader::new("local-changes-file", path)
            .on_copy(fl!("file-header-copy-path"), move |_, window, cx| {
                crate::ui::copy_to_clipboard(copied.clone(), window, cx)
            })
            .when_some(status, |header, status| header.status(status))
            .when_some(counts, |header, (added, removed)| {
                header.stats(added, removed)
            });
        for group in toolbar.groups(cx) {
            header = header.action_group(group);
        }
        measured(&self.diff_keys, header).into_any_element()
    }
}

/// What the diff pane shows instead of a diff: an icon, a title and a sentence.
fn empty_state(id: &'static str, icon: Ph, title: String, description: String) -> AnyElement {
    EmptyState::new(id, title)
        .icon(icon)
        .description(description)
        .into_any_element()
}
