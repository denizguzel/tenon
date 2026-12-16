//! `Welcome` and `WelcomeStep`.

use gpui_kit::component::{ActiveTheme as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::{
    AnyElement, App, IntoElement, ParentElement, RenderOnce, SharedString, Styled as _, Window,
    div, prelude::FluentBuilder as _,
};

use crate::foundations::tokens::width;

/// The first start's screen: the step on the left half, centered, and an illustration on
/// the right half over the sidebar color.
#[derive(IntoElement)]
pub struct Welcome {
    step: AnyElement,
    art: AnyElement,
}

impl Welcome {
    pub fn new(step: impl IntoElement, art: impl IntoElement) -> Self {
        Self {
            step: step.into_any_element(),
            art: art.into_any_element(),
        }
    }
}

impl RenderOnce for Welcome {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let half = || {
            v_flex()
                .flex_1()
                .h_full()
                .items_center()
                .justify_center()
                .p_8()
        };
        h_flex().size_full().child(half().child(self.step)).child(
            half()
                .border_l_1()
                .border_color(theme.border)
                .bg(theme.sidebar)
                .overflow_hidden()
                .child(self.art),
        )
    }
}

/// One step's column ([`width::WELCOME_COLUMN`] wide): a mark (the app icon), a large title
/// and a lead, then the `child`ren (choices or fields), then a footer (Skip, Back and
/// Continue).
#[derive(IntoElement)]
pub struct WelcomeStep {
    mark: Option<AnyElement>,
    title: SharedString,
    lead: Option<SharedString>,
    footer: Option<AnyElement>,
    children: Vec<AnyElement>,
}

impl WelcomeStep {
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            mark: None,
            title: title.into(),
            lead: None,
            footer: None,
            children: Vec::new(),
        }
    }

    /// An element above the title (the app icon).
    pub fn mark(mut self, mark: impl IntoElement) -> Self {
        self.mark = Some(mark.into_any_element());
        self
    }

    pub fn lead(mut self, lead: impl Into<SharedString>) -> Self {
        self.lead = Some(lead.into());
        self
    }

    pub fn footer(mut self, footer: impl IntoElement) -> Self {
        self.footer = Some(footer.into_any_element());
        self
    }
}

impl ParentElement for WelcomeStep {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for WelcomeStep {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        v_flex()
            .w(width::WELCOME_COLUMN)
            .gap_8()
            .child(
                v_flex()
                    .gap_3()
                    .children(self.mark)
                    .child(div().text_3xl().font_semibold().child(self.title))
                    .when_some(self.lead, |this, lead| {
                        this.child(div().text_color(muted).child(lead))
                    }),
            )
            .when(!self.children.is_empty(), |this| {
                this.child(v_flex().gap_2().children(self.children))
            })
            .children(self.footer)
    }
}
