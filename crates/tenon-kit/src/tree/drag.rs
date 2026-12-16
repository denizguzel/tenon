//! How a drag looks, for any payload: the ghost under the pointer, the tint of a drop target
//! and the bar showing where a dragged item lands. The payload types stay the app's own.

use gpui_kit::component::{ActiveTheme as _, Icon, StyledExt as _, h_flex};
use gpui_kit::{
    App, Context, InteractiveElement, IntoElement, ParentElement as _, Pixels, Render,
    SharedString, StyleRefinement, Styled as _, Window, div, prelude::FluentBuilder as _, rems,
};

use crate::foundations::Tint;
use crate::foundations::tokens::{height, icon, space};
use crate::icons::Ph;

/// The ghost's shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GhostShape {
    /// A small pill around the name (a repository dragged onto a group).
    #[default]
    Pill,
    /// A row's shape: icon and name on an accent bar as wide as the row (a branch).
    Row,
    /// A raised chip with a border and a shadow (a tab or a tab group).
    Raised,
}

/// What follows the pointer while something is dragged: an optional icon and a label on a
/// translucent accent fill. Use it as the view of `on_drag`:
/// `cx.new(|_| DragGhost::new(name).icon(Ph::GitBranch))`.
pub struct DragGhost {
    label: SharedString,
    icon: Option<Ph>,
    shape: GhostShape,
    width: Option<Pixels>,
}

impl DragGhost {
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            icon: None,
            shape: GhostShape::default(),
            width: None,
        }
    }

    pub fn icon(mut self, icon: Ph) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn shape(mut self, shape: GhostShape) -> Self {
        self.shape = shape;
        self
    }

    /// A fixed width, so the ghost has the row's shape.
    pub fn width(mut self, width: Pixels) -> Self {
        self.width = Some(width);
        self
    }
}

impl Render for DragGhost {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (fill, text) = (theme.primary, theme.primary_foreground);
        let content = h_flex()
            .when_some(self.width, |this, width| this.w(width))
            .gap_1p5()
            .rounded(theme.radius)
            .text_sm()
            .map_shape(self.shape, fill, text, theme.primary)
            .when_some(self.icon, |this, glyph| {
                this.child(Icon::new(glyph).size(icon::SMALL).flex_none())
            })
            .child(div().min_w_0().truncate().child(self.label.clone()));
        // Offset so the pointer does not cover the ghost's start.
        div().pl(rems(space::S)).pt(rems(space::XS)).child(content)
    }
}

trait ShapeStyle: Sized {
    fn map_shape(
        self,
        shape: GhostShape,
        fill: gpui_kit::Hsla,
        text: gpui_kit::Hsla,
        border: gpui_kit::Hsla,
    ) -> Self;
}

impl ShapeStyle for gpui_kit::Div {
    fn map_shape(
        self,
        shape: GhostShape,
        fill: gpui_kit::Hsla,
        text: gpui_kit::Hsla,
        border: gpui_kit::Hsla,
    ) -> Self {
        match shape {
            GhostShape::Pill => self.px_3().py_1().bg(Tint::Faded.of(fill)).text_color(text),
            GhostShape::Row => self
                .h(height::ROW)
                .px_2()
                .items_center()
                .font_medium()
                .bg(Tint::Faded.of(fill))
                .text_color(text),
            GhostShape::Raised => self
                .h(height::CONTROL)
                .px_4()
                .items_center()
                .max_w(rems(15.))
                .bg(Tint::Faded.of(fill))
                .border_1()
                .border_color(border)
                .shadow_md()
                .text_color(text),
        }
    }
}

/// Style of an element a draggable item is over: the theme's drop-target fill.
pub fn drop_tint(style: StyleRefinement, cx: &App) -> StyleRefinement {
    use gpui_kit::Styled as _;
    style.bg(cx.theme().drop_target)
}

/// Which side of an element an item lands on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edge {
    /// Before the element: its start edge (left in a row of chips, top in a column).
    Before,
    /// After it.
    After,
}

/// Style of an element a draggable item is over when it would land beside it: a 2-px bar in
/// the accent color on the `edge`. `horizontal` is true for a row of chips (tabs), false for
/// a column of rows.
pub fn insertion_edge(
    style: StyleRefinement,
    edge: Edge,
    horizontal: bool,
    cx: &App,
) -> StyleRefinement {
    use gpui_kit::Styled as _;
    let bar = cx.theme().primary;
    let style = match (horizontal, edge) {
        (true, Edge::Before) => style.border_l_2(),
        (true, Edge::After) => style.border_r_2(),
        (false, Edge::Before) => style.border_t_2(),
        (false, Edge::After) => style.border_b_2(),
    };
    style.border_color(bar)
}

/// Drag-over styling on any interactive element, for any payload type.
pub trait DropStyleExt: InteractiveElement + Sized {
    /// Tints the element while a `T` is dragged over it.
    fn drop_tint<T: 'static>(self) -> Self {
        self.drag_over::<T>(|style, _, _, cx| drop_tint(style, cx))
    }

    /// Shows the insertion bar while a `T` is dragged over the element; `edge` can depend on
    /// the payload (an item coming from above lands after).
    fn insertion_edge<T: 'static>(
        self,
        horizontal: bool,
        edge: impl Fn(&T) -> Edge + 'static,
    ) -> Self {
        self.drag_over::<T>(move |style, dragged, _, cx| {
            insertion_edge(style, edge(dragged), horizontal, cx)
        })
    }
}

impl<E: InteractiveElement + Sized> DropStyleExt for E {}
