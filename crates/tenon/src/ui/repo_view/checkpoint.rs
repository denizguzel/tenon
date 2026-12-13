//! The checkpoint: the worktree's files saved at some moment, and what changed since.
//! Made for looking over what a coding agent (or anybody else) did in between.

use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _, WindowExt as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    menu::{DropdownMenu as _, PopupMenuItem},
};
use gpui_kit::{AnyElement, Context, IntoElement, ParentElement as _, Styled as _, Window};
use tenon_model::{Checkpoint, CheckpointAction};

use super::RepoView;
use crate::i18n::fl;
use crate::ui::compare::{self, CompareWith};
use crate::ui::icons::Ph;
use crate::ui::toast;

impl RepoView {
    /// Reads the saved checkpoint when the repository opens.
    pub(super) fn with_checkpoint_loaded(self, cx: &mut Context<Self>) -> Self {
        let task = self.handle.call(cx, |backend, repo| {
            backend.checkpoint(repo, CheckpointAction::Get)
        });
        cx.spawn(async move |this, cx| {
            if let Ok(checkpoint) = task.await {
                let _ = this.update(cx, |this, cx| {
                    this.checkpoint = checkpoint;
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
        let tooltip = match saved {
            Some(time) => fl!(
                "checkpoint-tooltip-saved",
                age = crate::ui::start::age_text(time)
            ),
            None => fl!("checkpoint-tooltip"),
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
