use std::rc::Rc;

use gpui_kit::component::{ActiveTheme as _, StyledExt as _, h_flex};
use gpui_kit::{
    App, ClickEvent, ElementId, FocusHandle, InteractiveElement as _, IntoElement,
    ParentElement as _, RenderOnce, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, TestSupportExt as _, Window, div, prelude::FluentBuilder as _,
};

use crate::foundations::tokens::stroke;

/// A row of text tabs over a hairline: the selected one in the text color and medium with
/// an accent line under it, the others muted until hovered. For a view that switches
/// between a few panes (a file's History and Blame). The strip is as wide as its parent.
///
/// Left and Right move the selection to the neighbor and its focus with it.
#[derive(IntoElement)]
pub struct UnderlineTabs {
    id: ElementId,
    tabs: Vec<SharedString>,
    selected: usize,
    on_change: Option<super::OnSelect>,
}

impl UnderlineTabs {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            tabs: Vec::new(),
            selected: 0,
            on_change: None,
        }
    }

    /// A tab with this label (its accessible name too).
    pub fn tab(mut self, label: impl Into<SharedString>) -> Self {
        self.tabs.push(label.into());
        self
    }

    pub fn selected(mut self, selected: usize) -> Self {
        self.selected = selected;
        self
    }

    /// Called with the index of the tab picked by click or arrow key.
    pub fn on_change(mut self, handler: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for UnderlineTabs {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let count = self.tabs.len();
        // One focus handle per tab, kept while the strip is drawn, for the arrow keys.
        let handles =
            window.use_keyed_state((self.id.clone(), format!("focus-{count}")), cx, |_, cx| {
                (0..count)
                    .map(|_| cx.focus_handle().tab_stop(true))
                    .collect::<Vec<FocusHandle>>()
            });
        let handles: Vec<FocusHandle> = handles.read(cx).clone();
        let theme = cx.theme();
        let (muted, foreground, accent, ring, border) = (
            theme.muted_foreground,
            theme.foreground,
            theme.primary,
            theme.ring,
            theme.border,
        );
        let on_select = self.on_change;
        let id = self.id.clone();
        let tabs = self.tabs.into_iter().enumerate().map(|(ix, label)| {
            let on = self.selected == ix;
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
                .flex_none()
                .px_3()
                .py_2()
                .text_sm()
                .cursor_pointer()
                .border_b(stroke::MARKER)
                .focus_visible(move |this| this.border_color(ring))
                .map(|this| {
                    if on {
                        this.font_medium()
                            .text_color(foreground)
                            .border_color(accent)
                    } else {
                        this.text_color(muted)
                            .border_color(gpui_kit::transparent_black())
                            .hover(move |this| this.text_color(foreground))
                    }
                })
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
        });
        h_flex()
            .w_full()
            .px_1()
            .border_b_1()
            .border_color(border)
            .children(tabs)
    }
}
