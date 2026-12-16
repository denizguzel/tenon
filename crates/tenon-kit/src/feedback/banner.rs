use gpui_kit::component::{ActiveTheme as _, Icon, h_flex};
use gpui_kit::{
    AnyElement, App, ClickEvent, ElementId, InteractiveElement as _, IntoElement, ParentElement,
    RenderOnce, Role, SharedString, StatefulInteractiveElement as _, Styled as _,
    TestSupportExt as _, Window, div, prelude::FluentBuilder as _,
};

use super::{Kind, Spinner};
use crate::controls::IconButton;
use crate::foundations::tokens::icon;
use crate::icons::Ph;

/// Where a banner sits, which decides its hairline.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BannerPlacement {
    /// Inside a pane, above its content: hairline below.
    #[default]
    Pane,
    /// The bottom strip of a dialog ([`crate::dialog::ModalShell::strip`]): hairline
    /// above, more room at the sides.
    DialogBottom,
}

type Close = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// A full-width strip with an icon, a message, optional actions on the right (small
/// [`crate::controls::ActionButton`]s) and an optional close button.
#[derive(IntoElement)]
pub struct Banner {
    id: ElementId,
    kind: Kind,
    placement: BannerPlacement,
    icon: Option<Ph>,
    message: AnyElement,
    actions: Vec<AnyElement>,
    close: Option<(SharedString, Close)>,
    busy: bool,
}

impl Banner {
    /// `message` may be a string or any rich element; it wraps over several lines.
    pub fn new(id: impl Into<ElementId>, kind: Kind, message: impl IntoElement) -> Self {
        Self {
            id: id.into(),
            kind,
            placement: BannerPlacement::default(),
            icon: None,
            message: message.into_any_element(),
            actions: Vec::new(),
            close: None,
            busy: false,
        }
    }

    pub fn placement(mut self, placement: BannerPlacement) -> Self {
        self.placement = placement;
        self
    }

    /// Replaces the kind's default icon.
    pub fn icon(mut self, icon: Ph) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Adds an action on the right, usually a small [`crate::controls::ActionButton`].
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.actions.push(action.into_any_element());
        self
    }

    /// Adds several actions on the right at once.
    pub fn actions<E: IntoElement>(mut self, actions: impl IntoIterator<Item = E>) -> Self {
        self.actions
            .extend(actions.into_iter().map(IntoElement::into_any_element));
        self
    }

    /// Shows a spinner in place of the icon: the banner's work is running (a bisect step,
    /// a history walk).
    pub fn busy(mut self, busy: bool) -> Self {
        self.busy = busy;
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

impl RenderOnce for Banner {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let color = self.kind.color(theme);
        let has_actions = !self.actions.is_empty();
        let row = h_flex()
            .id(self.id.clone())
            .test_support()
            .role(Role::Group)
            .w_full()
            .flex_none()
            .items_center()
            .gap_2()
            .py_2()
            .text_sm()
            .bg(self.kind.tint(theme))
            .border_color(theme.border)
            .map(|this| match self.placement {
                BannerPlacement::Pane => this.px_3().border_b_1(),
                BannerPlacement::DialogBottom => this.px_4().border_t_1(),
            })
            .child(if self.busy {
                div()
                    .flex_none()
                    .child(Spinner::new().small().tone(self.kind.tone()))
                    .into_any_element()
            } else {
                Icon::new(self.icon.unwrap_or_else(|| self.kind.icon()))
                    .size(icon::DEFAULT)
                    .flex_none()
                    .text_color(color)
                    .into_any_element()
            })
            .child(div().flex_1().min_w_0().child(self.message))
            .when(has_actions, |this| {
                this.child(h_flex().flex_none().gap_1p5().children(self.actions))
            });
        match self.close {
            Some((label, handler)) => row.child(
                IconButton::new((self.id, "close"), Ph::X, label)
                    .on_click(move |event, window, cx| handler(event, window, cx)),
            ),
            None => row,
        }
    }
}
