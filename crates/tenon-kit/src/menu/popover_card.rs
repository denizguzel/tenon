//! `PopoverCard`: the content of a popover that has a title, a body and actions.

use gpui_kit::component::{ActiveTheme as _, Selectable, StyledExt as _, h_flex, v_flex};
use gpui_kit::{
    Anchor, AnyElement, App, ElementId, IntoElement, ParentElement, Rems, RenderOnce, SharedString,
    Styled as _, Window, div, prelude::FluentBuilder as _, rems,
};

use super::Popover;
use crate::foundations::tokens::{space, width};

/// A card for a popover: a `text_sm` semibold title, an optional muted description, any
/// body, and actions at the bottom right (an `ActionButton` or two). Wide enough for a
/// sentence; the popover itself gives the surface, border and shadow (see [`popover`]).
#[derive(IntoElement)]
pub struct PopoverCard {
    title: SharedString,
    description: Option<SharedString>,
    body: Vec<AnyElement>,
    actions: Vec<AnyElement>,
    width: Rems,
}

impl PopoverCard {
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            description: None,
            body: Vec::new(),
            actions: Vec::new(),
            width: width::POPOVER,
        }
    }

    /// A muted line under the title.
    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// The card's width, 20rem by default.
    pub fn width(mut self, width: Rems) -> Self {
        self.width = width;
        self
    }

    /// A hover card for a commit: the subject as the title, then the author and date line,
    /// the sha in the code font and an optional body (the message's rest, ref labels), all
    /// supplied by the caller as text or elements.
    pub fn commit(
        subject: impl Into<SharedString>,
        author: impl IntoElement,
        date: impl IntoElement,
        sha: impl Into<SharedString>,
    ) -> Self {
        let sha: SharedString = sha.into();
        Self::new(subject).width(width::POPOVER_WIDE).child(
            v_flex()
                .gap_0p5()
                .child(
                    h_flex()
                        .gap_2()
                        .text_xs()
                        .child(div().min_w_0().truncate().child(author))
                        .child(div().flex_none().child(date)),
                )
                .child(div().text_xs().font_family("monospace").child(sha)),
        )
    }

    /// An action at the bottom right, in the order given (the primary one last).
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.actions.push(action.into_any_element());
        self
    }
}

impl ParentElement for PopoverCard {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.body.extend(elements);
    }
}

impl RenderOnce for PopoverCard {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let has_actions = !self.actions.is_empty();
        v_flex()
            .w(self.width)
            .max_w_full()
            .p(rems(space::M))
            .gap(rems(space::S))
            .child(
                v_flex()
                    .gap_0p5()
                    .child(div().text_sm().font_semibold().child(self.title))
                    .when_some(self.description, |this, description| {
                        this.child(div().text_xs().text_color(muted).child(description))
                    }),
            )
            .children(
                self.body
                    .into_iter()
                    .map(|body| div().text_sm().child(body)),
            )
            .when(has_actions, |this| {
                this.child(h_flex().gap_2().justify_end().children(self.actions))
            })
    }
}

/// A popover opened by `trigger` (a button) that shows the card `content` builds, hanging
/// from the trigger's `anchor` corner. Pass `open` and `on_open_change` to keep the state
/// in a view; without them the popover keeps its own.
pub fn popover<T: Selectable + IntoElement + 'static>(
    id: impl Into<ElementId>,
    trigger: T,
    anchor: Anchor,
    content: impl Fn(&mut Window, &mut App) -> PopoverCard + 'static,
) -> Popover {
    Popover::new(id)
        .anchor(anchor)
        .trigger(trigger)
        .p_0()
        .content(move |_, window, cx| content(window, cx))
}
