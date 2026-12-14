//! The rail: a narrow column of icons with labels at the left of a repository, which
//! switches between its views (Local Changes with the number of changes, History,
//! References) and opens the Worktrees overview, a terminal and Preferences.

use gpui_kit::TestSupportExt as _;
use gpui_kit::component::{
    ActiveTheme as _, Icon, StyledExt as _, h_flex, tooltip::Tooltip, v_flex,
};
use gpui_kit::{
    ClickEvent, Context, ElementId, InteractiveElement as _, IntoElement, ParentElement as _, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
    prelude::FluentBuilder as _, px,
};

use super::{Mode, RepoView};
use crate::i18n::fl;
use crate::ui::icons::Ph;

/// The rail's width.
pub(super) const RAIL_WIDTH: f32 = 80.;

/// What a rail entry does when clicked.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Entry {
    View(Mode),
    Worktrees,
    Terminal,
    Preferences,
}

impl RepoView {
    pub(super) fn render_rail(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let changes = self.status.entries.len();
        let item = |id: &'static str,
                    entry: Entry,
                    icon: Ph,
                    label: String,
                    tooltip: String,
                    badge: Option<usize>,
                    cx: &mut Context<Self>| {
            let active = matches!(entry, Entry::View(mode) if mode == self.mode);
            // Preferences is the gear alone, as in most apps; its name is in the tooltip.
            let label_hidden = entry == Entry::Preferences;
            let tooltip: SharedString = tooltip.into();
            v_flex()
                .id(ElementId::Name(id.into()))
                .test_support()
                .role(if matches!(entry, Entry::View(_)) {
                    Role::Tab
                } else {
                    Role::Button
                })
                .aria_label(label.clone())
                .when(matches!(entry, Entry::View(_)), |this| {
                    this.aria_selected(active)
                })
                .relative()
                .w(px(RAIL_WIDTH - 10.))
                .py_1p5()
                .gap_0p5()
                .items_center()
                .rounded(theme.radius_lg)
                .cursor_pointer()
                .when(active, |this| this.bg(theme.list_active))
                .when(!active, |this| this.hover(|this| this.bg(theme.list_hover)))
                .child(Icon::new(icon).size_5().text_color(if active {
                    theme.foreground
                } else {
                    theme.muted_foreground
                }))
                .when(!label_hidden, |this| {
                    this.child(
                        div()
                            .max_w_full()
                            .px_0p5()
                            .truncate()
                            .text_xs()
                            .text_color(if active {
                                theme.foreground
                            } else {
                                theme.muted_foreground
                            })
                            .when(active, |this| this.font_medium())
                            .child(label),
                    )
                })
                .children(badge.filter(|n| *n > 0).map(|n| {
                    div()
                        .absolute()
                        .top(px(2.))
                        .right(px(12.))
                        .min_w(px(16.))
                        .h(px(16.))
                        .px_1()
                        .rounded_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(theme.primary)
                        .text_color(theme.primary_foreground)
                        .text_size(px(10.))
                        .font_medium()
                        .child(if n > 999 {
                            "999+".to_owned()
                        } else {
                            n.to_string()
                        })
                }))
                .tooltip(move |window, cx| Tooltip::new(tooltip.clone()).build(window, cx))
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.rail_clicked(entry, window, cx)
                }))
        };
        let top = v_flex()
            .gap_1()
            .items_center()
            .child(item(
                "rail-changes",
                Entry::View(Mode::LocalChanges),
                Ph::GitDiff,
                fl!("rail-changes"),
                crate::i18n::fl_os!("rail-changes-tooltip", "rail-changes-tooltip-macos"),
                Some(changes),
                cx,
            ))
            .child(item(
                "rail-history",
                Entry::View(Mode::History),
                Ph::ClockCounterClockwise,
                fl!("rail-history"),
                crate::i18n::fl_os!("rail-history-tooltip", "rail-history-tooltip-macos"),
                None,
                cx,
            ))
            .child(item(
                "rail-references",
                Entry::View(Mode::References),
                Ph::GitBranch,
                fl!("rail-references"),
                fl!("references-view"),
                None,
                cx,
            ))
            .child(div().w_8().h_px().my_1().bg(theme.border))
            .child(item(
                "rail-worktrees",
                Entry::Worktrees,
                Ph::TreeStructure,
                fl!("rail-worktrees"),
                fl!("rail-worktrees-tooltip"),
                None,
                cx,
            ))
            .child(item(
                "rail-terminal",
                Entry::Terminal,
                Ph::TerminalWindow,
                fl!("rail-terminal"),
                fl!("menu-open-console"),
                None,
                cx,
            ));
        let bottom = item(
            "rail-preferences",
            Entry::Preferences,
            Ph::Gear,
            fl!("rail-preferences"),
            crate::i18n::fl_os!("rail-preferences-tooltip", "rail-preferences-tooltip-macos"),
            None,
            cx,
        );
        v_flex()
            .id("repo-rail")
            .role(Role::TabList)
            .aria_label(fl!("rail-label"))
            .flex_none()
            .w(px(RAIL_WIDTH))
            .h_full()
            .py_2()
            .items_center()
            .justify_between()
            .border_r_1()
            .border_color(theme.border)
            .bg(theme.sidebar)
            .child(top)
            .child(h_flex().child(bottom))
    }

    fn rail_clicked(&mut self, entry: Entry, window: &mut Window, cx: &mut Context<Self>) {
        match entry {
            Entry::View(mode) => self.set_mode(mode, cx),
            Entry::Worktrees => self.show_worktrees(window, cx),
            Entry::Terminal => self.open_terminal(window, cx),
            Entry::Preferences => {
                window.dispatch_action(Box::new(crate::ui::workspace::OpenPreferences), cx)
            }
        }
    }
}
