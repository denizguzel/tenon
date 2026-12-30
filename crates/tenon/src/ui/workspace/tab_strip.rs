//! The tab strip: repository tabs, group chips, drop markers and the tab menus.

use std::rc::Rc;

use crate::ui::icons::Ph;
use gpui_kit::{
    AnyElement, App, AppContext as _, ClickEvent, Context, ElementId, Entity,
    InteractiveElement as _, IntoElement, SharedString, StatefulInteractiveElement as _,
    Styled as _, Window, div, prelude::FluentBuilder as _,
};
use tenon_kit::chrome::metrics::GROUP_EDGE;
use tenon_kit::chrome::{Tab, TabGroupChip, TabMarker, TabStatus, TabStrip};
use tenon_kit::menu::ContextMenuExt as _;
use tenon_kit::menu::{Menu, MenuItem};
use tenon_kit::tree::{DragGhost, Edge, GhostShape, drop_tint, insertion_edge};

use crate::i18n::fl;
use crate::ui::repo_view::linux_path;

use super::{DraggedGroup, DraggedTab, TabState, Workspace};

impl Workspace {
    /// The repository tabs on a row of their own, "+" after them. Tabs are as wide as their
    /// title; past the window's width the strip scrolls sideways (the mouse wheel scrolls it
    /// too), the active tab is kept in view and an "All tabs" menu lists every tab.
    pub(super) fn render_tabs(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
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
        let mut strip = TabStrip::new("repo-tabs")
            .scroll_handle(self.tab_scroll.clone())
            .new_tab(
                crate::i18n::fl_os!("tab-new-tooltip", "tab-new-tooltip-macos"),
                cx.listener(|this, _: &ClickEvent, window, cx| this.open_start_page(window, cx)),
            )
            .overflow_menu(fl!("tab-all-tooltip"), self.all_tabs_menu(cx));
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
                strip = strip.child(group_chip(name, chip, &cx.entity()));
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
            strip = strip.child(self.render_tab(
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
            self.follow_active_tab = true;
            self.tab_scroll.scroll_to_item(active_child);
        }
        if self.follow_active_tab {
            strip = strip.selected_item(active_child);
        }
        strip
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

    /// Tab `ix`: where it lives, its title and its trailing slot, its group's underline and
    /// its context menu. It activates on a click, closes on a middle click and is dragged to
    /// move. Tabs are as wide as their whole title and never shrink: when they do not fit,
    /// the strip scrolls. A pinned or compact tab is only its badge.
    fn render_tab(
        &self,
        ix: usize,
        label: &crate::settings::RepoLabel,
        group_color: Option<gpui_kit::Hsla>,
        suffix: Option<SharedString>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let tab = &self.tabs[ix];
        let (workspace, key) = (cx.entity(), tab.key);
        // Pinned and compact tabs both show only their badge.
        let small = (label.pinned || label.compact) && !tab.path.is_empty();
        let tab_color = label
            .color
            .map(|color| crate::ui::start::label_color(color, cx));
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
        let status = match tab.state {
            TabState::Opening | TabState::Cloning(_) => TabStatus::Loading,
            // A tab whose folder could not be opened says so before it is clicked.
            TabState::Failed(_) => TabStatus::Failed,
            _ => TabStatus::Ready,
        };
        // The full path as opened; the title is only the folder name. A pinned or compact
        // tab, which shows no title, names it first.
        let full_path = (!tab.path.is_empty()).then(|| {
            SharedString::from(if small {
                format!("{title}\n{}", tab.path)
            } else {
                tab.path.clone()
            })
        });
        // Where the repository lives: a WSL distribution or Windows.
        let place = (!tab.path.is_empty()).then(|| match tenon_backend::locate(&tab.path) {
            tenon_backend::Location::Wsl { .. } => Ph::FaLinux,
            tenon_backend::Location::Local(_) => crate::ui::icons::LOCAL_LOGO,
        });
        let dragged = DraggedTab {
            key: tab.key,
            ix,
            title: tab.title.clone(),
        };
        // The accessible name stays the folder's title, without the worktree's repository.
        let name = tab.title.clone();
        let on_drop_tab =
            cx.listener(move |this, drag: &DraggedTab, _, cx| this.drop_tab(drag.key, ix, cx));
        // A group dropped on a tab moves before or after it, the side it came from.
        let on_drop_group = cx.listener(move |this, drag: &DraggedGroup, _, cx| {
            this.move_group(&drag.name, ix, false, cx)
        });
        let mut item = Tab::new(ElementId::Name(format!("tab-{}", tab.key).into()), title)
            .accessible_label(name)
            .selected(ix == self.active)
            .status(status)
            .marker(if dirty {
                TabMarker::Changes
            } else {
                TabMarker::None
            })
            .color(tab_color)
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.activate(ix, cx)))
            .on_close(
                fl!("tab-menu-close"),
                cx.listener(move |this, _: &ClickEvent, _, cx| this.close(ix, cx)),
            )
            .decorate(move |tab| {
                // Drag a tab to move it; a bar on the side it will land on marks the place.
                tab.on_drag(dragged, |drag, _, _, cx| {
                    cx.new(|_| DragGhost::new(drag.title.clone()).shape(GhostShape::Raised))
                })
                .drag_over::<DraggedTab>(move |style, drag, _, cx| {
                    drop_marker(style, drag.ix, ix, cx)
                })
                .on_drop(on_drop_tab)
                .drag_over::<DraggedGroup>(move |style, drag, _, cx| {
                    drop_marker(style, drag.ix, ix, cx)
                })
                .on_drop(on_drop_group)
            })
            .wrap_cell(move |cell| {
                cell.context_menu(move |popup, window, cx| {
                    tab_menu(&workspace, key, cx).build(popup, window, cx)
                })
                .into_any_element()
            });
        if let Some(suffix) = suffix {
            item = item.suffix(suffix);
        }
        if let Some(place) = place {
            item = item.icon(place);
        }
        if let Some(path) = full_path {
            item = item.tooltip(path);
        }
        // A group's tabs are underlined in its color.
        if label.group.is_some() {
            item = item.group(group_color);
        }
        if small {
            item = item.badge(crate::ui::start::tab_badge(&tab.path, &tab.title, cx));
        }
        item
    }

    /// The "All tabs" menu, offered by the strip once it overflows.
    fn all_tabs_menu(&self, cx: &mut Context<Self>) -> Menu {
        let workspace = cx.entity();
        let suffixes = self.title_suffixes();
        let titles: Vec<SharedString> = self
            .tabs
            .iter()
            .zip(suffixes)
            .map(|(tab, suffix)| match suffix {
                Some(suffix) => format!("{} · {suffix}", tab.title).into(),
                None => tab.title.clone(),
            })
            .collect();
        Menu::new().items(titles.into_iter().enumerate().map(|(ix, title)| {
            let workspace = workspace.clone();
            MenuItem::new(title)
                .checked(ix == self.active)
                .on_click(move |_, _, cx| workspace.update(cx, |this, cx| this.activate(ix, cx)))
        }))
    }
}

/// The menu of a repository tab: its paths, where to open it, and closing tabs.
fn tab_menu(workspace: &Entity<Workspace>, key: u64, cx: &App) -> Menu {
    let this = workspace.read(cx);
    let Some(tab) = this.tabs.iter().find(|tab| tab.key == key) else {
        return Menu::new();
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
        MenuItem::new(label).on_click(move |_, window, cx| {
            crate::ui::copy_to_clipboard(text.clone(), window, cx);
        })
    };
    let pinned = super::tabs::is_pinned(&path, cx);
    let compact = !path.is_empty() && crate::ui::repo_label(&path, cx).compact;
    let any_failed = this
        .tabs
        .iter()
        .any(|tab| matches!(tab.state, TabState::Failed(_)));
    // The color and group submenus are the Start page's.
    let mut menu = Menu::new();
    if !path.is_empty() {
        let pin_workspace = workspace.clone();
        menu = menu
            .item(
                MenuItem::new(if pinned {
                    fl!("tab-menu-unpin")
                } else {
                    fl!("tab-menu-pin")
                })
                .on_click(move |_, _, cx| {
                    pin_workspace.update(cx, |this, cx| this.toggle_pin(key, cx))
                }),
            )
            // A pinned tab is small already.
            .when(!pinned, |menu| {
                let compact_path = path.clone();
                menu.item(
                    MenuItem::new(if compact {
                        fl!("tab-menu-expand")
                    } else {
                        fl!("tab-menu-compact")
                    })
                    .on_click(move |_, _, cx| {
                        crate::ui::update_repo_label(&compact_path, cx, |label| {
                            label.compact = !label.compact
                        })
                    }),
                )
            })
            .separator()
            .item(copy(fl!("tab-menu-copy-path"), path.clone()));
        if let Some(linux) = linux_path(&path) {
            menu = menu.item(copy(fl!("tab-menu-copy-linux-path"), linux));
        }
        let label = crate::ui::repo_label(&path, cx);
        let groups = crate::ui::repo_groups(cx);
        menu = menu
            .separator()
            .append(crate::ui::start::repo_color_menu(&path, label.color))
            .append(crate::ui::start::repo_group_menu(
                &path,
                label.group,
                groups,
            ));
    }
    menu = menu.separator();
    if let Some(view) = view {
        let console = view.clone();
        let settings_workspace = workspace.clone();
        menu = menu
            .item(
                MenuItem::new(crate::i18n::fl_os!(
                    "menu-open-explorer",
                    "menu-open-explorer-macos",
                    "menu-open-explorer-linux"
                ))
                .on_click(move |_, window, cx| {
                    view.update(cx, |view, cx| view.open_in_explorer(window, cx))
                }),
            )
            .item(
                MenuItem::new(fl!("menu-open-console")).on_click(move |_, window, cx| {
                    console.update(cx, |view, cx| view.open_terminal(window, cx))
                }),
            )
            .item(
                MenuItem::new(fl!("menu-repo-settings")).on_click(move |_, window, cx| {
                    // Preferences shows the active tab's repository: this one first.
                    settings_workspace.update(cx, |this, cx| {
                        if let Some(ix) = this.tabs.iter().position(|tab| tab.key == key) {
                            this.activate(ix, cx);
                        }
                        this.open_preferences_at(
                            super::super::preferences::Target::Repository,
                            window,
                            cx,
                        );
                    })
                }),
            );
        if let Some(url) = web_url {
            menu = menu.item(
                MenuItem::new(fl!("tab-menu-open-web")).on_click(move |_, _, cx| cx.open_url(&url)),
            );
        }
    }
    let close =
        |label: String, enabled: bool, action: fn(&mut Workspace, u64, &mut Context<Workspace>)| {
            let workspace = workspace.clone();
            MenuItem::new(label)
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
fn group_chip(name: &str, chip: GroupChip, workspace: &Entity<Workspace>) -> AnyElement {
    let GroupChip {
        first_ix,
        color,
        collapsed,
        count,
    } = chip;
    let tooltip = if collapsed {
        fl!("tab-group-expand")
    } else {
        fl!("tab-group-collapse")
    };
    let (click, menu, drop) = (workspace.clone(), workspace.clone(), workspace.clone());
    let (click_name, menu_name, drop_name) = (name.to_owned(), name.to_owned(), name.to_owned());
    let group_drop = workspace.clone();
    let dragged = DraggedGroup {
        name: name.to_owned(),
        ix: first_ix,
    };
    // The middle of the chip collapses the group on a click and takes a dropped tab into
    // the group; its left edge is where a tab or group lands right before the group (and,
    // for the last group in the strip, a [`group_edge`] after it where one lands after it).
    let edge_workspace = workspace.clone();
    let edge_name = name.to_owned();
    TabGroupChip::new(
        ElementId::Name(format!("tab-group-{name}").into()),
        name.to_owned(),
    )
    .color(color)
    .collapsed(collapsed)
    .count(count)
    .tooltip(tooltip)
    .on_click(move |_, _, cx| {
        click.update(cx, |this, cx| this.toggle_group(&click_name, cx));
    })
    .decorate(move |chip| {
        chip.drag_over::<DraggedTab>(|style, _, _, cx| drop_tint(style, cx))
            .on_drop(move |drag: &DraggedTab, _, cx| {
                drop.update(cx, |this, cx| this.join_group(drag.key, &drop_name, cx));
            })
            // Drag the chip to move the whole group.
            .on_drag(dragged, |drag, _, _, cx| {
                cx.new(|_| DragGhost::new(drag.name.clone()).shape(GhostShape::Raised))
            })
            .drag_over::<DraggedGroup>(move |style, drag, _, cx| {
                drop_marker(style, drag.ix, first_ix, cx)
            })
            .on_drop(move |drag: &DraggedGroup, _, cx| {
                group_drop.update(cx, |this, cx| {
                    this.move_group(&drag.name, first_ix, true, cx)
                });
            })
    })
    .edge(move |spacer| edge_targets(spacer, &edge_name, true, &edge_workspace))
    .wrap(move |cell| {
        cell.context_menu(move |popup, window, cx| {
            group_menu(&menu, &menu_name, cx).build(popup, window, cx)
        })
        .into_any_element()
    })
    .into_any_element()
}

/// Where a tab or group dropped lands right before the group `name` (its chip's left
/// edge) or, `before` false, right after it (after the last group in the strip).
fn group_edge(name: &str, before: bool, workspace: &Entity<Workspace>) -> gpui_kit::Div {
    edge_targets(
        div().flex_none().w(GROUP_EDGE).h_full(),
        name,
        before,
        workspace,
    )
}

/// Makes `edge` the drop target of [`group_edge`].
fn edge_targets(
    edge_div: gpui_kit::Div,
    name: &str,
    before: bool,
    workspace: &Entity<Workspace>,
) -> gpui_kit::Div {
    let (tab_target, group_target) = (workspace.clone(), workspace.clone());
    let (tab_name, group_name) = (name.to_owned(), name.to_owned());
    let edge = if before { Edge::Before } else { Edge::After };
    edge_div
        .drag_over::<DraggedTab>(move |style, _, _, cx| insertion_edge(style, edge, true, cx))
        .drag_over::<DraggedGroup>(move |style, _, _, cx| insertion_edge(style, edge, true, cx))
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

/// The menu of a group's chip.
fn group_menu(workspace: &Entity<Workspace>, name: &str, cx: &App) -> Menu {
    let current = workspace
        .read(cx)
        .settings
        .tab_groups
        .get(name)
        .and_then(|group| group.color);
    let item =
        |label: String, action: fn(&mut Workspace, &str, &mut Window, &mut Context<Workspace>)| {
            let (workspace, name) = (workspace.clone(), name.to_owned());
            MenuItem::new(label).on_click(move |_, window, cx| {
                workspace.update(cx, |this, cx| action(this, &name, window, cx))
            })
        };
    let (color_workspace, color_name) = (workspace.clone(), name.to_owned());
    let ungroup_name = name.to_owned();
    // The group's tabs, to make them all compact or show their titles again.
    let paths: Vec<String> = workspace
        .read(cx)
        .tabs
        .iter()
        .filter(|tab| super::tabs::tab_group(&tab.path, cx).as_deref() == Some(name))
        .map(|tab| tab.path.clone())
        .collect();
    let all_compact = paths
        .iter()
        .all(|path| crate::ui::repo_label(path, cx).compact);
    Menu::new()
        .item(item(fl!("tab-group-rename"), |this, name, window, cx| {
            this.ask_to_rename_group(name.to_owned(), window, cx)
        }))
        .item(
            MenuItem::new(if all_compact {
                fl!("tab-group-show-titles")
            } else {
                fl!("tab-group-compact")
            })
            .on_click(move |_, _, cx| {
                for path in &paths {
                    crate::ui::update_repo_label(path, cx, |label| label.compact = !all_compact);
                }
            }),
        )
        // The color submenu is the Start page's.
        .append(crate::ui::start::color_menu(
            current,
            Rc::new(move |color, cx| {
                color_workspace.update(cx, |this, cx| this.set_group_color(&color_name, color, cx))
            }),
        ))
        .separator()
        .item(
            MenuItem::new(fl!("tab-group-ungroup"))
                .on_click(move |_, _, cx| crate::ui::regroup_repos(&ungroup_name, None, cx)),
        )
        .item(item(fl!("tab-group-close"), |this, name, _, cx| {
            this.close_group(name, cx)
        }))
}

/// The bar on the side a dragged tab or group will land on: the right when it comes from
/// the left, the left otherwise; none over itself.
fn drop_marker(
    style: gpui_kit::StyleRefinement,
    from: usize,
    to: usize,
    cx: &gpui_kit::App,
) -> gpui_kit::StyleRefinement {
    match from.cmp(&to) {
        std::cmp::Ordering::Greater => insertion_edge(style, Edge::Before, true, cx),
        std::cmp::Ordering::Less => insertion_edge(style, Edge::After, true, cx),
        std::cmp::Ordering::Equal => style,
    }
}
