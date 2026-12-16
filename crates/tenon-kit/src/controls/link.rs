//! The text link.

use std::rc::Rc;

use gpui_kit::component::{ActiveTheme as _, Icon, h_flex};
use gpui_kit::{
    App, ClickEvent, ElementId, InteractiveElement as _, IntoElement, ParentElement as _,
    RenderOnce, Role, SharedString, StatefulInteractiveElement as _, Styled as _,
    TestSupportExt as _, Window, prelude::FluentBuilder as _,
};

use crate::foundations::Tint;
use crate::foundations::tokens::icon;
use crate::icons::Ph;

type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// Text in the link color that does something: "Look again" in a footer, "tenon sets its
/// own ›" after a sentence, "Show" on a search result's heading. Optionally a chevron after
/// it for links that open another page; underlined on hover and when focused by keyboard
/// (Tab reaches it, Enter and Space press it). It takes its parent's text size, so it fits
/// a `text_xs` footer as well as a `text_sm` line.
///
/// The kit's only text link. A button that should look like a button is an
/// [`super::ActionButton`].
#[derive(IntoElement)]
pub struct Link {
    id: ElementId,
    label: SharedString,
    chevron: bool,
    expanded: Option<bool>,
    disabled: bool,
    on_click: Option<ClickHandler>,
}

impl Link {
    /// A link reading `label`; `id` must be unique on the page.
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            chevron: false,
            expanded: None,
            disabled: false,
            on_click: None,
        }
    }

    /// Adds a chevron after the label, for links that open another page.
    pub fn chevron(mut self) -> Self {
        self.chevron = true;
        self
    }

    /// Adds a chevron that turns down while `open`, for a link that shows and hides
    /// something in place ("Show details"); its accessible state says whether it is open.
    pub fn disclosure(mut self, open: bool) -> Self {
        self.chevron = true;
        self.expanded = Some(open);
        self
    }

    /// Dims the link and ignores clicks.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// What a click (or Enter and Space) does.
    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for Link {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let focus = window
            .use_keyed_state(self.id.clone(), cx, |_, cx| cx.focus_handle())
            .read(cx)
            .clone();
        let focus_visible = focus.is_focused(window) && window.last_input_was_keyboard();
        let link = cx.theme().link;
        let active = !self.disabled && self.on_click.is_some();
        h_flex()
            .id(self.id)
            .test_support()
            .role(Role::Link)
            .aria_label(self.label.clone())
            .flex_none()
            .gap_0p5()
            .text_color(link)
            .child(self.label)
            .when(self.chevron, |this| {
                let open = self.expanded == Some(true);
                let caret = if open { Ph::CaretDown } else { Ph::CaretRight };
                this.child(Icon::new(caret).size(icon::BADGE))
            })
            .when_some(self.expanded, |this, open| this.aria_expanded(open))
            .when(self.disabled, |this| this.opacity(Tint::Disabled.alpha()))
            .when(focus_visible, |this| this.underline())
            .when_some(self.on_click.filter(|_| active), |this, on_click| {
                this.track_focus(&focus)
                    .tab_stop(true)
                    .cursor_pointer()
                    .hover(|this| this.underline())
                    // A click must not move the keyboard focus, as with buttons.
                    .on_any_mouse_down(|_, window, _| window.prevent_default())
                    .on_click(move |event, window, cx| on_click(event, window, cx))
            })
    }
}
