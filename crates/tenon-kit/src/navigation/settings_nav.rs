use std::rc::Rc;

use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme as _, Icon, h_flex, v_flex};
use gpui_kit::{
    AnyElement, App, ClickEvent, ElementId, FocusHandle, InteractiveElement as _, IntoElement,
    ParentElement as _, RenderOnce, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, TestSupportExt as _, Window, div, prelude::FluentBuilder as _, rems,
};

use crate::foundations::tokens::icon;
use crate::icons::Ph;

/// The nav's width in its two modes, in pixels at 100% zoom (it follows the zoom).
pub const SETTINGS_NAV_WIDTH: f32 = 208.;
pub const SETTINGS_NAV_RAIL_WIDTH: f32 = 46.;

struct Item {
    icon: Ph,
    label: SharedString,
}

/// The left navigation of a settings dialog: an optional search field on top, rows of 30 px
/// (a small icon and a label) one under the other, and after a hairline and a muted divider
/// label the rows that belong to the current context (the open repository's own settings).
/// The nav is as tall as its parent and never scrolls with the page next to it.
///
/// Rows are numbered from 0 across both groups; `selected(None)` selects none (while a
/// search shows its results). Up and Down move the selection to the neighbor and its focus
/// with it. [`Self::counts`] puts a hit count after each label and dims the rows without
/// one, for search results.
///
/// [`Self::compact`] turns it into an icon rail of 46 px: labels (and the divider label) are
/// gone and each row has its label as a tooltip. The search field is the caller's to move
/// elsewhere then (leave it out of the nav).
///
/// ```ignore
/// SettingsNav::new("prefs-nav")
///     .search(SearchField::new(&state, "Search settings").hint("Ctrl+F"))
///     .item(Ph::Gear, "General")
///     .item(Ph::Palette, "Appearance")
///     .divider("This repository")
///     .trailing(Ph::BookBookmark, "work")
///     .selected(0)
///     .on_change(|ix, window, cx| ..)
/// ```
#[derive(IntoElement)]
pub struct SettingsNav {
    id: ElementId,
    search: Option<AnyElement>,
    items: Vec<Item>,
    trailing: Vec<Item>,
    divider: Option<SharedString>,
    counts: Option<Vec<usize>>,
    selected: Option<usize>,
    compact: bool,
    on_change: Option<super::OnSelect>,
}

impl SettingsNav {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            search: None,
            items: Vec::new(),
            trailing: Vec::new(),
            divider: None,
            counts: None,
            selected: None,
            compact: false,
            on_change: None,
        }
    }

    /// The search field on top, usually a [`crate::controls::SearchField`] with a hint.
    pub fn search(mut self, search: impl IntoElement) -> Self {
        self.search = Some(search.into_any_element());
        self
    }

    /// A row with `icon` and `label`.
    pub fn item(mut self, icon: Ph, label: impl Into<SharedString>) -> Self {
        self.items.push(Item {
            icon,
            label: label.into(),
        });
        self
    }

    /// The muted label over the rows added with [`Self::trailing`], after a hairline.
    pub fn divider(mut self, label: impl Into<SharedString>) -> Self {
        self.divider = Some(label.into());
        self
    }

    /// A row after the divider.
    pub fn trailing(mut self, icon: Ph, label: impl Into<SharedString>) -> Self {
        self.trailing.push(Item {
            icon,
            label: label.into(),
        });
        self
    }

    /// The selected row; `None` selects none.
    pub fn selected(mut self, selected: impl Into<Option<usize>>) -> Self {
        self.selected = selected.into();
        self
    }

    /// Search hits per row, in row order: the count after the label, and rows with 0 dimmed.
    pub fn counts(mut self, counts: impl IntoIterator<Item = usize>) -> Self {
        self.counts = Some(counts.into_iter().collect());
        self
    }

    /// The icon rail.
    pub fn compact(mut self, compact: bool) -> Self {
        self.compact = compact;
        self
    }

    /// Called with the index of the row picked by click or arrow key.
    pub fn on_change(mut self, handler: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for SettingsNav {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let count = self.items.len() + self.trailing.len();
        let split = self.items.len();
        let handles =
            window.use_keyed_state((self.id.clone(), format!("focus-{count}")), cx, |_, cx| {
                (0..count)
                    .map(|_| cx.focus_handle().tab_stop(true))
                    .collect::<Vec<FocusHandle>>()
            });
        let handles: Vec<FocusHandle> = handles.read(cx).clone();
        let theme = cx.theme();
        let (muted, foreground, ring) = (theme.muted_foreground, theme.foreground, theme.ring);
        let (hover, active, border, side) = (
            theme.list_hover,
            theme.list_active,
            theme.border,
            theme.sidebar,
        );
        let compact = self.compact;
        let (selected, counts, on_select) = (self.selected, self.counts, self.on_change);
        let id = self.id.clone();
        let row = |ix: usize, item: Item| {
            let on = selected == Some(ix);
            let hits = counts.as_ref().and_then(|c| c.get(ix).copied());
            let dim = hits == Some(0);
            let handle = handles[ix].clone();
            let click = on_select.clone();
            let keys = on_select.clone();
            let all = handles.clone();
            let label = item.label.clone();
            h_flex()
                .id((id.clone(), format!("item-{ix}")))
                .test_support()
                .role(Role::Tab)
                .aria_label(item.label.clone())
                .aria_selected(on)
                .track_focus(&handle)
                .h(rems(1.875))
                .flex_none()
                .gap_2()
                .items_center()
                .rounded(rems(0.3125))
                .text_sm()
                .cursor_pointer()
                .text_color(foreground)
                .when(compact, |this| this.w(rems(2.)).justify_center())
                .when(!compact, |this| this.w_full().px_2())
                .when(dim, |this| this.opacity(0.45))
                .focus_visible(move |this| this.border_1().border_color(ring))
                .when(on, |this| this.bg(active))
                .when(!on, |this| this.hover(move |this| this.bg(hover)))
                .when(compact, |this| {
                    this.tooltip(move |window, cx| Tooltip::new(label.clone()).build(window, cx))
                })
                .child(
                    Icon::new(item.icon)
                        .size(icon::DEFAULT)
                        .flex_none()
                        .text_color(if on { ring } else { muted }),
                )
                .when(!compact, |this| {
                    this.child(div().flex_1().min_w_0().truncate().child(item.label))
                        .when_some(hits.filter(|n| *n > 0), |this, n| {
                            this.child(
                                div()
                                    .flex_none()
                                    .text_xs()
                                    .text_color(muted)
                                    .child(n.to_string()),
                            )
                        })
                })
                .on_click(move |_: &ClickEvent, window, cx| {
                    if let Some(on_select) = &click {
                        on_select(ix, window, cx);
                    }
                })
                .on_key_down(move |event, window, cx| {
                    let target = match event.keystroke.key.as_str() {
                        "up" => ix.checked_sub(1),
                        "down" => Some(ix + 1).filter(|next| *next < all.len()),
                        _ => None,
                    };
                    if let Some(target) = target {
                        all[target].focus(window, cx);
                        if let Some(on_select) = &keys {
                            on_select(target, window, cx);
                        }
                        cx.stop_propagation();
                    }
                })
        };
        let mut nav = v_flex()
            .id(self.id.clone())
            .h_full()
            .flex_none()
            .w(rems(
                if compact {
                    SETTINGS_NAV_RAIL_WIDTH
                } else {
                    SETTINGS_NAV_WIDTH
                } / 16.,
            ))
            .bg(side)
            .border_r_1()
            .border_color(border)
            .py_2()
            .gap_px()
            .when(compact, |this| this.items_center().px_0())
            .when(!compact, |this| this.px_1p5());
        if let Some(search) = self.search.filter(|_| !compact) {
            nav = nav.child(div().w_full().px_0p5().pb_2().child(search));
        }
        for (ix, item) in self.items.into_iter().enumerate() {
            nav = nav.child(row(ix, item));
        }
        if !self.trailing.is_empty() {
            nav = nav.child(div().h_px().w_full().my_1p5().bg(border));
            if let Some(label) = self.divider.filter(|_| !compact) {
                nav = nav.child(
                    div()
                        .px_2p5()
                        .pb_0p5()
                        .text_xs()
                        .text_color(muted)
                        .child(label),
                );
            }
            for (n, item) in self.trailing.into_iter().enumerate() {
                nav = nav.child(row(split + n, item));
            }
        }
        nav
    }
}
