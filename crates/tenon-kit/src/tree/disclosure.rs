//! The open/closed chevron.

use std::rc::Rc;

use gpui_kit::TestSupportExt as _;
use gpui_kit::component::{ActiveTheme as _, Icon};
use gpui_kit::{
    App, ElementId, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
    prelude::FluentBuilder as _,
};

use super::ToggleHandler;
use crate::foundations::tokens::icon;
use crate::icons::Ph;

/// A chevron that shows whether a folder or section is open (down) or closed (right), in a
/// slot as wide as an icon so names line up. `expanded` of `None` draws only the empty slot
/// (a file among folders, an empty section). With [`Disclosure::on_toggle`] it is a button
/// of its own: clicking it opens or closes without selecting the row it is in.
#[derive(IntoElement)]
pub struct Disclosure {
    id: ElementId,
    expanded: Option<bool>,
    label: Option<SharedString>,
    on_toggle: Option<ToggleHandler>,
}

impl Disclosure {
    pub fn new(id: impl Into<ElementId>, expanded: impl Into<Option<bool>>) -> Self {
        Self {
            id: id.into(),
            expanded: expanded.into(),
            label: None,
            on_toggle: None,
        }
    }

    /// The accessible label of the button (the folder's name).
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Makes the chevron clickable; the handler gets whether the row is open after the click.
    pub fn on_toggle(mut self, handler: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_toggle = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for Disclosure {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let slot = div()
            .flex_none()
            .w(icon::DEFAULT)
            .h_full()
            .flex()
            .items_center()
            .justify_center();
        let Some(expanded) = self.expanded else {
            return slot.into_any_element();
        };
        let chevron = Icon::new(if expanded {
            Ph::CaretDown
        } else {
            Ph::CaretRight
        })
        .size(icon::BADGE)
        .text_color(muted);
        match self.on_toggle {
            Some(handler) => slot
                .id(self.id)
                .test_support()
                .role(Role::Button)
                .aria_expanded(expanded)
                .when_some(self.label, |this, label| this.aria_label(label))
                .cursor_pointer()
                .on_click(move |_, window, cx| {
                    cx.stop_propagation();
                    handler(!expanded, window, cx);
                })
                .child(chevron)
                .into_any_element(),
            None => slot.child(chevron).into_any_element(),
        }
    }
}
