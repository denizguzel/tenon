//! The repository toolbar: the current branch, Fetch, Pull and Push, and places.

use crate::ui::icons::Ph;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, Selectable as _, Sizable as _, StyledExt as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    menu::{DropdownMenu as _, PopupMenu, PopupMenuItem},
};
use gpui_kit::{
    AnyElement, ClickEvent, Context, Entity, IntoElement, ParentElement as _, SharedString,
    Styled as _, div, prelude::FluentBuilder as _, px, rems,
};
use tenon_model::{Head, Operation};

use super::{RepoView, RunningKind};
use crate::i18n::fl;
use crate::ui::flow;

impl RepoView {
    /// The header above the active view: the current branch on the left; Fetch, Pull,
    /// Push, the checkpoint and the repository's places on the right (the views are on the rail, `rail.rs`). The workspace
    /// draws it under the tabs for the active repository.
    pub(in crate::ui) fn render_toolbar(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let sidebar_toggle = self.render_sidebar_toggle(cx);
        let sync_group = self.render_sync_group(cx);
        let branch_picker = self.render_branch_picker(cx);
        let checkpoint = self.render_checkpoint(cx);
        let open_in = self.render_open_in(cx);
        h_flex()
            .flex_none()
            .h(rems(2.25))
            .px_2()
            .gap_1()
            .border_b_1()
            .border_color(theme.border)
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_1()
                    .child(sidebar_toggle)
                    .child(branch_picker),
            )
            .child(
                h_flex()
                    .flex_none()
                    .justify_end()
                    .gap_1()
                    .child(sync_group)
                    .child(div().w_px().h_4().mx_1().bg(theme.border))
                    .child(checkpoint)
                    .child(
                        h_flex()
                            .h_6()
                            .rounded(theme.radius)
                            .border_1()
                            .border_color(theme.border)
                            .overflow_hidden()
                            .child(open_in),
                    ),
            )
    }

    /// Shows or hides the sidebar.
    fn render_sidebar_toggle(&self, cx: &gpui_kit::App) -> AnyElement {
        let sidebar_hidden = crate::ui::view_options(cx).sidebar_hidden;
        let label = if sidebar_hidden {
            fl!("header-show-sidebar")
        } else {
            fl!("header-hide-sidebar")
        };
        Button::new("toggle-sidebar")
            .ghost()
            .small()
            .icon(Icon::new(Ph::SidebarSimple))
            .selected(!sidebar_hidden)
            .accessibility_label(label.clone())
            .tooltip_with_action(
                label,
                &crate::ui::app_menu::ToggleSidebar,
                Some("Workspace"),
            )
            .on_click(|_, _, cx| {
                crate::ui::update_view_options(cx, |view| {
                    view.sidebar_hidden = !view.sidebar_hidden
                })
            })
            .into_any_element()
    }

    /// Fetch, Pull and Push as buttons of their own, the commits waiting each way as a
    /// badge on Pull and Push, and a menu with the pull options and stash. While one of
    /// them runs it shows a spinner and a click cancels it; the others wait.
    fn render_sync_group(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let (_, ahead, behind) = self.head_sync();
        let running = self.running.as_ref().map(|r| r.kind);
        let view = cx.entity();
        let has_changes = !self.status.entries.is_empty();
        let button = |id: &'static str,
                      kind: RunningKind,
                      icon: Ph,
                      label: String,
                      tooltip: String,
                      badge: u32,
                      cx: &mut Context<Self>| {
            let busy = running == Some(kind);
            let icon = if busy {
                gpui_kit::component::spinner::Spinner::new()
                    .small()
                    .into_any_element()
            } else {
                Icon::new(icon).small().into_any_element()
            };
            // Not `loading(busy)`: a loading button ignores clicks, and the click cancels.
            Button::new(id)
                .ghost()
                .small()
                .disabled(running.is_some() && !busy)
                .accessibility_label(label.clone())
                .child(
                    h_flex()
                        .gap_1p5()
                        .child(div().relative().child(icon).when(badge > 0, |this| {
                            this.child(
                                div()
                                    .absolute()
                                    .top(px(-7.))
                                    .left(px(8.))
                                    .min_w(px(15.))
                                    .h(px(15.))
                                    .px(px(3.))
                                    .rounded_full()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .bg(theme.primary)
                                    .text_color(theme.primary_foreground)
                                    .text_size(px(10.))
                                    .font_medium()
                                    .child(if badge > 999 {
                                        "999+".to_owned()
                                    } else {
                                        badge.to_string()
                                    }),
                            )
                        }))
                        .child(label),
                )
                .tooltip(if busy {
                    fl!("toolbar-cancel-tooltip")
                } else {
                    tooltip
                })
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.run_remote(kind, window, cx)
                }))
        };
        let fetch = button(
            "sync-fetch",
            RunningKind::Fetch,
            Ph::ArrowsClockwise,
            fl!("header-fetch"),
            fl!("header-fetch-tooltip"),
            0,
            cx,
        );
        let pull = button(
            "sync-pull",
            RunningKind::Pull,
            Ph::ArrowLineDown,
            fl!("header-pull"),
            fl!("header-pull-tooltip", count = behind),
            behind,
            cx,
        );
        let push = button(
            "sync-push",
            RunningKind::Push,
            Ph::ArrowLineUp,
            fl!("header-push"),
            fl!("header-push-tooltip", count = ahead),
            ahead,
            cx,
        );
        let more = Button::new("sync-menu")
            .ghost()
            .small()
            .icon(Icon::new(Ph::DotsThree))
            .accessibility_label(fl!("header-sync-menu"))
            .tooltip(fl!("header-sync-menu"))
            .dropdown_menu(move |menu, _, _| sync_menu(menu, &view, running, has_changes));
        h_flex()
            .gap_0p5()
            .child(fetch)
            .child(pull)
            .child(push)
            .child(more)
            .into_any_element()
    }

    /// "Open in": Explorer, the terminal and the installed editors.
    fn render_open_in(&self, cx: &mut Context<Self>) -> AnyElement {
        let editors = crate::editors::installed();
        let open_view = cx.entity();
        Button::new("open-in")
            .ghost()
            .small()
            .child(
                h_flex()
                    .gap_1()
                    .child(Icon::new(Ph::AppWindow).small())
                    .child(fl!("header-open-in"))
                    .child(Icon::new(Ph::CaretDown).size_3()),
            )
            .accessibility_label(fl!("header-open-in"))
            .tooltip(crate::i18n::fl_os!(
                "header-open-in-tooltip",
                "header-open-in-tooltip-macos",
                "header-open-in-tooltip-linux"
            ))
            .dropdown_menu(move |menu, _, _| open_in_menu(menu, &open_view, &editors))
            .into_any_element()
    }

    /// The current branch at the toolbar's left; a click opens the branch menu: switch,
    /// create, git-flow, and the repository's settings.
    fn render_branch_picker(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let (icon, name): (Ph, SharedString) = match &self.status.head {
            Head::Branch(name) | Head::Unborn(name) => (Ph::GitBranch, name.clone().into()),
            Head::Detached(id) => (
                Ph::GitCommit,
                fl!("head-detached-short", commit = id.get(..8).unwrap_or(id)).into(),
            ),
        };
        let current = match &self.status.head {
            Head::Branch(name) | Head::Unborn(name) => Some(name.clone()),
            Head::Detached(_) => None,
        };
        let branches: Vec<String> = self
            .refs
            .as_ref()
            .map(|refs| refs.branches.iter().map(|b| b.name.clone()).collect())
            .unwrap_or_default();
        let flow = self.flow_context(cx);
        let view = cx.entity();
        Button::new("branch-picker")
            .ghost()
            .small()
            .accessibility_label(name.clone())
            .tooltip(fl!("header-branch-tooltip"))
            .child(
                h_flex()
                    .gap_1p5()
                    .max_w(px(260.))
                    .child(
                        Icon::new(icon)
                            .size_3p5()
                            .flex_none()
                            .text_color(theme.muted_foreground),
                    )
                    .child(div().min_w_0().truncate().font_medium().child(name))
                    .child(
                        Icon::new(Ph::CaretDown)
                            .size_3()
                            .flex_none()
                            .text_color(theme.muted_foreground),
                    ),
            )
            .dropdown_menu(move |menu, window, cx| {
                let mut menu = menu
                    .max_h(window.rem_size() * 20.)
                    .scrollable(true)
                    .min_w(px(260.))
                    .max_w(px(400.))
                    .label(fl!("branch-card-switch"));
                for branch in &branches {
                    let (view, target) = (view.clone(), branch.clone());
                    let is_current = current.as_deref() == Some(branch.as_str());
                    menu = menu.item(
                        PopupMenuItem::new(branch.clone())
                            .checked(is_current)
                            .on_click(move |_, window, cx| {
                                if !is_current {
                                    view.update(cx, |this, cx| {
                                        this.run(
                                            Operation::Checkout {
                                                target: target.clone(),
                                            },
                                            window,
                                            cx,
                                        )
                                    });
                                }
                            }),
                    );
                }
                let new_view = view.clone();
                let settings_view = view.clone();
                let flow = flow.clone();
                menu.separator()
                    .item(PopupMenuItem::new(fl!("menu-bar-new-branch")).on_click(
                        move |_, window, cx| {
                            new_view.update(cx, |this, cx| this.new_branch(None, window, cx));
                        },
                    ))
                    .submenu(fl!("toolbar-git-flow"), window, cx, move |menu, _, _| {
                        flow::menu(menu, &flow)
                    })
                    .separator()
                    .item(PopupMenuItem::new(fl!("menu-repo-settings")).on_click(
                        move |_, window, cx| {
                            settings_view.update(cx, |this, cx| this.open_settings(window, cx));
                        },
                    ))
            })
            .into_any_element()
    }
}

/// A menu row of a muted icon and a label.
fn icon_menu_item(icon: Ph, label: String) -> PopupMenuItem {
    PopupMenuItem::element(move |_, cx| {
        let muted = cx.theme().muted_foreground;
        h_flex()
            .gap_2()
            .child(Icon::new(icon).size_3p5().text_color(muted))
            .child(label.clone())
    })
}

/// The menu after Push: pull with options and stash.
fn sync_menu(
    menu: PopupMenu,
    view: &Entity<RepoView>,
    running: Option<RunningKind>,
    has_changes: bool,
) -> PopupMenu {
    let stash_view = view.clone();
    let options_view = view.clone();
    menu.min_w(gpui_kit::px(220.))
        .item(
            icon_menu_item(Ph::SlidersHorizontal, fl!("menu-pull-options"))
                .disabled(running.is_some())
                .on_click(move |_, window, cx| {
                    options_view.update(cx, |this, cx| this.pull_with_options(window, cx));
                }),
        )
        .separator()
        .item(
            icon_menu_item(Ph::Archive, fl!("menu-stash"))
                .disabled(!has_changes)
                .on_click(move |_, window, cx| {
                    stash_view.update(cx, |this, cx| this.stash(window, cx));
                }),
        )
}

/// The "Open in" menu: Explorer, the terminal and each installed editor.
fn open_in_menu(
    menu: PopupMenu,
    view: &Entity<RepoView>,
    editors: &[(crate::editors::Editor, std::path::PathBuf)],
) -> PopupMenu {
    let (explorer, terminal) = (view.clone(), view.clone());
    let mut menu = menu
        .min_w(gpui_kit::px(220.))
        .item(
            icon_menu_item(
                Ph::FolderOpen,
                crate::i18n::fl_os!(
                    "menu-open-explorer",
                    "menu-open-explorer-macos",
                    "menu-open-explorer-linux"
                ),
            )
            .action(Box::new(crate::ui::app_menu::OpenInExplorer))
            .on_click(move |_, window, cx| {
                explorer.update(cx, |this, cx| this.open_in_explorer(window, cx))
            }),
        )
        .item(
            icon_menu_item(Ph::TerminalWindow, fl!("header-open-terminal"))
                .action(Box::new(crate::ui::app_menu::OpenInConsole))
                .on_click(move |_, window, cx| {
                    terminal.update(cx, |this, cx| this.open_terminal(window, cx))
                }),
        );
    if !editors.is_empty() {
        menu = menu.separator();
    }
    for (editor, launcher) in editors {
        let (view, launcher) = (view.clone(), launcher.clone());
        menu = menu.item(icon_menu_item(Ph::Code, editor.name.to_owned()).on_click(
            move |_, window, cx| {
                view.update(cx, |this, cx| this.open_in_editor(&launcher, window, cx))
            },
        ));
    }
    menu
}
