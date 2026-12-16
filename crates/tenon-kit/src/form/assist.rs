//! The pieces of AI-written commit messages: the status line, the chips that refine a
//! written message, the list of candidates and the candidate pager.

use std::rc::Rc;

use gpui_kit::TestSupportExt as _;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::{
    App, ClickEvent, ElementId, InteractiveElement as _, IntoElement, ParentElement as _,
    RenderOnce, Role, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
    prelude::FluentBuilder as _,
};

use crate::controls::{ActionButton, ButtonKind, IconButton};
use crate::foundations::tokens::icon;
use crate::icons::Ph;

type Click = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;
type Pick = Rc<dyn Fn(usize, &mut Window, &mut App)>;

/// What the assistant is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssistState {
    /// Text is arriving: a spinner, the status text and Stop.
    Writing,
    /// Stopped by the user: the text says so; Undo is offered if there is a handler.
    Stopped,
    /// Finished: the text sums up what was sent; it opens the details.
    Done,
}

/// The line under the description while a message is written and after: spinner and
/// "Writing with `<provider>`…" with Stop, or a sparkle and the summary (a button that opens
/// "What was sent") with Undo (when [`AssistLine::on_undo`] is set). A [`super::CommitBox`] takes it with `assist`.
#[derive(IntoElement)]
pub struct AssistLine {
    id: ElementId,
    state: AssistState,
    text: SharedString,
    hint: Option<SharedString>,
    stop_label: SharedString,
    undo_label: SharedString,
    undo_tooltip: Option<SharedString>,
    details_tooltip: Option<SharedString>,
    on_stop: Option<Click>,
    on_undo: Option<Click>,
    on_details: Option<Click>,
}

impl AssistLine {
    pub fn new(
        id: impl Into<ElementId>,
        state: AssistState,
        text: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            state,
            text: text.into(),
            hint: None,
            stop_label: "Stop".into(),
            undo_label: "Undo".into(),
            undo_tooltip: None,
            details_tooltip: None,
            on_stop: None,
            on_undo: None,
            on_details: None,
        }
    }

    /// A muted note after the text while writing ("Esc stops").
    pub fn hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    /// The text of the Stop button, from the caller's localization.
    pub fn stop_label(mut self, stop: impl Into<SharedString>) -> Self {
        self.stop_label = stop.into();
        self
    }

    /// The text of the Undo button, from the caller's localization.
    pub fn undo_label(mut self, undo: impl Into<SharedString>) -> Self {
        self.undo_label = undo.into();
        self
    }

    /// The texts of the Stop and Undo buttons, from the caller's localization.
    pub fn labels(mut self, stop: impl Into<SharedString>, undo: impl Into<SharedString>) -> Self {
        self.stop_label = stop.into();
        self.undo_label = undo.into();
        self
    }

    pub fn undo_tooltip(mut self, tooltip: impl Into<SharedString>) -> Self {
        self.undo_tooltip = Some(tooltip.into());
        self
    }

    pub fn details_tooltip(mut self, tooltip: impl Into<SharedString>) -> Self {
        self.details_tooltip = Some(tooltip.into());
        self
    }

    pub fn on_stop(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_stop = Some(Rc::new(handler));
        self
    }

    /// Offers Undo, which is left out without a handler (a line that has nothing to take
    /// back).
    pub fn on_undo(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_undo = Some(Rc::new(handler));
        self
    }

    pub fn on_details(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_details = Some(Rc::new(handler));
        self
    }
}

fn forward(handler: Option<Click>) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    move |event, window, cx| {
        if let Some(handler) = &handler {
            handler(event, window, cx);
        }
    }
}

impl RenderOnce for AssistLine {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let line = h_flex()
            .w_full()
            .min_w_0()
            .gap_1p5()
            .items_center()
            .text_xs()
            .text_color(muted);
        match self.state {
            // Stop shows only with a handler: the caller may put it on its own button.
            AssistState::Writing => line
                .child(Spinner::new().xsmall())
                .child(div().min_w_0().truncate().child(self.text))
                .children(
                    self.hint
                        .map(|hint| div().flex_none().opacity(0.8).child(hint)),
                )
                .child(div().flex_1())
                .children(self.on_stop.map(|on_stop| {
                    ActionButton::ghost((self.id, "stop"), self.stop_label)
                        .xsmall()
                        .on_click(forward(Some(on_stop)))
                })),
            state => {
                let undo = self.on_undo.map(|on_undo| {
                    ActionButton::ghost((self.id.clone(), "undo"), self.undo_label)
                        .xsmall()
                        .icon(Ph::ArrowUUpLeft)
                        .when_some(self.undo_tooltip, |button, tip| button.tooltip(tip))
                        .on_click(forward(Some(on_undo)))
                });
                // A button rather than clickable text: it takes focus and says what it does.
                let text = if state == AssistState::Done {
                    ActionButton::ghost((self.id, "details"), self.text)
                        .xsmall()
                        .when_some(self.details_tooltip, |button, tip| button.tooltip(tip))
                        .on_click(forward(self.on_details))
                        .into_any_element()
                } else {
                    div()
                        .min_w_0()
                        .truncate()
                        .child(self.text)
                        .into_any_element()
                };
                line.child(Icon::new(Ph::Sparkle).size(icon::BADGE))
                    .child(h_flex().flex_1().min_w_0().child(text))
                    .children(undo)
            }
        }
    }
}

/// One refinement offered once a message is written ("Shorter", "More detail", "Undo").
struct AssistChip {
    id: SharedString,
    icon: Ph,
    label: SharedString,
    tooltip: Option<SharedString>,
    on_click: Click,
}

/// The row under a written message: chips that refine it (Shorter, More detail, Other
/// options, Undo) and, at the end, a muted summary of the generation (model, time, what was
/// left out) that opens the details. It appears only once there is something to refine, so
/// the box carries nothing for the assistant before it is used.
#[derive(IntoElement)]
pub struct AssistChips {
    id: ElementId,
    chips: Vec<AssistChip>,
    meta: Option<(SharedString, Option<SharedString>, Click)>,
}

impl AssistChips {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            chips: Vec::new(),
            meta: None,
        }
    }

    /// A chip; `id` tells it apart from the others (its driver id is `(row id, id)`).
    pub fn chip(
        mut self,
        id: impl Into<SharedString>,
        icon: Ph,
        label: impl Into<SharedString>,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.chips.push(AssistChip {
            id: id.into(),
            icon,
            label: label.into(),
            tooltip: None,
            on_click: Rc::new(on_click),
        });
        self
    }

    /// A tooltip for the chip added last.
    pub fn tooltip(mut self, tooltip: impl Into<SharedString>) -> Self {
        if let Some(chip) = self.chips.last_mut() {
            chip.tooltip = Some(tooltip.into());
        }
        self
    }

    /// The summary at the end of the row and what a click on it opens.
    pub fn meta(
        mut self,
        text: impl Into<SharedString>,
        tooltip: Option<SharedString>,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.meta = Some((text.into(), tooltip, Rc::new(on_click)));
        self
    }
}

impl RenderOnce for AssistChips {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let id = self.id;
        h_flex()
            .w_full()
            .min_w_0()
            .gap_1()
            .items_center()
            .flex_wrap()
            .children(self.chips.into_iter().map(|chip| {
                let on_click = chip.on_click;
                ActionButton::outline((id.clone(), chip.id), chip.label)
                    .xsmall()
                    .icon(chip.icon)
                    .when_some(chip.tooltip, |button, tip| button.tooltip(tip))
                    .on_click(move |event, window, cx| on_click(event, window, cx))
            }))
            .child(div().flex_1())
            .children(self.meta.map(|(text, tooltip, on_click)| {
                ActionButton::ghost((id.clone(), "meta"), text)
                    .xsmall()
                    .icon(Ph::Info)
                    .when_some(tooltip, |button, tip| button.tooltip(tip))
                    .on_click(move |event, window, cx| on_click(event, window, cx))
            }))
    }
}

/// Several suggested messages at once, each a row with its number, subject and the start of
/// its description; a click takes one. A title line with a close button sits above. The
/// caller keeps the list.
#[derive(IntoElement)]
pub struct CandidateList {
    id: ElementId,
    title: SharedString,
    close_label: SharedString,
    items: Vec<(SharedString, Option<SharedString>)>,
    on_pick: Option<Pick>,
    on_close: Option<Click>,
}

impl CandidateList {
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            close_label: "Close".into(),
            items: Vec::new(),
            on_pick: None,
            on_close: None,
        }
    }

    /// A candidate: its subject and, when it has one, the first line of its description.
    pub fn item(
        mut self,
        subject: impl Into<SharedString>,
        body: Option<impl Into<SharedString>>,
    ) -> Self {
        self.items.push((subject.into(), body.map(Into::into)));
        self
    }

    /// The close button's tooltip, from the caller's localization.
    pub fn close_label(mut self, label: impl Into<SharedString>) -> Self {
        self.close_label = label.into();
        self
    }

    pub fn on_pick(mut self, handler: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_pick = Some(Rc::new(handler));
        self
    }

    pub fn on_close(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_close = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for CandidateList {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let (border, muted, hover, radius) = (
            theme.border,
            theme.muted_foreground,
            theme.list_hover,
            theme.radius,
        );
        let id = self.id;
        let on_pick = self.on_pick;
        v_flex()
            .w_full()
            .gap_1()
            .child(
                h_flex()
                    .gap_1()
                    .items_center()
                    .text_xs()
                    .text_color(muted)
                    .child(Icon::new(Ph::Sparkle).size(icon::BADGE))
                    .child(div().flex_1().min_w_0().truncate().child(self.title))
                    .child(
                        IconButton::new((id.clone(), "close"), Ph::X, self.close_label)
                            .on_click(forward(self.on_close)),
                    ),
            )
            .children(
                self.items
                    .into_iter()
                    .enumerate()
                    .map(|(ix, (subject, body))| {
                        let on_pick = on_pick.clone();
                        h_flex()
                            .id((id.clone(), SharedString::from(format!("item-{ix}"))))
                            .role(Role::ListItem)
                            .aria_label(subject.clone())
                            .w_full()
                            .min_w_0()
                            .gap_2()
                            .px_2()
                            .py_1()
                            .items_center()
                            .rounded(radius)
                            .border_1()
                            .border_color(border)
                            .cursor_pointer()
                            .hover(move |row| row.bg(hover))
                            .on_click(move |_, window, cx| {
                                if let Some(on_pick) = &on_pick {
                                    on_pick(ix, window, cx);
                                }
                            })
                            .child(
                                div()
                                    .flex_none()
                                    .text_xs()
                                    .text_color(muted)
                                    .child(format!("{}", ix + 1)),
                            )
                            .child(
                                div()
                                    .flex_none()
                                    .max_w_full()
                                    .text_sm()
                                    .font_semibold()
                                    .truncate()
                                    .child(subject),
                            )
                            .children(body.map(|body| {
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_xs()
                                    .text_color(muted)
                                    .truncate()
                                    .child(body)
                            }))
                            // Last, since the driver feature changes the element's type.
                            .test_support()
                    }),
            )
    }
}

/// Which candidate comes after (`step` is -1 or 1) `index` of `total`, stopping at the ends.
pub fn step_candidate(index: usize, total: usize, step: i32) -> usize {
    let last = total.saturating_sub(1);
    if step < 0 {
        index.saturating_sub(1)
    } else {
        (index + 1).min(last)
    }
}

/// One of several suggested messages, with "1/3" and previous and next: the subject, the
/// start of its description, Use and a close button. The caller keeps the index and the
/// list; `previous_label` and `next_label` are the arrows' tooltips.
#[derive(IntoElement)]
pub struct CandidatePager {
    id: ElementId,
    title: SharedString,
    subject: SharedString,
    body: Option<SharedString>,
    index: usize,
    total: usize,
    use_label: SharedString,
    previous_label: SharedString,
    next_label: SharedString,
    close_label: SharedString,
    on_previous: Option<Click>,
    on_next: Option<Click>,
    on_use: Option<Click>,
    on_close: Option<Click>,
}

impl CandidatePager {
    /// `index` is zero-based; the line shows `index + 1` of `total`.
    pub fn new(
        id: impl Into<ElementId>,
        title: impl Into<SharedString>,
        subject: impl Into<SharedString>,
        index: usize,
        total: usize,
    ) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            subject: subject.into(),
            body: None,
            index,
            total,
            use_label: "Use".into(),
            previous_label: "Previous".into(),
            next_label: "Next".into(),
            close_label: "Close".into(),
            on_previous: None,
            on_next: None,
            on_use: None,
            on_close: None,
        }
    }

    pub fn body(mut self, body: impl Into<SharedString>) -> Self {
        self.body = Some(body.into());
        self
    }

    /// The texts of Use and the tooltips of the arrows and the close button.
    pub fn labels(
        mut self,
        use_label: impl Into<SharedString>,
        previous: impl Into<SharedString>,
        next: impl Into<SharedString>,
        close: impl Into<SharedString>,
    ) -> Self {
        self.use_label = use_label.into();
        self.previous_label = previous.into();
        self.next_label = next.into();
        self.close_label = close.into();
        self
    }

    pub fn on_previous(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_previous = Some(Rc::new(handler));
        self
    }

    pub fn on_next(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_next = Some(Rc::new(handler));
        self
    }

    pub fn on_use(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_use = Some(Rc::new(handler));
        self
    }

    pub fn on_close(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_close = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for CandidatePager {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let (border, muted, popover, radius) = (
            theme.border,
            theme.muted_foreground,
            theme.popover,
            theme.radius,
        );
        let last = self.total.saturating_sub(1);
        v_flex()
            .w_full()
            .p_2()
            .gap_1()
            .rounded(radius)
            .border_1()
            .border_color(border)
            .bg(popover)
            .child(
                h_flex()
                    .gap_1()
                    .items_center()
                    .text_xs()
                    .text_color(muted)
                    .child(div().flex_1().min_w_0().truncate().child(self.title))
                    .child(
                        IconButton::new(
                            (self.id.clone(), "previous"),
                            Ph::CaretLeft,
                            self.previous_label,
                        )
                        .disabled(self.index == 0)
                        .on_click(forward(self.on_previous)),
                    )
                    .child(format!("{}/{}", self.index + 1, self.total))
                    .child(
                        IconButton::new((self.id.clone(), "next"), Ph::CaretRight, self.next_label)
                            .disabled(self.index >= last)
                            .on_click(forward(self.on_next)),
                    )
                    .child(
                        IconButton::new((self.id.clone(), "close"), Ph::X, self.close_label)
                            .on_click(forward(self.on_close)),
                    ),
            )
            .child(div().text_sm().truncate().child(self.subject))
            .when_some(self.body, |this, body| {
                this.child(div().text_xs().text_color(muted).line_clamp(3).child(body))
            })
            .child(
                h_flex().justify_end().child(
                    ActionButton::new((self.id, "use"), self.use_label)
                        .kind(ButtonKind::Primary)
                        .small()
                        .on_click(forward(self.on_use)),
                ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stepping_stops_at_the_ends() {
        assert_eq!(step_candidate(0, 3, -1), 0);
        assert_eq!(step_candidate(0, 3, 1), 1);
        assert_eq!(step_candidate(2, 3, 1), 2);
        assert_eq!(step_candidate(0, 0, 1), 0);
    }
}
