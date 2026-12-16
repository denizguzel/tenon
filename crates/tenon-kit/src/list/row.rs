//! List rows, the pane bar and the hover slot.

use std::rc::Rc;

use super::ClickHandler;

use gpui_kit::TestSupportExt as _;
use gpui_kit::component::{ActiveTheme as _, Icon, StyledExt as _, h_flex};
use gpui_kit::{
    AnyElement, App, ClickEvent, Div, ElementId, Hsla, InteractiveElement as _, IntoElement,
    ParentElement, RenderOnce, Role, SharedString, Stateful, StatefulInteractiveElement as _,
    Styled as _, Window, div, prelude::FluentBuilder as _, rems,
};

use crate::foundations::tokens::{height, icon, space};
use crate::icons::Ph;

/// A row's height.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RowSize {
    /// [`height::ROW`] (`h_6`): file, tree, sidebar and menu rows.
    #[default]
    Small,
    /// [`height::COMMIT_ROW`] (`h_7`): History's and Start's roomier rows.
    Medium,
}

/// Changes a row's element after it is styled: drag source, drop target, tooltip.
type Decorator = Box<dyn FnOnce(Stateful<Div>) -> Stateful<Div>>;

/// The app's file, tree and sidebar row: `h_6`, `text_sm`, selected and focused on
/// `list_active`, selected without focus on `sidebar_accent`, hover on `list_hover`.
/// `child`ren (after the `label`) fill the middle; `trailing` and `hover_action` sit at the
/// end.
///
/// For the driver and assistive technology it is a [`Role::Row`] named by its label; a tree
/// row sets [`Self::role`] (`TreeItem`), [`Self::expanded`] and, when it draws its own
/// text, [`Self::accessible_label`].
#[derive(IntoElement)]
pub struct ListRow {
    id: ElementId,
    label: Option<SharedString>,
    accessible_label: Option<SharedString>,
    role: Role,
    expanded: Option<bool>,
    decorators: Vec<Decorator>,
    selected: bool,
    focused: bool,
    level: usize,
    size: RowSize,
    icon: Option<(Ph, Option<Hsla>)>,
    trailing: Option<AnyElement>,
    hover_action: Option<AnyElement>,
    children: Vec<AnyElement>,
    on_click: Option<ClickHandler>,
}

impl ListRow {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            label: None,
            accessible_label: None,
            role: Role::Row,
            expanded: None,
            decorators: Vec::new(),
            selected: false,
            focused: true,
            level: 0,
            size: RowSize::default(),
            icon: None,
            trailing: None,
            hover_action: None,
            children: Vec::new(),
            on_click: None,
        }
    }

    /// The row's text, truncated; also its accessible label.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// The accessible name when the row draws its text as a child (a tree row's styled
    /// name, a rename field) instead of through [`Self::label`].
    pub fn accessible_label(mut self, label: impl Into<SharedString>) -> Self {
        self.accessible_label = Some(label.into());
        self
    }

    /// The accessible role: [`Role::Row`] by default, [`Role::TreeItem`] in a tree,
    /// [`Role::ListItem`] or [`Role::MenuItem`] elsewhere.
    pub fn role(mut self, role: Role) -> Self {
        self.role = role;
        self
    }

    /// Whether the row's children show (`Some(true)`), are hidden (`Some(false)`), or it has
    /// none (`None`, the default): its `aria-expanded`.
    pub fn expanded(mut self, expanded: impl Into<Option<bool>>) -> Self {
        self.expanded = expanded.into();
        self
    }

    /// Changes the row's element after it is styled, for what the builder has no setter for
    /// (`on_drag`, `drag_over`, `on_drop`, a tooltip). Applied in order.
    pub fn decorate(
        mut self,
        decorate: impl FnOnce(Stateful<Div>) -> Stateful<Div> + 'static,
    ) -> Self {
        self.decorators.push(Box::new(decorate));
        self
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    /// Whether the list the row is in has keyboard focus (selection is stronger then).
    pub fn focused(mut self, focused: bool) -> Self {
        self.focused = focused;
        self
    }

    /// Indentation steps for tree rows, one step per level.
    pub fn level(mut self, level: usize) -> Self {
        self.level = level;
        self
    }

    pub fn size(mut self, size: RowSize) -> Self {
        self.size = size;
        self
    }

    /// The leading icon, in the muted color.
    pub fn icon(mut self, icon: Ph) -> Self {
        self.icon = Some((icon, None));
        self
    }

    /// The leading icon in `color`.
    pub fn icon_colored(mut self, icon: Ph, color: Hsla) -> Self {
        self.icon = Some((icon, Some(color)));
        self
    }

    /// What sits at the end of the row (a status badge, a count).
    pub fn trailing(mut self, trailing: impl IntoElement) -> Self {
        self.trailing = Some(trailing.into_any_element());
        self
    }

    /// A button at the very end (an [`crate::controls::IconButton`]), shown while the row is
    /// hovered or selected; its space is kept otherwise.
    pub fn hover_action(mut self, action: impl IntoElement) -> Self {
        self.hover_action = Some(action.into_any_element());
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

impl ParentElement for ListRow {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for ListRow {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let group = SharedString::from(format!("kit-list-row-{}", self.id));
        let row = h_flex()
            .group(group.clone())
            .w_full()
            .pl_2()
            .pr_3p5()
            .gap_1p5();
        let row = match self.size {
            RowSize::Small => row.h(height::ROW),
            RowSize::Medium => row.h(height::COMMIT_ROW),
        }
        .text_sm();
        let row = match (self.selected, self.focused) {
            (true, true) => row.bg(theme.list_active),
            (true, false) => row.bg(theme.sidebar_accent),
            (false, _) => {
                let hover = theme.list_hover;
                row.hover(move |style| style.bg(hover))
            }
        };
        let muted = theme.muted_foreground;
        let aria = self.accessible_label.or_else(|| self.label.clone());
        let mut row = row
            .id(self.id)
            .role(self.role)
            .when_some(aria, |this, label| this.aria_label(label))
            .when_some(self.expanded, |this, open| this.aria_expanded(open))
            .aria_selected(self.selected)
            .when(self.on_click.is_some(), |this| this.cursor_pointer())
            .when_some(self.on_click, |this, handler| {
                this.on_click(move |event, window, cx| handler(event, window, cx))
            })
            .when(self.level > 0, |this| {
                // One step is an icon's width, so a child's icon sits under its parent's name.
                this.pl(rems(space::S + icon::SMALL.0 * self.level as f32))
            })
            .when_some(self.icon, |this, (icon, color)| {
                this.child(
                    Icon::new(icon)
                        .size(icon::SMALL)
                        .flex_none()
                        .text_color(color.unwrap_or(muted)),
                )
            })
            .when_some(self.label, |this, label| {
                this.child(div().flex_1().min_w_0().truncate().child(label))
            })
            .children(self.children)
            .when_some(self.trailing, |this, trailing| this.child(trailing))
            .when_some(self.hover_action, |this, action| {
                this.child(HoverSlot::new(group).selected(self.selected).child(action))
            });
        for decorate in self.decorators {
            row = decorate(row);
        }
        // Last, since the driver feature changes the element's type.
        row.test_support()
    }
}

/// Room at the end of a row for a button that shows only while the row (named by `group`)
/// is hovered, or always when `selected`. The space is `w_6` either way, so the row does not
/// shift. [`ListRow::hover_action`] uses it with the row's own group.
#[derive(IntoElement)]
pub struct HoverSlot {
    group: SharedString,
    selected: bool,
    children: Vec<AnyElement>,
}

impl HoverSlot {
    pub fn new(group: impl Into<SharedString>) -> Self {
        Self {
            group: group.into(),
            selected: false,
            children: Vec::new(),
        }
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }
}

impl ParentElement for HoverSlot {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for HoverSlot {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let slot: Div = div().flex_none().w_6();
        let slot = if self.selected {
            slot
        } else {
            slot.invisible()
                .group_hover(self.group, |style| style.visible())
        };
        slot.children(self.children)
    }
}

/// The bar along the top of a pane (Unstaged, Staged, a conflicted file's actions):
/// [`height::PANE_HEADER`], a hairline below; a diff header beside it uses the same height so
/// the two hairlines line up. The `title` takes the free width; `child`ren
/// (buttons, counts) sit at the end.
#[derive(IntoElement)]
pub struct PaneBar {
    title: Option<SharedString>,
    leading: Option<AnyElement>,
    children: Vec<AnyElement>,
}

impl PaneBar {
    pub fn new() -> Self {
        Self {
            title: None,
            leading: None,
            children: Vec::new(),
        }
    }

    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// An element before the title (a checkbox, an icon).
    pub fn leading(mut self, leading: impl IntoElement) -> Self {
        self.leading = Some(leading.into_any_element());
        self
    }
}

impl Default for PaneBar {
    fn default() -> Self {
        Self::new()
    }
}

impl ParentElement for PaneBar {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for PaneBar {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        h_flex()
            .flex_none()
            .w_full()
            .h(height::PANE_HEADER)
            .px_2()
            .gap_1p5()
            .border_b_1()
            .border_color(theme.border)
            .bg(theme.background)
            .when_some(self.leading, |this, leading| this.child(leading))
            .when_some(self.title, |this, title| {
                this.child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_xs()
                        .font_medium()
                        .text_color(theme.muted_foreground)
                        .child(title),
                )
            })
            .children(self.children)
    }
}
