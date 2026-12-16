//! The tree and sidebar row.

use std::rc::Rc;

use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme as _, Icon, StyledExt as _, h_flex};
use gpui_kit::{
    AnyElement, App, ClickEvent, Div, ElementId, Hsla, InteractiveElement as _, IntoElement,
    MouseButton, MouseDownEvent, ParentElement, RenderOnce, Role, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, Window, div, prelude::FluentBuilder as _, rems,
};

use super::drag::{Edge, drop_tint};
use super::{ClickHandler, Disclosure, IndentGuides, ToggleHandler};
use crate::foundations::Tint;
use crate::foundations::tokens::{icon, space, width};
use crate::icons::Ph;
use crate::list::ListRow;

/// How the row's decorators change its element: drag source, drop target.
type Decorator = Box<dyn FnOnce(Stateful<Div>) -> Stateful<Div>>;

/// A [`ListRow`] for trees and sidebars: one element, a [`Role::TreeItem`] with the row's
/// id and label and `aria-expanded` on folders.
///
/// Left to right: indentation guides (one column per `level`), the disclosure chevron
/// (folders, with [`TreeRow::chevron`]; leaves reserve its slot with
/// [`TreeRow::chevron_gap`] so names line up), the icon, the label (or the
/// [`TreeRow::rename`] element), a muted `suffix`, `child`ren (marks), a `count`, a
/// `trailing` element and the `hover_action`. It sets no keys: enter, space and delete belong
/// to the view the rows are in.
///
/// States: `selected` (with `focused` for the list's focus), `picked` (one of several rows
/// selected), `cursor` (the keyboard's row among several, drawn as a ring), `drop_target`
/// and `drop_edge`; typed drags come from [`TreeRow::drag_source`] and
/// [`TreeRow::drop_target`].
#[derive(IntoElement)]
pub struct TreeRow {
    id: ElementId,
    label: SharedString,
    level: usize,
    guides: bool,
    folder: Option<bool>,
    chevron: bool,
    chevron_gap: bool,
    icon: Option<(Ph, Option<Hsla>)>,
    selected: bool,
    focused: bool,
    picked: bool,
    cursor: bool,
    drop_target: bool,
    drop_edge: Option<Edge>,
    inset: bool,
    emphasized: bool,
    muted: bool,
    faded: bool,
    strikethrough: bool,
    label_color: Option<Hsla>,
    suffix: Option<SharedString>,
    count: Option<usize>,
    rename: Option<AnyElement>,
    trailing: Option<AnyElement>,
    hover_action: Option<AnyElement>,
    tooltip: Option<SharedString>,
    children: Vec<AnyElement>,
    on_click: Option<ClickHandler>,
    on_toggle: Option<ToggleHandler>,
    on_right_mouse_down: Option<super::RightMouseHandler>,
    decorators: Vec<Decorator>,
}

impl TreeRow {
    /// `label` is the row's text and its accessible name.
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            level: 0,
            guides: true,
            folder: None,
            chevron: false,
            chevron_gap: false,
            icon: None,
            selected: false,
            focused: true,
            picked: false,
            cursor: false,
            drop_target: false,
            drop_edge: None,
            inset: false,
            emphasized: false,
            muted: false,
            faded: false,
            strikethrough: false,
            label_color: None,
            suffix: None,
            count: None,
            rename: None,
            trailing: None,
            hover_action: None,
            tooltip: None,
            children: Vec::new(),
            on_click: None,
            on_toggle: None,
            on_right_mouse_down: None,
            decorators: Vec::new(),
        }
    }

    /// Indentation columns, one per level below the top.
    pub fn level(mut self, level: usize) -> Self {
        self.level = level;
        self
    }

    /// Whether the indentation columns draw their line (on by default).
    pub fn guides(mut self, guides: bool) -> Self {
        self.guides = guides;
        self
    }

    /// Makes the row a folder: open or closed. It gets the folder icon (unless
    /// [`TreeRow::icon`] is set) and `aria-expanded`.
    pub fn folder(mut self, expanded: bool) -> Self {
        self.folder = Some(expanded);
        self
    }

    /// Draws the chevron on a folder (Local Changes does; the sidebar's folders tell open
    /// from closed by their icon alone).
    pub fn chevron(mut self, chevron: bool) -> Self {
        self.chevron = chevron;
        self
    }

    /// Reserves the chevron's slot on a row that has none, so its icon lines up with the
    /// folders' icons.
    pub fn chevron_gap(mut self, gap: bool) -> Self {
        self.chevron_gap = gap;
        self
    }

    /// The leading icon, muted.
    pub fn icon(mut self, icon: Ph) -> Self {
        self.icon = Some((icon, None));
        self
    }

    pub fn icon_colored(mut self, icon: Ph, color: Hsla) -> Self {
        self.icon = Some((icon, Some(color)));
        self
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    /// Whether the list has keyboard focus (a selection is stronger then).
    pub fn focused(mut self, focused: bool) -> Self {
        self.focused = focused;
        self
    }

    /// One of several selected rows: drawn selected in the strong color whatever the focus.
    pub fn picked(mut self, picked: bool) -> Self {
        self.picked = picked;
        self
    }

    /// The keyboard's row among several picked ones: a ring.
    pub fn cursor(mut self, cursor: bool) -> Self {
        self.cursor = cursor;
        self
    }

    /// Drawn as the drop target (a drag is over it).
    pub fn drop_target(mut self, over: bool) -> Self {
        self.drop_target = over;
        self
    }

    /// Drawn with the insertion bar on one side (a drag would land there).
    pub fn drop_edge(mut self, edge: impl Into<Option<Edge>>) -> Self {
        self.drop_edge = edge.into();
        self
    }

    /// The sidebar's look: a margin on both sides and rounded corners.
    pub fn inset(mut self, inset: bool) -> Self {
        self.inset = inset;
        self
    }

    /// The checked-out branch: medium weight and an accent icon.
    pub fn emphasized(mut self, emphasized: bool) -> Self {
        self.emphasized = emphasized;
        self
    }

    /// A muted label (folders in Local Changes).
    pub fn muted(mut self, muted: bool) -> Self {
        self.muted = muted;
        self
    }

    /// A faded label ([`Tint::Faded`]): a branch no remote has.
    pub fn faded(mut self, faded: bool) -> Self {
        self.faded = faded;
        self
    }

    /// A struck-through, muted label (a deleted file).
    pub fn strikethrough(mut self, strikethrough: bool) -> Self {
        self.strikethrough = strikethrough;
        self
    }

    /// A label in `color` (a conflicted file).
    pub fn label_color(mut self, color: Hsla) -> Self {
        self.label_color = Some(color);
        self
    }

    /// A small muted text after the label, at most half the row (a worktree's branch).
    pub fn suffix(mut self, suffix: impl Into<SharedString>) -> Self {
        self.suffix = Some(suffix.into());
        self
    }

    /// A count at the end, in a column as wide as the status badges'.
    pub fn count(mut self, count: usize) -> Self {
        self.count = Some(count);
        self
    }

    /// Replaces the label while the row is renamed in place (a text input).
    pub fn rename(mut self, input: impl IntoElement) -> Self {
        self.rename = Some(input.into_any_element());
        self
    }

    /// What sits at the end of the row (a status letter, sync counts).
    pub fn trailing(mut self, trailing: impl IntoElement) -> Self {
        self.trailing = Some(trailing.into_any_element());
        self
    }

    /// A button at the very end, shown while the row is hovered or selected.
    pub fn hover_action(mut self, action: impl IntoElement) -> Self {
        self.hover_action = Some(action.into_any_element());
        self
    }

    /// A tooltip with the full text, for names too long for the row.
    pub fn tooltip(mut self, text: impl Into<SharedString>) -> Self {
        self.tooltip = Some(text.into());
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }

    /// The chevron was clicked; gets whether the folder is open after it. The row's own
    /// click is not fired.
    pub fn on_toggle(mut self, handler: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_toggle = Some(Rc::new(handler));
        self
    }

    /// A right mouse press on the row, to select it before the caller's context menu opens.
    pub fn on_right_mouse_down(
        mut self,
        handler: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_right_mouse_down = Some(Rc::new(handler));
        self
    }

    /// Makes the row draggable with `value`; `ghost` builds the view under the pointer
    /// (usually a [`super::DragGhost`]).
    pub fn drag_source<T: 'static, V: gpui_kit::Render + 'static>(
        mut self,
        value: T,
        ghost: impl Fn(&T, &mut Window, &mut App) -> gpui_kit::Entity<V> + 'static,
    ) -> Self {
        self.decorators.push(Box::new(move |element| {
            element.on_drag(value, move |value, _, window, cx| ghost(value, window, cx))
        }));
        self
    }

    /// Accepts a dragged `T`, tinting the row while one is over it.
    pub fn drop_target_for<T: 'static>(
        mut self,
        on_drop: impl Fn(&T, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.decorators.push(Box::new(move |element| {
            element
                .drag_over::<T>(|style, _, _, cx| drop_tint(style, cx))
                .on_drop(on_drop)
        }));
        self
    }

    /// Escape hatch for anything else the row's element can take (`can_drop`, `on_drag_move`).
    pub fn decorate(
        mut self,
        decorate: impl FnOnce(Stateful<Div>) -> Stateful<Div> + 'static,
    ) -> Self {
        self.decorators.push(Box::new(decorate));
        self
    }
}

impl ParentElement for TreeRow {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for TreeRow {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let (muted, radius, ring, primary) = (
            theme.muted_foreground,
            theme.radius,
            theme.ring,
            theme.primary,
        );
        let foreground = theme.foreground;
        let look_selected = self.selected || self.picked;
        let focused = self.focused || self.picked;

        let icon_pair = self.icon.or(self
            .folder
            .map(|open| (if open { Ph::FolderOpen } else { Ph::Folder }, None)));
        let show_chevron = self.folder.is_some() && self.chevron;
        let lead_slot = show_chevron || self.chevron_gap;
        let lead = (self.level > 0 || lead_slot).then(|| {
            h_flex()
                .flex_none()
                .h_full()
                .when(self.level > 0, |this| {
                    this.child(IndentGuides::new(if self.guides { self.level } else { 0 }))
                        .when(!self.guides, |this| {
                            this.child(div().w(rems(icon::DEFAULT.0 * self.level as f32)))
                        })
                })
                .when(lead_slot, |this| {
                    let expanded = if show_chevron { self.folder } else { None };
                    let mut chevron = Disclosure::new(format!("{}-chevron", self.id), expanded)
                        .label(self.label.clone());
                    if let Some(handler) = self.on_toggle.clone() {
                        chevron =
                            chevron.on_toggle(move |open, window, cx| handler(open, window, cx));
                    }
                    this.child(chevron)
                })
        });

        let icon_color = if self.emphasized {
            primary
        } else {
            icon_pair.and_then(|(_, color)| color).unwrap_or(muted)
        };
        let label_color = self.label_color.or(if self.strikethrough || self.muted {
            Some(muted)
        } else if self.faded {
            Some(Tint::Faded.of(foreground))
        } else {
            None
        });
        let label = match self.rename {
            Some(input) => div().flex_1().min_w_0().child(input).into_any_element(),
            None => div()
                .flex_1()
                .min_w_0()
                .truncate()
                .when(self.emphasized, |this| this.font_medium())
                .when(self.strikethrough, |this| this.line_through())
                .when_some(label_color, |this, color| this.text_color(color))
                .child(self.label.clone())
                .into_any_element(),
        };

        let mut inner = ListRow::new(self.id.clone())
            .role(Role::TreeItem)
            .accessible_label(self.label.clone())
            .expanded(self.folder)
            .selected(look_selected)
            .focused(focused);
        // Under the content and over the row's hover fill; a selected row keeps its own fill.
        if self.drop_target && !look_selected {
            inner = inner.child(div().absolute().inset_0().bg(cx.theme().drop_target));
        }
        if let Some(lead) = lead {
            inner = inner.child(lead);
        }
        if let Some((glyph, _)) = icon_pair {
            inner = inner.child(
                Icon::new(glyph)
                    .size(icon::SMALL)
                    .flex_none()
                    .text_color(icon_color),
            );
        }
        inner = inner.child(label);
        if let Some(suffix) = self.suffix {
            // At most half the row, so a long suffix never squeezes the name away.
            inner = inner.child(
                div()
                    .flex_shrink(1.)
                    .min_w_0()
                    .max_w_1_2()
                    .truncate()
                    .text_xs()
                    .text_color(muted)
                    .child(suffix),
            );
        }
        inner = inner.children(self.children);
        if let Some(count) = self.count {
            inner = inner.child(
                div()
                    .flex_none()
                    .min_w(width::COUNT_COLUMN)
                    .ml(rems(space::XS))
                    .text_xs()
                    .text_center()
                    .text_color(muted)
                    .child(count.to_string()),
            );
        }
        if let Some(trailing) = self.trailing {
            inner = inner.trailing(trailing);
        }
        if let Some(action) = self.hover_action {
            inner = inner.hover_action(action);
        }
        if let Some(handler) = self.on_click {
            inner = inner.on_click(move |event, window, cx| handler(event, window, cx));
        }

        let inset = self.inset;
        let drop_edge = self.drop_edge;
        let tooltip = self.tooltip;
        let on_right_mouse_down = self.on_right_mouse_down;
        let cursor = self.cursor;
        inner = inner.decorate(move |row| {
            row.relative()
                .when(inset, |this| this.rounded(radius).overflow_hidden())
                .when_some(drop_edge, |this, edge| {
                    let this = match edge {
                        Edge::Before => this.border_t_2(),
                        Edge::After => this.border_b_2(),
                    };
                    this.border_color(primary)
                })
                .when_some(tooltip, |this, text| {
                    this.tooltip(move |window, cx| Tooltip::new(text.clone()).build(window, cx))
                })
                .when_some(on_right_mouse_down, |this, handler| {
                    this.on_mouse_down(MouseButton::Right, move |event, window, cx| {
                        handler(event, window, cx)
                    })
                })
                .when(cursor, |this| {
                    this.child(
                        div()
                            .absolute()
                            .inset_0()
                            .rounded(radius)
                            .border_1()
                            .border_color(ring),
                    )
                })
        });
        for decorate in self.decorators {
            inner = inner.decorate(decorate);
        }
        if inset {
            div()
                .w_full()
                .px(rems(space::XS))
                .child(inner)
                .into_any_element()
        } else {
            inner.into_any_element()
        }
    }
}
