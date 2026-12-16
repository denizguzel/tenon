//! `ShortcutTooltip`: a tooltip with a label and the shortcut that does the same.
//!
//! Adoption: every hover tooltip in the app becomes one of these. A button keeps gpui-kit's
//! `.tooltip(text)` (the kit's `IconButton` already does); anything else, and anything with
//! a shortcut, uses
//! `.tooltip(move |_, cx| Tip::new(text).kbd("Ctrl+K").view(cx))`, or `.action(&Action, ctx)`
//! to show the key binding the app has. No other tooltip look is built by hand.

use gpui_kit::component::{ActiveTheme as _, h_flex, kbd::Kbd as ActionKbd};
use gpui_kit::{
    Action, AnyView, App, AppContext as _, IntoElement, ParentElement as _, Render, RenderOnce,
    SharedString, Styled as _, Window, div,
};

use crate::foundations::Kbd;
use crate::foundations::tokens::space;

enum Shortcut {
    Text(SharedString),
    Action(Box<dyn Action>, Option<SharedString>),
}

impl Clone for Shortcut {
    fn clone(&self) -> Self {
        match self {
            Shortcut::Text(text) => Shortcut::Text(text.clone()),
            Shortcut::Action(action, context) => {
                Shortcut::Action(action.boxed_clone(), context.clone())
            }
        }
    }
}

/// The bubble of a tooltip: the label, then the shortcut as key caps. Use [`Self::view`]
/// in a `.tooltip(move |window, cx| ..)` closure; for a button with a plain label gpui-kit's
/// own `.tooltip(text)` and `.tooltip_with_action(..)` are enough.
#[derive(IntoElement, Clone)]
pub struct ShortcutTooltip {
    label: SharedString,
    shortcut: Option<Shortcut>,
}

impl ShortcutTooltip {
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            shortcut: None,
        }
    }

    /// The shortcut written for the platform ("Ctrl+Shift+M"), as [`Kbd`] key caps.
    pub fn shortcut(mut self, shortcut: impl Into<SharedString>) -> Self {
        self.shortcut = Some(Shortcut::Text(shortcut.into()));
        self
    }

    /// The key binding of `action` (in key `context`), looked up when the tooltip shows;
    /// nothing is drawn when it has none.
    pub fn action(mut self, action: &dyn Action, context: Option<&str>) -> Self {
        self.shortcut = Some(Shortcut::Action(
            action.boxed_clone(),
            context.map(|context| SharedString::from(context.to_owned())),
        ));
        self
    }

    /// The tooltip as the view a `.tooltip(..)` closure returns, with the margin that keeps
    /// it off the pointer.
    pub fn view(self, cx: &mut App) -> AnyView {
        cx.new(|_| Placed(self)).into()
    }
}

impl RenderOnce for ShortcutTooltip {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let keys = match self.shortcut {
            None => None,
            Some(Shortcut::Text(text)) => Some(Kbd::new(&text).into_any_element()),
            Some(Shortcut::Action(action, context)) => {
                ActionKbd::binding_for_action(action.as_ref(), context.as_deref(), window)
                    .map(|kbd| kbd.into_any_element())
            }
        };
        h_flex()
            .gap_3()
            .items_center()
            .py_0p5()
            .px_2()
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.border)
            .bg(theme.popover)
            .text_color(theme.popover_foreground)
            .shadow_md()
            .text_sm()
            .child(self.label)
            .children(keys)
    }
}

/// [`ShortcutTooltip`] with its margin, drawn once.
struct Placed(ShortcutTooltip);

impl Render for Placed {
    fn render(&mut self, _: &mut Window, _: &mut gpui_kit::Context<Self>) -> impl IntoElement {
        div().m(gpui_kit::rems(space::M)).child(self.0.clone())
    }
}

/// The short name call sites use: `Tip::new(text).kbd("Ctrl+K")`.
pub type Tip = ShortcutTooltip;

impl ShortcutTooltip {
    /// Same as [`ShortcutTooltip::shortcut`].
    pub fn kbd(self, shortcut: impl Into<SharedString>) -> Self {
        self.shortcut(shortcut)
    }
}
