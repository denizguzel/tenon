//! [`SubpageHeader`]: the top of a drill-in page.

use std::rc::Rc;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex, v_flex};
use gpui_kit::{
    App, ClickEvent, ElementId, IntoElement, ParentElement as _, RenderOnce, SharedString,
    Styled as _, Window, prelude::FluentBuilder as _,
};

use crate::foundations::text;
use crate::icons::Ph;

/// The top of a drill-in page: a back button named after the parent ("‹ AI"), the page's
/// title and, under it, an optional hint. The kit's only back button; pages opened with a
/// [`super::NavStack`] start with it.
#[derive(IntoElement)]
pub struct SubpageHeader {
    id: ElementId,
    back_label: SharedString,
    title: SharedString,
    hint: Option<SharedString>,
    on_back: Option<super::OnClick>,
}

impl SubpageHeader {
    /// `id` names the back button; `back_label` is the parent page's name, which the button
    /// reads after its chevron.
    pub fn new(
        id: impl Into<ElementId>,
        back_label: impl Into<SharedString>,
        title: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            back_label: back_label.into(),
            title: title.into(),
            hint: None,
            on_back: None,
        }
    }

    /// A line under the title saying what the page is for.
    pub fn hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    /// What Back does: usually `NavStack::pop`.
    pub fn on_back(
        mut self,
        on_back: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_back = Some(Rc::new(on_back));
        self
    }
}

impl RenderOnce for SubpageHeader {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        // gpui-kit's ghost button with the muted text of a secondary action; it turns to
        // the foreground on hover like every ghost button.
        let back = Button::new(self.id)
            .ghost()
            .small()
            .icon(Ph::CaretLeft)
            .label(self.back_label.clone())
            .accessibility_label(self.back_label)
            .text_color(muted)
            .when_some(self.on_back, |this, on_back| {
                this.on_click(move |event, window, cx| on_back(event, window, cx))
            });
        v_flex().w_full().gap_1().child(h_flex().child(back)).child(
            v_flex()
                .px_1()
                .gap_0p5()
                .child(text::title(self.title))
                .when_some(self.hint, |this, hint| this.child(text::caption(hint, cx))),
        )
    }
}
