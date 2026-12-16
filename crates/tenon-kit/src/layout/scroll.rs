//! `ScrollArea` and `with_scrollbar`: the app's scrollbar on a container or a list.

use gpui_kit::component::scroll::{ScrollableElement as _, Scrollbar};
use gpui_kit::prelude::Refineable as _;
use gpui_kit::{
    AnyElement, ElementId, IntoElement, ParentElement, Rems, RenderOnce, ScrollHandle,
    StatefulInteractiveElement as _, StyleRefinement, Styled, UniformListScrollHandle, Window, div,
    prelude::FluentBuilder as _,
};
use gpui_kit::{App, InteractiveElement as _};

/// Which way a [`ScrollArea`] scrolls.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ScrollAxis {
    #[default]
    Vertical,
    Horizontal,
    Both,
}

/// A container that scrolls its content and shows the theme's scrollbar (always on, see
/// `theme.rs`). By default it takes the room its flex parent leaves (`flex_1`, shrinkable);
/// [`ScrollArea::full`] makes it fill a parent that is not a flex container.
///
/// For a list inside a dialog or a form, which has no height of its own to share: give it
/// [`ScrollArea::fit`] (the content's height) and a `max_h`; the area is [`Styled`], so a
/// width, padding and the like go on it directly, and [`ScrollArea::gap`] stacks the
/// children in a column with a gap.
#[derive(IntoElement)]
pub struct ScrollArea {
    id: ElementId,
    axis: ScrollAxis,
    full: bool,
    fit: bool,
    gap: Option<Rems>,
    track: Option<ScrollHandle>,
    style: StyleRefinement,
    children: Vec<AnyElement>,
}

impl ScrollArea {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            axis: ScrollAxis::default(),
            full: false,
            fit: false,
            gap: None,
            track: None,
            style: StyleRefinement::default(),
            children: Vec::new(),
        }
    }

    pub fn axis(mut self, axis: ScrollAxis) -> Self {
        self.axis = axis;
        self
    }

    /// Fills the parent instead of sharing a flex parent's room.
    pub fn full(mut self) -> Self {
        self.full = true;
        self
    }

    /// Takes its content's height (up to a `max_h`) instead of a flex parent's room.
    pub fn fit(mut self) -> Self {
        self.fit = true;
        self
    }

    /// Tracks the scrolling in `handle`, which the caller keeps (in its state) to scroll a
    /// child into view: `handle.scroll_to_item(ix)` addresses the area's direct children.
    /// Draws the same scrollbar, over the right edge of a box around the area; the area's
    /// own styles (`max_h`, padding) stay on the area inside it.
    pub fn track(mut self, handle: &ScrollHandle) -> Self {
        self.track = Some(handle.clone());
        self
    }

    /// Lays the children out in a column with `gap` between them.
    pub fn gap(mut self, gap: Rems) -> Self {
        self.gap = Some(gap);
        self
    }
}

impl Styled for ScrollArea {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl ParentElement for ScrollArea {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for ScrollArea {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let mut base = div()
            .min_w_0()
            .min_h_0()
            .map(|this| {
                if self.full {
                    this.size_full()
                } else if self.fit {
                    this
                } else {
                    this.flex_1()
                }
            })
            .when_some(self.gap, |this, gap| this.flex().flex_col().gap(gap));
        base.style().refine(&self.style);
        if let Some(handle) = self.track {
            // The caller's handle follows the area, so the children are its direct children
            // and the scrollbar is bound to it instead of an own handle.
            let area = base
                .id(self.id.clone())
                .children(self.children)
                .overflow_y_scroll()
                .track_scroll(&handle)
                .when(self.full, |this| this.size_full())
                .when(!self.full && !self.fit, |this| this.h_full());
            return div()
                .relative()
                .min_w_0()
                .min_h_0()
                .map(|this| {
                    if self.full {
                        this.size_full()
                    } else if self.fit {
                        this
                    } else {
                        this.flex_1()
                    }
                })
                .child(area)
                .vertical_scrollbar(&handle)
                .into_any_element();
        }
        let area = base.id(self.id.clone()).children(self.children);
        match self.axis {
            ScrollAxis::Vertical => area.overflow_y_scrollbar().id(self.id).into_any_element(),
            ScrollAxis::Horizontal => area.overflow_x_scrollbar().id(self.id).into_any_element(),
            ScrollAxis::Both => area.overflow_scrollbar().id(self.id).into_any_element(),
        }
    }
}

/// `list`, a `uniform_list` tracking `handle`, with a vertical scrollbar over its right
/// edge. `id` tells the scrollbar from others drawn by the same call site.
pub fn with_scrollbar(
    id: impl Into<ElementId>,
    list: impl IntoElement,
    handle: &UniformListScrollHandle,
) -> AnyElement {
    div()
        .relative()
        .size_full()
        .child(list)
        .child(Scrollbar::vertical(handle).id(id))
        .into_any_element()
}
