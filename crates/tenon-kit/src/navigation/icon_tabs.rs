use std::rc::Rc;

use gpui_kit::component::{ActiveTheme as _, Icon, h_flex, v_flex};
use gpui_kit::{
    App, ClickEvent, ElementId, FocusHandle, InteractiveElement as _, IntoElement,
    ParentElement as _, RenderOnce, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, TestSupportExt as _, Window, div, prelude::FluentBuilder as _,
};

use crate::foundations::tokens::{icon, width};
use crate::icons::Ph;

/// A row of tabs, each an icon above a label, the selected one on `list_active` with its
/// icon in the accent. Tabs added with [`Self::trailing`] come after a hairline, for what is
/// not part of the same set (a repository's own settings next to the app's). The strip is
/// as wide as its tabs; [`crate::dialog::ModalShell::tabs`] centers it.
///
/// Tabs are numbered from 0 across both groups. Left and Right move the selection to the
/// neighbor and its focus with it.
#[derive(IntoElement)]
pub struct IconTabs {
    id: ElementId,
    tabs: Vec<(Ph, SharedString)>,
    trailing: Vec<(Ph, SharedString)>,
    selected: Option<usize>,
    on_change: Option<super::OnSelect>,
}

impl IconTabs {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            tabs: Vec::new(),
            trailing: Vec::new(),
            selected: None,
            on_change: None,
        }
    }

    /// A tab with `icon` over `label`.
    pub fn tab(mut self, icon: Ph, label: impl Into<SharedString>) -> Self {
        self.tabs.push((icon, label.into()));
        self
    }

    /// A tab after the separator.
    pub fn trailing(mut self, icon: Ph, label: impl Into<SharedString>) -> Self {
        self.trailing.push((icon, label.into()));
        self
    }

    /// The selected tab; `None` selects none (while a search shows its results).
    pub fn selected(mut self, selected: impl Into<Option<usize>>) -> Self {
        self.selected = selected.into();
        self
    }

    /// Called with the index of the tab picked by click or arrow key.
    pub fn on_change(mut self, handler: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for IconTabs {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let count = self.tabs.len() + self.trailing.len();
        let split = self.tabs.len();
        // One focus handle per tab, kept while the strip is drawn, for the arrow keys.
        let handles =
            window.use_keyed_state((self.id.clone(), format!("focus-{count}")), cx, |_, cx| {
                (0..count)
                    .map(|_| cx.focus_handle().tab_stop(true))
                    .collect::<Vec<FocusHandle>>()
            });
        let handles: Vec<FocusHandle> = handles.read(cx).clone();
        let theme = cx.theme();
        let (muted, foreground, ring) = (theme.muted_foreground, theme.foreground, theme.ring);
        let (hover, active, border, radius) = (
            theme.list_hover,
            theme.list_active,
            theme.border,
            theme.radius,
        );
        let selected = self.selected;
        let on_select = self.on_change;
        let id = self.id.clone();
        let tab = |ix: usize, icon: Ph, label: SharedString| {
            let on = selected == Some(ix);
            let handle = handles[ix].clone();
            let click = on_select.clone();
            let keys = on_select.clone();
            let all = handles.clone();
            div()
                .id((id.clone(), format!("tab-{ix}")))
                .test_support()
                .role(Role::Tab)
                .aria_label(label.clone())
                .aria_selected(on)
                .track_focus(&handle)
                .flex()
                .flex_col()
                .flex_none()
                .items_center()
                .gap_1()
                .w(width::ICON_TAB)
                .py_2()
                .rounded(radius)
                .text_xs()
                .cursor_pointer()
                .focus_visible(move |this| this.border_1().border_color(ring))
                .when(on, |this| this.bg(active).text_color(foreground))
                .when(!on, |this| {
                    this.text_color(muted)
                        .hover(move |this| this.bg(hover).text_color(foreground))
                })
                .child(
                    Icon::new(icon)
                        .size(icon::LARGE)
                        .text_color(if on { ring } else { muted }),
                )
                .child(label)
                .on_click(move |_: &ClickEvent, window, cx| {
                    if let Some(on_select) = &click {
                        on_select(ix, window, cx);
                    }
                })
                .on_key_down(move |event, window, cx| {
                    let target = match event.keystroke.key.as_str() {
                        "left" => ix.checked_sub(1),
                        "right" => Some(ix + 1).filter(|next| *next < all.len()),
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
        let mut row = h_flex().gap_1().items_start();
        for (ix, (icon, label)) in self.tabs.into_iter().enumerate() {
            row = row.child(tab(ix, icon, label));
        }
        if !self.trailing.is_empty() {
            row = row.child(v_flex().self_stretch().my_1p5().mx_2().w_px().bg(border));
            for (n, (icon, label)) in self.trailing.into_iter().enumerate() {
                row = row.child(tab(split + n, icon, label));
            }
        }
        row
    }
}
