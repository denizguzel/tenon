//! A file in a list with a status mark, its path and a reason.

use std::rc::Rc;

use gpui_kit::TestSupportExt as _;
use gpui_kit::component::{ActiveTheme as _, Icon, h_flex};
use gpui_kit::{
    App, ClickEvent, ElementId, Hsla, InteractiveElement as _, IntoElement, ParentElement as _,
    RenderOnce, Role, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
    prelude::FluentBuilder as _,
};

use super::ClickHandler;
use super::path::{PathTruncation, path_text};
use crate::foundations::tokens::icon;
use crate::foundations::{FileStatus, StatusLetter};
use crate::icons::Ph;

/// The mark at the start of a [`FileLine`], in a fixed slot so paths line up.
#[derive(Debug, Clone, Copy)]
pub enum FileMark {
    /// A status icon in `color` (left out, binary).
    Icon(Ph, Hsla),
    /// The file's status as a [`StatusLetter`].
    Status(FileStatus),
}

/// A listed file: a status mark, the path in mono (the file name always visible) and a
/// muted reason at the end ("Binary file", "Matches an ignore rule").
#[derive(IntoElement)]
pub struct FileLine {
    id: ElementId,
    path: SharedString,
    mark: Option<FileMark>,
    reason: Option<SharedString>,
    on_click: Option<ClickHandler>,
}

impl FileLine {
    pub fn new(id: impl Into<ElementId>, path: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            path: path.into(),
            mark: None,
            reason: None,
            on_click: None,
        }
    }

    pub fn mark(mut self, mark: FileMark) -> Self {
        self.mark = Some(mark);
        self
    }

    pub fn reason(mut self, reason: impl Into<SharedString>) -> Self {
        self.reason = Some(reason.into());
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for FileLine {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let hover = theme.list_hover;
        let slot = div()
            .flex_none()
            .w_5()
            .flex()
            .items_center()
            .justify_center();
        h_flex()
            .id(self.id)
            .test_support()
            .role(Role::ListItem)
            .aria_label(self.path.clone())
            .w_full()
            .h_6()
            .px_2()
            .gap_2()
            .when(self.on_click.is_some(), |this| {
                this.cursor_pointer().hover(move |style| style.bg(hover))
            })
            .child(match self.mark {
                Some(FileMark::Icon(glyph, color)) => {
                    slot.child(Icon::new(glyph).size(icon::SMALL).text_color(color))
                }
                Some(FileMark::Status(status)) => slot.child(StatusLetter::new(status)),
                None => slot,
            })
            .child(path_text(self.path, PathTruncation::Middle, cx))
            .when_some(self.reason, |this, reason| {
                this.child(
                    div()
                        .flex_none()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(reason),
                )
            })
            .when_some(self.on_click, |this, handler| {
                this.on_click(move |event, window, cx| handler(event, window, cx))
            })
    }
}
