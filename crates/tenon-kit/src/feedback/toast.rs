//! What a notification draws: one [`Toast`] card and the [`ToastStack`] that layers
//! several. The app keeps the plumbing (queue, timers, merging repeats, whether the stack
//! is open); these only draw.

use gpui_kit::component::{ActiveTheme as _, Icon, StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::Refineable as _;
use gpui_kit::{
    Animation, AnimationExt as _, AnyElement, App, BoxShadow, ClickEvent, ElementId,
    InteractiveElement as _, IntoElement, ParentElement, Pixels, Rems, RenderOnce, Role,
    SharedString, StatefulInteractiveElement as _, StyleRefinement, Styled, TestSupportExt as _,
    Window, div, prelude::FluentBuilder as _, px, rems,
};

use super::Kind;
use crate::controls::{IconButton, Link};
use crate::dialog::CodeBlock;
use crate::foundations::tokens::{icon, width};
use crate::layout::ScrollArea;

// The stack's own geometry stays here: no other component peeks.
/// How much of each toast behind the newest shows above it.
const PEEK: Rems = rems(0.5);
/// How much narrower each layer behind is, on each side.
const PEEK_INSET: Rems = rems(0.5);
/// How many toasts show behind the newest while the stack is collapsed.
pub const MAX_PEEKING: usize = 2;
/// How many lines of its message the toast in front of a closed stack shows; the rest is
/// in the open stack (or its details).
pub const FRONT_MESSAGE_LINES: usize = 3;
/// The open stack's header.
const HEADER_HEIGHT: Rems = rems(2.25);
/// How long a toast takes to come in, and to go.
pub const ENTER_DURATION: std::time::Duration = std::time::Duration::from_millis(400);
pub const EXIT_DURATION: std::time::Duration = std::time::Duration::from_millis(200);
/// How far below its place a new toast starts, and where a leaving one goes.
const ENTER_OFFSET: f32 = 96.;
/// The same for a toast that comes to the front from behind, and for the open list's rows.
const SHIFT_OFFSET: f32 = 12.;

/// CSS's `ease`, the curve gpui-kit's own notifications move by. A steeper ease-out spends
/// the motion in its first frames, so a short exit would hardly be seen.
fn easing() -> impl Fn(f32) -> f32 {
    gpui_kit::base::animation::cubic_bezier(0.25, 0.1, 0.25, 1.)
}

type HoverHandler = Box<dyn Fn(&bool, &mut Window, &mut App)>;
type Handler = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// One notification card: a kind's icon, a title, a message, an expander for details,
/// actions and a close button.
#[derive(IntoElement)]
pub struct Toast {
    id: ElementId,
    kind: Kind,
    title: Option<SharedString>,
    message: Option<SharedString>,
    details: Option<Details>,
    actions: Vec<AnyElement>,
    close: Option<(SharedString, Handler)>,
    repeat: usize,
    message_lines: Option<usize>,
    flat: bool,
    arriving: bool,
    leaving: bool,
}

struct Details {
    lines: Vec<SharedString>,
    expanded: bool,
    show: SharedString,
    hide: SharedString,
    toggle: Option<Handler>,
}

impl Toast {
    pub fn new(id: impl Into<ElementId>, kind: Kind) -> Self {
        Self {
            id: id.into(),
            kind,
            title: None,
            message: None,
            details: None,
            actions: Vec::new(),
            close: None,
            repeat: 1,
            message_lines: None,
            flat: false,
            arriving: true,
            leaving: false,
        }
    }

    /// Just pushed (the default): in front of a [`ToastStack`] it slides in from below.
    /// One that comes to the front from behind (the one before it went) only settles in.
    pub fn arriving(mut self, arriving: bool) -> Self {
        self.arriving = arriving;
        self
    }

    /// On its way out: a [`ToastStack`] slides it down and fades it in
    /// [`EXIT_DURATION`]; the app drops it after that.
    pub fn leaving(mut self, leaving: bool) -> Self {
        self.leaving = leaving;
        self
    }

    /// How many times the same notification came: from 2 on, a `×n` chip follows the
    /// first line. The app merges repeats into one toast instead of stacking copies.
    pub fn repeat(mut self, count: usize) -> Self {
        self.repeat = count;
        self
    }

    /// Shows at most `lines` lines of the message, the last one ending in an ellipsis.
    pub fn message_lines(mut self, lines: usize) -> Self {
        self.message_lines = Some(lines);
        self
    }

    /// Without its own card (border, fill, shadow): a row of the open [`ToastStack`],
    /// which draws one card around them all.
    pub fn flat(mut self, flat: bool) -> Self {
        self.flat = flat;
        self
    }

    /// The bold first line: what went wrong or happened.
    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// The text under the title: why, and what to do.
    pub fn message(mut self, message: impl Into<SharedString>) -> Self {
        self.message = Some(message.into());
        self
    }

    /// Technical details (the command and its output) behind a link reading `show` while
    /// collapsed and `hide` while open. The caller owns the state: pass it with
    /// [`Self::expanded`] and flip it in [`Self::on_toggle_details`].
    pub fn details<S: Into<SharedString>>(
        mut self,
        show: impl Into<SharedString>,
        hide: impl Into<SharedString>,
        lines: impl IntoIterator<Item = S>,
    ) -> Self {
        self.details = Some(Details {
            lines: lines.into_iter().map(Into::into).collect(),
            expanded: false,
            show: show.into(),
            hide: hide.into(),
            toggle: None,
        });
        self
    }

    /// Whether the details are open. No effect without [`Self::details`].
    pub fn expanded(mut self, expanded: bool) -> Self {
        if let Some(details) = &mut self.details {
            details.expanded = expanded;
        }
        self
    }

    pub fn on_toggle_details(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        if let Some(details) = &mut self.details {
            details.toggle = Some(Box::new(handler));
        }
        self
    }

    /// Adds an action under the message, usually a small [`crate::controls::ActionButton`].
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.actions.push(action.into_any_element());
        self
    }

    /// Shows a close button; `label` is its accessible name.
    pub fn on_close(
        mut self,
        label: impl Into<SharedString>,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.close = Some((label.into(), Box::new(handler)));
        self
    }
}

/// The inside of a notification without a card: the kind's icon on the first line, a bold
/// title and the message, plus whatever is added with `child` under them. For a frame that
/// brings its own card, shadow and close button (gpui-kit's notification list); [`Toast`]
/// is this inside a card of its own. It is [`Styled`], so the caller can give it a height,
/// padding or `overflow_hidden`.
#[derive(IntoElement)]
pub struct ToastBody {
    kind: Kind,
    title: Option<SharedString>,
    message: Option<SharedString>,
    children: Vec<AnyElement>,
    actions: Vec<AnyElement>,
    overlay: Vec<AnyElement>,
    repeat: usize,
    message_lines: Option<usize>,
    style: StyleRefinement,
}

impl ToastBody {
    pub fn new(kind: Kind) -> Self {
        Self {
            kind,
            title: None,
            message: None,
            children: Vec::new(),
            actions: Vec::new(),
            overlay: Vec::new(),
            repeat: 1,
            message_lines: None,
            style: StyleRefinement::default(),
        }
    }

    /// See [`Toast::repeat`].
    pub fn repeat(mut self, count: usize) -> Self {
        self.repeat = count;
        self
    }

    /// See [`Toast::message_lines`].
    pub fn message_lines(mut self, lines: usize) -> Self {
        self.message_lines = Some(lines);
        self
    }

    /// The bold first line.
    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// The text under the title.
    pub fn message(mut self, message: impl Into<SharedString>) -> Self {
        self.message = Some(message.into());
        self
    }

    /// Adds an action under the message ("Undo", "Pull"), usually a small
    /// [`crate::controls::ActionButton`], as in [`Toast::action`].
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.actions.push(action.into_any_element());
        self
    }

    /// An element on the body's own box rather than inside its text column (an absolutely
    /// positioned measuring layer, say). The body is `relative`.
    pub fn overlay(mut self, element: impl IntoElement) -> Self {
        self.overlay.push(element.into_any_element());
        self
    }
}

impl Styled for ToastBody {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl ParentElement for ToastBody {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for ToastBody {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let color = self.kind.color(theme);
        let chip = (self.repeat > 1).then(|| repeat_chip(self.repeat, cx));
        let message_lines = self.message_lines;
        let message = self.message.map(|message| {
            div()
                .when_some(message_lines, |text, lines| {
                    text.line_clamp(lines).text_ellipsis()
                })
                .child(message)
                .into_any_element()
        });
        // The chip goes on the first line, the title's or else the message's.
        let (first, rest) = match (self.title, message) {
            (Some(title), message) => (
                Some(div().font_semibold().child(title).into_any_element()),
                message,
            ),
            (None, message) => (message, None),
        };
        let first = first.map(|first| {
            h_flex()
                .items_start()
                .gap_1p5()
                .child(div().flex_1().min_w_0().child(first))
                .children(chip)
        });
        let mut body = h_flex();
        body.style().refine(&self.style);
        body.relative()
            .items_start()
            .gap_3()
            .child(
                // A zero-width space gives the icon's box a text line's height, so the
                // icon sits on the middle of the first line.
                h_flex()
                    .flex_none()
                    .text_sm()
                    .child(
                        Icon::new(self.kind.icon())
                            .size(icon::DEFAULT)
                            .text_color(color),
                    )
                    .child("\u{200b}"),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_1()
                    .text_sm()
                    .children(first)
                    .children(rest)
                    .children(self.children)
                    .when(!self.actions.is_empty(), |col| {
                        col.child(h_flex().flex_wrap().gap_2().pt_1().children(self.actions))
                    }),
            )
            .children(self.overlay)
    }
}

/// The `×n` of a toast that came `count` times.
fn repeat_chip(count: usize, cx: &App) -> AnyElement {
    let theme = cx.theme();
    div()
        .flex_none()
        .px_1p5()
        .rounded_full()
        .bg(theme.muted)
        .text_xs()
        .font_medium()
        .text_color(theme.muted_foreground)
        .child(format!("\u{00d7}{count}"))
        .into_any_element()
}

impl RenderOnce for Toast {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let label = self.title.clone().or_else(|| self.message.clone());
        let id = self.id.clone();
        let flat = self.flat;
        h_flex()
            .id(self.id)
            .test_support()
            .role(Role::Group)
            .when_some(label, |card, label| card.aria_label(label))
            .relative()
            .w_full()
            .items_start()
            .p_3()
            .when(self.close.is_some(), |card| card.pr_8())
            .text_color(theme.popover_foreground)
            .when(!flat, |card| {
                card.rounded(theme.radius_lg)
                    .border_1()
                    .border_color(theme.border)
                    .bg(theme.popover)
                    .shadow_lg()
            })
            .child(
                ToastBody::new(self.kind)
                    .flex_1()
                    .min_w_0()
                    .repeat(self.repeat)
                    .when_some(self.message_lines, |body, lines| body.message_lines(lines))
                    .when_some(self.title, |body, title| body.title(title))
                    .when_some(self.message, |body, message| body.message(message))
                    .when(!self.actions.is_empty(), |body| {
                        body.child(h_flex().flex_wrap().gap_2().pt_1().children(self.actions))
                    })
                    .when_some(self.details, |body, details| {
                        let link = Link::new(
                            (id.clone(), "details"),
                            if details.expanded {
                                details.hide
                            } else {
                                details.show
                            },
                        )
                        .disclosure(details.expanded);
                        let link = match details.toggle {
                            Some(toggle) => {
                                link.on_click(move |event, window, cx| toggle(event, window, cx))
                            }
                            None => link,
                        };
                        body.child(h_flex().pt_1().child(link))
                            .when(details.expanded, |body| {
                                body.child(div().mt_1().child(
                                    CodeBlock::new((id.clone(), "lines")).lines(details.lines),
                                ))
                            })
                    }),
            )
            .when_some(self.close, |card, (label, handler)| {
                card.child(
                    div().absolute().top_2().right_2().child(
                        IconButton::new((id, "close"), crate::icons::Ph::X, label)
                            .on_click(move |event, window, cx| handler(event, window, cx)),
                    ),
                )
            })
    }
}

/// How the closed stack lays out `count` toasts: the indices that show and the depth of
/// each (0 for the newest, in front): the newest and up to [`MAX_PEEKING`] behind it,
/// however many there are.
pub fn layers(count: usize) -> Vec<(usize, usize)> {
    let first = count.saturating_sub(MAX_PEEKING + 1);
    (first..count).map(|ix| (ix, count - 1 - ix)).collect()
}

/// Notifications in a corner of the window, in two states the app switches between.
///
/// - Closed (the default): a deck as tall as one toast whatever their number. The newest
///   is in front (its message cut to [`FRONT_MESSAGE_LINES`] lines) with the top edges of
///   up to [`MAX_PEEKING`] before it showing above. From two toasts on, a bar above the
///   deck says how many there are ([`Self::summary`]) with "show all" and "clear all"; a
///   click on a peeking edge opens the stack too. Hovering changes nothing here: the app
///   pauses the timers meanwhile ([`Self::on_hover`]).
/// - Open: one card listing every toast, newest first, under a header with the count,
///   "clear all" and a button that closes it. Past [`Self::max_height`] the list scrolls
///   inside the card, so the stack never runs off the window.
#[derive(IntoElement)]
pub struct ToastStack {
    id: ElementId,
    toasts: Vec<Toast>,
    expanded: bool,
    max_height: Option<Pixels>,
    summary: Option<SharedString>,
    expand: Option<(SharedString, Handler)>,
    collapse: Option<(SharedString, Handler)>,
    clear: Option<(SharedString, Handler)>,
    on_hover: Option<HoverHandler>,
}

impl ToastStack {
    /// `toasts`, oldest first (the last one is the newest).
    pub fn new(id: impl Into<ElementId>, toasts: Vec<Toast>) -> Self {
        Self {
            id: id.into(),
            toasts,
            expanded: false,
            max_height: None,
            summary: None,
            expand: None,
            collapse: None,
            clear: None,
            on_hover: None,
        }
    }

    /// Open: every toast in one scrolling card.
    pub fn expanded(mut self, expanded: bool) -> Self {
        self.expanded = expanded;
        self
    }

    /// The most the stack may take, usually the window's height less its margins. The
    /// open stack's list scrolls past it.
    pub fn max_height(mut self, height: Pixels) -> Self {
        self.max_height = Some(height);
        self
    }

    /// How many there are, in words ("5 notifications"): the closed stack's bar and the
    /// open stack's header.
    pub fn summary(mut self, summary: impl Into<SharedString>) -> Self {
        self.summary = Some(summary.into());
        self
    }

    /// The closed stack's "show all" link (also a click on a peeking edge).
    pub fn on_expand(
        mut self,
        label: impl Into<SharedString>,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.expand = Some((label.into(), Box::new(handler)));
        self
    }

    /// The open stack's close button; `label` is its tooltip.
    pub fn on_collapse(
        mut self,
        label: impl Into<SharedString>,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.collapse = Some((label.into(), Box::new(handler)));
        self
    }

    /// "Clear all", in both states.
    pub fn on_clear(
        mut self,
        label: impl Into<SharedString>,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.clear = Some((label.into(), Box::new(handler)));
        self
    }

    /// Called when the pointer enters or leaves, so the app can hold the timers.
    pub fn on_hover(mut self, handler: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_hover = Some(Box::new(handler));
        self
    }
}

impl RenderOnce for ToastStack {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let id = self.id.clone();
        let on_hover = self.on_hover.take();
        let max_height = self.max_height;
        let content = if self.toasts.is_empty() {
            None
        } else if self.expanded {
            Some(open_stack(id.clone(), self, window, cx))
        } else {
            Some(closed_stack(id.clone(), self, cx))
        };
        v_flex()
            .id(id)
            .test_support()
            .role(Role::Group)
            .w(width::TOAST)
            .max_w_full()
            .when_some(max_height, |stack, height| stack.max_h(height))
            .when_some(on_hover, |stack, handler| {
                stack.on_hover(move |hovered, window, cx| handler(hovered, window, cx))
            })
            .children(content)
    }
}

/// A link in the stack's bar or header.
fn stack_link(id: ElementId, (label, handler): (SharedString, Handler)) -> Link {
    Link::new(id, label).on_click(move |event, window, cx| handler(event, window, cx))
}

/// The front toast of a closed stack in a card of its own that moves: a new one slides
/// up from below and fades in, one coming forward from behind settles in from just above
/// its place, a leaving one slides down and fades out. The card's shadow fades with it,
/// as the cube of its opacity: GPUI has no group opacity, so a half clear card would
/// show its own shadow through as a dark slab.
fn moving_card(toast: Toast, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let (leaving, arriving) = (toast.leaving, toast.arriving);
    // The motion plays once when the card comes to the front (and again as it leaves);
    // whether it arrived or came forward only picks where it starts from.
    let motion: ElementId = (toast.id.clone(), if leaving { "leave" } else { "front" }).into();
    let offset = if arriving || leaving {
        ENTER_OFFSET
    } else {
        -SHIFT_OFFSET
    };
    div()
        .relative()
        .w_full()
        // Clicks on a card stay with it, not with what lies under the stack.
        .occlude()
        .rounded(theme.radius_lg)
        .border_1()
        .border_color(theme.border)
        .bg(theme.popover)
        .child(toast.flat(true))
        .with_animation(
            motion,
            Animation::new(if leaving {
                EXIT_DURATION
            } else {
                ENTER_DURATION
            })
            .with_easing(easing()),
            move |card, delta| {
                let shown = if leaving { 1. - delta } else { delta };
                card.opacity(shown)
                    .top(px(offset * (1. - shown)))
                    .shadow(card_shadow(shown.powi(3)))
            },
        )
        .into_any_element()
}

/// Whether an open stack's row is leaving, and the id its motion goes by.
fn row_motion(toast: &Toast) -> (bool, ElementId) {
    let phase = if toast.leaving {
        "row-leave"
    } else {
        "row-enter"
    };
    (toast.leaving, (toast.id.clone(), phase).into())
}

/// `shadow_lg`, its ink scaled by `strength` (0 to 1).
fn card_shadow(strength: f32) -> Vec<BoxShadow> {
    let ink = gpui_kit::hsla(0., 0., 0., 0.1 * strength);
    vec![
        BoxShadow::new(px(0.), px(10.), ink)
            .blur_radius(px(15.))
            .spread_radius(px(-3.)),
        BoxShadow::new(px(0.), px(4.), ink)
            .blur_radius(px(6.))
            .spread_radius(px(-4.)),
    ]
}

fn closed_stack(id: ElementId, this: ToastStack, cx: &mut App) -> AnyElement {
    let theme = cx.theme();
    let count = this.toasts.len();
    let plan = layers(count);
    let mut toasts: Vec<Option<Toast>> = this.toasts.into_iter().map(Some).collect();
    let (expand_label, expand_handler) = match this.expand {
        Some((label, handler)) => (Some(label), Some(std::rc::Rc::new(handler))),
        None => (None, None),
    };
    // The bar above the deck, once there is more than one.
    let bar = (count > 1).then(|| {
        h_flex().justify_end().pb_1p5().child(
            h_flex()
                .h_6()
                .px_2p5()
                .occlude()
                .gap_2()
                .rounded_full()
                .border_1()
                .border_color(theme.border)
                .bg(theme.popover)
                .shadow_sm()
                .text_xs()
                .when_some(this.summary.clone(), |bar, summary| {
                    bar.child(div().text_color(theme.muted_foreground).child(summary))
                })
                .when_some(
                    expand_label.clone().zip(expand_handler.clone()),
                    |bar, (label, handler)| {
                        bar.child(
                            Link::new((id.clone(), "show-all"), label)
                                .on_click(move |event, window, cx| handler(event, window, cx)),
                        )
                    },
                )
                .when_some(this.clear, |bar, clear| {
                    bar.child(stack_link((id.clone(), "clear-all").into(), clear))
                }),
        )
    });
    v_flex()
        .w_full()
        .children(bar)
        .children(plan.into_iter().filter_map(|(ix, depth)| {
            let toast = toasts.get_mut(ix)?.take()?;
            Some(if depth == 0 {
                moving_card(toast.message_lines(FRONT_MESSAGE_LINES), cx)
            } else {
                let handler = expand_handler.clone();
                div()
                    .id((id.clone(), format!("peek-{ix}")))
                    .h(PEEK)
                    .mx(PEEK_INSET * depth as f32)
                    .occlude()
                    .overflow_hidden()
                    .when_some(handler, |peek, handler| {
                        peek.cursor_pointer()
                            .on_click(move |event, window, cx| handler(event, window, cx))
                    })
                    .child(toast)
                    .into_any_element()
            })
        }))
        .into_any_element()
}

fn open_stack(id: ElementId, this: ToastStack, window: &mut Window, cx: &mut App) -> AnyElement {
    let theme = cx.theme();
    let header_height = HEADER_HEIGHT.to_pixels(window.rem_size());
    // The card's two borders and the header's hairline.
    let list_max = this
        .max_height
        .map(|height| (height - header_height - gpui_kit::px(3.)).max(header_height));
    let count = this.toasts.len();
    let rows = this
        .toasts
        .into_iter()
        .rev()
        .enumerate()
        .map(|(ix, toast)| {
            let (leaving, motion) = row_motion(&toast);
            div()
                .relative()
                .when(ix > 0, |row| row.border_t_1().border_color(theme.border))
                .child(toast.flat(true))
                .with_animation(
                    motion,
                    Animation::new(if leaving {
                        EXIT_DURATION
                    } else {
                        ENTER_DURATION
                    })
                    .with_easing(easing()),
                    move |row, delta| {
                        let shown = if leaving { 1. - delta } else { delta };
                        row.opacity(shown).top(px(SHIFT_OFFSET * (1. - shown)))
                    },
                )
        });
    let header = h_flex()
        .flex_none()
        .h(HEADER_HEIGHT)
        .pl_3()
        .pr_1()
        .gap_2()
        .border_b_1()
        .border_color(theme.border)
        .text_xs()
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .font_semibold()
                .text_color(theme.muted_foreground)
                .children(
                    this.summary
                        .clone()
                        .or_else(|| Some(count.to_string().into())),
                ),
        )
        .when_some(this.clear, |header, clear| {
            header.child(stack_link((id.clone(), "clear-all").into(), clear))
        })
        .when_some(this.collapse, |header, (label, handler)| {
            header.child(
                IconButton::new((id.clone(), "collapse"), crate::icons::Ph::CaretDown, label)
                    .on_click(move |event, window, cx| handler(event, window, cx)),
            )
        });
    v_flex()
        .w_full()
        .occlude()
        .when_some(this.max_height, |card, height| card.max_h(height))
        .rounded(theme.radius_lg)
        .border_1()
        .border_color(theme.border)
        .bg(theme.popover)
        .shadow_lg()
        .overflow_hidden()
        .child(header)
        .child(
            ScrollArea::new((id.clone(), "list"))
                .fit()
                .when_some(list_max, |list, max| list.max_h(max))
                .children(rows),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closed_stack_shows_newest_and_a_few_behind() {
        assert_eq!(layers(0), vec![]);
        assert_eq!(layers(1), vec![(0, 0)]);
        assert_eq!(layers(2), vec![(0, 1), (1, 0)]);
        assert_eq!(layers(5), vec![(2, 2), (3, 1), (4, 0)]);
        assert_eq!(layers(40).len(), MAX_PEEKING + 1);
    }
}
