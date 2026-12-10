//! Notifications with the icon centered on the first line of text. The kit places a
//! notification's icon at a fixed offset, which misses the text at our font size and
//! zoom; these draw the icon and the text themselves.

use gpui_kit::component::{
    ActiveTheme as _, Icon, StyledExt as _, h_flex, notification::Notification, v_flex,
};
use gpui_kit::{
    IntoElement as _, ParentElement as _, SharedString, Styled as _, div,
    prelude::FluentBuilder as _,
};

use super::icons::Ph;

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
            .content(move |_, _, cx| {
                let theme = cx.theme();
                let (icon, color) = match kind {
                    Kind::Success => (Ph::CheckCircle, theme.success),
                    Kind::Warning => (Ph::Warning, theme.warning),
                    Kind::Error => (Ph::XCircle, theme.danger),
                };
                h_flex()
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
                    .into_any_element()
            })
    }
}
