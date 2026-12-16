//! `Pane`: a header, a body and a footer.

use gpui_kit::component::{ActiveTheme as _, v_flex};
use gpui_kit::{
    AnyElement, App, ElementId, IntoElement, ParentElement, RenderOnce, Styled as _, Window, div,
    prelude::FluentBuilder as _,
};

use super::ScrollArea;

/// One pane of a view: an optional header (a [`crate::list::PaneBar`], or any element of
/// that kind), the body that takes the remaining height, and an optional footer under a
/// hairline. `child`ren are the body; [`Pane::scrollable`] makes the body scroll.
#[derive(IntoElement)]
pub struct Pane {
    header: Option<AnyElement>,
    footer: Option<AnyElement>,
    scroll: Option<ElementId>,
    children: Vec<AnyElement>,
}

impl Pane {
    pub fn new() -> Self {
        Self {
            header: None,
            footer: None,
            scroll: None,
            children: Vec::new(),
        }
    }

    pub fn header(mut self, header: impl IntoElement) -> Self {
        self.header = Some(header.into_any_element());
        self
    }

    /// A strip under the body (a commit box, a status line), above a hairline.
    pub fn footer(mut self, footer: impl IntoElement) -> Self {
        self.footer = Some(footer.into_any_element());
        self
    }

    /// Scrolls the body (with the scrollbar); `id` names the scroll area.
    pub fn scrollable(mut self, id: impl Into<ElementId>) -> Self {
        self.scroll = Some(id.into());
        self
    }
}

impl Default for Pane {
    fn default() -> Self {
        Self::new()
    }
}

impl ParentElement for Pane {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for Pane {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let border = cx.theme().border;
        let body = match self.scroll {
            Some(id) => ScrollArea::new(id)
                .children(self.children)
                .into_any_element(),
            None => div()
                .flex_1()
                .min_h_0()
                .min_w_0()
                .overflow_hidden()
                .children(self.children)
                .into_any_element(),
        };
        v_flex()
            .size_full()
            .min_w_0()
            .min_h_0()
            .when_some(self.header, |this, header| this.child(header))
            .child(body)
            .when_some(self.footer, |this, footer| {
                this.child(
                    div()
                        .flex_none()
                        .w_full()
                        .border_t_1()
                        .border_color(border)
                        .child(footer),
                )
            })
    }
}
