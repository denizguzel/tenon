//! `ContextMenuExt`: `.context_menu(..)` with Tenon's placement.
//!
//! gpui-kit's context menu slides a menu that does not fit into the window, so near an edge it
//! ends up over the pointer. This one is the same call (a builder over a `PopupMenu`) that
//! opens on a right press, on Shift+F10 / the menu key (gpui-kit's `ShowContextMenu`), and
//! places the menu with [`Floating`]: below and right of the pointer when there is room,
//! flipped above and left of it when not. From the keyboard it hangs below the focused element
//! (above when there is no room), never over it. Escape, a press outside and an item click
//! close it as with any `PopupMenu`; focus goes back to where it was.

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::base::POPUP_PRIORITY;
use gpui_kit::component::menu::{PopupMenu, ShowContextMenu};
use gpui_kit::{
    Anchor, AnyElement, App, Bounds, Context, DismissEvent, ElementId, Entity, FocusHandle,
    Focusable, InteractiveElement, IntoElement, MouseButton, ParentElement, Pixels, RenderOnce,
    Size, StyleRefinement, Styled, Subscription, Window, canvas, deferred, px,
};

use super::placement::Floating;

type MenuBuilder = dyn Fn(PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu;

/// Adds `.context_menu(..)` to an element, like gpui-kit's trait of the same name.
pub trait ContextMenuExt:
    InteractiveElement + ParentElement + Styled + IntoElement + Sized + 'static
{
    /// Opens a menu built by `f` on a right press on the element (or the keyboard's context
    /// menu key while focus is in it). A builder that adds no items offers nothing, and the
    /// press goes on to an enclosing element's menu.
    #[track_caller]
    fn context_menu(
        mut self,
        f: impl Fn(PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu + 'static,
    ) -> ContextMenu<Self> {
        let caller = std::panic::Location::caller();
        let id = self
            .interactivity()
            .element_id
            .clone()
            .map(|id| ElementId::Name(format!("tenon-context-menu-{id:?}").into()))
            .unwrap_or_else(|| ElementId::CodeLocation(*caller));
        ContextMenu {
            id,
            element: self,
            builder: Rc::new(f),
        }
    }
}

impl<E: InteractiveElement + ParentElement + Styled + IntoElement + Sized + 'static> ContextMenuExt
    for E
{
}

/// An element with a context menu, see [`ContextMenuExt`].
#[derive(IntoElement)]
pub struct ContextMenu<E: InteractiveElement + ParentElement + Styled + IntoElement + 'static> {
    id: ElementId,
    element: E,
    builder: Rc<MenuBuilder>,
}

impl<E: InteractiveElement + ParentElement + Styled + IntoElement + 'static> ParentElement
    for ContextMenu<E>
{
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.element.extend(elements);
    }
}

impl<E: InteractiveElement + ParentElement + Styled + IntoElement + 'static> Styled
    for ContextMenu<E>
{
    fn style(&mut self) -> &mut StyleRefinement {
        self.element.style()
    }
}

#[derive(Default)]
struct Shared {
    menu: Option<Entity<PopupMenu>>,
    /// What the menu hangs from: a point for a press, the element's bounds for the keyboard.
    target: Bounds<Pixels>,
    subscription: Option<Subscription>,
}

fn open(
    shared: &Entity<Shared>,
    builder: &Rc<MenuBuilder>,
    target: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
) -> bool {
    // Where focus goes back to: not the menu this one replaces.
    let focused = window.focused(cx);
    let replaced = shared.read(cx).menu.clone();
    let previous: Option<FocusHandle> = match (&focused, &replaced) {
        (Some(focused), Some(old)) if *focused == old.focus_handle(cx) => None,
        _ => focused,
    };
    // Actions go to, and shortcut hints resolve against, where focus was: known before the
    // menu's first frame, so the hints are in it.
    let build = builder.clone();
    let from = previous.clone();
    let menu = PopupMenu::build(window, cx, move |menu, window, cx| {
        let menu = match &from {
            Some(from) => menu.action_context(from.clone()),
            None => menu,
        };
        build(menu, window, cx)
    });
    if menu.read(cx).is_empty() {
        return false;
    }
    let subscription = window.subscribe(&menu, cx, {
        let shared = shared.downgrade();
        let menu = menu.downgrade();
        move |_, _: &DismissEvent, window, cx| {
            let Some(menu) = menu.upgrade() else { return };
            let had_focus = menu.focus_handle(cx).contains_focused(window, cx);
            _ = shared.update(cx, |shared, _| {
                if shared.menu.as_ref() == Some(&menu) {
                    shared.menu = None;
                    shared.subscription = None;
                }
            });
            if had_focus && let Some(previous) = &previous {
                previous.focus(window, cx);
            }
            window.refresh();
        }
    });
    menu.focus_handle(cx).focus(window, cx);
    shared.update(cx, |shared, _| {
        shared.menu = Some(menu);
        shared.target = target;
        shared.subscription = Some(subscription);
    });
    window.refresh();
    true
}

impl<E: InteractiveElement + ParentElement + Styled + IntoElement + 'static> RenderOnce
    for ContextMenu<E>
{
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        // Rows drawn from one call site share this state (their wrappers have no id), so
        // where each one was painted is kept by the row itself: a right press opens the
        // menu of the row under the pointer, not of the last row painted.
        let shared = window.use_keyed_state(self.id, cx, |_, _| Shared::default());
        let painted_at = Rc::new(Cell::new(Bounds::default()));
        let builder = self.builder;
        let mut element = self.element;

        element.interactivity().on_mouse_down(MouseButton::Right, {
            let shared = shared.clone();
            let builder = builder.clone();
            let painted_at = painted_at.clone();
            // Registered before the children paint, so the innermost trigger sees the press
            // first; one with nothing to offer lets it reach the one around it.
            move |event, window, cx| {
                let at = event.position;
                let hit = painted_at.get().contains(&at);
                if hit
                    && open(
                        &shared,
                        &builder,
                        Bounds::new(at, Size::new(px(0.), px(0.))),
                        window,
                        cx,
                    )
                {
                    cx.stop_propagation();
                }
            }
        });
        element.interactivity().on_action({
            let shared = shared.clone();
            let builder = builder.clone();
            let painted_at = painted_at.clone();
            move |_: &ShowContextMenu, window, cx| {
                if !open(&shared, &builder, painted_at.get(), window, cx) {
                    cx.propagate();
                }
            }
        });

        let painted = shared.clone();
        element.child(
            canvas(
                move |bounds, window, cx| {
                    painted_at.set(bounds);
                    let shared = painted.read(cx);
                    // A trigger shared by rows of one call site draws the menu only in the
                    // row it was opened on.
                    let menu = shared
                        .menu
                        .clone()
                        .filter(|_| bounds.contains(&shared.target.origin))?;
                    let target = shared.target;
                    let at_point = target.size.width <= px(0.) && target.size.height <= px(0.);
                    let mut layer = deferred(
                        Floating::new(Anchor::TopLeft, target)
                            .offset(if at_point { px(0.) } else { px(2.) })
                            .occlude()
                            .child(menu),
                    )
                    .with_priority(POPUP_PRIORITY)
                    .into_any_element();
                    layer.prepaint_as_root(
                        bounds.origin,
                        window.viewport_size().into(),
                        window,
                        cx,
                    );
                    Some(layer)
                },
                |_, layer, window, cx| {
                    if let Some(mut layer) = layer {
                        layer.paint(window, cx);
                    }
                },
            )
            .absolute()
            .size_full()
            .top_0()
            .left_0(),
        )
    }
}
