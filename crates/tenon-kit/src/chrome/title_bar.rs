//! The title bar and the in-window menu bar's look.

use std::rc::Rc;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{
    ActiveTheme as _, Icon, Selectable as _, Sizable as _, TitleBar as WindowTitleBar, h_flex,
};
use gpui_kit::{
    AnyElement, App, ElementId, InteractiveElement as _, IntoElement, MouseButton,
    ParentElement as _, RenderOnce, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, TestSupportExt as _, Window, div, prelude::FluentBuilder as _,
};

use super::metrics::CAPTION_WIDTH;
use crate::foundations::tokens::{height, icon};
use crate::icons::Ph;

/// Wraps `child` so a press on it does not start dragging the window: everything clickable
/// in the title bar goes through this ([`TitleBar::leading`] and [`TitleBar::trailing`] do it
/// for their items).
pub fn no_drag(child: impl IntoElement) -> impl IntoElement {
    div()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(child)
}

/// The window's first row: the menu bar at the start, the app's name in the middle, badges
/// and buttons at the end. The empty area drags the window and a double click maximizes it.
///
/// In the default mode this is gpui-kit's title bar (system window buttons, drag region).
/// [`TitleBar::preview`] draws the same row as plain content with caption glyphs, for the
/// gallery.
#[derive(IntoElement)]
pub struct TitleBar {
    id: ElementId,
    title: Option<SharedString>,
    leading: Vec<AnyElement>,
    trailing: Vec<AnyElement>,
    window_controls: bool,
    preview: bool,
}

impl TitleBar {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            title: None,
            leading: Vec::new(),
            trailing: Vec::new(),
            window_controls: true,
            preview: false,
        }
    }

    /// The name centered in the bar, muted.
    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// An item at the start (the menu bar); a press on it does not drag the window.
    pub fn leading(mut self, item: impl IntoElement) -> Self {
        self.leading.push(item.into_any_element());
        self
    }

    /// An item at the end, before the window buttons; a press on it does not drag.
    pub fn trailing(mut self, item: impl IntoElement) -> Self {
        self.trailing.push(item.into_any_element());
        self
    }

    /// Whether the minimize, maximize and close buttons are drawn (default on).
    pub fn window_controls(mut self, visible: bool) -> Self {
        self.window_controls = visible;
        self
    }

    /// Draws plain content that never moves the window.
    pub fn preview(mut self, preview: bool) -> Self {
        self.preview = preview;
        self
    }
}

impl RenderOnce for TitleBar {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let (muted, border, fill, hover) = (
            theme.muted_foreground,
            theme.title_bar_border,
            theme.title_bar,
            theme.list_hover,
        );
        let content = h_flex()
            .id(self.id)
            .relative()
            .size_full()
            .justify_between()
            .when_some(self.title, |this, title| {
                this.child(
                    h_flex()
                        .absolute()
                        .inset_0()
                        .justify_center()
                        .text_sm()
                        .text_color(muted)
                        .child(title),
                )
            })
            .child(
                h_flex()
                    .flex_none()
                    .h_full()
                    .children(self.leading.into_iter().map(no_drag)),
            )
            .child(
                h_flex()
                    .px_1()
                    .gap_1()
                    .children(self.trailing.into_iter().map(no_drag)),
            );
        if self.preview {
            h_flex()
                .flex_none()
                .w_full()
                .h(height::TITLE_BAR)
                .pl_3()
                .border_b_1()
                .border_color(border)
                .bg(fill)
                .child(div().flex_1().min_w_0().h_full().child(content))
                .when(self.window_controls, |this| {
                    this.children([Ph::Minus, Ph::Square, Ph::X].map(|glyph| {
                        h_flex()
                            .w(CAPTION_WIDTH)
                            .h_full()
                            .justify_center()
                            .text_color(muted)
                            .hover(move |this| this.bg(hover))
                            .child(Icon::new(glyph).size(icon::BADGE))
                    }))
                })
                .into_any_element()
        } else {
            WindowTitleBar::new()
                .window_controls(self.window_controls)
                .h(height::TITLE_BAR)
                .child(content)
                .into_any_element()
        }
    }
}

type OnOpen = Rc<dyn Fn(usize, &mut Window, &mut App)>;

/// The in-window menu bar's look: ghost buttons named File, View, … The menus themselves
/// (what opens under a button) are the menu area's; this draws the row, which menu is open,
/// and moves the open menu along when the pointer passes over another button.
#[derive(IntoElement)]
pub struct MenuBar {
    id: ElementId,
    menus: Vec<SharedString>,
    open: Option<usize>,
    on_open: Option<OnOpen>,
}

impl MenuBar {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            menus: Vec::new(),
            open: None,
            on_open: None,
        }
    }

    /// A menu button named `label`.
    pub fn menu(mut self, label: impl Into<SharedString>) -> Self {
        self.menus.push(label.into());
        self
    }

    /// The menu drawn open.
    pub fn open(mut self, open: impl Into<Option<usize>>) -> Self {
        self.open = open.into();
        self
    }

    /// Called with a menu's index when it is clicked, or hovered while another is open.
    pub fn on_open(mut self, handler: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_open = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for MenuBar {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let (id, open, on_open) = (self.id, self.open, self.on_open);
        h_flex()
            .id(id.clone())
            .test_support()
            .role(Role::MenuBar)
            .h_full()
            .gap_x_1()
            .children(self.menus.into_iter().enumerate().map(|(ix, label)| {
                let (click, hover) = (on_open.clone(), on_open.clone());
                div()
                    .id((id.clone(), format!("menu-{ix}")))
                    .on_hover(move |entered, window, cx| {
                        if let (true, Some(_), Some(handler)) = (*entered, open, &hover) {
                            handler(ix, window, cx);
                        }
                    })
                    .child(
                        Button::new((id.clone(), format!("button-{ix}")))
                            .small()
                            .py_0p5()
                            .compact()
                            .ghost()
                            .label(label.clone())
                            .accessibility_label(label)
                            .selected(open == Some(ix))
                            .on_click(move |_, window, cx| {
                                if let Some(handler) = &click {
                                    handler(ix, window, cx);
                                }
                            }),
                    )
            }))
    }
}
