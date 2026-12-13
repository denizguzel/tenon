//! The checkpoint: the worktree's files saved at some moment, and what changed since.
//! Made for looking over what a coding agent (or anybody else) did in between.

use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _, WindowExt as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    menu::{DropdownMenu as _, PopupMenuItem},
};
use gpui_kit::{AnyElement, Context, IntoElement, ParentElement as _, Styled as _, Window, div};
use tenon_model::{Checkpoint, CheckpointAction};

use super::RepoView;
use crate::i18n::fl;
use crate::ui::compare::{self, CompareWith};
use crate::ui::icons::Ph;
use crate::ui::toast;

/// The number of files changed since the checkpoint, counted again after every change
/// the watcher reports. One count runs at a time; changes reported meanwhile ask for one
/// more count once it is done, however many they are.
#[derive(Default)]
pub(super) struct ChangeCount {
    /// `None` without a checkpoint or before the first count.
    files: Option<u32>,
    running: bool,
    again: bool,
}

impl RepoView {
    /// Counts the files changed since the checkpoint, in the background.
    pub(super) fn count_checkpoint_changes(&mut self, cx: &mut Context<Self>) {
        let count = &mut self.checkpoint_changes;
        if self.checkpoint.is_none() {
            // A count still running finds no checkpoint either.
            count.files = None;
            return;
        }
        if count.running {
            count.again = true;
            return;
        }
        count.running = true;
        let task = self
            .handle
            .call(cx, |backend, repo| backend.checkpoint_changes(repo));
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                let count = &mut this.checkpoint_changes;
                count.running = false;
                match result {
                    Ok(files) => count.files = files,
                    Err(error) => tracing::debug!("cannot count checkpoint changes: {error}"),
                }
                if std::mem::take(&mut count.again) || this.checkpoint.is_none() {
                    this.count_checkpoint_changes(cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Reads the saved checkpoint when the repository opens.
    pub(super) fn with_checkpoint_loaded(self, cx: &mut Context<Self>) -> Self {
        let task = self.handle.call(cx, |backend, repo| {
            backend.checkpoint(repo, CheckpointAction::Get)
        });
        cx.spawn(async move |this, cx| {
            if let Ok(checkpoint) = task.await {
                let _ = this.update(cx, |this, cx| {
                    this.checkpoint = checkpoint;
                    this.count_checkpoint_changes(cx);
                    cx.notify();
                });
            }
        })
        .detach();
        self
    }

    /// Saves the worktree as it is now as the checkpoint, or clears it.
    pub(in crate::ui) fn change_checkpoint(
        &mut self,
        action: CheckpointAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let task = self
            .handle
            .call(cx, move |backend, repo| backend.checkpoint(repo, action));
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                match result {
                    Ok(checkpoint) => {
                        let message = match (&checkpoint, action) {
                            (Some(_), _) => fl!("checkpoint-saved"),
                            (None, _) => fl!("checkpoint-cleared"),
                        };
                        this.checkpoint = checkpoint;
                        this.count_checkpoint_changes(cx);
                        window.push_notification(toast::success(message).autohide(true), cx);
                    }
                    Err(error) => window.push_notification(toast::failure(&error), cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Shows what changed in the worktree since the checkpoint, in one diff.
    pub(in crate::ui) fn show_checkpoint_changes(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(Checkpoint { commit, .. }) = self.checkpoint.clone() else {
            return;
        };
        // The other side is the worktree as it is now, untracked files included.
        let task = self.handle.call(cx, |backend, repo| backend.snapshot(repo));
        let repo = self.handle.clone();
        cx.spawn_in(window, async move |_, cx| {
            let result = task.await;
            let _ = cx.update(|window, cx| match result {
                Ok(now) => compare::open(repo, commit, CompareWith::Checkpoint(now), window, cx),
                Err(error) => window.push_notification(toast::failure(&error), cx),
            });
        })
        .detach();
    }

    /// The toolbar's checkpoint button and its menu.
    pub(super) fn render_checkpoint(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let saved = self.checkpoint.as_ref().map(|checkpoint| checkpoint.time);
        let changed = saved.and(self.checkpoint_changes.files);
        let tooltip = match (saved, changed) {
            (Some(time), Some(count)) => fl!(
                "checkpoint-tooltip-changed",
                age = crate::ui::start::age_text(time),
                count = count
            ),
            (Some(time), None) => fl!(
                "checkpoint-tooltip-saved",
                age = crate::ui::start::age_text(time)
            ),
            (None, _) => fl!("checkpoint-tooltip"),
        };
        let icon = Icon::new(Ph::Flag).small();
        let (show, set, clear) = (cx.entity(), cx.entity(), cx.entity());
        Button::new("checkpoint")
            .ghost()
            .small()
            .child(
                h_flex()
                    .gap_1()
                    .child(match saved {
                        Some(_) => icon.text_color(theme.primary),
                        None => icon,
                    })
                    .child(fl!("checkpoint"))
                    .children(changed.filter(|count| *count > 0).map(|count| {
                        // Like the Local Changes switch's count.
                        div()
                            .px_1p5()
                            .rounded_full()
                            .text_xs()
                            .bg(theme.muted)
                            .text_color(theme.muted_foreground)
                            .child(count.to_string())
                    }))
                    .child(Icon::new(Ph::CaretDown).size_3()),
            )
            .accessibility_label(fl!("checkpoint"))
            .tooltip(tooltip)
            .dropdown_menu(move |menu, _, _| {
                let (show, set, clear) = (show.clone(), set.clone(), clear.clone());
                menu.min_w(gpui_kit::px(240.))
                    .item(
                        PopupMenuItem::new(fl!("checkpoint-show"))
                            .disabled(saved.is_none())
                            .action(Box::new(crate::ui::app_menu::ShowCheckpointChanges))
                            .on_click(move |_, window, cx| {
                                show.update(cx, |this, cx| this.show_checkpoint_changes(window, cx))
                            }),
                    )
                    .separator()
                    .item(
                        PopupMenuItem::new(match saved {
                            Some(_) => fl!("checkpoint-move"),
                            None => fl!("checkpoint-set"),
                        })
                        .action(Box::new(crate::ui::app_menu::SetCheckpoint))
                        .on_click(move |_, window, cx| {
                            set.update(cx, |this, cx| {
                                this.change_checkpoint(CheckpointAction::Set, window, cx)
                            })
                        }),
                    )
                    .item(
                        PopupMenuItem::new(fl!("checkpoint-clear"))
                            .disabled(saved.is_none())
                            .on_click(move |_, window, cx| {
                                clear.update(cx, |this, cx| {
                                    this.change_checkpoint(CheckpointAction::Clear, window, cx)
                                })
                            }),
                    )
            })
            .into_any_element()
    }
}
