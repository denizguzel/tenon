//! One workspace tab.

use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, StyledExt as _, h_flex};
use gpui_kit::{
    AnyElement, App, ClickEvent, Div, ElementId, Hsla, InteractiveElement as _, IntoElement,
    MouseButton, ParentElement as _, RenderOnce, Role, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, Window, div,
    prelude::FluentBuilder as _,
};

use super::OnClick;
use super::metrics::{BADGE_DOT_OFFSET, TAB_MIN_WIDTH};
use crate::controls::IconButton;
use crate::foundations::Tint;
use crate::foundations::tokens::{icon, stroke};
use crate::icons::Ph;

/// What a tab is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TabStatus {
    #[default]
    Ready,
    /// Opening or cloning: a spinner replaces the place icon.
    Loading,
    /// The folder could not be opened: a warning icon, the tab faded until selected.
    Failed,
}

/// The dot in a tab's trailing slot; hover swaps it for the close button.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TabMarker {
    #[default]
    None,
    /// The repository has uncommitted changes.
    Changes,
    /// Something needs a look (a failed operation, a conflict).
    Attention,
}

pub(super) type Decorate = Box<dyn FnOnce(Stateful<Div>) -> Stateful<Div>>;
type WrapCell = Box<dyn FnOnce(Div) -> AnyElement>;

/// A tab: a place icon, the title, a muted suffix that tells same-titled tabs apart, and a
/// trailing slot holding the marker dot or the close button. The selected tab is washed with
/// its accent and carries it along its top edge; others show their color faintly. A tab with
/// a [`Tab::badge`] is pinned: only the badge shows.
///
/// Tabs go into a [`super::TabStrip`]. Dragging, dropping and menus are the caller's: the
/// hooks [`Tab::decorate`] (on the tab) and [`Tab::wrap_cell`] (around it) take them.
#[derive(IntoElement)]
pub struct Tab {
    id: ElementId,
    title: SharedString,
    accessible_label: Option<SharedString>,
    suffix: Option<SharedString>,
    icon: Option<Ph>,
    tooltip: Option<SharedString>,
    selected: bool,
    status: TabStatus,
    marker: TabMarker,
    color: Option<Hsla>,
    group_color: Option<Hsla>,
    in_group: bool,
    badge: Option<AnyElement>,
    on_click: Option<OnClick>,
    on_close: Option<(SharedString, OnClick)>,
    decorate: Option<Decorate>,
    wrap_cell: Option<WrapCell>,
}

impl Tab {
    /// `title` is also the accessible name unless [`Tab::accessible_label`] says otherwise.
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            accessible_label: None,
            suffix: None,
            icon: None,
            tooltip: None,
            selected: false,
            status: TabStatus::default(),
            marker: TabMarker::default(),
            color: None,
            group_color: None,
            in_group: false,
            badge: None,
            on_click: None,
            on_close: None,
            decorate: None,
            wrap_cell: None,
        }
    }

    /// The accessible name when the shown title says more than the name ("main › feature"
    /// for a worktree's tab, whose name is "feature").
    pub fn accessible_label(mut self, label: impl Into<SharedString>) -> Self {
        self.accessible_label = Some(label.into());
        self
    }

    /// The folder (or place) that tells this tab from another with the same title.
    pub fn suffix(mut self, suffix: impl Into<SharedString>) -> Self {
        self.suffix = Some(suffix.into());
        self
    }

    /// Where the repository lives (the platform's logo).
    pub fn icon(mut self, icon: Ph) -> Self {
        self.icon = Some(icon);
        self
    }

    /// The full path or a description, on hover.
    pub fn tooltip(mut self, tooltip: impl Into<SharedString>) -> Self {
        self.tooltip = Some(tooltip.into());
        self
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    pub fn status(mut self, status: TabStatus) -> Self {
        self.status = status;
        self
    }

    pub fn marker(mut self, marker: TabMarker) -> Self {
        self.marker = marker;
        self
    }

    /// The repository's color label: the accent of the selected tab, a faint tint otherwise.
    pub fn color(mut self, color: impl Into<Option<Hsla>>) -> Self {
        self.color = color.into();
        self
    }

    /// Underlines the tab in its group's color (`None` color: a neutral line).
    pub fn group(mut self, color: impl Into<Option<Hsla>>) -> Self {
        self.in_group = true;
        self.group_color = color.into();
        self
    }

    /// Pins the tab: only this badge shows, no title or close button.
    pub fn badge(mut self, badge: impl IntoElement) -> Self {
        self.badge = Some(badge.into_any_element());
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(std::rc::Rc::new(handler));
        self
    }

    /// Adds a close button (shown on hover and on the selected tab) and closes on a middle
    /// click; `label` is the button's accessible name.
    pub fn on_close(
        mut self,
        label: impl Into<SharedString>,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_close = Some((label.into(), std::rc::Rc::new(handler)));
        self
    }

    /// Adds behavior to the tab element: drag, drop targets.
    pub fn decorate(mut self, f: impl FnOnce(Stateful<Div>) -> Stateful<Div> + 'static) -> Self {
        self.decorate = Some(Box::new(f));
        self
    }

    /// Wraps the tab's cell: a context menu.
    pub fn wrap_cell(mut self, f: impl FnOnce(Div) -> AnyElement + 'static) -> Self {
        self.wrap_cell = Some(Box::new(f));
        self
    }
}

impl RenderOnce for Tab {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme().clone();
        let selected = self.selected;
        let pinned = self.badge.is_some();
        let failed = self.status == TabStatus::Failed;
        let loading = self.status == TabStatus::Loading;
        let group = SharedString::from(format!("tab-{:?}", self.id));
        let accent = self.color.unwrap_or(theme.primary);
        let dot_color = match self.marker {
            TabMarker::Attention => theme.warning,
            _ if selected => theme.primary,
            _ => theme.muted_foreground,
        };
        let marked = self.marker != TabMarker::None;
        let place_color = match self.color {
            Some(color) => color,
            None if selected => theme.primary,
            None => theme.muted_foreground,
        };
        let close_id = (self.id.clone(), "close".to_string());
        let mut tab = h_flex()
            .id(self.id)
            .role(Role::Tab)
            .aria_label(self.accessible_label.unwrap_or_else(|| self.title.clone()))
            .aria_selected(selected)
            .group(group.clone())
            .relative()
            .h_full()
            .gap_1p5()
            .text_sm()
            .when(pinned, |this| this.px_2())
            .when(!pinned, |this| this.pl_3().pr_1())
            .when(failed && !selected, |this| {
                this.opacity(Tint::Faded.alpha())
            })
            .when(selected, |this| {
                // The selected tab wins over tabs tinted with their color: washed with its
                // accent, carrying it along its top edge, the only strong title.
                this.bg(theme.tab_active)
                    .text_color(theme.tab_active_foreground)
                    .font_semibold()
                    .child(div().absolute().inset_0().bg(Tint::Selected.of(accent)))
                    .child(
                        div()
                            .absolute()
                            .top_0()
                            .left_0()
                            .right_0()
                            .h(stroke::ACCENT)
                            .bg(accent),
                    )
            })
            .when(!selected, |this| {
                let hover = theme.list_hover;
                this.text_color(theme.tab_foreground)
                    .when_some(self.color, |this, color| this.bg(Tint::Hover.of(color)))
                    .hover(move |this| this.bg(hover))
            })
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
        if let Some(handler) = self.on_click {
            tab = tab.on_click(move |event, window, cx| handler(event, window, cx));
        }
        if let Some((_, close)) = self.on_close.clone() {
            tab = tab.on_mouse_down(MouseButton::Middle, move |_, window, cx| {
                // A middle press has no click event; the handler only needs its effect.
                close(
                    &ClickEvent::Mouse(gpui_kit::MouseClickEvent::default()),
                    window,
                    cx,
                )
            });
        }
        if let Some(tooltip) = self.tooltip {
            tab = tab.tooltip(move |window, cx| Tooltip::new(tooltip.clone()).build(window, cx));
        }
        if let Some(decorate) = self.decorate {
            tab = decorate(tab);
        }
        tab = tab
            .when(loading, |this| this.child(Spinner::new().xsmall()))
            .when(failed, |this| {
                this.child(
                    Icon::new(Ph::Warning)
                        .size(icon::SMALL)
                        .text_color(theme.warning),
                )
            });
        if let Some(badge) = self.badge.filter(|_| !loading && !failed) {
            // The dot of a repository with changes sits on the badge.
            let border = theme.tab_bar;
            tab = tab.child(div().relative().child(badge).when(marked, move |this| {
                this.child(
                    div()
                        .absolute()
                        .top(BADGE_DOT_OFFSET)
                        .right(BADGE_DOT_OFFSET)
                        .size_2()
                        .rounded_full()
                        .border_1()
                        .border_color(border)
                        .bg(dot_color),
                )
            }));
        } else if let Some(glyph) = self.icon.filter(|_| !loading && !failed && !pinned) {
            tab = tab.child(Icon::new(glyph).size(icon::DEFAULT).text_color(place_color));
        }
        if !pinned {
            let muted = theme.muted_foreground;
            tab = tab.child(
                h_flex()
                    .flex_1()
                    .gap_1()
                    .whitespace_nowrap()
                    .child(div().flex_none().child(self.title))
                    .when_some(self.suffix, |this, suffix| {
                        this.child(
                            div()
                                .flex_none()
                                .text_xs()
                                .font_normal()
                                .text_color(muted)
                                .child(suffix),
                        )
                    }),
            );
            // The trailing slot is always as wide as the close button, so titles never move.
            let close = self.on_close.map(|(label, handler)| {
                IconButton::new(close_id, Ph::X, label)
                    .stop_propagation()
                    .on_click(move |event, window, cx| handler(event, window, cx))
            });
            let hide_close = !selected || marked;
            let dot_group = group.clone();
            tab = tab.child(
                div()
                    .flex_none()
                    .relative()
                    .size_5()
                    .flex()
                    .items_center()
                    .justify_center()
                    .when(marked, |this| {
                        this.child(
                            div()
                                .size_1p5()
                                .rounded_full()
                                .bg(dot_color)
                                .group_hover(dot_group, |style| style.invisible()),
                        )
                    })
                    .when_some(close, |this, close| {
                        this.child(
                            div()
                                .absolute()
                                .inset_0()
                                .flex()
                                .items_center()
                                .justify_center()
                                .when(hide_close, |this| {
                                    this.invisible().group_hover(group, |style| style.visible())
                                })
                                .child(close),
                        )
                    }),
            );
        }
        let border = Tint::Faded.of(theme.border);
        let line = theme.muted_foreground;
        let cell = div()
            .relative()
            .flex_none()
            .when(!pinned, |this| this.min_w(TAB_MIN_WIDTH))
            .h_full()
            .border_r_1()
            .border_color(border)
            .child(tab.test_support())
            // A group's tabs are underlined in its color.
            .when(self.in_group && !pinned, |this| {
                this.child(
                    div()
                        .absolute()
                        .bottom_0()
                        .left_0()
                        .right_0()
                        .h(stroke::MARKER)
                        .bg(self.group_color.unwrap_or(line)),
                )
            });
        match self.wrap_cell {
            Some(wrap) => wrap(cell),
            None => cell.into_any_element(),
        }
    }
}
