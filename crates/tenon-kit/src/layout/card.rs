//! `Card` and `ActionCard`.

use std::rc::Rc;

use gpui_kit::component::{ActiveTheme as _, Icon, StyledExt as _, h_flex, v_flex};
use gpui_kit::{
    AnyElement, App, ClickEvent, ElementId, InteractiveElement as _, IntoElement, ParentElement,
    RenderOnce, Role, SharedString, StatefulInteractiveElement as _, Styled as _,
    TestSupportExt as _, Window, div, prelude::FluentBuilder as _,
};

use crate::foundations::tokens::{Tint, height, icon};
use crate::foundations::{IconTile, Tone};
use crate::icons::Ph;

type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// A bordered box (`radius_lg`, a hairline) with an optional header: a title, a muted
/// count and trailing content under a hairline. `child`ren are the body. By default it is
/// as wide as its parent; [`Card::grow`] lets cards share a row.
#[derive(IntoElement)]
pub struct Card {
    title: Option<SharedString>,
    icon: Option<Ph>,
    count: Option<usize>,
    trailing: Option<AnyElement>,
    grow: bool,
    children: Vec<AnyElement>,
}

impl Card {
    pub fn new() -> Self {
        Self {
            title: None,
            icon: None,
            count: None,
            trailing: None,
            grow: false,
            children: Vec::new(),
        }
    }

    /// The header's title; without one there is no header.
    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = Some(title.into());
        self
    }

    pub fn icon(mut self, icon: Ph) -> Self {
        self.icon = Some(icon);
        self
    }

    /// The muted total at the header's end.
    pub fn count(mut self, count: usize) -> Self {
        self.count = Some(count);
        self
    }

    /// Content at the header's end, before the count.
    pub fn trailing(mut self, trailing: impl IntoElement) -> Self {
        self.trailing = Some(trailing.into_any_element());
        self
    }

    /// Takes an equal share of a row of cards.
    pub fn grow(mut self) -> Self {
        self.grow = true;
        self
    }
}

impl Default for Card {
    fn default() -> Self {
        Self::new()
    }
}

impl ParentElement for Card {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for Card {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let (border, muted) = (theme.border, theme.muted_foreground);
        v_flex()
            .min_w_0()
            .map(|this| {
                if self.grow {
                    this.flex_1()
                } else {
                    this.w_full()
                }
            })
            .rounded(theme.radius_lg)
            .border_1()
            .border_color(border)
            .when_some(self.title, |this, title| {
                this.child(
                    h_flex()
                        .flex_none()
                        .px_3()
                        .h(height::CARD_HEADER)
                        .gap_2()
                        .justify_between()
                        .border_b_1()
                        .border_color(border)
                        .child(
                            h_flex()
                                .min_w_0()
                                .gap_1p5()
                                .when_some(self.icon, |this, glyph| {
                                    this.child(
                                        Icon::new(glyph)
                                            .size(icon::SMALL)
                                            .flex_none()
                                            .text_color(muted),
                                    )
                                })
                                .child(
                                    div()
                                        .min_w_0()
                                        .truncate()
                                        .text_sm()
                                        .font_semibold()
                                        .child(title),
                                ),
                        )
                        .child(
                            h_flex()
                                .flex_none()
                                .gap_2()
                                .children(self.trailing)
                                .when_some(self.count, |this, count| {
                                    this.child(
                                        div().text_xs().text_color(muted).child(count.to_string()),
                                    )
                                }),
                        ),
                )
            })
            .children(self.children)
    }
}

/// A card that is a button: an icon tile, a title with a hint under it and a chevron; the
/// border and fill take the accent on hover. The first start's choices (Open, Clone, WSL).
#[derive(IntoElement)]
pub struct ActionCard {
    id: ElementId,
    icon: Ph,
    title: SharedString,
    hint: Option<SharedString>,
    disabled: bool,
    on_click: Option<ClickHandler>,
}

impl ActionCard {
    pub fn new(id: impl Into<ElementId>, icon: Ph, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            icon,
            title: title.into(),
            hint: None,
            disabled: false,
            on_click: None,
        }
    }

    /// The muted line under the title.
    pub fn hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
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

impl RenderOnce for ActionCard {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let (border, primary, muted) = (theme.border, theme.primary, theme.muted_foreground);
        let active = !self.disabled;
        h_flex()
            .id(self.id)
            .test_support()
            .role(Role::Button)
            .aria_label(self.title.clone())
            .w_full()
            .min_w_0()
            .gap_3()
            .p_3()
            .rounded(theme.radius_lg)
            .border_1()
            .border_color(border)
            .when(active, |this| {
                this.cursor_pointer()
                    .hover(move |this| this.border_color(primary).bg(Tint::Hover.of(primary)))
            })
            .when(!active, |this| this.opacity(Tint::Disabled.alpha()))
            .child(IconTile::new(self.icon).large().tone(Tone::Accent))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(div().font_medium().child(self.title))
                    .when_some(self.hint, |this, hint| {
                        this.child(div().text_sm().text_color(muted).child(hint))
                    }),
            )
            .child(
                Icon::new(Ph::CaretRight)
                    .size(icon::SMALL)
                    .flex_none()
                    .text_color(muted),
            )
            .when_some(self.on_click.filter(|_| active), |this, handler| {
                this.on_click(move |event, window, cx| handler(event, window, cx))
            })
    }
}
