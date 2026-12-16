//! A row of an orderable list.

use std::rc::Rc;

use gpui_kit::TestSupportExt as _;
use gpui_kit::component::{ActiveTheme as _, Icon, h_flex};
use gpui_kit::{
    AnyElement, App, AppContext as _, ElementId, InteractiveElement as _, IntoElement,
    ParentElement, RenderOnce, Role, SharedString, StatefulInteractiveElement as _, Styled as _,
    Window, div, prelude::FluentBuilder as _, rems,
};

use super::drag::{DragGhost, Edge, GhostShape, insertion_edge};
use crate::controls::IconButton;
use crate::foundations::tokens::{height, icon, space, width};
use crate::icons::Ph;

/// The payload of a [`ReorderRow`] drag. Rows of one list share a `group`, so a row of
/// another list does not accept it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReorderDrag {
    pub group: SharedString,
    /// The dragged row's position.
    pub from: usize,
    label: SharedString,
}

type MoveHandler = Rc<dyn Fn(usize, usize, &mut Window, &mut App)>;

/// A row of a list the user orders by hand (the interactive rebase's commits): a drag
/// handle, the row's number, its content (`child`ren, filling the width) and move up and
/// move down buttons.
///
/// `on_move(from, to)` is called by the buttons (`index` to its neighbour) and by dropping a
/// dragged row on this one (the dragged row's position to `index`); the app reorders its
/// list. The first row's up button and the last row's down button are disabled. The buttons'
/// ids are `<id>-up` and `<id>-down` unless set, so scripts can keep their own. The row binds
/// no keys.
#[derive(IntoElement)]
pub struct ReorderRow {
    id: ElementId,
    index: usize,
    count: usize,
    group: SharedString,
    numbered: bool,
    up_label: SharedString,
    down_label: SharedString,
    drag_label: SharedString,
    ghost_label: SharedString,
    up_id: Option<ElementId>,
    down_id: Option<ElementId>,
    on_move: Option<MoveHandler>,
    children: Vec<AnyElement>,
}

impl ReorderRow {
    /// Row `index` of `count`, zero-based.
    pub fn new(id: impl Into<ElementId>, index: usize, count: usize) -> Self {
        let id = id.into();
        Self {
            group: format!("kit-reorder-{id}").into(),
            id,
            index,
            count,
            numbered: true,
            up_label: SharedString::default(),
            down_label: SharedString::default(),
            drag_label: SharedString::default(),
            ghost_label: SharedString::default(),
            up_id: None,
            down_id: None,
            on_move: None,
            children: Vec::new(),
        }
    }

    /// The list this row is in; rows of one list must share it (defaults to one per row id,
    /// so set it).
    pub fn group(mut self, group: impl Into<SharedString>) -> Self {
        self.group = group.into();
        self
    }

    /// Shows the row's number (index plus one); on by default.
    pub fn numbered(mut self, numbered: bool) -> Self {
        self.numbered = numbered;
        self
    }

    /// The texts of the buttons and the handle ("Move up", "Move down", "Drag to reorder").
    pub fn labels(
        mut self,
        up: impl Into<SharedString>,
        down: impl Into<SharedString>,
        drag: impl Into<SharedString>,
    ) -> Self {
        self.up_label = up.into();
        self.down_label = down.into();
        self.drag_label = drag.into();
        self
    }

    /// The text of the ghost that follows the pointer (the commit's summary).
    pub fn ghost_label(mut self, label: impl Into<SharedString>) -> Self {
        self.ghost_label = label.into();
        self
    }

    /// The element ids of the two buttons.
    pub fn button_ids(mut self, up: impl Into<ElementId>, down: impl Into<ElementId>) -> Self {
        self.up_id = Some(up.into());
        self.down_id = Some(down.into());
        self
    }

    pub fn on_move(
        mut self,
        handler: impl Fn(usize, usize, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_move = Some(Rc::new(handler));
        self
    }
}

impl ParentElement for ReorderRow {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

/// The position a button moves a row to, or `None` at the ends of the list.
pub(crate) fn neighbour(index: usize, count: usize, up: bool) -> Option<usize> {
    if up {
        index.checked_sub(1)
    } else {
        Some(index + 1).filter(|next| *next < count)
    }
}

/// Which side of the row a dragged row from `from` lands on at `index`: coming from above it
/// lands after, from below before.
pub(crate) fn landing(from: usize, index: usize) -> Edge {
    if from < index {
        Edge::After
    } else {
        Edge::Before
    }
}

impl RenderOnce for ReorderRow {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let (border, muted) = (theme.border, theme.muted_foreground);
        let (index, count) = (self.index, self.count);
        let up_to = neighbour(index, count, true);
        let down_to = neighbour(index, count, false);
        let on_move = self.on_move;
        let drop_move = on_move.clone();
        let button = |id: ElementId, glyph: Ph, label: SharedString, to: Option<usize>| {
            let handler = on_move.clone();
            IconButton::new(id, glyph, label)
                .disabled(to.is_none())
                .on_click(move |_, window, cx| {
                    if let (Some(to), Some(handler)) = (to, handler.as_ref()) {
                        handler(index, to, window, cx);
                    }
                })
        };
        let up_id = self
            .up_id
            .unwrap_or_else(|| ElementId::Name(format!("{}-up", self.id).into()));
        let down_id = self
            .down_id
            .unwrap_or_else(|| ElementId::Name(format!("{}-down", self.id).into()));
        let drag = ReorderDrag {
            group: self.group.clone(),
            from: index,
            label: if self.ghost_label.is_empty() {
                SharedString::from((index + 1).to_string())
            } else {
                self.ghost_label
            },
        };
        let group = self.group;
        let (over_group, drop_group) = (group.clone(), group);
        let handle = div()
            .id(ElementId::Name(format!("{}-handle", self.id).into()))
            .test_support()
            .role(Role::Button)
            .aria_label(self.drag_label)
            .flex_none()
            .cursor_pointer()
            .text_color(muted)
            .child(Icon::new(Ph::DotsSixVertical).size(icon::SMALL))
            .on_drag(drag, |drag, _, _, cx| {
                cx.new(|_| DragGhost::new(drag.label.clone()).shape(GhostShape::Pill))
            });
        h_flex()
            .id(self.id)
            .w_full()
            .min_h(height::COMMIT_ROW)
            .py(rems(space::XS))
            .gap_2()
            .border_b_1()
            .border_color(border)
            .drag_over::<ReorderDrag>(move |style, dragged, _, cx| {
                if dragged.group == over_group && dragged.from != index {
                    insertion_edge(style, landing(dragged.from, index), false, cx)
                } else {
                    style
                }
            })
            .on_drop(move |dragged: &ReorderDrag, window, cx| {
                if dragged.group == drop_group
                    && dragged.from != index
                    && let Some(handler) = drop_move.as_ref()
                {
                    handler(dragged.from, index, window, cx);
                }
            })
            .child(handle)
            .when(self.numbered, |this| {
                this.child(
                    div()
                        .flex_none()
                        .min_w(width::COUNT_COLUMN)
                        .text_xs()
                        .text_color(muted)
                        .child((index + 1).to_string()),
                )
            })
            .child(h_flex().flex_1().min_w_0().gap_2().children(self.children))
            .child(button(up_id, Ph::ArrowUp, self.up_label, up_to))
            .child(button(down_id, Ph::ArrowDown, self.down_label, down_to))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buttons_stop_at_the_ends() {
        assert_eq!(neighbour(0, 3, true), None);
        assert_eq!(neighbour(1, 3, true), Some(0));
        assert_eq!(neighbour(1, 3, false), Some(2));
        assert_eq!(neighbour(2, 3, false), None);
    }

    #[test]
    fn a_dragged_row_lands_on_the_side_it_comes_from() {
        assert_eq!(landing(0, 2), Edge::After);
        assert_eq!(landing(3, 1), Edge::Before);
    }
}
