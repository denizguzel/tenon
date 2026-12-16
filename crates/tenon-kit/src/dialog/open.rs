//! Opening a standard form dialog.

use std::rc::Rc;

use gpui_kit::component::WindowExt as _;
use gpui_kit::{AnyElement, App, IntoElement, ParentElement as _, SharedString, Window};

use super::{DialogFooter, DialogHeading, DialogWidth};
use crate::icons::Ph;

type Body = Rc<dyn Fn(&mut Window, &mut App) -> AnyElement>;
type Ready = Rc<dyn Fn(&mut Window, &mut App) -> bool>;
type Confirm = Rc<dyn Fn(&mut Window, &mut App) -> bool>;

/// A dialog made of the frame's pieces: a [`DialogHeading`], a body, and a
/// [`DialogFooter::confirm`] band. Texts come from the caller.
///
/// The body is built each time the dialog draws, so it can read the entities it shows
/// (create them before opening). `on_ok` returns whether the dialog should close.
///
/// ```ignore
/// FormDialog::new("Delete branch", "Cancel", "Delete")
///     .hint("This cannot be undone.")
///     .danger(true)
///     .body(|_, _| div().child("feature/x will be deleted").into_any_element())
///     .on_ok(|_, _| true)
///     .open(window, cx);
/// ```
pub struct FormDialog {
    title: SharedString,
    hint: Option<SharedString>,
    icon: Option<Ph>,
    width: DialogWidth,
    cancel: SharedString,
    action: SharedString,
    danger: bool,
    body: Option<Body>,
    ready: Option<Ready>,
    on_ok: Option<Confirm>,
}

impl FormDialog {
    pub fn new(
        title: impl Into<SharedString>,
        cancel: impl Into<SharedString>,
        action: impl Into<SharedString>,
    ) -> Self {
        Self {
            title: title.into(),
            hint: None,
            icon: None,
            width: DialogWidth::Form,
            cancel: cancel.into(),
            action: action.into(),
            danger: false,
            body: None,
            ready: None,
            on_ok: None,
        }
    }

    pub fn hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    pub fn icon(mut self, icon: Ph) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn width(mut self, width: DialogWidth) -> Self {
        self.width = width;
        self
    }

    /// Makes the action destructive.
    pub fn danger(mut self, danger: bool) -> Self {
        self.danger = danger;
        self
    }

    /// Builds the content between the heading and the footer.
    pub fn body<E: IntoElement>(
        mut self,
        body: impl Fn(&mut Window, &mut App) -> E + 'static,
    ) -> Self {
        self.body = Some(Rc::new(move |window, cx| {
            body(window, cx).into_any_element()
        }));
        self
    }

    /// Whether the action can be pressed, asked on every draw (the form is valid).
    pub fn ready(mut self, ready: impl Fn(&mut Window, &mut App) -> bool + 'static) -> Self {
        self.ready = Some(Rc::new(ready));
        self
    }

    /// Called when the action is pressed; return `true` to close the dialog.
    pub fn on_ok(mut self, on_ok: impl Fn(&mut Window, &mut App) -> bool + 'static) -> Self {
        self.on_ok = Some(Rc::new(on_ok));
        self
    }

    /// Opens the dialog in `window`.
    pub fn open(self, window: &mut Window, cx: &mut App) {
        let this = Rc::new(self);
        window.open_dialog(cx, move |dialog, window, cx| {
            let mut heading = DialogHeading::new(this.title.clone());
            if let Some(hint) = &this.hint {
                heading = heading.hint(hint.clone());
            }
            if let Some(icon) = this.icon {
                heading = heading.icon(icon);
            }
            let enabled = this.ready.as_ref().is_none_or(|ready| ready(window, cx));
            let footer = DialogFooter::confirm(this.cancel.clone(), this.action.clone())
                .enabled(enabled)
                .danger(this.danger);
            let on_ok = this.on_ok.clone();
            let mut dialog = dialog
                .title(heading)
                .w(this.width.pixels(cx))
                .footer(footer)
                .on_ok(move |_, window, cx| on_ok.as_ref().is_none_or(|on_ok| on_ok(window, cx)));
            if let Some(body) = &this.body {
                dialog = dialog.child(body(window, cx));
            }
            dialog
        });
    }
}
