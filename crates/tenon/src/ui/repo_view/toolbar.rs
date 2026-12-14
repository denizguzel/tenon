//! The repository toolbar (Sync, view switcher, places) and the sidebar's branch card.

use crate::ui::icons::Ph;
use gpui_kit::TestSupportExt as _;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Selectable as _, Sizable as _, StyledExt as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    menu::{DropdownMenu as _, PopupMenu, PopupMenuItem},
    v_flex,
};
use gpui_kit::{
    AnyElement, ClickEvent, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Role, SharedString, StatefulInteractiveElement as _, Styled as _, div,
    prelude::FluentBuilder as _, rems,
};
use tenon_model::{Head, Operation};

use super::{Mode, RepoView, RunningKind, sidebar_width, sync_chip};
use crate::i18n::fl;
use crate::ui::flow;

impl RepoView {
    /// The header above the active view: Sync with its menu on the left, the view
    /// switcher in the middle, and the repository's places on the right. The workspace
    /// draws it under the tabs for the active repository.
    pub(in crate::ui) fn render_toolbar(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let sidebar_toggle = self.render_sidebar_toggle(cx);
        let sync_group = self.render_sync_group(cx);
        let switcher = self.render_view_switcher(cx);
        let checkpoint = self.render_checkpoint(cx);
        let open_in = self.render_open_in(cx);
        let settings = Button::new("repo-settings")
            .ghost()
            .small()
            .icon(Icon::new(Ph::Wrench))
            .accessibility_label(fl!("repo-settings-title"))
            .tooltip(fl!("repo-settings-title"))
            .on_click(
                cx.listener(|this, _: &ClickEvent, window, cx| this.open_settings(window, cx)),
            );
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
                    .gap_1()
                    .child(sidebar_toggle)
                    .child(sync_group),
            )
            .child(switcher)
            .child(
                h_flex()
                    .flex_1()
                    .justify_end()
                    .gap_1()
                    .child(checkpoint)
                    .child(
                        h_flex()
                            .h_6()
                            .rounded(theme.radius)
                            .border_1()
                            .border_color(theme.border)
                            .overflow_hidden()
                            .child(open_in)
                            .child(div().w_px().h_full().bg(theme.border))
                            .child(settings),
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

    /// Sync and its menu as one split button.
    fn render_sync_group(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let (_, ahead, behind) = self.head_sync();
        let running = self.running.as_ref().map(|r| r.kind);
        let view = cx.entity();
        let has_changes = !self.status.entries.is_empty();

        // The button names what a click does: pull when behind, push when ahead, fetch
        // otherwise (or what is running, which a click cancels).
        let action = running.unwrap_or(if behind > 0 {
            RunningKind::Pull
        } else if ahead > 0 {
            RunningKind::Push
        } else {
            RunningKind::Fetch
        });
        let (action_icon, action_label) = match action {
            RunningKind::Pull => (Ph::ArrowLineDown, fl!("header-pull")),
            RunningKind::Push => (Ph::ArrowLineUp, fl!("header-push")),
            _ => (Ph::ArrowsClockwise, fl!("header-fetch")),
        };
        let sync_icon = if running.is_some() {
            gpui_kit::component::spinner::Spinner::new()
                .small()
                .into_any_element()
        } else {
            Icon::new(action_icon).small().into_any_element()
        };
        // Not `loading(busy)`: a loading button ignores clicks, and the click cancels.
        let sync = Button::new("sync")
            .ghost()
            .small()
            .accessibility_label(action_label.clone())
            .child(
                h_flex()
                    .min_w(rems(4.5))
                    .gap_1p5()
                    .child(sync_icon)
                    .child(action_label)
                    // Both counts, so what is waiting both ways is seen at once.
                    .when(behind > 0, |this| {
                        this.child(sync_chip(Ph::ArrowDown, behind, theme.warning, &theme))
                    })
                    .when(ahead > 0, |this| {
                        this.child(sync_chip(Ph::ArrowUp, ahead, theme.success, &theme))
                    }),
            )
            .tooltip(if running.is_some() {
                fl!("toolbar-cancel-tooltip")
            } else {
                fl!("header-sync-tooltip")
            })
            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.sync(window, cx)));
        let sync_menu = Button::new("sync-menu")
            .ghost()
            .small()
            .icon(Icon::new(Ph::CaretDown))
            .accessibility_label(fl!("header-sync-menu"))
            .tooltip(fl!("header-sync-menu"))
            .dropdown_menu(move |menu, _, _| {
                sync_menu(menu, &view, running, ahead, behind, has_changes)
            });
        h_flex()
            .h_6()
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.border)
            .overflow_hidden()
            .child(sync)
            .child(div().w_px().h_full().bg(theme.border))
            .child(sync_menu)
            .into_any_element()
    }

    /// The Local Changes / All Commits switcher, with the change count as a badge.
    fn render_view_switcher(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let changes = self.status.entries.len();
        let has_changes = changes > 0;
        let segment = |id: &'static str, label: String, badge: Option<usize>, mode: Mode| {
            let selected = self.mode == mode;
            h_flex()
                .id(id)
                .test_support()
                .role(Role::Tab)
                .aria_label(label.clone())
                .aria_selected(selected)
                .map(|this| crate::ui::style::segment(this, selected, cx))
                .child(label)
                .children(badge.map(|n| {
                    div()
                        .px_1p5()
                        .rounded_full()
                        .text_xs()
                        .bg(if selected { theme.primary } else { theme.muted })
                        .text_color(if selected {
                            theme.primary_foreground
                        } else {
                            theme.muted_foreground
                        })
                        .child(n.to_string())
                }))
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.set_mode(mode, cx)))
        };
        crate::ui::style::segmented(cx)
            .child(segment(
                "view-changes",
                fl!("sidebar-local-changes"),
                has_changes.then_some(changes),
                Mode::LocalChanges,
            ))
            .child(segment(
                "view-history",
                fl!("sidebar-all-commits"),
                None,
                Mode::History,
            ))
            .child(segment(
                "view-references",
                fl!("references-view"),
                None,
                Mode::References,
            ))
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

    /// The card at the top of the sidebar: the current branch, its upstream and how far
    /// apart they are. A click opens the branch menu: switch, create, git-flow.
    pub(super) fn render_branch_card(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let (upstream, ahead, behind) = self.head_sync();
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
        let chip = |icon: Ph, n: u32, color| sync_chip(icon, n, color, &theme);
        let card = Button::new("branch-card")
            .accessibility_label(name.clone())
            .ghost()
            .mx_2()
            .mt_2()
            .mb_1()
            .h(rems(3.25))
            .px_2p5()
            .rounded(theme.radius_lg)
            .border_1()
            .border_color(theme.border)
            .bg(theme.background)
            .child(
                h_flex()
                    .w_full()
                    .gap_2()
                    .child(
                        div()
                            .flex_none()
                            .size_7()
                            .rounded(theme.radius)
                            .bg(theme.primary.opacity(0.15))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(Icon::new(icon).size_4().text_color(theme.primary)),
                    )
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(div().text_sm().font_semibold().truncate().child(name))
                            .child(
                                h_flex()
                                    .gap_1()
                                    .text_xs()
                                    .text_color(theme.muted_foreground)
                                    .child(div().min_w_0().truncate().child(
                                        upstream.unwrap_or_else(|| fl!("branch-card-no-upstream")),
                                    ))
                                    .when(ahead > 0, |this| {
                                        this.child(chip(Ph::ArrowUp, ahead, theme.success))
                                    })
                                    .when(behind > 0, |this| {
                                        this.child(chip(Ph::ArrowDown, behind, theme.warning))
                                    }),
                            ),
                    )
                    .child(
                        Icon::new(Ph::CaretUpDown)
                            .size_4()
                            .text_color(theme.muted_foreground),
                    ),
            );
        // The menu is as wide as the card: the sidebar less the card's margins.
        let card_rems = sidebar_width(cx) - 1.;
        card.dropdown_menu(move |menu, window, cx| {
            let width = window.rem_size() * card_rems;
            let mut menu = menu
                .max_h(window.rem_size() * 20.)
                .scrollable(true)
                .min_w(width)
                .max_w(width)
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
        })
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

/// One of the sync menu's fetch, pull and push rows, with how many commits it moves.
fn sync_item(
    view: &Entity<RepoView>,
    running: Option<RunningKind>,
    icon: Ph,
    label: String,
    count: Option<(Ph, u32)>,
    kind: RunningKind,
) -> PopupMenuItem {
    let view = view.clone();
    PopupMenuItem::element(move |_, cx| {
        let muted = cx.theme().muted_foreground;
        h_flex()
            .w_full()
            .gap_2()
            .child(Icon::new(icon).size_3p5().text_color(muted))
            .child(div().flex_1().child(label.clone()))
            .children(count.filter(|(_, n)| *n > 0).map(|(arrow, n)| {
                let theme = cx.theme();
                let color = if matches!(arrow, Ph::ArrowUp) {
                    theme.success
                } else {
                    theme.warning
                };
                sync_chip(arrow, n, color, theme)
            }))
    })
    .disabled(running.is_some() && running != Some(kind))
    .on_click(move |_, window, cx| {
        view.update(cx, |this, cx| this.run_remote(kind, window, cx));
    })
}

/// The menu next to Sync: fetch, pull (with options), push and stash.
fn sync_menu(
    menu: PopupMenu,
    view: &Entity<RepoView>,
    running: Option<RunningKind>,
    ahead: u32,
    behind: u32,
    has_changes: bool,
) -> PopupMenu {
    let item = |icon, label, count, kind| sync_item(view, running, icon, label, count, kind);
    let stash_view = view.clone();
    let options_view = view.clone();
    menu.min_w(gpui_kit::px(220.))
        .item(item(
            Ph::ArrowsClockwise,
            fl!("menu-fetch"),
            None,
            RunningKind::Fetch,
        ))
        .item(item(
            Ph::ArrowLineDown,
            fl!("menu-pull"),
            Some((Ph::ArrowDown, behind)),
            RunningKind::Pull,
        ))
        .item(
            icon_menu_item(Ph::SlidersHorizontal, fl!("menu-pull-options"))
                .disabled(running.is_some())
                .on_click(move |_, window, cx| {
                    options_view.update(cx, |this, cx| this.pull_with_options(window, cx));
                }),
        )
        .item(item(
            Ph::ArrowLineUp,
            fl!("menu-push"),
            Some((Ph::ArrowUp, ahead)),
            RunningKind::Push,
        ))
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
