//! The repository's rail: an icon column that switches views and opens tools, in one of
//! three layouts ([`RailLayout`]).

use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme as _, Icon, StyledExt as _, h_flex, v_flex};
use gpui_kit::{
    AnyElement, App, ClickEvent, ElementId, InteractiveElement as _, IntoElement,
    ParentElement as _, RenderOnce, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, TestSupportExt as _, Window, div, prelude::FluentBuilder as _, relative,
};

use super::OnClick;
use super::metrics::{RAIL_COUNT_LEFT, RAIL_COUNT_TOP};
use crate::foundations::tokens::{icon, stroke, width};
use crate::foundations::{CountPill, DEFAULT_CAP, Tint, with_count};
use crate::icons::Ph;

/// One rail entry: an icon over a label, a count over the icon, a tooltip. A view
/// ([`IconRail::view`]) is a tab and can be selected; an action opens something.
#[derive(Clone)]
pub struct RailItem {
    id: ElementId,
    icon: Ph,
    label: SharedString,
    tooltip: Option<SharedString>,
    count: usize,
    selected: bool,
    label_hidden: bool,
    on_click: Option<OnClick>,
}

impl RailItem {
    /// `label` is shown under the icon and is the accessible name.
    pub fn new(id: impl Into<ElementId>, icon: Ph, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            icon,
            label: label.into(),
            tooltip: None,
            count: 0,
            selected: false,
            label_hidden: false,
            on_click: None,
        }
    }

    pub fn tooltip(mut self, tooltip: impl Into<SharedString>) -> Self {
        self.tooltip = Some(tooltip.into());
        self
    }

    /// The number of changes on the icon; 0 shows none.
    pub fn count(mut self, count: usize) -> Self {
        self.count = count;
        self
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    /// Shows the icon alone (Preferences is a gear); the label stays the accessible name.
    pub fn label_hidden(mut self, hidden: bool) -> Self {
        self.label_hidden = hidden;
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(std::rc::Rc::new(handler));
        self
    }
}

enum Entry {
    View(RailItem),
    Action(RailItem),
    Separator,
}

/// How an [`IconRail`] lays out its entries.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum RailLayout {
    /// A column of icons with their labels under them.
    #[default]
    Labeled,
    /// A narrow column of icons alone, the current view marked by an accent bar; labels
    /// are in the tooltips.
    Compact,
    /// Full-width rows of icon, label and count, for the top of a sidebar. It fills its
    /// parent and draws no edge of its own.
    List,
}

/// The rail at the left of a repository: views and tools on top, [`IconRail::footer`] items
/// at the bottom.
#[derive(IntoElement)]
pub struct IconRail {
    id: ElementId,
    label: SharedString,
    entries: Vec<Entry>,
    footer: Vec<RailItem>,
    layout: RailLayout,
}

impl IconRail {
    /// `label` names the rail for assistive tools ("Views").
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            entries: Vec::new(),
            footer: Vec::new(),
            layout: RailLayout::Labeled,
        }
    }

    pub fn layout(mut self, layout: RailLayout) -> Self {
        self.layout = layout;
        self
    }

    /// A view, one of which is selected.
    pub fn view(mut self, item: RailItem) -> Self {
        self.entries.push(Entry::View(item));
        self
    }

    /// A tool that opens something.
    pub fn action(mut self, item: RailItem) -> Self {
        self.entries.push(Entry::Action(item));
        self
    }

    pub fn separator(mut self) -> Self {
        self.entries.push(Entry::Separator);
        self
    }

    /// An item at the bottom.
    pub fn footer(mut self, item: RailItem) -> Self {
        self.footer.push(item);
        self
    }
}

fn item(item: RailItem, tab: bool, layout: RailLayout, cx: &App) -> AnyElement {
    match layout {
        RailLayout::Labeled => labeled_item(item, tab, cx),
        RailLayout::Compact => compact_item(item, tab, cx),
        RailLayout::List => list_item(item, tab, cx),
    }
}

fn labeled_item(item: RailItem, tab: bool, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let active = item.selected;
    let tooltip = with_count(
        item.tooltip.clone().unwrap_or_else(|| item.label.clone()),
        item.count,
        DEFAULT_CAP,
    );
    let mut entry = v_flex()
        .id(item.id)
        .test_support()
        .role(if tab { Role::Tab } else { Role::Button })
        .aria_label(item.label.clone())
        .when(tab, |this| this.aria_selected(active))
        .relative()
        .w(width::RAIL_ITEM)
        .py_1p5()
        .gap_0p5()
        .items_center()
        .rounded(theme.radius_lg)
        .cursor_pointer()
        .when(active, |this| this.bg(theme.list_active))
        .when(!active, |this| {
            let hover = theme.list_hover;
            this.hover(move |this| this.bg(hover))
        })
        .child(
            Icon::new(item.icon)
                .size(icon::LARGE)
                .text_color(if active {
                    theme.foreground
                } else {
                    theme.muted_foreground
                }),
        )
        .when(!item.label_hidden, |this| {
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
                    .child(item.label),
            )
        })
        .when(item.count > 0, |this| {
            this.child(
                div()
                    .absolute()
                    .top(RAIL_COUNT_TOP)
                    .left(relative(RAIL_COUNT_LEFT))
                    .child(CountPill::new(item.count).tooltip(false)),
            )
        })
        .tooltip(move |window, cx| Tooltip::new(tooltip.clone()).build(window, cx));
    if let Some(handler) = item.on_click {
        entry = entry.on_click(move |event, window, cx| handler(event, window, cx));
    }
    entry.into_any_element()
}

/// An icon alone in a square; the current view gets the accent's tint, an accent icon and
/// a bar at the rail's left edge.
fn compact_item(item: RailItem, tab: bool, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let active = item.selected;
    let (primary, muted, hover) = (theme.primary, theme.muted_foreground, theme.list_hover);
    let tooltip = with_count(
        item.tooltip.clone().unwrap_or_else(|| item.label.clone()),
        item.count,
        DEFAULT_CAP,
    );
    let mut entry = div()
        .id(item.id)
        .test_support()
        .role(if tab { Role::Tab } else { Role::Button })
        .aria_label(item.label.clone())
        .when(tab, |this| this.aria_selected(active))
        .relative()
        .size(width::RAIL_COMPACT_ITEM)
        .flex()
        .items_center()
        .justify_center()
        .rounded(theme.radius)
        .cursor_pointer()
        .when(active, |this| this.bg(Tint::Selected.of(primary)))
        .when(!active, move |this| this.hover(move |this| this.bg(hover)))
        .when(active, |this| {
            // The bar sits in the rail's padding, against its left edge.
            this.child(
                div()
                    .absolute()
                    .left(gpui_kit::rems(
                        -(width::RAIL_COMPACT.0 - width::RAIL_COMPACT_ITEM.0) / 2.,
                    ))
                    .top_2()
                    .bottom_2()
                    .w(stroke::ACCENT)
                    .rounded_r(stroke::ACCENT)
                    .bg(primary),
            )
        })
        .child(
            Icon::new(item.icon)
                .size(icon::LARGE)
                .text_color(if active { primary } else { muted }),
        )
        .when(item.count > 0, |this| {
            this.child(
                // Spans the tile's width with the pill at its right end, so a wide count
                // grows over the icon and never past the tile into the rail's edge, where
                // the next pane would cover it.
                div()
                    .absolute()
                    .top(-RAIL_COUNT_TOP)
                    .left_0()
                    .right_0()
                    .flex()
                    .justify_end()
                    .child(CountPill::new(item.count).tooltip(false)),
            )
        })
        .tooltip(move |window, cx| Tooltip::new(tooltip.clone()).build(window, cx));
    if let Some(handler) = item.on_click {
        entry = entry.on_click(move |event, window, cx| handler(event, window, cx));
    }
    entry.into_any_element()
}

/// A full-width row: icon, label and the count at the end, the current view on the
/// accent's tint.
fn list_item(item: RailItem, tab: bool, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let active = item.selected;
    let (primary, muted, foreground, hover) = (
        theme.primary,
        theme.muted_foreground,
        theme.sidebar_foreground,
        theme.list_hover,
    );
    let tooltip = item
        .tooltip
        .clone()
        .map(|tooltip| with_count(tooltip, item.count, DEFAULT_CAP));
    let pill_tooltip = tooltip.is_none();
    let mut entry = h_flex()
        .id(item.id)
        .test_support()
        .role(if tab { Role::Tab } else { Role::Button })
        .aria_label(item.label.clone())
        .when(tab, |this| this.aria_selected(active))
        .w_full()
        .h_7()
        .px_2()
        .gap_2()
        .items_center()
        .rounded(theme.radius)
        .text_sm()
        .text_color(foreground)
        .cursor_pointer()
        .when(active, |this| {
            this.bg(Tint::Selected.of(primary)).font_medium()
        })
        .when(!active, move |this| this.hover(move |this| this.bg(hover)))
        .child(
            Icon::new(item.icon)
                .size(icon::DEFAULT)
                .text_color(if active { primary } else { muted }),
        )
        .child(div().flex_1().min_w_0().truncate().child(item.label))
        .when(item.count > 0, |this| {
            this.child(CountPill::new(item.count).tooltip(pill_tooltip))
        })
        .when_some(tooltip, |this, tooltip| {
            this.tooltip(move |window, cx| Tooltip::new(tooltip.clone()).build(window, cx))
        });
    if let Some(handler) = item.on_click {
        entry = entry.on_click(move |event, window, cx| handler(event, window, cx));
    }
    entry.into_any_element()
}

impl RenderOnce for IconRail {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let border = theme.border;
        let layout = self.layout;
        let list = layout == RailLayout::List;
        let top = v_flex()
            .gap_1()
            .when(list, |this| this.w_full().gap_0p5())
            .when(!list, |this| this.items_center())
            .children(self.entries.into_iter().map(|entry| match entry {
                Entry::View(rail_item) => item(rail_item, true, layout, cx),
                Entry::Action(rail_item) => item(rail_item, false, layout, cx),
                Entry::Separator if list => {
                    div().w_full().h_px().my_1().bg(border).into_any_element()
                }
                Entry::Separator => div().w_6().h_px().my_1().bg(border).into_any_element(),
            }));
        let bottom = v_flex()
            .gap_1()
            .when(list, |this| this.w_full())
            .when(!list, |this| this.items_center())
            .children(
                self.footer
                    .into_iter()
                    .map(|rail_item| item(rail_item, false, layout, cx)),
            );
        let rail = v_flex()
            .id(self.id)
            .test_support()
            .role(Role::TabList)
            .aria_label(self.label);
        match layout {
            RailLayout::List => rail.w_full().child(top).child(bottom),
            RailLayout::Labeled | RailLayout::Compact => rail
                .flex_none()
                .w(if layout == RailLayout::Compact {
                    width::RAIL_COMPACT
                } else {
                    width::RAIL
                })
                .h_full()
                .py_2()
                .items_center()
                .justify_between()
                .border_r_1()
                .border_color(border)
                .bg(theme.sidebar)
                .child(top)
                .child(bottom),
        }
    }
}
