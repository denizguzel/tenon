//! Conflicted files: the conflict editor, the whole-file choices and staging what is
//! resolved.

use std::collections::HashMap;

use gpui_kit::component::WindowExt as _;
use gpui_kit::{
    AnyElement, App, AppContext as _, ClickEvent, Context, Entity, IntoElement, Window,
    prelude::FluentBuilder as _,
};
use tenon_kit::code::{ConflictHeader, ConflictProgress};
use tenon_kit::menu::{Menu, MenuItem};
use tenon_model::{ConflictResolution, FileContent, Operation};

use super::menus::path_items;
use super::{DiffPane, LoadedConflict, LocalChangesView, OpaqueReason};
use crate::changes::Section;
use crate::i18n::fl;
use crate::ui::merge_view;

impl LocalChangesView {
    pub(super) fn conflict_loaded(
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
    pub(super) fn conflict_progress(&self, cx: &App) -> (usize, usize) {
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
    pub(super) fn resolve_files(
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
    pub(super) fn conflicted_paths(&self) -> impl Iterator<Item = &str> {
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
    pub(super) fn stage_resolved(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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
                        crate::ui::toast::warning(fl!("conflict-stage-resolved-none")),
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
    pub(super) fn mark_resolved(
        &mut self,
        path: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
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

    pub(super) fn render_conflict_header(
        &mut self,
        path: String,
        editable: bool,
        count: usize,
        resolved: usize,
        cx: &mut Context<Self>,
    ) -> AnyElement {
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
        let progress = if ready {
            ConflictProgress::Done
        } else {
            ConflictProgress::Open
        };
        fn step(
            forward: bool,
            cx: &mut Context<LocalChangesView>,
        ) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
            cx.listener(move |this, _: &ClickEvent, _, cx| {
                if let DiffPane::Conflict(LoadedConflict {
                    view: Some(view), ..
                }) = &this.diff
                {
                    view.update(cx, |view, cx| view.go(forward, cx));
                }
            })
        }
        fn whole_file(
            side: ConflictResolution,
            path: String,
            cx: &mut Context<LocalChangesView>,
        ) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
            cx.listener(move |this, _: &ClickEvent, window, cx| {
                this.resolve_files(vec![path.clone()], side.clone(), window, cx);
            })
        }
        ConflictHeader::new("conflict-header", path.clone())
            .when_some(summary, |header, summary| {
                header.progress(summary, progress)
            })
            .when(count > 0, |header| {
                header
                    .on_previous(fl!("merge-previous"), step(false, cx))
                    .on_next(fl!("merge-next"), step(true, cx))
            })
            .on_take_ours(
                fl!("conflict-take-ours"),
                fl!("conflict-take-ours-tooltip"),
                whole_file(ConflictResolution::Ours, path.clone(), cx),
            )
            .on_take_theirs(
                fl!("conflict-take-theirs"),
                fl!("conflict-take-theirs-tooltip"),
                whole_file(ConflictResolution::Theirs, path.clone(), cx),
            )
            .when(editable, |header| {
                header.on_mark_resolved(
                    fl!("conflict-mark-resolved"),
                    ready,
                    if ready {
                        fl!("conflict-mark-resolved-tooltip")
                    } else {
                        fl!("conflict-resolve-all-first")
                    },
                    cx.listener(move |this, _: &ClickEvent, window, cx| {
                        this.mark_resolved(path.clone(), window, cx);
                    }),
                )
            })
            .into_any_element()
    }
}

/// The menu of a conflicted file row: whole-file choices instead of staging.
pub(super) fn conflict_menu(view: &Entity<LocalChangesView>, section: Section, path: &str) -> Menu {
    let choice = |label: String, resolution: ConflictResolution| {
        let (view, path) = (view.clone(), path.to_owned());
        MenuItem::new(label).on_click(move |_, window, cx| {
            view.update(cx, |this, cx| {
                let paths = this.targets(section, &path);
                this.resolve_files(paths, resolution.clone(), window, cx);
            });
        })
    };
    let mark = {
        let (view, path) = (view.clone(), path.to_owned());
        MenuItem::new(fl!("conflict-mark-resolved")).on_click(move |_, window, cx| {
            view.update(cx, |this, cx| {
                for path in this.targets(section, &path) {
                    this.mark_resolved(path, window, cx);
                }
            });
        })
    };
    let (copy, explorer) = path_items(view, path);
    Menu::new()
        .item(choice(fl!("conflict-take-ours"), ConflictResolution::Ours))
        .item(choice(
            fl!("conflict-take-theirs"),
            ConflictResolution::Theirs,
        ))
        .item(mark)
        .separator()
        .item(copy)
        .item(explorer)
}
