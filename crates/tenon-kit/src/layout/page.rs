//! `Page`, `Section` and `SectionHeader`.

use gpui_kit::component::{ActiveTheme as _, Icon, StyledExt as _, h_flex, v_flex};
use gpui_kit::{
    AnyElement, App, ElementId, InteractiveElement as _, IntoElement, ParentElement, Rems,
    RenderOnce, SharedString, Styled as _, Window, div, prelude::FluentBuilder as _,
};

use super::ScrollArea;
use crate::foundations::tokens::{icon, space, width};
use crate::foundations::{CountKind, CountPill};
use crate::icons::Ph;

/// A page: a column centered in the width it has, at most [`width::PAGE`] wide, padded and
/// with a gap between its children (sections, a [`super::Hero`], a [`super::TileStrip`]).
/// It scrolls with the scrollbar unless [`Page::scroll`] is off.
#[derive(IntoElement)]
pub struct Page {
    id: ElementId,
    max_width: Rems,
    scroll: bool,
    children: Vec<AnyElement>,
}

impl Page {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            max_width: width::PAGE,
            scroll: true,
            children: Vec::new(),
        }
    }

    /// The widest the column grows.
    pub fn max_width(mut self, width: Rems) -> Self {
        self.max_width = width;
        self
    }

    /// Whether the page scrolls (on by default); off when the parent scrolls it.
    pub fn scroll(mut self, scroll: bool) -> Self {
        self.scroll = scroll;
        self
    }
}

impl ParentElement for Page {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for Page {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let column = v_flex()
            .w_full()
            .max_w(self.max_width)
            .mx_auto()
            .p_6()
            .gap_4()
            .children(self.children);
        if self.scroll {
            ScrollArea::new(self.id).child(column).into_any_element()
        } else {
            div().id(self.id).w_full().child(column).into_any_element()
        }
    }
}

/// The line above a section: an optional icon, the title, a count, a description under it
/// and trailing content (buttons, a [`crate::controls::Link`]) at the end.
#[derive(IntoElement)]
pub struct SectionHeader {
    title: SharedString,
    description: Option<SharedString>,
    icon: Option<Ph>,
    count: Option<usize>,
    children: Vec<AnyElement>,
}

impl SectionHeader {
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            description: None,
            icon: None,
            count: None,
            children: Vec::new(),
        }
    }

    /// A muted line under the title.
    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
        self
    }

    pub fn icon(mut self, icon: Ph) -> Self {
        self.icon = Some(icon);
        self
    }

    /// A [`CountPill`] after the title (shown when above 0).
    pub fn count(mut self, count: usize) -> Self {
        self.count = Some(count);
        self
    }
}

impl ParentElement for SectionHeader {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for SectionHeader {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        h_flex()
            .w_full()
            .min_w_0()
            .gap_2()
            .items_center()
            .justify_between()
            .child(
                v_flex()
                    .min_w_0()
                    .gap_0p5()
                    .child(
                        h_flex()
                            .gap_1p5()
                            .min_w_0()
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
                                    .child(self.title),
                            )
                            .when_some(self.count, |this, count| {
                                this.child(CountPill::new(count).kind(CountKind::Tab))
                            }),
                    )
                    .when_some(self.description, |this, description| {
                        this.child(div().text_xs().text_color(muted).child(description))
                    }),
            )
            .when(!self.children.is_empty(), |this| {
                this.child(
                    h_flex()
                        .flex_none()
                        .items_center()
                        .text_sm()
                        .gap(rems_of(space::S))
                        .children(self.children),
                )
            })
    }
}

fn rems_of(value: f32) -> Rems {
    gpui_kit::rems(value)
}

/// A header over content: the unit a [`Page`] is made of. `child`ren are the content, in a
/// column with a small gap.
#[derive(IntoElement)]
pub struct Section {
    header: Option<AnyElement>,
    children: Vec<AnyElement>,
}

impl Section {
    pub fn new() -> Self {
        Self {
            header: None,
            children: Vec::new(),
        }
    }

    /// A [`SectionHeader`] (or any element) above the content.
    pub fn header(mut self, header: impl IntoElement) -> Self {
        self.header = Some(header.into_any_element());
        self
    }
}

impl Default for Section {
    fn default() -> Self {
        Self::new()
    }
}

impl ParentElement for Section {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for Section {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        v_flex()
            .w_full()
            .min_w_0()
            .gap_3()
            .when_some(self.header, |this, header| this.child(header))
            .children(self.children)
    }
}
