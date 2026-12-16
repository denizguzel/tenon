//! The bottom line: where the repository lives, its state, what is running.

use std::time::Duration;

use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, h_flex};
use gpui_kit::{
    Animation, AnimationExt as _, AnyElement, App, BoxShadow, ClickEvent, ElementId,
    InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, Window, div, ease_out_quint,
    point, prelude::FluentBuilder as _, px,
};

use super::OnClick;
use super::metrics::{LIVE_DOT, LIVE_GLOW_BLUR, LIVE_GLOW_MS, LIVE_GLOW_SPREAD};
use crate::controls::IconButton;
use crate::foundations::tokens::{height, icon};
use crate::foundations::{Tint, Tone};
use crate::icons::Ph;

/// The status bar: small muted text, items at the start and at the end.
#[derive(IntoElement)]
pub struct StatusBar {
    id: ElementId,
    start: Vec<AnyElement>,
    end: Vec<AnyElement>,
}

impl StatusBar {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            start: Vec::new(),
            end: Vec::new(),
        }
    }

    /// An item at the start.
    pub fn start(mut self, item: impl IntoElement) -> Self {
        self.start.push(item.into_any_element());
        self
    }

    /// An item at the end ("Last fetch: 3 minutes ago").
    pub fn end(mut self, item: impl IntoElement) -> Self {
        self.end.push(item.into_any_element());
        self
    }
}

impl RenderOnce for StatusBar {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        h_flex()
            .id(self.id)
            .test_support()
            .role(Role::Group)
            .flex_none()
            .w_full()
            .h(height::STATUS_BAR)
            .px_2()
            .gap_3()
            .text_xs()
            .text_color(theme.muted_foreground)
            .bg(theme.status_bar)
            .border_t_1()
            .border_color(theme.border)
            .children(self.start)
            .child(div().flex_1())
            .children(self.end)
    }
}

enum Lead {
    None,
    Icon(Ph),
    Spinner,
    /// A dot that glows once for every `pulse` count.
    Live(u64),
}

/// One thing in the status bar: an optional icon (or spinner, or live dot) and a text, in a
/// tone. Warning and danger items are how a degraded state shows (a repository that cannot
/// be watched); [`StatusItem::retry`] adds a button that tries again. Clickable items need
/// [`StatusItem::on_click`] and a tooltip saying what happens.
#[derive(IntoElement)]
pub struct StatusItem {
    id: ElementId,
    label: SharedString,
    lead: Lead,
    tone: Tone,
    tooltip: Option<SharedString>,
    on_click: Option<OnClick>,
    retry: Option<(SharedString, OnClick)>,
}

impl StatusItem {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            lead: Lead::None,
            tone: Tone::Muted,
            tooltip: None,
            on_click: None,
            retry: None,
        }
    }

    /// "Live": a dot that lights up and glows for 0.7 s whenever `pulse` changes (the
    /// number of changes seen so far).
    pub fn live(id: impl Into<ElementId>, label: impl Into<SharedString>, pulse: u64) -> Self {
        let mut item = Self::new(id, label).tone(Tone::Success);
        item.lead = Lead::Live(pulse);
        item
    }

    pub fn icon(mut self, icon: Ph) -> Self {
        self.lead = Lead::Icon(icon);
        self
    }

    /// A spinner before the text: an operation is running.
    pub fn busy(mut self) -> Self {
        self.lead = Lead::Spinner;
        self
    }

    /// The text's color: [`Tone::Muted`] by default, [`Tone::Neutral`] for the branch,
    /// [`Tone::Success`] ahead, [`Tone::Warning`] behind or degraded.
    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }

    pub fn tooltip(mut self, tooltip: impl Into<SharedString>) -> Self {
        self.tooltip = Some(tooltip.into());
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(std::rc::Rc::new(handler));
        self
    }

    /// A small button after the text that tries again; `label` is its tooltip and name.
    pub fn retry(
        mut self,
        label: impl Into<SharedString>,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.retry = Some((label.into(), std::rc::Rc::new(handler)));
        self
    }
}

/// The live dot: bright and large when a change arrives, settling back to a quiet dot.
fn live_dot(pulse: u64, color: gpui_kit::Hsla) -> impl IntoElement {
    div()
        .flex_none()
        .size(LIVE_DOT)
        .rounded_full()
        .bg(color)
        .with_animation(
            ElementId::NamedInteger("live-dot".into(), pulse),
            Animation::new(Duration::from_millis(LIVE_GLOW_MS)).with_easing(ease_out_quint()),
            move |dot, delta| {
                let grow = 1. - delta;
                dot.opacity(Tint::Faded.alpha() + (1. - Tint::Faded.alpha()) * grow)
                    .shadow(vec![BoxShadow {
                        color: Tint::Faded.of(color).opacity(grow),
                        offset: point(px(0.), px(0.)),
                        blur_radius: LIVE_GLOW_BLUR * grow,
                        spread_radius: LIVE_GLOW_SPREAD * grow,
                        inset: false,
                    }])
            },
        )
}

impl RenderOnce for StatusItem {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let color = self.tone.color(theme);
        let retry = self.retry.map(|(label, handler)| {
            IconButton::new(
                (self.id.clone(), "retry".to_string()),
                Ph::ArrowsClockwise,
                label,
            )
            .on_click(move |event, window, cx| handler(event, window, cx))
        });
        let mut body = h_flex()
            .id(self.id)
            .test_support()
            .min_w_0()
            .gap_1()
            .when(self.tone != Tone::Muted, |this| this.text_color(color))
            .aria_label(self.label.clone());
        body = match self.lead {
            Lead::None => body,
            Lead::Icon(glyph) => body.child(Icon::new(glyph).size(icon::BADGE).flex_none()),
            Lead::Spinner => body.child(Spinner::new().xsmall()),
            Lead::Live(pulse) => body.child(live_dot(pulse, color)).gap_1p5(),
        };
        let mut body = body.child(div().min_w_0().truncate().child(self.label));
        if let Some(handler) = self.on_click {
            body = body
                .role(Role::Button)
                .cursor_pointer()
                .hover(|this| this.underline())
                .on_click(move |event, window, cx| handler(event, window, cx));
        }
        if let Some(tooltip) = self.tooltip {
            body = body.tooltip(move |window, cx| Tooltip::new(tooltip.clone()).build(window, cx));
        }
        h_flex().min_w_0().gap_1().child(body).children(retry)
    }
}
