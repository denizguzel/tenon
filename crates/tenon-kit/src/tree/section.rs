//! The sidebar's collapsible sections.

use std::rc::Rc;

use gpui_kit::TestSupportExt as _;
use gpui_kit::component::{ActiveTheme as _, Icon, StyledExt as _, h_flex, v_flex};
use gpui_kit::{
    AnyElement, App, ClickEvent, ElementId, FocusHandle, InteractiveElement as _, IntoElement,
    ParentElement, RenderOnce, Role, SharedString, StatefulInteractiveElement as _, Styled as _,
    Window, div, prelude::FluentBuilder as _, rems,
};

use super::ToggleHandler;
use crate::foundations::tokens::{height, icon, space};
use crate::foundations::{CountKind, CountPill, Tint};
use crate::icons::Ph;
use crate::list::HoverSlot;

/// A sidebar section: a header (caret, title, count, an optional action that shows on
/// hover) and its rows below (`child`ren), which a collapsed section leaves out.
///
/// A section with nothing in it has no caret (its slot stays), a quieter title and, if set,
/// its `empty_hint` below instead of rows. The count shows on a closed section always and
/// on an open one only with [`SidebarSection::show_count`] (the "sidebar counts" setting).
#[derive(IntoElement)]
pub struct SidebarSection {
    id: ElementId,
    title: SharedString,
    count: Option<usize>,
    show_count: bool,
    collapsed: bool,
    cursor: Option<FocusHandle>,
    action: Option<AnyElement>,
    empty_hint: Option<SharedString>,
    on_toggle: Option<ToggleHandler>,
    on_right_mouse_down: Option<super::RightMouseHandler>,
    children: Vec<AnyElement>,
}

impl SidebarSection {
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            count: None,
            show_count: false,
            collapsed: false,
            cursor: None,
            action: None,
            empty_hint: None,
            on_toggle: None,
            on_right_mouse_down: None,
            children: Vec::new(),
        }
    }

    /// How many items the section holds. Without it the section counts as empty when it has
    /// no children.
    pub fn count(mut self, count: usize) -> Self {
        self.count = Some(count);
        self
    }

    /// Shows the count while the section is open too.
    pub fn show_count(mut self, show: bool) -> Self {
        self.show_count = show;
        self
    }

    pub fn collapsed(mut self, collapsed: bool) -> Self {
        self.collapsed = collapsed;
        self
    }

    /// The keyboard's cursor is on the header: it takes the focus handle and is drawn
    /// selected.
    pub fn cursor(mut self, focus: impl Into<Option<FocusHandle>>) -> Self {
        self.cursor = focus.into();
        self
    }

    /// A button at the end of the header, shown while it is hovered.
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.action = Some(action.into_any_element());
        self
    }

    /// What an empty section says below its header.
    pub fn empty_hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.empty_hint = Some(hint.into());
        self
    }

    /// The header was clicked; gets whether the section is collapsed after it.
    pub fn on_toggle(mut self, handler: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_toggle = Some(Rc::new(handler));
        self
    }

    /// A right mouse press on the header, for the caller's context menu.
    pub fn on_right_mouse_down(
        mut self,
        handler: impl Fn(&gpui_kit::MouseDownEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_right_mouse_down = Some(Rc::new(handler));
        self
    }
}

impl ParentElement for SidebarSection {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for SidebarSection {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let (muted, radius, active) = (theme.muted_foreground, theme.radius, theme.list_active);
        let count = self.count.unwrap_or(self.children.len());
        let empty = count == 0;
        let collapsed = self.collapsed && !empty;
        let group = SharedString::from(format!("kit-section-{}", self.id));
        let shown_count = super::model::shows_count(count, collapsed, self.show_count);
        let on_cursor = self.cursor.is_some();

        let header = h_flex()
            .id(self.id.clone())
            .group(group.clone())
            .test_support()
            .role(Role::TreeItem)
            .aria_label(self.title.clone())
            .when(!empty, |this| this.aria_expanded(!collapsed))
            .when_some(self.cursor, |this, focus| {
                this.track_focus(&focus)
                    .aria_selected(true)
                    .rounded(radius)
                    .bg(active)
            })
            .mt_2()
            .mx_1()
            .h(height::ROW)
            .px_1()
            .gap_1()
            .text_xs()
            .font_medium()
            .text_color(muted)
            .when(!on_cursor && !empty, |this| {
                let hover = cx.theme().list_hover;
                this.rounded(radius).hover(move |style| style.bg(hover))
            })
            .when(empty, |this| this.opacity(Tint::Faded.alpha()))
            .when(!empty, |this| this.cursor_pointer())
            .child(
                div()
                    .flex_none()
                    .w(icon::SMALL)
                    .h(icon::SMALL)
                    .when(!empty, |this| {
                        this.child(
                            Icon::new(if collapsed {
                                Ph::CaretRight
                            } else {
                                Ph::CaretDown
                            })
                            .size(icon::SMALL),
                        )
                    }),
            )
            .child(div().flex_1().min_w_0().truncate().child(self.title))
            .when(shown_count, |this| {
                this.child(CountPill::new(count).kind(CountKind::Tab))
            })
            .when_some(self.action, |this, action| {
                this.child(HoverSlot::new(group).child(action))
            })
            .when_some(self.on_toggle.filter(|_| !empty), |this, handler| {
                this.on_click(move |_: &ClickEvent, window, cx| handler(!collapsed, window, cx))
            })
            .when_some(self.on_right_mouse_down, |this, handler| {
                this.on_mouse_down(gpui_kit::MouseButton::Right, move |event, window, cx| {
                    handler(event, window, cx)
                })
            });

        v_flex()
            .w_full()
            .child(header)
            .when(empty && self.empty_hint.is_some(), |this| {
                this.child(
                    div()
                        .px(rems(space::XL))
                        .py(rems(space::XS))
                        .text_xs()
                        .text_color(muted)
                        .child(self.empty_hint.clone().unwrap_or_default()),
                )
            })
            .when(!collapsed && !empty, |this| this.children(self.children))
    }
}
