//! The tab strip: repository tabs, group chips, drop markers and the tab menus.

use std::rc::Rc;

use crate::ui::icons::Ph;
use gpui_kit::TestSupportExt as _;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _, StyledExt as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    menu::{ContextMenuExt as _, DropdownMenu as _, PopupMenu, PopupMenuItem},
    spinner::Spinner,
    tooltip::Tooltip,
};
use gpui_kit::{
    AnyElement, AppContext as _, ClickEvent, Context, ElementId, Entity, InteractiveElement as _,
    IntoElement, MouseButton, ParentElement as _, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, canvas, div, prelude::FluentBuilder as _,
    px, rems,
};

use crate::i18n::fl;
use crate::ui::repo_view::linux_path;

use super::{DraggedGroup, DraggedTab, TabGhost, TabState, Workspace};

/// How strongly the active tab is washed with its accent.
const ACTIVE_TAB_WASH: f32 = 0.16;
/// How strongly a tab in the background shows its repository's color; kept well under
/// [`ACTIVE_TAB_WASH`] so the active tab stays the loudest one.
const INACTIVE_TAB_TINT: f32 = 0.06;

impl Workspace {
    /// The repository tabs on a row of their own, "+" after them. Tabs shrink down to a
    /// minimum width; past that the strip scrolls sideways (the mouse wheel scrolls it too),
    /// the active tab is kept in view and an "All tabs" menu lists every tab.
    pub(super) fn render_tabs(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let active_key = self.tabs.get(self.active).map(|tab| tab.key);
        let labels: Vec<crate::settings::RepoLabel> = self
            .tabs
            .iter()
            .map(|tab| crate::ui::repo_label(&tab.path, cx))
            .collect();
        let suffixes = self.title_suffixes();
        // The strip's children: group chips among the tabs, so the active tab's child index
        // differs from its tab index.
        let mut children = 0;
        let mut active_child = 0;
        let mut previous_group: Option<&str> = None;
        let mut strip = h_flex()
            .id("repo-tabs")
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_x_scroll()
            .track_scroll(&self.tab_scroll);
        for (ix, label) in labels.iter().enumerate() {
            let active = ix == self.active;
            let pinned = label.pinned && !self.tabs[ix].path.is_empty();
            // A pinned tab stays out of its group.
            let group = label.group.as_deref().filter(|_| !pinned);
            let group_state = group.and_then(|name| self.settings.tab_groups.get(name));
            let group_color = group_state
                .and_then(|state| state.color)
                .map(|color| crate::ui::start::label_color(color, cx));
            if let Some(name) = group.filter(|&name| previous_group != Some(name)) {
                let collapsed = group_state.is_some_and(|state| state.collapsed);
                let count = labels
                    .iter()
                    .filter(|label| !label.pinned && label.group.as_deref() == Some(name))
                    .count();
                let chip = GroupChip {
                    first_ix: ix,
                    color: group_color,
                    collapsed,
                    count,
                };
                strip = strip.child(group_chip(name, chip, &cx.entity(), cx));
                children += 1;
            }
            previous_group = group;
            // A collapsed group shows only its chip, and its tab if that is the active one.
            if group_state.is_some_and(|state| state.collapsed) && !active {
                continue;
            }
            if active {
                active_child = children;
            }
            children += 1;
            strip = strip.child(self.render_tab_cell(
                ix,
                label,
                group_color.filter(|_| !pinned),
                suffixes[ix].clone(),
                cx,
            ));
        }
        // After the last group in the strip (expanded or not), a drop edge for what goes
        // after it; elsewhere the next chip's or tab's edge is that place.
        if let Some(name) = labels
            .last()
            .filter(|label| !label.pinned)
            .and_then(|label| label.group.as_deref())
        {
            strip = strip.child(group_edge(name, false, &cx.entity()));
        }
        if active_key != self.revealed_tab {
            self.revealed_tab = active_key;
            self.tab_scroll.scroll_to_item(active_child);
        }
        h_flex()
            .flex_none()
            .w_full()
            .h_8()
            .min_w_0()
            .overflow_hidden()
            .bg(theme.tab_bar)
            .border_t_1()
            .border_b_1()
            .border_color(theme.border)
            .child(strip)
            .child(self.watch_tab_overflow())
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .px_1()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .children(self.all_tabs_button(cx))
                    .child(
                        Button::new("tab-new")
                            .ghost()
                            .xsmall()
                            .icon(Ph::Plus)
                            .accessibility_label(crate::i18n::fl_os!(
                                "tab-new-tooltip",
                                "tab-new-tooltip-macos"
                            ))
                            .tooltip(crate::i18n::fl_os!(
                                "tab-new-tooltip",
                                "tab-new-tooltip-macos"
                            ))
                            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                                this.open_start_page(window, cx)
                            })),
                    ),
            )
    }

    /// What each tab shows after its title so tabs with the same title can be told apart.
    fn title_suffixes(&self) -> Vec<Option<SharedString>> {
        let entries: Vec<(&str, &str)> = self
            .tabs
            .iter()
            .map(|tab| (tab.title.as_ref(), tab.path.as_str()))
            .collect();
        crate::tab_titles::distinguishers(&entries)
            .into_iter()
            .map(|suffix| suffix.map(SharedString::from))
            .collect()
    }

    /// The strip's cell of tab `ix`: the tab, its group's underline and its context menu.
    /// Tabs are as wide as their title within limits; the active one is never cut short,
    /// a pinned one is only its badge and one that could not open is kept narrow.
    fn render_tab_cell(
        &self,
        ix: usize,
        label: &crate::settings::RepoLabel,
        group_color: Option<gpui_kit::Hsla>,
        suffix: Option<SharedString>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme().clone();
        let tab = &self.tabs[ix];
        let (workspace, key) = (cx.entity(), tab.key);
        let active = ix == self.active;
        let pinned = label.pinned && !tab.path.is_empty();
        let failed = matches!(tab.state, TabState::Failed(_));
        let tab_color = label
            .color
            .map(|color| crate::ui::start::label_color(color, cx));
        div()
            .relative()
            .map(|this| {
                if pinned {
                    this.flex_none()
                } else if active {
                    this.flex_none().min_w(rems(4.5)).max_w(rems(22.))
                } else if failed {
                    this.min_w(rems(3.5)).max_w(rems(11.))
                } else {
                    this.min_w(rems(4.5)).max_w(rems(15.))
                }
            })
            .h_full()
            .border_r_1()
            .border_color(theme.border.opacity(0.6))
            .child(self.render_tab(ix, tab_color, suffix, pinned, cx))
            // A group's tabs are underlined in its color.
            .when(label.group.is_some() && !pinned, |this| {
                this.child(
                    div()
                        .absolute()
                        .bottom_0()
                        .left_0()
                        .right_0()
                        .h(gpui_kit::px(2.))
                        .bg(group_color.unwrap_or(theme.muted_foreground)),
                )
            })
            .context_menu(move |menu, window, cx| tab_menu(menu, &workspace, key, window, cx))
    }

    /// Tab `ix`: where it lives, its title and its trailing slot; it activates on a click,
    /// closes on a middle click and is dragged to move.
    fn render_tab(
        &self,
        ix: usize,
        tab_color: Option<gpui_kit::Hsla>,
        suffix: Option<SharedString>,
        pinned: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme().clone();
        let tab = &self.tabs[ix];
        let active = ix == self.active;
        let dirty = match &tab.state {
            TabState::Open(view) => view.read(cx).has_changes(),
            _ => false,
        };
        // A linked worktree's tab names the repository it belongs to first.
        let title: SharedString = match &tab.state {
            TabState::Open(view) => view.read(cx).main_repo_name(),
            _ => None,
        }
        .map(|main| format!("{main} › {}", tab.title).into())
        .unwrap_or_else(|| tab.title.clone());
        let loading = matches!(tab.state, TabState::Opening | TabState::Cloning(_));
        // A tab whose folder could not be opened says so before it is clicked.
        let failed = matches!(tab.state, TabState::Failed(_));
        // The full path as opened; the title is only the folder name. A pinned tab, which
        // shows no title, names it first.
        let full_path = (!tab.path.is_empty()).then(|| {
            SharedString::from(if pinned {
                format!("{title}\n{}", tab.path)
            } else {
                tab.path.clone()
            })
        });
        let badge = pinned.then(|| crate::ui::start::tab_badge(&tab.path, &tab.title, cx));
        // Where the repository lives: a WSL distribution or Windows.
        let place = (!tab.path.is_empty()).then(|| match tenon_backend::locate(&tab.path) {
            tenon_backend::Location::Wsl { .. } => Ph::FaLinux,
            tenon_backend::Location::Local(_) => crate::ui::icons::LOCAL_LOGO,
        });
        h_flex()
            .id(ElementId::Name(format!("tab-{}", tab.key).into()))
            .test_support()
            .role(Role::Tab)
            .aria_label(tab.title.clone())
            .aria_selected(active)
            .group("tab")
            .relative()
            .h_full()
            .when(pinned, |this| this.px_2())
            .when(!pinned, |this| this.pl_3().pr_1())
            .gap_1p5()
            .text_sm()
            .when(failed && !active, |this| this.opacity(0.55))
            .when(active, |this| {
                // The active tab has to win over tabs tinted with their repository's
                // color: it is washed with the accent (or its own color), carries it
                // along its top edge and has the only strong title.
                let accent = tab_color.unwrap_or(theme.primary);
                this.bg(theme.tab_active)
                    .text_color(theme.foreground)
                    .font_semibold()
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .bg(accent.opacity(ACTIVE_TAB_WASH)),
                    )
                    .child(
                        div()
                            .absolute()
                            .top_0()
                            .left_0()
                            .right_0()
                            .h(gpui_kit::px(3.))
                            .bg(accent),
                    )
            })
            .when(!active, |this| {
                this.text_color(theme.foreground.opacity(0.8))
                    .when_some(tab_color, |this, color| {
                        this.bg(color.opacity(INACTIVE_TAB_TINT))
                    })
                    .hover(|this| this.bg(theme.list_hover))
            })
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.activate(ix, cx)))
            // Drag a tab to move it; a bar on the side it will land on marks the place.
            .on_drag(
                DraggedTab {
                    key: tab.key,
                    ix,
                    title: tab.title.clone(),
                },
                move |drag, _, _, cx| {
                    cx.new(|_| TabGhost {
                        title: drag.title.clone(),
                    })
                },
            )
            .drag_over::<DraggedTab>(move |style, drag, _, cx| {
                let marker = cx.theme().primary;
                match drag.ix.cmp(&ix) {
                    std::cmp::Ordering::Greater => style.border_l_2().border_color(marker),
                    std::cmp::Ordering::Less => {
                        style.border_l_0().border_r_2().border_color(marker)
                    }
                    std::cmp::Ordering::Equal => style,
                }
            })
            .on_drop(
                cx.listener(move |this, drag: &DraggedTab, _, cx| this.drop_tab(drag.key, ix, cx)),
            )
            // A group dropped on a tab moves before or after it, the side it came from.
            .drag_over::<DraggedGroup>(move |style, drag, _, cx| {
                group_drop_marker(style, drag.ix, ix, cx)
            })
            .on_drop(cx.listener(move |this, drag: &DraggedGroup, _, cx| {
                this.move_group(&drag.name, ix, false, cx)
            }))
            .on_mouse_down(
                MouseButton::Middle,
                cx.listener(move |this, _, _, cx| this.close(ix, cx)),
            )
            .when(loading, |this| this.child(Spinner::new().xsmall()))
            .when(failed, |this| {
                this.child(Icon::new(Ph::Warning).size_3p5().text_color(theme.warning))
            })
            .when_some(badge.filter(|_| !loading && !failed), |this, badge| {
                // The dot of a repository with changes sits on the badge.
                this.child(div().relative().child(badge).when(dirty, |this| {
                    this.child(
                        div()
                            .absolute()
                            .top(px(-2.))
                            .right(px(-2.))
                            .size_2()
                            .rounded_full()
                            .border_1()
                            .border_color(theme.tab_bar)
                            .bg(if active {
                                theme.primary
                            } else {
                                theme.muted_foreground
                            }),
                    )
                }))
            })
            .when_some(
                place.filter(|_| !loading && !failed && !pinned),
                |this, icon| {
                    this.child(Icon::new(icon).size_4().text_color(match tab_color {
                        Some(color) => color,
                        None if active => theme.primary,
                        None => theme.foreground.opacity(0.7),
                    }))
                },
            )
            .when_some(full_path, |this, path| {
                this.tooltip(move |window, cx| Tooltip::new(path.clone()).build(window, cx))
            })
            .when(!pinned, |this| {
                this.child(
                    h_flex()
                        .flex_1()
                        .min_w_0()
                        .gap_1()
                        // The title gives way last: the folder after it is cut first.
                        .child(
                            div()
                                .flex_shrink_0()
                                .max_w(rems(11.))
                                .truncate()
                                .child(title),
                        )
                        .children(suffix.map(|suffix| {
                            div()
                                .min_w_0()
                                .max_w(rems(8.))
                                .truncate()
                                .text_xs()
                                .font_normal()
                                .text_color(theme.muted_foreground)
                                .child(suffix)
                        })),
                )
                .child(tab_trailing_slot(tab.key, ix, active, dirty, cx))
            })
    }

    /// An invisible element that notes whether the strip overflows. That is known only
    /// after layout: it is noted while painting and the window redraws once when it
    /// changes, so the "All tabs" menu appears and disappears with it.
    fn watch_tab_overflow(&self) -> impl IntoElement {
        let overflow = self.tabs_overflow.clone();
        let scroll = self.tab_scroll.clone();
        canvas(
            move |_, window, _| {
                let now = scroll.max_offset().x > px(0.);
                if overflow.replace(now) != now {
                    window.refresh();
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_0()
    }

    /// The "All tabs" menu button, once the strip overflows.
    fn all_tabs_button(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        self.tabs_overflow.get().then(|| {
            let workspace = cx.entity();
            let suffixes = self.title_suffixes();
            let entries: Vec<(SharedString, bool)> = self
                .tabs
                .iter()
                .zip(suffixes)
                .enumerate()
                .map(|(ix, (tab, suffix))| {
                    let title = match suffix {
                        Some(suffix) => format!("{} · {suffix}", tab.title).into(),
                        None => tab.title.clone(),
                    };
                    (title, ix == self.active)
                })
                .collect();
            Button::new("tab-all")
                .ghost()
                .xsmall()
                .icon(Ph::CaretDown)
                .accessibility_label(fl!("tab-all-tooltip"))
                .tooltip(fl!("tab-all-tooltip"))
                .dropdown_menu(move |menu, _, _| {
                    entries.iter().enumerate().fold(
                        menu.scrollable(true),
                        |menu, (ix, (title, active))| {
                            let workspace = workspace.clone();
                            menu.item(PopupMenuItem::new(title.clone()).checked(*active).on_click(
                                move |_, _, cx| {
                                    workspace.update(cx, |this, cx| this.activate(ix, cx))
                                },
                            ))
                        },
                    )
                })
        })
    }
}

/// The trailing slot of a tab: a dot while the repository has changes, the close button on
/// hover (and on the active tab when it is clean), so titles never move.
fn tab_trailing_slot(
    key: u64,
    ix: usize,
    active: bool,
    dirty: bool,
    cx: &mut Context<Workspace>,
) -> impl IntoElement {
    let theme = cx.theme().clone();
    div()
        .flex_none()
        .relative()
        .size_5()
        .flex()
        .items_center()
        .justify_center()
        .when(dirty, |this| {
            this.child(
                div()
                    .size_1p5()
                    .rounded_full()
                    .bg(if active {
                        theme.primary
                    } else {
                        theme.muted_foreground
                    })
                    .group_hover("tab", |s| s.invisible()),
            )
        })
        .child(
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .when(!active || dirty, |this| {
                    this.invisible().group_hover("tab", |s| s.visible())
                })
                .child(
                    Button::new(ElementId::Name(format!("tab-close-{key}").into()))
                        .ghost()
                        .xsmall()
                        .compact()
                        .icon(Ph::X)
                        .accessibility_label(fl!("tab-menu-close"))
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            cx.stop_propagation();
                            this.close(ix, cx)
                        })),
                ),
        )
}

/// The menu of a repository tab: its paths, where to open it, and closing tabs.
fn tab_menu(
    menu: PopupMenu,
    workspace: &Entity<Workspace>,
    key: u64,
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    let this = workspace.read(cx);
    let Some(tab) = this.tabs.iter().find(|tab| tab.key == key) else {
        return menu;
    };
    let path = tab.path.clone();
    let view = match &tab.state {
        TabState::Open(view) => Some(view.clone()),
        _ => None,
    };
    let web_url = view.as_ref().and_then(|view| view.read(cx).web_url(cx));
    let has_right = this.tabs.last().is_some_and(|last| last.key != key);
    let has_others = this.tabs.len() > 1;

    let copy = |label: String, text: String| {
        PopupMenuItem::new(label).on_click(move |_, window, cx| {
            crate::ui::copy_to_clipboard(text.clone(), window, cx);
        })
    };
    let pinned = super::tabs::is_pinned(&path, cx);
    let any_failed = this
        .tabs
        .iter()
        .any(|tab| matches!(tab.state, TabState::Failed(_)));
    let mut menu = menu;
    if !path.is_empty() {
        let pin_workspace = workspace.clone();
        menu = menu
            .item(
                PopupMenuItem::new(if pinned {
                    fl!("tab-menu-unpin")
                } else {
                    fl!("tab-menu-pin")
                })
                .on_click(move |_, _, cx| {
                    pin_workspace.update(cx, |this, cx| this.toggle_pin(key, cx))
                }),
            )
            .separator();
        menu = menu.item(copy(fl!("tab-menu-copy-path"), path.clone()));
        if let Some(linux) = linux_path(&path) {
            menu = menu.item(copy(fl!("tab-menu-copy-linux-path"), linux));
        }
    }
    if !path.is_empty() {
        let label = crate::ui::repo_label(&path, cx);
        let groups = crate::ui::repo_groups(cx);
        menu = menu.separator();
        menu = crate::ui::start::repo_color_menu(menu, &path, label.color, window, cx);
        menu = crate::ui::start::repo_group_menu(menu, &path, label.group, groups, window, cx);
    }
    if let Some(view) = view {
        let console = view.clone();
        let settings = view.clone();
        menu = menu
            .separator()
            .item(
                PopupMenuItem::new(crate::i18n::fl_os!(
                    "menu-open-explorer",
                    "menu-open-explorer-macos",
                    "menu-open-explorer-linux"
                ))
                .on_click(move |_, window, cx| {
                    view.update(cx, |view, cx| view.open_in_explorer(window, cx))
                }),
            )
            .item(
                PopupMenuItem::new(fl!("menu-open-console")).on_click(move |_, window, cx| {
                    console.update(cx, |view, cx| view.open_terminal(window, cx))
                }),
            )
            .item(
                PopupMenuItem::new(fl!("menu-repo-settings")).on_click(move |_, window, cx| {
                    settings.update(cx, |view, cx| view.open_settings(window, cx))
                }),
            );
        if let Some(url) = web_url {
            menu = menu.item(
                PopupMenuItem::new(fl!("tab-menu-open-web"))
                    .on_click(move |_, _, cx| cx.open_url(&url)),
            );
        }
    }
    let close =
        |label: String, enabled: bool, action: fn(&mut Workspace, u64, &mut Context<Workspace>)| {
            let workspace = workspace.clone();
            PopupMenuItem::new(label)
                .disabled(!enabled)
                .on_click(move |_, _, cx| workspace.update(cx, |this, cx| action(this, key, cx)))
        };
    menu.separator()
        .item(close(fl!("tab-menu-close"), true, |this, key, cx| {
            if let Some(ix) = this.tabs.iter().position(|tab| tab.key == key) {
                this.close(ix, cx);
            }
        }))
        .item(close(
            fl!("tab-menu-close-others"),
            has_others,
            |this, key, cx| this.close_others(key, false, cx),
        ))
        .item(close(
            fl!("tab-menu-close-right"),
            has_right,
            |this, key, cx| this.close_others(key, true, cx),
        ))
        .when(any_failed, |menu| {
            menu.item(close(
                fl!("tab-menu-close-unopened"),
                true,
                |this, _, cx| this.close_unopened(cx),
            ))
        })
}

/// Text that reads on `background`: near-black on light colors, white on dark ones.
fn text_on(background: gpui_kit::Hsla) -> gpui_kit::Hsla {
    let rgb = background.to_rgb();
    let linear = |c: f32| {
        if c <= 0.040_45 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    let luminance = 0.2126 * linear(rgb.r) + 0.7152 * linear(rgb.g) + 0.0722 * linear(rgb.b);
    // The luminance where black and white text have the same contrast.
    if luminance > 0.179 {
        gpui_kit::rgb(0x1d1e22).into()
    } else {
        gpui_kit::white()
    }
}

/// How a group's chip shows.
struct GroupChip {
    /// The index of the group's first tab.
    first_ix: usize,
    color: Option<gpui_kit::Hsla>,
    collapsed: bool,
    /// How many tabs the group has.
    count: usize,
}

/// The chip in front of a group's tabs: its name on its color. A click collapses or
/// expands the group; its menu renames, recolors, ungroups or closes it.
fn group_chip(
    name: &str,
    chip: GroupChip,
    workspace: &Entity<Workspace>,
    cx: &gpui_kit::App,
) -> AnyElement {
    let GroupChip {
        first_ix,
        color,
        collapsed,
        count,
    } = chip;
    let theme = cx.theme();
    let fill = color.unwrap_or(theme.muted);
    let text = if color.is_some() {
        text_on(fill)
    } else {
        theme.foreground
    };
    let tooltip: SharedString = if collapsed {
        fl!("tab-group-expand")
    } else {
        fl!("tab-group-collapse")
    }
    .into();
    let (click, menu, drop) = (workspace.clone(), workspace.clone(), workspace.clone());
    let (click_name, menu_name, drop_name) = (name.to_owned(), name.to_owned(), name.to_owned());
    let group_drop = workspace.clone();
    let dragged = DraggedGroup {
        name: name.to_owned(),
        ix: first_ix,
    };
    // The middle of the chip collapses the group on a click and takes a dropped tab into
    // the group; its left edge is where a tab or group lands right before the group (and,
    // for the last group in the strip, its right edge where one lands after it).
    let chip = h_flex()
        .id(ElementId::Name(format!("tab-group-{name}").into()))
        .h_full()
        .items_center()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(move |_, _, cx| {
            click.update(cx, |this, cx| this.toggle_group(&click_name, cx));
        })
        .tooltip(move |window, cx| Tooltip::new(tooltip.clone()).build(window, cx))
        .drag_over::<DraggedTab>(|style, _, _, cx| style.bg(cx.theme().drop_target))
        .on_drop(move |drag: &DraggedTab, _, cx| {
            drop.update(cx, |this, cx| this.join_group(drag.key, &drop_name, cx));
        })
        // Drag the chip to move the whole group.
        .on_drag(dragged, |drag, _, _, cx| {
            cx.new(|_| TabGhost {
                title: drag.name.clone().into(),
            })
        })
        .drag_over::<DraggedGroup>(move |style, drag, _, cx| {
            group_drop_marker(style, drag.ix, first_ix, cx)
        })
        .on_drop(move |drag: &DraggedGroup, _, cx| {
            group_drop.update(cx, |this, cx| {
                this.move_group(&drag.name, first_ix, true, cx)
            });
        })
        .child(
            h_flex()
                .h_5()
                .px_2()
                .gap_1p5()
                .items_center()
                .rounded(theme.radius)
                .bg(fill)
                .text_color(text)
                .text_xs()
                .font_semibold()
                .child(div().max_w(rems(10.)).truncate().child(name.to_owned()))
                .when(collapsed, |this| {
                    this.child(
                        div()
                            .px_1()
                            .rounded(theme.radius)
                            .bg(text.opacity(0.18))
                            .child(count.to_string()),
                    )
                }),
        )
        .context_menu(move |popup, window, cx| group_menu(popup, &menu, &menu_name, window, cx));
    h_flex()
        .flex_none()
        .h_full()
        .items_center()
        .border_r_1()
        .border_color(theme.border)
        .child(group_edge(name, true, workspace))
        .child(chip)
        .into_any_element()
}

/// Where a tab or group dropped lands right before the group `name` (its chip's left
/// edge) or, `before` false, right after it (after the last group in the strip).
fn group_edge(name: &str, before: bool, workspace: &Entity<Workspace>) -> gpui_kit::Div {
    let (tab_target, group_target) = (workspace.clone(), workspace.clone());
    let (tab_name, group_name) = (name.to_owned(), name.to_owned());
    div()
        .flex_none()
        .w(px(10.))
        .h_full()
        .drag_over::<DraggedTab>(move |style, _, _, cx| edge_marker(style, before, cx))
        .drag_over::<DraggedGroup>(move |style, _, _, cx| edge_marker(style, before, cx))
        .on_drop(move |drag: &DraggedTab, _, cx| {
            tab_target.update(cx, |this, cx| {
                this.place_tab_beside(drag.key, &tab_name, before, cx)
            });
        })
        .on_drop(move |drag: &DraggedGroup, _, cx| {
            group_target.update(cx, |this, cx| {
                this.place_group_beside(&drag.name, &group_name, before, cx)
            });
        })
}

/// The bar of a chip edge a tab or group is dragged over: where it will land.
fn edge_marker(
    style: gpui_kit::StyleRefinement,
    before: bool,
    cx: &gpui_kit::App,
) -> gpui_kit::StyleRefinement {
    let marker = cx.theme().primary;
    if before {
        style.border_l_2().border_color(marker)
    } else {
        style.border_r_2().border_color(marker)
    }
}

/// The menu of a group's chip.
fn group_menu(
    menu: PopupMenu,
    workspace: &Entity<Workspace>,
    name: &str,
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    let current = workspace
        .read(cx)
        .settings
        .tab_groups
        .get(name)
        .and_then(|group| group.color);
    let item =
        |label: String, action: fn(&mut Workspace, &str, &mut Window, &mut Context<Workspace>)| {
            let (workspace, name) = (workspace.clone(), name.to_owned());
            PopupMenuItem::new(label).on_click(move |_, window, cx| {
                workspace.update(cx, |this, cx| action(this, &name, window, cx))
            })
        };
    let menu = menu.item(item(fl!("tab-group-rename"), |this, name, window, cx| {
        this.ask_to_rename_group(name.to_owned(), window, cx)
    }));
    let (color_workspace, color_name) = (workspace.clone(), name.to_owned());
    let menu = crate::ui::start::color_menu(
        menu,
        current,
        Rc::new(move |color, cx| {
            color_workspace.update(cx, |this, cx| this.set_group_color(&color_name, color, cx))
        }),
        window,
        cx,
    );
    let ungroup_name = name.to_owned();
    menu.separator()
        .item(
            PopupMenuItem::new(fl!("tab-group-ungroup"))
                .on_click(move |_, _, cx| crate::ui::regroup_repos(&ungroup_name, None, cx)),
        )
        .item(item(fl!("tab-group-close"), |this, name, _, cx| {
            this.close_group(name, cx)
        }))
}

/// The bar on the side a dragged group will land on: the right when it comes from the
/// left, the left otherwise.
fn group_drop_marker(
    style: gpui_kit::StyleRefinement,
    from: usize,
    to: usize,
    cx: &gpui_kit::App,
) -> gpui_kit::StyleRefinement {
    let marker = cx.theme().primary;
    match from.cmp(&to) {
        std::cmp::Ordering::Greater => style.border_l_2().border_color(marker),
        std::cmp::Ordering::Less => style.border_l_0().border_r_2().border_color(marker),
        std::cmp::Ordering::Equal => style,
    }
}
