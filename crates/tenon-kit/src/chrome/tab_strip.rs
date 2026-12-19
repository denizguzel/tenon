//! The tab row: tabs and group chips that scroll sideways, an "all tabs" menu once they
//! overflow and a new-tab button.

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::component::{ActiveTheme as _, StyledExt as _, h_flex};
use gpui_kit::{
    AnyElement, App, ClickEvent, Div, ElementId, Hsla, InteractiveElement as _, IntoElement,
    MouseButton, ParentElement as _, RenderOnce, Role, ScrollHandle, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, Window, canvas, div,
    prelude::FluentBuilder as _, px,
};

use super::OnClick;
use super::color::readable_on;
use super::metrics::{GROUP_CHIP_MAX_WIDTH, GROUP_EDGE};
use crate::controls::{ButtonKind, IconButton};
use crate::foundations::Tint;
use crate::foundations::tokens::height;
use crate::icons::Ph;
use crate::menu::{DropdownButton, Menu};

/// The chip in front of a group's tabs: its name on its color, with the number of tabs while
/// collapsed. A click collapses or expands the group; menus and dragging come through
/// [`TabGroupChip::decorate`], [`TabGroupChip::edge`] and [`TabGroupChip::wrap`].
#[derive(IntoElement)]
pub struct TabGroupChip {
    id: ElementId,
    name: SharedString,
    color: Option<Hsla>,
    collapsed: bool,
    count: usize,
    tooltip: Option<SharedString>,
    on_click: Option<OnClick>,
    decorate: Option<super::tab::Decorate>,
    edge: Option<Box<dyn FnOnce(Div) -> Div>>,
    wrap: Option<Box<dyn FnOnce(Div) -> AnyElement>>,
}

impl TabGroupChip {
    pub fn new(id: impl Into<ElementId>, name: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            color: None,
            collapsed: false,
            count: 0,
            tooltip: None,
            on_click: None,
            decorate: None,
            edge: None,
            wrap: None,
        }
    }

    /// The group's color; without one the chip is neutral.
    pub fn color(mut self, color: impl Into<Option<Hsla>>) -> Self {
        self.color = color.into();
        self
    }

    pub fn collapsed(mut self, collapsed: bool) -> Self {
        self.collapsed = collapsed;
        self
    }

    /// How many tabs the group has, shown while collapsed.
    pub fn count(mut self, count: usize) -> Self {
        self.count = count;
        self
    }

    /// "Collapse group" or "Expand group".
    pub fn tooltip(mut self, tooltip: impl Into<SharedString>) -> Self {
        self.tooltip = Some(tooltip.into());
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }

    /// Adds behavior to the chip element: drag, drop targets.
    pub fn decorate(mut self, f: impl FnOnce(Stateful<Div>) -> Stateful<Div> + 'static) -> Self {
        self.decorate = Some(Box::new(f));
        self
    }

    /// Adds behavior to the empty strip in front of the chip, [`GROUP_EDGE`] wide: the place
    /// a tab or group dropped right before this group lands (drag-over, drop).
    pub fn edge(mut self, f: impl FnOnce(Div) -> Div + 'static) -> Self {
        self.edge = Some(Box::new(f));
        self
    }

    /// Wraps the chip's cell: a context menu.
    pub fn wrap(mut self, f: impl FnOnce(Div) -> AnyElement + 'static) -> Self {
        self.wrap = Some(Box::new(f));
        self
    }
}

impl RenderOnce for TabGroupChip {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let fill = self.color.unwrap_or(theme.muted);
        let text = match self.color {
            Some(color) => readable_on(color, theme.background, theme.foreground),
            None => theme.foreground,
        };
        let mut chip = h_flex()
            .id(self.id)
            .role(Role::Button)
            .aria_label(self.name.clone())
            .h_full()
            .items_center()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
        if let Some(handler) = self.on_click {
            chip = chip.on_click(move |event, window, cx| handler(event, window, cx));
        }
        if let Some(tooltip) = self.tooltip {
            chip = chip.tooltip(move |window, cx| {
                gpui_kit::component::tooltip::Tooltip::new(tooltip.clone()).build(window, cx)
            });
        }
        if let Some(decorate) = self.decorate {
            chip = decorate(chip);
        }
        let chip = chip.child(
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
                .child(
                    div()
                        .max_w(GROUP_CHIP_MAX_WIDTH)
                        .truncate()
                        .child(self.name),
                )
                .when(self.collapsed, |this| {
                    this.child(
                        div()
                            .px_1()
                            .rounded(theme.radius)
                            .bg(Tint::Strong.of(text))
                            .child(self.count.to_string()),
                    )
                }),
        );
        let spacer = div().flex_none().w(GROUP_EDGE).h_full();
        let spacer = match self.edge {
            Some(edge) => edge(spacer),
            None => spacer,
        };
        let cell = h_flex()
            .flex_none()
            .h_full()
            .items_center()
            .border_r_1()
            .border_color(theme.border)
            .child(spacer)
            .child(chip.test_support());
        match self.wrap {
            Some(wrap) => wrap(cell),
            None => cell.into_any_element(),
        }
    }
}

/// The row of tabs under the title bar. Tabs are as wide as their title and never shrink;
/// past the width the row scrolls (the wheel too) and, when [`TabStrip::overflow_menu`] is
/// set, an "all tabs" button appears. The new-tab button ([`TabStrip::new_tab`]) stays at
/// the end.
#[derive(IntoElement)]
pub struct TabStrip {
    id: ElementId,
    items: Vec<AnyElement>,
    scroll: Option<ScrollHandle>,
    selected: Option<usize>,
    new_tab: Option<(SharedString, OnClick)>,
    overflow: Option<(SharedString, Menu)>,
}

impl TabStrip {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            items: Vec::new(),
            scroll: None,
            selected: None,
            new_tab: None,
            overflow: None,
        }
    }

    /// A [`super::Tab`] or [`TabGroupChip`], in order.
    pub fn child(mut self, item: impl IntoElement) -> Self {
        self.items.push(item.into_any_element());
        self
    }

    /// The scroll handle, kept by the caller to bring the selected tab into view
    /// (`scroll_to_item`). Without one the strip keeps its own.
    pub fn scroll_handle(mut self, handle: ScrollHandle) -> Self {
        self.scroll = Some(handle);
        self
    }

    /// The item (counted among the children, chips included) that is brought into view
    /// again whenever the tabs or the room for them change size (tabs that finish opening
    /// get wider, the "all tabs" button comes or goes): scrolled into view before, the
    /// selected tab would be pushed out of it.
    pub fn selected_item(mut self, ix: usize) -> Self {
        self.selected = Some(ix);
        self
    }

    /// The "+" button; `label` is its tooltip and accessible name.
    pub fn new_tab(
        mut self,
        label: impl Into<SharedString>,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.new_tab = Some((label.into(), Rc::new(handler)));
        self
    }

    /// The "All tabs" menu, offered once the tabs overflow.
    pub fn overflow_menu(mut self, label: impl Into<SharedString>, menu: Menu) -> Self {
        self.overflow = Some((label.into(), menu));
        self
    }
}

impl RenderOnce for TabStrip {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let scroll = match self.scroll {
            Some(handle) => handle,
            None => window
                .use_keyed_state((self.id.clone(), "scroll".to_string()), cx, |_, _| {
                    ScrollHandle::new()
                })
                .read(cx)
                .clone(),
        };
        // Whether the row overflows is known only after layout: noted while painting, and
        // the window redraws once when it changes.
        let overflowing = window
            .use_keyed_state((self.id.clone(), "overflow".to_string()), cx, |_, _| {
                Rc::new(Cell::new(false))
            })
            .read(cx)
            .clone();
        // How far the row could scroll when last painted: it changes when tabs change width
        // (a tab still opening gets its icons) or the room for them does (the "all tabs"
        // button), never by scrolling, so then the selected item is brought back into view.
        let max_offset = window
            .use_keyed_state((self.id.clone(), "max-offset".to_string()), cx, |_, _| {
                Rc::new(Cell::new(px(0.)))
            })
            .read(cx)
            .clone();
        let watch = {
            let (overflowing, scroll) = (overflowing.clone(), scroll.clone());
            let selected = self.selected;
            canvas(
                move |_, window, _| {
                    let offset = scroll.max_offset().x;
                    let now = offset > px(0.);
                    let resized = max_offset.replace(offset) != offset;
                    if resized && let Some(ix) = selected {
                        scroll.scroll_to_item(ix);
                    }
                    if overflowing.replace(now) != now || (resized && selected.is_some()) {
                        window.refresh();
                    }
                },
                |_, _, _, _| {},
            )
            .absolute()
            .size_0()
        };
        let theme = cx.theme();
        let all_tabs = self
            .overflow
            .filter(|_| overflowing.get())
            .map(|(label, menu)| {
                DropdownButton::new((self.id.clone(), "all".to_string()), menu)
                    .kind(ButtonKind::Ghost)
                    .xsmall()
                    .icon(Ph::CaretDown)
                    .tooltip(label)
            });
        let new_tab = self.new_tab.map(|(label, handler)| {
            IconButton::new((self.id.clone(), "new".to_string()), Ph::Plus, label)
                .on_click(move |event, window, cx| handler(event, window, cx))
        });
        h_flex()
            .flex_none()
            .w_full()
            .h(height::TAB_BAR)
            .min_w_0()
            .overflow_hidden()
            .bg(theme.tab_bar)
            .border_t_1()
            .border_b_1()
            .border_color(theme.border)
            .child(
                h_flex()
                    .id(self.id)
                    .test_support()
                    .role(Role::TabList)
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .overflow_x_scroll()
                    .track_scroll(&scroll)
                    .children(self.items),
            )
            .child(watch)
            .child(
                h_flex()
                    .flex_none()
                    .px_1()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .children(all_tabs)
                    .children(new_tab),
            )
    }
}
