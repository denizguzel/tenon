//! Where a repository's views (Local Changes with the number of changes, History,
//! References) are switched, as picked in Preferences ([`ViewSwitcher`]): a segmented switch
//! in the toolbar, rows at the top of the sidebar, or a narrow icon rail at the left edge.
//! The Worktrees overview and the terminal sit in the toolbar, or in the rail when there
//! is one.

use gpui_kit::{AnyElement, App, ClickEvent, Context, IntoElement, Window};
use tenon_kit::chrome::{IconRail, RailItem, RailLayout};
use tenon_kit::controls::{IconButton, Segment, Segmented};

use super::{Mode, RepoView};
use crate::i18n::fl;
use crate::settings::ViewSwitcher;
use crate::ui::icons::Ph;

/// The views in the order every switch shows them.
const VIEWS: [Mode; 3] = [Mode::LocalChanges, Mode::History, Mode::References];

/// What a rail entry does when clicked.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Entry {
    View(Mode),
    Worktrees,
    Terminal,
}

/// Where the views are switched, from Preferences.
pub(super) fn view_switcher(cx: &App) -> ViewSwitcher {
    crate::ui::diff_settings::get(cx).view_switcher
}

impl RepoView {
    /// The view's id, icon, name and tooltip; `long` names it in full (rows in the
    /// sidebar), otherwise in a word (rail tooltips, the toolbar's switch).
    fn view_parts(mode: Mode, long: bool) -> (&'static str, Ph, String, String) {
        match mode {
            Mode::LocalChanges => (
                "rail-changes",
                Ph::GitDiff,
                if long {
                    fl!("sidebar-local-changes")
                } else {
                    fl!("rail-changes")
                },
                crate::i18n::fl_os!("rail-changes-tooltip", "rail-changes-tooltip-macos"),
            ),
            Mode::History => (
                "rail-history",
                Ph::ClockCounterClockwise,
                fl!("rail-history"),
                crate::i18n::fl_os!("rail-history-tooltip", "rail-history-tooltip-macos"),
            ),
            Mode::References => (
                "rail-references",
                Ph::GitBranch,
                if long {
                    fl!("references-view")
                } else {
                    fl!("rail-references")
                },
                crate::i18n::fl_os!("rail-references-tooltip", "rail-references-tooltip-macos"),
            ),
        }
    }

    fn rail_item(&self, entry: Entry, long: bool, cx: &mut Context<Self>) -> RailItem {
        let (id, icon, label, tooltip) = match entry {
            Entry::View(mode) => Self::view_parts(mode, long),
            Entry::Worktrees => (
                "rail-worktrees",
                Ph::Folders,
                fl!("rail-worktrees"),
                fl!("rail-worktrees-tooltip"),
            ),
            Entry::Terminal => (
                "rail-terminal",
                Ph::TerminalWindow,
                fl!("rail-terminal"),
                fl!("menu-open-console"),
            ),
        };
        let item = RailItem::new(id, icon, label)
            .tooltip(tooltip)
            .selected(matches!(entry, Entry::View(mode) if mode == self.mode))
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                this.rail_clicked(entry, window, cx)
            }));
        if entry == Entry::View(Mode::LocalChanges) {
            item.count(self.status.entries.len())
        } else {
            item
        }
    }

    /// The icon rail at the left edge, when the views are switched there.
    pub(super) fn render_rail(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if view_switcher(cx) != ViewSwitcher::Rail {
            return None;
        }
        let mut rail = IconRail::new("repo-rail", fl!("rail-label")).layout(RailLayout::Compact);
        for mode in VIEWS {
            rail = rail.view(self.rail_item(Entry::View(mode), false, cx));
        }
        let rail = rail
            .separator()
            .action(self.rail_item(Entry::Worktrees, false, cx))
            .action(self.rail_item(Entry::Terminal, false, cx));
        Some(rail.into_any_element())
    }

    /// The views as rows at the top of the sidebar, when they are switched there.
    pub(super) fn render_view_list(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if view_switcher(cx) != ViewSwitcher::Sidebar {
            return None;
        }
        let mut list = IconRail::new("repo-rail", fl!("rail-label")).layout(RailLayout::List);
        for mode in VIEWS {
            list = list.view(self.rail_item(Entry::View(mode), true, cx));
        }
        Some(list.into_any_element())
    }

    /// The views as a segmented switch in the toolbar, when they are switched there.
    pub(super) fn render_view_switch(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if view_switcher(cx) != ViewSwitcher::Toolbar {
            return None;
        }
        let changes = self.status.entries.len();
        let segments = VIEWS.map(|mode| {
            let (_, icon, label, _) = Self::view_parts(mode, false);
            let segment = Segment::new(label).icon(icon);
            if mode == Mode::LocalChanges {
                segment.count(changes)
            } else {
                segment
            }
        });
        let selected = VIEWS.iter().position(|mode| *mode == self.mode);
        let view = cx.entity().downgrade();
        Some(
            Segmented::new("repo-views", segments)
                .small()
                .selected(selected)
                .on_change(move |ix, _, cx| {
                    if let Some(mode) = VIEWS.get(ix).copied() {
                        let _ = view.update(cx, |this, cx| this.set_mode(mode, cx));
                    }
                })
                .into_any_element(),
        )
    }

    /// The Worktrees overview and the terminal as toolbar buttons, unless the rail holds
    /// them.
    pub(super) fn render_tool_buttons(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        if view_switcher(cx) == ViewSwitcher::Rail {
            return Vec::new();
        }
        vec![
            IconButton::new("rail-worktrees", Ph::Folders, fl!("rail-worktrees-tooltip"))
                .small()
                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                    this.rail_clicked(Entry::Worktrees, window, cx)
                }))
                .into_any_element(),
            IconButton::new(
                "rail-terminal",
                Ph::TerminalWindow,
                fl!("menu-open-console"),
            )
            .small()
            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                this.rail_clicked(Entry::Terminal, window, cx)
            }))
            .into_any_element(),
        ]
    }

    fn rail_clicked(&mut self, entry: Entry, window: &mut Window, cx: &mut Context<Self>) {
        match entry {
            Entry::View(mode) => self.set_mode(mode, cx),
            Entry::Worktrees => self.show_worktrees(window, cx),
            Entry::Terminal => self.open_terminal(window, cx),
        }
    }
}
