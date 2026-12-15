//! What the sidebar does with several picked refs: the bar under the rows, the bulk menu
//! (also on a right click among picked rows) and its actions. The rules are in
//! `crate::ref_selection`.

use crate::ui::icons::Ph;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _, WindowExt as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    menu::{DropdownMenu as _, PopupMenu, PopupMenuItem},
};
use gpui_kit::{
    Anchor, AnyElement, App, ClipboardItem, Context, Entity, IntoElement, ParentElement as _,
    Styled as _, Window, div,
};
use tenon_backend::git_commands::command_lines;
use tenon_model::Operation;

use super::{RepoView, update_branch_view};
use crate::i18n::fl;
use crate::ref_selection::{self, PickedRef, Selection};
use crate::settings::BranchMark;
use crate::ui::compare::{self, CompareWith};
use crate::ui::references::{Cleanup, cleanup_dialog};
use crate::ui::repo::{RepoHandle, next_op_id};
use crate::ui::tasks;
use std::cell::Cell;
use std::rc::Rc;
use tenon_model::OpId;

impl RepoView {
    /// The bar under the sidebar's rows while several refs are picked: how many, Delete,
    /// the bulk menu and a button that lets go of them.
    pub(super) fn render_pick_bar(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let selection = &self.sidebar_keys.selection;
        if !selection.is_multiple() {
            return None;
        }
        let theme = cx.theme().clone();
        let count = selection.len();
        let view = cx.entity();
        let delete_view = view.clone();
        let menu_view = view.clone();
        Some(
            h_flex()
                .flex_none()
                .px_2()
                .py_1()
                .gap_1()
                .border_t_1()
                .border_color(theme.border)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_sm()
                        .child(fl!("sidebar-picked", count = count)),
                )
                .child(
                    Button::new("picked-delete")
                        .ghost()
                        .small()
                        .icon(Icon::new(Ph::Trash))
                        .accessibility_label(fl!("bulk-delete", count = count))
                        .tooltip(fl!("bulk-delete", count = count))
                        .on_click(move |_, window, cx| {
                            delete_picked(&delete_view, None, window, cx);
                        }),
                )
                .child(
                    Button::new("picked-actions")
                        .ghost()
                        .small()
                        .icon(Icon::new(Ph::DotsThree))
                        .accessibility_label(fl!("sidebar-picked-actions"))
                        .tooltip(fl!("sidebar-picked-actions"))
                        // The bar sits at the bottom of the sidebar: open upwards.
                        .dropdown_menu_with_anchor(Anchor::BottomRight, move |menu, window, cx| {
                            bulk_menu(menu, &menu_view, window, cx)
                        }),
                )
                .child(
                    Button::new("picked-clear")
                        .ghost()
                        .small()
                        .icon(Icon::new(Ph::X))
                        .accessibility_label(fl!("sidebar-picked-clear"))
                        .tooltip(fl!("sidebar-picked-clear"))
                        .on_click(move |_, _, cx| {
                            view.update(cx, |this, cx| {
                                this.sidebar_keys.selection.clear();
                                cx.notify();
                            });
                        }),
                )
                .into_any_element(),
        )
    }
}

/// The bulk menu: what can be done with all the picked refs at once.
pub(super) fn bulk_menu(
    menu: PopupMenu,
    view: &Entity<RepoView>,
    _: &mut Window,
    cx: &mut App,
) -> PopupMenu {
    let this = view.read(cx);
    let selection = this.sidebar_keys.selection.clone();
    let Some(refs) = this.refs.clone() else {
        return menu;
    };
    let count = selection.len();
    let branches: Vec<String> = selection
        .branches()
        .into_iter()
        .map(str::to_owned)
        .collect();
    let branch_refs = selection.branch_refs();
    let fast_forwards = ref_selection::fast_forwards(&selection, &refs);
    let local_branches = ref_selection::local_branches(&selection, &refs);
    let tags = selection.tags().len();
    let remotes: Vec<String> = refs.remotes.iter().map(|r| r.name.clone()).collect();
    let marks = super::branch_view(&this.handle.path, cx);
    let all_pinned = !branches.is_empty()
        && branches
            .iter()
            .all(|name| marks.has(BranchMark::Pinned, &super::local_ref(name)));

    let mut menu = menu.label(fl!("sidebar-picked", count = count));
    // Sync.
    if !branches.is_empty() {
        let view = view.clone();
        let branches = branches.clone();
        menu = menu.item(
            PopupMenuItem::new(fl!("bulk-push-branches", count = branches.len())).on_click(
                move |_, window, cx| {
                    view.update(cx, |this, cx| {
                        this.push_branches(branches.clone(), None, window, cx)
                    });
                },
            ),
        );
    }
    if !fast_forwards.is_empty() {
        menu = menu.item(run_all_item(
            view,
            fl!("bulk-fast-forward", count = fast_forwards.len()),
            fast_forwards,
        ));
    }
    if !local_branches.is_empty() {
        menu = menu.item(run_all_item(
            view,
            fl!("bulk-local-branches", count = local_branches.len()),
            local_branches,
        ));
    }
    if tags > 0 {
        for remote in &remotes {
            menu = menu.item(run_all_item(
                view,
                fl!("bulk-push-tags", count = tags, remote = remote.as_str()),
                ref_selection::push_tags(&selection, remote),
            ));
        }
    }
    // Two refs side by side.
    if let [from, to] = selection.picked() {
        let (from_target, to_target) = (from.target(&refs), to.target(&refs));
        if let (Some(from_target), Some(to_target)) = (from_target, to_target) {
            let repo = this.handle.clone();
            menu = menu.separator().item(
                PopupMenuItem::new(fl!("bulk-compare", from = from.label(), to = to.label()))
                    .on_click(move |_, window, cx| {
                        compare::open(
                            repo.clone(),
                            from_target.clone(),
                            CompareWith::Commit(to_target.clone()),
                            window,
                            cx,
                        );
                    }),
            );
        }
    }
    // How History and the sidebar show them.
    if !branch_refs.is_empty() {
        let path = this.handle.path.to_string();
        let show_only = {
            let (path, refs) = (path.clone(), branch_refs.clone());
            move |_: &gpui_kit::ClickEvent, window: &mut Window, cx: &mut App| {
                update_branch_view(&path, cx, |view| view.show_only(&refs));
                window.refresh();
            }
        };
        let hide = {
            let (path, refs) = (path.clone(), branch_refs.clone());
            move |_: &gpui_kit::ClickEvent, window: &mut Window, cx: &mut App| {
                update_branch_view(&path, cx, |view| {
                    view.set_marks(BranchMark::Hidden, &refs, true)
                });
                window.refresh();
            }
        };
        menu = menu
            .separator()
            .item(PopupMenuItem::new(fl!("bulk-show-only")).on_click(show_only))
            .item(PopupMenuItem::new(fl!("bulk-hide")).on_click(hide));
        if !branches.is_empty() {
            let local: Vec<String> = branches.iter().map(|b| super::local_ref(b)).collect();
            let label = if all_pinned {
                fl!("bulk-unpin", count = branches.len())
            } else {
                fl!("bulk-pin", count = branches.len())
            };
            menu = menu.item(PopupMenuItem::new(label).on_click(move |_, window, cx| {
                update_branch_view(&path, cx, |view| {
                    view.set_marks(BranchMark::Pinned, &local, !all_pinned)
                });
                window.refresh();
            }));
        }
    }
    let names = selection.names_text();
    menu = menu
        .separator()
        .item(
            PopupMenuItem::new(fl!("bulk-copy-names")).on_click(move |_, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(names.clone()));
            }),
        );
    // Delete, last.
    let delete_view = view.clone();
    menu = menu.separator().item(
        PopupMenuItem::new(fl!("bulk-delete", count = count))
            .danger()
            .on_click(move |_, window, cx| delete_picked(&delete_view, None, window, cx)),
    );
    if tags > 0 {
        for remote in remotes {
            let view = view.clone();
            menu = menu.item(
                PopupMenuItem::new(fl!("bulk-delete-tags-remote", remote = remote.as_str()))
                    .danger()
                    .on_click(move |_, window, cx| {
                        delete_picked(&view, Some(remote.clone()), window, cx)
                    }),
            );
        }
    }
    menu
}

/// A menu item that runs `operations` one after another.
fn run_all_item(
    view: &Entity<RepoView>,
    label: String,
    operations: Vec<Operation>,
) -> PopupMenuItem {
    let view = view.clone();
    PopupMenuItem::new(label.clone()).on_click(move |_, window, cx| {
        let handle = view.read(cx).handle.clone();
        run_all(
            handle,
            label.clone(),
            operations.clone(),
            window,
            cx,
            |_, _, _| {},
        );
    })
}

/// Runs `operations` in order; one that fails does not stop the rest (each failure shows
/// on its own). Listed as a task called `title` while it runs; cancelling it stops the
/// running operation and skips the rest. `done` gets how many went through.
fn run_all(
    handle: RepoHandle,
    title: String,
    operations: Vec<Operation>,
    window: &mut Window,
    cx: &mut App,
    done: impl FnOnce(usize, &mut Window, &mut App) + 'static,
) {
    let total = operations.len() as u64;
    // The operation running now, and whether the rest are called off.
    let current = Rc::new(Cell::new(None::<OpId>));
    let cancelled = Rc::new(Cell::new(false));
    let task = {
        let (handle, current, cancelled) = (handle.clone(), current.clone(), cancelled.clone());
        tasks::NewTask::new(title.trim_end_matches('…').to_owned())
            .repo(tasks::TaskRepo::of(&handle))
            .progress(tasks::TaskProgress::Steps { done: 0, total })
            .cancel(move |_, cx| {
                cancelled.set(true);
                if let Some(op) = current.get() {
                    handle.cancel(op, cx);
                }
            })
            .start(cx)
    };
    window
        .spawn(cx, async move |cx| {
            let mut succeeded = 0;
            for (ran, operation) in (0u64..).zip(operations) {
                if cancelled.get() {
                    break;
                }
                let op = next_op_id();
                current.set(Some(op));
                let Ok(run) = cx.update(|window, cx| {
                    task.set_steps(ran, total, cx);
                    handle.run_with_id(op, operation, window, cx)
                }) else {
                    return;
                };
                if run.await {
                    succeeded += 1;
                }
            }
            let _ = cx.update(|window, cx| {
                task.finish(cx);
                done(succeeded, window, cx)
            });
        })
        .detach();
}

/// Asks, then deletes the picked refs (tags also on `tags_remote`). Reads first which
/// local branches are not merged, to say so.
fn delete_picked(
    view: &Entity<RepoView>,
    tags_remote: Option<String>,
    window: &mut Window,
    cx: &mut App,
) {
    let this = view.read(cx);
    let Some(refs) = this.refs.clone() else {
        return;
    };
    let selection = this.sidebar_keys.selection.clone();
    let handle = this.handle.clone();
    let details = handle.call(cx, |backend, repo| backend.ref_details(repo));
    let view = view.clone();
    window
        .spawn(cx, async move |cx| {
            // Without the details the dialog just says nothing about merging.
            let merged = details.await.map(|details| details.merged_branches).ok();
            let _ = cx.update(|window, cx| {
                let plan = ref_selection::delete_plan(&selection, &refs, tags_remote.as_deref());
                if plan.operations.is_empty() {
                    if let Some(name) = plan.skipped_head {
                        window.push_notification(fl!("bulk-delete-head", name = name.as_str()), cx);
                    }
                    return;
                }
                open_delete_dialog(&view, &selection, plan, merged, window, cx);
            });
        })
        .detach();
}

fn open_delete_dialog(
    view: &Entity<RepoView>,
    selection: &Selection,
    plan: ref_selection::DeletePlan,
    merged: Option<Vec<String>>,
    window: &mut Window,
    cx: &mut App,
) {
    let head = plan.skipped_head.clone();
    let items: Vec<String> = selection
        .picked()
        .iter()
        .filter(|picked| !matches!(picked, PickedRef::Branch(name) if Some(name) == head.as_ref()))
        .map(|picked| match picked {
            PickedRef::Branch(name) => fl!("bulk-item-branch", name = name.as_str()),
            PickedRef::RemoteBranch { .. } => {
                fl!("bulk-item-remote-branch", name = picked.label())
            }
            PickedRef::Tag(name) => fl!("bulk-item-tag", name = name.as_str()),
        })
        .collect();
    let mut notes = Vec::new();
    if let Some(merged) = merged {
        let unmerged: Vec<&str> = selection
            .branches()
            .into_iter()
            .filter(|name| Some(*name) != head.as_deref() && !merged.iter().any(|m| m == name))
            .collect();
        if !unmerged.is_empty() {
            notes.push(fl!("bulk-delete-unmerged", names = unmerged.join(", ")));
        }
    }
    if let Some(name) = &head {
        notes.push(fl!("bulk-delete-head", name = name.as_str()));
    }
    let count = items.len();
    let commands = plan
        .operations
        .iter()
        .flat_map(|operation| command_lines(operation).unwrap_or_default())
        .collect();
    let handle = view.read(cx).handle.clone();
    let view = view.clone();
    let operations = plan.operations;
    cleanup_dialog(
        window,
        cx,
        Cleanup {
            title: fl!("bulk-delete-title", count = count),
            description: fl!("bulk-delete-description"),
            list_label: fl!("bulk-delete-list"),
            items,
            notes,
            commands,
            ok: fl!("bulk-delete-ok"),
        },
        move |window, cx| {
            let view = view.clone();
            run_all(
                handle.clone(),
                fl!("bulk-delete-title", count = count),
                operations.clone(),
                window,
                cx,
                move |succeeded, window, cx| {
                    view.update(cx, |this, cx| {
                        this.sidebar_keys.selection.clear();
                        cx.notify();
                    });
                    if succeeded > 0 {
                        window.push_notification(
                            crate::ui::toast::success(fl!("bulk-deleted", count = succeeded)),
                            cx,
                        );
                    }
                },
            );
        },
    );
}

/// The Branches header's "Select merged branches": reads which are merged into `HEAD`
/// (as the References view's clean-up does) and picks them.
pub(super) fn select_merged(view: &Entity<RepoView>, window: &mut Window, cx: &mut App) {
    let handle = view.read(cx).handle.clone();
    let details = handle.call(cx, |backend, repo| backend.ref_details(repo));
    let view = view.clone();
    window
        .spawn(cx, async move |cx| {
            let Ok(details) = details.await else {
                return;
            };
            let _ = cx.update(|window, cx| {
                let picked = view
                    .read(cx)
                    .refs
                    .as_ref()
                    .map(|refs| ref_selection::merged_branches(refs, &details.merged_branches));
                pick(
                    &view,
                    picked.unwrap_or_default(),
                    fl!("sidebar-none-merged"),
                    window,
                    cx,
                );
            });
        })
        .detach();
}

/// The Branches header's "Select branches whose upstream is gone".
pub(super) fn select_gone(view: &Entity<RepoView>, window: &mut Window, cx: &mut App) {
    let picked = view
        .read(cx)
        .refs
        .as_ref()
        .map(ref_selection::gone_branches)
        .unwrap_or_default();
    pick(view, picked, fl!("sidebar-none-gone"), window, cx);
}

/// Picks `picked` in the sidebar, with the Branches section open; says `none` instead
/// when there is nothing to pick.
fn pick(
    view: &Entity<RepoView>,
    picked: Vec<PickedRef>,
    none: String,
    window: &mut Window,
    cx: &mut App,
) {
    if picked.is_empty() {
        window.push_notification(none, cx);
        return;
    }
    view.update(cx, |this, cx| {
        this.collapsed.retain(|s| *s != super::Section::Branches);
        for picked in &picked {
            if let PickedRef::Branch(name) = picked {
                this.expanded_folders
                    .extend(crate::ref_tree::folder_keys("branch", name));
            }
        }
        this.sidebar_keys.selection.set(picked);
        cx.notify();
    });
}
