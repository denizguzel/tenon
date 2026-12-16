//! `Chip`: a pattern or value in the code font, such as `.env*`, optionally removable.

use std::rc::Rc;

use gpui_kit::component::{ActiveTheme as _, Icon, h_flex};
use gpui_kit::{
    App, ClickEvent, ElementId, InteractiveElement as _, IntoElement, ParentElement as _,
    RenderOnce, Role, SharedString, StatefulInteractiveElement as _, Styled as _,
    TestSupportExt as _, Window, div,
};

use super::tokens::{Tint, height, icon};
use crate::icons::Ph;

type RemoveHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// A pattern chip: code font, hairline border, muted text. For words in the UI font (a
/// state, a place) use [`super::Badge`].
#[derive(IntoElement)]
pub struct Chip {
    id: ElementId,
    label: SharedString,
    remove: Option<(SharedString, RemoveHandler)>,
}

impl Chip {
    /// `id` must be unique on the page (it names the remove button).
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            remove: None,
        }
    }

    /// Adds a remove button. `label` names it for screen readers and the driver ("Remove
    /// .env*"); `handler` runs on click.
    pub fn on_remove(
        mut self,
        label: impl Into<SharedString>,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.remove = Some((label.into(), Rc::new(handler)));
        self
    }
}

impl RenderOnce for Chip {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let (muted, foreground, hover) = (
            theme.muted_foreground,
            theme.foreground,
            Tint::Hover.of(theme.foreground),
        );
        let chip = h_flex()
            .flex_none()
            .h(height::ICON_BUTTON_SMALL)
            .px_1p5()
            .gap_1()
            .items_center()
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.border)
            .text_xs()
            .font_family(theme.mono_font_family.clone())
            .text_color(muted)
            .child(self.label);
        match self.remove {
            None => chip.into_any_element(),
            Some((label, handler)) => chip
                .child(
                    div()
                        .id((self.id, "remove"))
                        .test_support()
                        .role(Role::Button)
                        .aria_label(label)
                        .flex_none()
                        .rounded_sm()
                        .cursor_pointer()
                        .hover(move |this| this.bg(hover).text_color(foreground))
                        .on_click(move |event, window, cx| handler(event, window, cx))
                        .child(Icon::new(Ph::X).size(icon::BADGE)),
                )
                .into_any_element(),
        }
    }
}
