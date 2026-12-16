//! Notifications: gpui-kit's notification list keeps the plumbing (the queue, the timers,
//! the motion, the close button and the card); what a notification says is drawn here in
//! the look of tenon-kit's `feedback::Toast`: its `ToastBody` (the kind's icon centered on
//! the first line, a bold title and the message) without a second card.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use gpui_kit::component::{WindowExt as _, notification::Notification};
use gpui_kit::{
    AnyElement, Bounds, EntityId, IntoElement as _, MouseMoveEvent, Pixels, SharedString,
    Styled as _, canvas, prelude::FluentBuilder as _, px,
};
use tenon_kit::controls::ActionButton;
use tenon_kit::feedback::{Kind, ToastBody};

thread_local! {
    static STACK: RefCell<Stack> = RefCell::default();
}

/// What the notifications know of each other to stack like Sonner's: the kit lays
/// collapsed notifications out at their own heights, so the ones behind are made as
/// tall as the front one here, until the pointer opens the stack.
#[derive(Default)]
struct Stack {
    /// Each notification's content height, as laid out in full.
    heights: HashMap<EntityId, Pixels>,
    /// Where each notification's content was painted.
    bounds: HashMap<EntityId, Bounds<Pixels>>,
    /// Whether the pointer is over the stack, which the kit opens then.
    hovered: bool,
}

impl Stack {
    fn keep(&mut self, ids: &[EntityId]) {
        self.heights.retain(|id, _| ids.contains(id));
        self.bounds.retain(|id, _| ids.contains(id));
        if self.bounds.is_empty() {
            self.hovered = false;
        }
    }

    /// The box around every notification, with room for the gaps between them.
    fn area(&self) -> Option<Bounds<Pixels>> {
        let margin = px(24.);
        self.bounds
            .values()
            .copied()
            .reduce(|a, b| a.union(&b))
            .map(|area| area.dilate(margin))
    }
}

/// An empty overlay that records the content's bounds (and height, when `full`) and
/// follows the pointer over the stack.
fn measure(id: EntityId, full: bool) -> AnyElement {
    canvas(
        move |bounds, _, _| {
            STACK.with_borrow_mut(|stack| {
                if full {
                    stack.heights.insert(id, bounds.size.height);
                }
                stack.bounds.insert(id, bounds);
            });
        },
        |_, _, window, _| {
            window.on_mouse_event(|event: &MouseMoveEvent, _, _, cx| {
                let hovered = STACK.with_borrow(|stack| {
                    stack
                        .area()
                        .is_some_and(|area| area.contains(&event.position))
                });
                if STACK.with_borrow_mut(|stack| std::mem::replace(&mut stack.hovered, hovered))
                    != hovered
                {
                    cx.refresh_windows();
                }
            });
        },
    )
    .absolute()
    .size_full()
    .into_any_element()
}

/// A notification being built; turns into a [`Notification`] when pushed.
pub(super) struct Toast {
    kind: Kind,
    title: Option<SharedString>,
    message: SharedString,
    autohide: bool,
    actions: Vec<(SharedString, ToastAction)>,
}

/// What a notification's button does; the notification closes after it.
type ToastAction = Rc<dyn Fn(&mut gpui_kit::Window, &mut gpui_kit::App)>;

pub(super) fn success(message: impl Into<SharedString>) -> Toast {
    Toast::new(Kind::Success, message)
}

pub(super) fn warning(message: impl Into<SharedString>) -> Toast {
    Toast::new(Kind::Warning, message)
}

pub(super) fn error(message: impl Into<SharedString>) -> Toast {
    Toast::new(Kind::Danger, message)
}

/// A failed operation: what went wrong as the title, why and what to do below. Stopping
/// at conflicts is a step to take rather than an error, so it is a warning. Stays until
/// closed.
pub(super) fn failure(error: &tenon_model::Error) -> Toast {
    let (title, text) = crate::text::error_parts(error);
    let conflicts = matches!(
        &error.kind,
        tenon_model::ErrorKind::GitFailed {
            reason: tenon_model::GitFailure::Conflicts { .. },
            ..
        }
    );
    let kind = if conflicts {
        Kind::Warning
    } else {
        Kind::Danger
    };
    Toast::new(kind, text).title(title).autohide(false)
}

impl Toast {
    fn new(kind: Kind, message: impl Into<SharedString>) -> Self {
        Self {
            kind,
            title: None,
            message: message.into(),
            autohide: true,
            actions: Vec::new(),
        }
    }

    /// A button under the message ("Undo", "Pull"); clicking it closes the notification.
    /// Like gpui-kit's own, a notification with a button stays until it is used or closed.
    pub(super) fn action(
        mut self,
        label: impl Into<SharedString>,
        handler: impl Fn(&mut gpui_kit::Window, &mut gpui_kit::App) + 'static,
    ) -> Self {
        self.actions.push((label.into(), Rc::new(handler)));
        self.autohide = false;
        self
    }

    pub(super) fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = Some(title.into());
        self
    }

    pub(super) fn autohide(mut self, autohide: bool) -> Self {
        self.autohide = autohide;
        self
    }
}

impl From<Toast> for Notification {
    fn from(toast: Toast) -> Self {
        let Toast {
            kind,
            title,
            message,
            autohide,
            actions,
        } = toast;
        Notification::new()
            .autohide(autohide)
            .content(move |_, window, cx| {
                let me = cx.entity_id();
                let notification = cx.entity();
                let ids: Vec<EntityId> = window
                    .notifications(cx)
                    .iter()
                    .map(|n| n.entity_id())
                    .collect();
                let front = ids.last() == Some(&me);
                // Behind the newest, collapsed: as tall as the newest, so its top edge
                // shows above it as in Sonner, whatever its own text.
                let squeeze = (!front)
                    .then(|| {
                        STACK.with_borrow_mut(|stack| {
                            stack.keep(&ids);
                            (!stack.hovered)
                                .then(|| ids.last().and_then(|id| stack.heights.get(id)).copied())
                                .flatten()
                        })
                    })
                    .flatten();
                let body = ToastBody::new(kind)
                    .pr_4()
                    .when_some(title.clone(), |body, title| body.title(title))
                    .when(!message.is_empty(), |body| body.message(message.clone()));
                with_actions(body, &actions, &notification)
                    .when_some(squeeze, |body, height| body.h(height).overflow_hidden())
                    .overlay(measure(me, squeeze.is_none()))
                    .into_any_element()
            })
    }
}

/// Adds a notification's buttons to its body.
fn with_actions(
    body: ToastBody,
    actions: &[(SharedString, ToastAction)],
    notification: &gpui_kit::Entity<Notification>,
) -> ToastBody {
    actions
        .iter()
        .enumerate()
        .fold(body, |body, (ix, (label, handler))| {
            let (handler, notification) = (handler.clone(), notification.clone());
            body.action(
                ActionButton::new(("toast-action", ix), label.clone())
                    .small()
                    .on_click(move |_, window, cx| {
                        handler(window, cx);
                        notification.update(cx, |notification, cx| {
                            notification.dismiss(window, cx);
                        });
                    }),
            )
        })
}
