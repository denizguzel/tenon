//! `StageGroup`: the named stage and discard buttons above a file's diff.

use std::rc::Rc;

use gpui_kit::component::{ActiveTheme as _, ElementExt as _, h_flex};
use gpui_kit::{
    Action, App, ClickEvent, ElementId, IntoElement, ParentElement as _, RenderOnce, SharedString,
    Styled as _, Window, prelude::FluentBuilder as _,
};

use crate::controls::{ActionButton, ButtonKind, IconButton};
use crate::foundations::{CountKind, CountPill, Tint};
use crate::icons::Ph;

type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

struct Tooltip {
    text: SharedString,
    action: Box<dyn Action>,
    context: Option<&'static str>,
}

/// The buttons that stage (or unstage) what the diff has selected and discard it, named for
/// what they act on: the caller words them "Stage file" with no lines selected and "Stage 3
/// lines" with some. With lines selected the group is framed in the accent, so it reads as
/// belonging to the selection. [`StageGroup::compact`] keeps only the icons (the labels stay
/// as tooltips and accessible names) with a count badge for the selection.
///
/// Pressing a button leaves the diff's text selection alone, so the click still finds it.
#[derive(IntoElement)]
pub struct StageGroup {
    id: ElementId,
    label: SharedString,
    icon: Ph,
    tooltip: Option<Tooltip>,
    on_stage: Option<ClickHandler>,
    discard: Option<(SharedString, Option<Tooltip>, Option<ClickHandler>)>,
    selection: Option<usize>,
    compact: bool,
}

impl StageGroup {
    /// `label` names the main button ("Stage file", "Unstage 3 lines").
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            icon: Ph::Plus,
            tooltip: None,
            on_stage: None,
            discard: None,
            selection: None,
            compact: false,
        }
    }

    /// The main button's icon: a plus (the default) for staging, a minus for unstaging.
    pub fn icon(mut self, icon: Ph) -> Self {
        self.icon = icon;
        self
    }

    /// A tooltip for the main button that also shows the key binding of `action`.
    pub fn tooltip_action(
        mut self,
        text: impl Into<SharedString>,
        action: &dyn Action,
        context: Option<&'static str>,
    ) -> Self {
        self.tooltip = Some(Tooltip {
            text: text.into(),
            action: action.boxed_clone(),
            context,
        });
        self
    }

    pub fn on_stage(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_stage = Some(Rc::new(handler));
        self
    }

    /// A Discard button after the main one (for changes that are not staged yet).
    pub fn discard(
        mut self,
        label: impl Into<SharedString>,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.discard = Some((label.into(), None, Some(Rc::new(handler))));
        self
    }

    /// A tooltip for the Discard button with its key binding; call after [`Self::discard`].
    pub fn discard_tooltip(
        mut self,
        text: impl Into<SharedString>,
        action: &dyn Action,
        context: Option<&'static str>,
    ) -> Self {
        if let Some((_, tooltip, _)) = &mut self.discard {
            *tooltip = Some(Tooltip {
                text: text.into(),
                action: action.boxed_clone(),
                context,
            });
        }
        self
    }

    /// How many lines are selected: the group is framed, and a compact one shows the count.
    pub fn selection(mut self, lines: impl Into<Option<usize>>) -> Self {
        self.selection = lines.into().filter(|lines| *lines > 0);
        self
    }

    /// Icons only, for a narrow pane.
    pub fn compact(mut self, compact: bool) -> Self {
        self.compact = compact;
        self
    }
}

impl RenderOnce for StageGroup {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let (primary, ring, radius) = (theme.primary, theme.ring, theme.radius);
        let selected = self.selection;
        let compact = self.compact;
        let stage: gpui_kit::AnyElement = if compact {
            let mut button = IconButton::new((self.id.clone(), "stage"), self.icon, self.label)
                .small()
                .icon_color(ring)
                .kind(ButtonKind::Ghost);
            if let Some(tip) = self.tooltip {
                button = button.tooltip_action(tip.text, tip.action.as_ref(), tip.context);
            }
            if let Some(handler) = self.on_stage {
                button = button.on_click(move |event, window, cx| handler(event, window, cx));
            }
            button.into_any_element()
        } else {
            let mut button = ActionButton::ghost((self.id.clone(), "stage"), self.label)
                .small()
                .icon_color(ring)
                .icon(self.icon);
            if let Some(tip) = self.tooltip {
                button = button.tooltip_action(tip.text, tip.action.as_ref(), tip.context);
            }
            if let Some(handler) = self.on_stage {
                button = button.on_click(move |event, window, cx| handler(event, window, cx));
            }
            button.into_any_element()
        };
        let discard = self.discard.map(|(label, tooltip, handler)| {
            let id = (self.id.clone(), "discard");
            let element: gpui_kit::AnyElement = if compact {
                let mut button = IconButton::new(id, Ph::ArrowCounterClockwise, label)
                    .small()
                    .icon_color(ring);
                if let Some(tip) = tooltip {
                    button = button.tooltip_action(tip.text, tip.action.as_ref(), tip.context);
                }
                if let Some(handler) = handler {
                    button = button.on_click(move |event, window, cx| handler(event, window, cx));
                }
                button.into_any_element()
            } else {
                let mut button = ActionButton::ghost(id, label)
                    .small()
                    .icon_color(ring)
                    .icon(Ph::ArrowCounterClockwise);
                if let Some(tip) = tooltip {
                    button = button.tooltip_action(tip.text, tip.action.as_ref(), tip.context);
                }
                if let Some(handler) = handler {
                    button = button.on_click(move |event, window, cx| handler(event, window, cx));
                }
                button.into_any_element()
            };
            element
        });
        h_flex()
            .flex_none()
            .items_center()
            .gap_0p5()
            .p_px()
            .rounded(radius)
            .border_1()
            .border_color(gpui_kit::transparent_black())
            .when(selected.is_some(), |this| {
                this.border_color(Tint::Border.of(primary))
                    .bg(Tint::Subtle.of(primary))
            })
            .child(stage)
            .when_some(selected.filter(|_| compact), |this, lines| {
                this.child(CountPill::new(lines).kind(CountKind::Toolbar))
            })
            .children(discard)
            // Pressing a button must not clear the line selection it acts on.
            .keep_text_selection((self.id, "keep-selection"))
    }
}
