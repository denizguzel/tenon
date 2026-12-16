//! `ChangeNav`: the arrows that move between a diff's changes, with the position between them.

use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme as _, h_flex};
use gpui_kit::{
    ElementId, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, Window, div,
    prelude::FluentBuilder as _,
};

use crate::controls::IconButton;
use crate::foundations::tokens::width;

/// Previous and next arrows with a position ("2 / 5") between them. The caller makes the two
/// [`IconButton`]s (their labels, shortcuts and handlers) and the position's text; the nav
/// lays them out and gives the position a steady width so the arrows do not move as the
/// number changes. Without a position (a diff without changes) the arrows are disabled.
#[derive(IntoElement)]
pub struct ChangeNav {
    id: ElementId,
    previous: IconButton,
    next: IconButton,
    position: Option<(SharedString, SharedString)>,
}

impl ChangeNav {
    /// `id` must be unique among the siblings.
    pub fn new(id: impl Into<ElementId>, previous: IconButton, next: IconButton) -> Self {
        Self {
            id: id.into(),
            previous,
            next,
            position: None,
        }
    }

    /// The position between the arrows: `text` as it shows ("2 / 5") and `label` as it is
    /// named to screen readers and in its tooltip ("Change 2 of 5").
    pub fn position(
        mut self,
        text: impl Into<SharedString>,
        label: impl Into<SharedString>,
    ) -> Self {
        self.position = Some((text.into(), label.into()));
        self
    }
}

impl RenderOnce for ChangeNav {
    fn render(self, _: &mut Window, cx: &mut gpui_kit::App) -> impl gpui_kit::IntoElement {
        let theme = cx.theme();
        let has_position = self.position.is_some();
        h_flex()
            .id(self.id.clone())
            .test_support()
            .role(Role::Group)
            .flex_none()
            .items_center()
            .child(self.previous.disabled(!has_position))
            .when_some(self.position, |this, (text, label)| {
                this.child(
                    div()
                        .id((self.id.clone(), "position"))
                        .test_support()
                        .role(Role::Label)
                        .aria_label(label.clone())
                        .tooltip({
                            let label = label.clone();
                            move |window, cx| Tooltip::new(label.clone()).build(window, cx)
                        })
                        .min_w(width::CHANGE_POSITION)
                        .flex()
                        .justify_center()
                        .text_xs()
                        .text_color(theme.foreground)
                        .child(text),
                )
            })
            .child(self.next.disabled(!has_position))
    }
}
