//! What a notification draws: one [`Toast`] card and the [`ToastStack`] that layers
//! several. The app keeps the plumbing (queue, timers, hover state); these only draw.

use gpui_kit::component::{ActiveTheme as _, Icon, StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::Refineable as _;
use gpui_kit::{
    AnyElement, App, ClickEvent, ElementId, InteractiveElement as _, IntoElement, ParentElement,
    Rems, RenderOnce, Role, SharedString, StatefulInteractiveElement as _, StyleRefinement, Styled,
    TestSupportExt as _, Window, div, prelude::FluentBuilder as _, rems,
};

use super::Kind;
use crate::controls::{IconButton, Link};
use crate::dialog::CodeBlock;
use crate::foundations::tokens::{icon, width};

// The stack's own geometry stays here: no other component peeks.
/// How much of each toast behind the newest shows above it.
const PEEK: Rems = rems(0.5);
/// How much narrower each layer behind is, on each side.
const PEEK_INSET: Rems = rems(0.5);
/// How many toasts show behind the newest while the stack is collapsed.
pub const MAX_PEEKING: usize = 2;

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
        }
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
            style: StyleRefinement::default(),
        }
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
        let color = self.kind.color(cx.theme());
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
                    .when_some(self.title, |col, title| {
                        col.child(div().font_semibold().child(title))
                    })
                    .when_some(self.message, |col, message| col.child(message))
                    .children(self.children)
                    .when(!self.actions.is_empty(), |col| {
                        col.child(h_flex().flex_wrap().gap_2().pt_1().children(self.actions))
                    }),
            )
            .children(self.overlay)
    }
}

impl RenderOnce for Toast {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let label = self.title.clone().or_else(|| self.message.clone());
        let id = self.id.clone();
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
            .rounded(theme.radius_lg)
            .border_1()
            .border_color(theme.border)
            .bg(theme.popover)
            .text_color(theme.popover_foreground)
            .shadow_lg()
            .child(
                ToastBody::new(self.kind)
                    .flex_1()
                    .min_w_0()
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

/// How the stack lays out `count` toasts: the indices that show and the depth of each
/// (0 for the newest, in front). Collapsed, only the newest and up to
/// [`MAX_PEEKING`] behind it show; expanded, every one does, all at depth 0.
pub fn layers(count: usize, expanded: bool) -> Vec<(usize, usize)> {
    if expanded {
        return (0..count).map(|ix| (ix, 0)).collect();
    }
    let first = count.saturating_sub(MAX_PEEKING + 1);
    (first..count).map(|ix| (ix, count - 1 - ix)).collect()
}

/// Notifications layered like a deck: the newest in front at the bottom with the top
/// edges of the ones before it showing above, each a little narrower. Expanded (the
/// pointer is over it), every toast shows in full with a gap.
#[derive(IntoElement)]
pub struct ToastStack {
    id: ElementId,
    toasts: Vec<Toast>,
    expanded: bool,
    on_hover: Option<HoverHandler>,
}

impl ToastStack {
    /// `toasts`, oldest first (the last one is in front).
    pub fn new(id: impl Into<ElementId>, toasts: Vec<Toast>) -> Self {
        Self {
            id: id.into(),
            toasts,
            expanded: false,
            on_hover: None,
        }
    }

    pub fn expanded(mut self, expanded: bool) -> Self {
        self.expanded = expanded;
        self
    }

    /// Called when the pointer enters or leaves, so the app can expand the stack.
    pub fn on_hover(mut self, handler: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_hover = Some(Box::new(handler));
        self
    }
}

impl RenderOnce for ToastStack {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let plan = layers(self.toasts.len(), self.expanded);
        let mut toasts: Vec<Option<Toast>> = self.toasts.into_iter().map(Some).collect();
        let expanded = self.expanded;
        v_flex()
            .id(self.id)
            .test_support()
            .role(Role::Group)
            .w(width::TOAST)
            .max_w_full()
            .when(expanded, |col| col.gap_2())
            .when_some(self.on_hover, |col, handler| {
                col.on_hover(move |hovered, window, cx| handler(hovered, window, cx))
            })
            .children(plan.into_iter().filter_map(|(ix, depth)| {
                let toast = toasts.get_mut(ix)?.take()?;
                Some(if depth == 0 {
                    toast.into_any_element()
                } else {
                    div()
                        .h(PEEK)
                        .mx(PEEK_INSET * depth as f32)
                        .overflow_hidden()
                        .child(toast)
                        .into_any_element()
                })
            }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collapsed_stack_shows_newest_and_a_few_behind() {
        assert_eq!(layers(0, false), vec![]);
        assert_eq!(layers(1, false), vec![(0, 0)]);
        assert_eq!(layers(2, false), vec![(0, 1), (1, 0)]);
        assert_eq!(layers(5, false), vec![(2, 2), (3, 1), (4, 0)]);
    }

    #[test]
    fn expanded_stack_shows_all_in_full() {
        assert_eq!(layers(3, true), vec![(0, 0), (1, 0), (2, 0)]);
    }
}
