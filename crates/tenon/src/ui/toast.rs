//! Notifications with the icon centered on the first line of text. The kit places a
//! notification's icon at a fixed offset, which misses the text at our font size and
//! zoom; these draw the icon and the text themselves.

use std::cell::RefCell;
use std::collections::HashMap;

use gpui_kit::component::{
    ActiveTheme as _, Icon, StyledExt as _, WindowExt as _, h_flex, notification::Notification,
    v_flex,
};
use gpui_kit::{
    AnyElement, Bounds, EntityId, IntoElement as _, MouseMoveEvent, ParentElement as _, Pixels,
    SharedString, Styled as _, canvas, div, prelude::FluentBuilder as _, px,
};

use super::icons::Ph;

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

#[derive(Clone, Copy)]
enum Kind {
    Success,
    Warning,
    Error,
}

/// A notification being built; turns into a [`Notification`] when pushed.
pub(super) struct Toast {
    kind: Kind,
    title: Option<SharedString>,
    message: SharedString,
    autohide: bool,
}

pub(super) fn success(message: impl Into<SharedString>) -> Toast {
    Toast::new(Kind::Success, message)
}

pub(super) fn warning(message: impl Into<SharedString>) -> Toast {
    Toast::new(Kind::Warning, message)
}

pub(super) fn error(message: impl Into<SharedString>) -> Toast {
    Toast::new(Kind::Error, message)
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
        Kind::Error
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
        }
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
        } = toast;
        Notification::new()
            .autohide(autohide)
            .content(move |_, window, cx| {
                let me = cx.entity_id();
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
                let theme = cx.theme();
                let (icon, color) = match kind {
                    Kind::Success => (Ph::CheckCircle, theme.success),
                    Kind::Warning => (Ph::Warning, theme.warning),
                    Kind::Error => (Ph::XCircle, theme.danger),
                };
                h_flex()
                    .relative()
                    .items_start()
                    .gap_3()
                    .pr_4()
                    // A zero-width space gives the icon's box the height of a text line,
                    // so the icon sits in the middle of the first line.
                    .child(
                        h_flex()
                            .flex_none()
                            .text_sm()
                            .child(Icon::new(icon).size_4().text_color(color))
                            .child("\u{200b}"),
                    )
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .text_sm()
                            .when_some(title.clone(), |this, title| {
                                this.child(div().font_semibold().child(title))
                            })
                            .when(!message.is_empty(), |this| this.child(message.clone())),
                    )
                    .when_some(squeeze, |this, height| this.h(height).overflow_hidden())
                    .child(measure(me, squeeze.is_none()))
                    .into_any_element()
            })
    }
}
