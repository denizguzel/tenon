//! `Popover` and `DropdownMenu`: gpui-kit's popover and dropdown menu with Tenon's placement.
//!
//! gpui-kit's popover puts its surface at a corner of the trigger and clamps it into the
//! window, so near the bottom or the right edge a menu slides over its own trigger. These are
//! the same components (state, focus, dismissal and surface from gpui-kit) with the popup
//! placed by [`Floating`](super::placement::Floating): below the trigger when there is room,
//! above it when not, aligned to the trigger's left or right edge and flipped when it would
//! leave the window. Every trigger-bound popup of Tenon is one of these.

use std::{cell::Cell, rc::Rc};

use gpui_kit::base::{POPUP_PRIORITY, PopoverState, actions::Confirm};
use gpui_kit::component::button::Button;
use gpui_kit::component::menu::PopupMenu;
use gpui_kit::component::{Selectable, StyledExt as _, ThemeStyled as _, v_flex};
use gpui_kit::{
    Anchor, AnyElement, App, Bounds, Context, DismissEvent, ElementId, Entity, FocusHandle,
    Focusable, InteractiveElement, IntoElement, MouseButton, ParentElement, Pixels, RenderOnce,
    Role, SharedString, StatefulInteractiveElement as _, StyleRefinement, Styled, Window, canvas,
    deferred, div, prelude::FluentBuilder as _,
};

use super::placement::{Floating, TRIGGER_GAP};

const CONTEXT: &str = "Popover";
const CONTENT_CONTEXT: &str = "PopoverContent";

type Trigger = Box<dyn FnOnce(bool, &Window, &App) -> AnyElement>;
type Content = Rc<dyn Fn(&mut PopoverState, &mut Window, &mut Context<PopoverState>) -> AnyElement>;
type OpenChange = Rc<dyn Fn(&bool, &mut Window, &mut App)>;

#[derive(Default)]
struct TriggerBounds {
    bounds: Bounds<Pixels>,
    captured: bool,
}

/// A popover opened by a trigger (a button), hanging from `anchor` and placed so it stays next
/// to the trigger and inside the window. Like gpui-kit's: `appearance(false)` leaves the
/// surface to the content (a menu), styles set on it style the content.
#[derive(IntoElement)]
pub struct Popover {
    id: ElementId,
    style: StyleRefinement,
    anchor: Anchor,
    offset: Pixels,
    default_open: bool,
    open: Option<bool>,
    trigger: Option<Trigger>,
    content: Option<Content>,
    appearance: bool,
    overlay_closable: bool,
    on_open_change: Option<OpenChange>,
    opened_from: Option<Entity<Option<FocusHandle>>>,
}

impl Popover {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            style: StyleRefinement::default(),
            anchor: Anchor::TopLeft,
            offset: TRIGGER_GAP,
            default_open: false,
            open: None,
            trigger: None,
            content: None,
            appearance: true,
            overlay_closable: true,
            on_open_change: None,
            opened_from: None,
        }
    }

    /// Where focus was when the popover was opened (the trigger's press or key), written into
    /// `slot` before the popover takes focus. A menu uses it as its action context, so its
    /// shortcut hints resolve in its very first frame.
    pub fn opened_from(mut self, slot: Entity<Option<FocusHandle>>) -> Self {
        self.opened_from = Some(slot);
        self
    }

    /// The popover's own corner that touches the trigger: `TopLeft` (the default) hangs it
    /// below the trigger, left-aligned; `TopRight` right-aligned; the `Bottom` anchors put it
    /// above. Whichever side has no room, the popover takes the other one.
    pub fn anchor(mut self, anchor: impl Into<Anchor>) -> Self {
        self.anchor = anchor.into();
        self
    }

    pub fn trigger<T: Selectable + IntoElement + 'static>(mut self, trigger: T) -> Self {
        self.trigger = Some(Box::new(|is_open, _, _| {
            let open = trigger.is_open();
            trigger.open(open || is_open).into_any_element()
        }));
        self
    }

    pub fn default_open(mut self, open: bool) -> Self {
        self.default_open = open;
        self
    }

    /// Controls the open state; pair it with `on_open_change`.
    pub fn open(mut self, open: bool) -> Self {
        self.open = Some(open);
        self
    }

    pub fn on_open_change(
        mut self,
        callback: impl Fn(&bool, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_open_change = Some(Rc::new(callback));
        self
    }

    /// Whether the popover has the popover surface (background, border, shadow, padding);
    /// `false` leaves it to the content.
    pub fn appearance(mut self, appearance: bool) -> Self {
        self.appearance = appearance;
        self
    }

    /// Whether a press outside closes it, on by default.
    pub fn overlay_closable(mut self, closable: bool) -> Self {
        self.overlay_closable = closable;
        self
    }

    /// Called every time the popover renders, so it builds no entities.
    pub fn content<E: IntoElement>(
        mut self,
        content: impl Fn(&mut PopoverState, &mut Window, &mut Context<PopoverState>) -> E + 'static,
    ) -> Self {
        self.content = Some(Rc::new(move |state, window, cx| {
            content(state, window, cx).into_any_element()
        }));
        self
    }
}

impl Styled for Popover {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for Popover {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = window.use_keyed_state(self.id.clone(), cx, |_, cx| {
            PopoverState::new(self.default_open, cx)
        });
        state.update(cx, |state, cx| {
            state.set_on_open_change(self.on_open_change);
            if let Some(open) = self.open {
                state.sync_open(open, window, cx);
            }
        });
        let open = state.read(cx).is_open();
        let focus_handle = state.read(cx).focus_handle(cx);
        let Some(trigger) = self.trigger else {
            return div().id("empty").into_any_element();
        };
        let parent_view = window.current_view();
        let opened_from = self.opened_from;

        let bounds_state = window.use_keyed_state((self.id.clone(), "bounds"), cx, |_, _| {
            TriggerBounds::default()
        });
        let measured = Rc::new(Cell::new(bounds_state.read(cx).bounds));
        let has_content = self.content.is_some();
        let host = div()
            .id(self.id.clone())
            .child(trigger(open, window, cx))
            .child(
                canvas(
                    {
                        let bounds_state = bounds_state.clone();
                        let measured = measured.clone();
                        move |bounds, window, cx| {
                            measured.set(bounds);
                            let first = bounds_state.update(cx, |state, _| {
                                let first = !state.captured;
                                state.bounds = bounds;
                                state.captured = true;
                                first
                            });
                            if first && has_content {
                                window.request_animation_frame();
                            }
                        }
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .size_full()
                .top_0()
                .left_0(),
            )
            .key_context(CONTEXT)
            .on_action({
                let state = state.clone();
                let opened_from = opened_from.clone();
                move |_: &Confirm, window, cx| {
                    remember_focus(&opened_from, window, cx);
                    state.update(cx, |state, cx| state.toggle_open(window, cx));
                    cx.notify(parent_view);
                }
            })
            .on_mouse_down(MouseButton::Left, {
                let state = state.clone();
                let opened_from = opened_from.clone();
                move |_, window, cx| {
                    cx.stop_propagation();
                    if !open {
                        remember_focus(&opened_from, window, cx);
                    }
                    state.update(cx, |state, cx| {
                        if state.is_open() == open {
                            state.toggle_open(window, cx);
                        }
                    });
                    cx.notify(parent_view);
                }
            });
        if !open || !bounds_state.read(cx).captured {
            return host.into_any_element();
        }

        let appearance = self.appearance;
        let style = self.style;
        let surface = v_flex()
            .id("surface")
            .occlude()
            .tab_group()
            .when(appearance, |this| this.popover_style(cx).p_3())
            .when_some(self.content, |this, content| {
                this.child(state.update(cx, |state, cx| content(state, window, cx)))
            })
            .refine_style(&style);
        let content = div()
            .id("content")
            .role(Role::Dialog)
            .occlude()
            .tab_group()
            .track_focus(&focus_handle)
            .key_context(CONTENT_CONTEXT)
            .on_action(window.listener_for(&state, PopoverState::on_action_cancel))
            .child(surface)
            .when(self.overlay_closable, |this| {
                this.on_mouse_down_out({
                    let state = state.clone();
                    move |_, window, cx| {
                        state.update(cx, |state, cx| state.dismiss(window, cx));
                        cx.notify(parent_view);
                    }
                })
            });
        let floating = Floating::new(self.anchor, bounds_state.read(cx).bounds)
            .tracked(measured)
            .offset(self.offset)
            .occlude()
            .child(content);
        host.child(deferred(floating).with_priority(POPUP_PRIORITY))
            .into_any_element()
    }
}

fn remember_focus(slot: &Option<Entity<Option<FocusHandle>>>, window: &Window, cx: &mut App) {
    if let Some(slot) = slot {
        let focused = window.focused(cx);
        slot.update(cx, |slot, _| *slot = focused);
    }
}

/// What a button needs to open a [`Menu`](super::Menu) below (or above) it: the same as
/// gpui-kit's `DropdownMenu`, with Tenon's placement.
pub trait DropdownMenu: Styled + Selectable + InteractiveElement + IntoElement + 'static {
    /// A dropdown menu that hangs from the trigger's left edge.
    fn dropdown_menu(
        self,
        f: impl Fn(PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu + 'static,
    ) -> DropdownMenuPopover<Self> {
        self.dropdown_menu_with_anchor(Anchor::TopLeft, f)
    }

    /// A dropdown menu hanging from `anchor` (`TopRight` for a trigger at the right edge).
    fn dropdown_menu_with_anchor(
        mut self,
        anchor: impl Into<Anchor>,
        f: impl Fn(PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu + 'static,
    ) -> DropdownMenuPopover<Self> {
        let id = self.interactivity().element_id.clone();
        DropdownMenuPopover::new(id.unwrap_or(0.into()), anchor, self, f)
    }
}

impl DropdownMenu for Button {}

type MenuBuilder = Rc<dyn Fn(PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu>;

/// A trigger with a menu, see [`DropdownMenu`].
#[derive(IntoElement)]
pub struct DropdownMenuPopover<T: Selectable + IntoElement + 'static> {
    id: ElementId,
    anchor: Anchor,
    trigger: T,
    builder: MenuBuilder,
    on_open_change: Option<OpenChange>,
}

impl<T: Selectable + IntoElement + 'static> DropdownMenuPopover<T> {
    fn new(
        id: ElementId,
        anchor: impl Into<Anchor>,
        trigger: T,
        builder: impl Fn(PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu + 'static,
    ) -> Self {
        Self {
            id: SharedString::from(format!("dropdown-menu:{id:?}")).into(),
            anchor: anchor.into(),
            trigger,
            builder: Rc::new(builder),
            on_open_change: None,
        }
    }

    pub fn anchor(mut self, anchor: impl Into<Anchor>) -> Self {
        self.anchor = anchor.into();
        self
    }

    /// Called with the new open state when the menu opens or closes.
    pub fn on_open_change(
        mut self,
        callback: impl Fn(&bool, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_open_change = Some(Rc::new(callback));
        self
    }
}

#[derive(Default)]
struct MenuState {
    menu: Option<Entity<PopupMenu>>,
}

impl<T: Selectable + IntoElement + 'static> RenderOnce for DropdownMenuPopover<T> {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        self.popover(window, cx)
    }
}

impl<T: Selectable + IntoElement + 'static> DropdownMenuPopover<T> {
    fn popover(self, window: &mut Window, cx: &mut App) -> Popover {
        let builder = self.builder.clone();
        let menu_state = window.use_keyed_state(self.id.clone(), cx, |_, _| MenuState::default());
        let from =
            window.use_keyed_state((self.id.clone(), "from"), cx, |_, _| None::<FocusHandle>);
        Popover::new(SharedString::from(format!("popover:{}", self.id)))
            .appearance(false)
            .opened_from(from.clone())
            .overlay_closable(false)
            .trigger(self.trigger)
            .anchor(self.anchor)
            .when_some(self.on_open_change, |this, callback| {
                this.on_open_change(move |open, window, cx| callback(open, window, cx))
            })
            .content(move |_, window, cx| {
                // The menu is built once per opening and reused by the frames while it is
                // open; dismissing it drops it, so the next opening builds the items afresh.
                if let Some(menu) = menu_state.read(cx).menu.clone() {
                    return menu;
                }
                let builder = builder.clone();
                // Actions go to, and shortcut hints resolve against, where focus was when the
                // menu opened: known before the menu's first frame, so the hints are in it.
                let from = from.read(cx).clone();
                let menu = PopupMenu::build(window, cx, move |menu, window, cx| {
                    let menu = match &from {
                        Some(from) => menu.action_context(from.clone()),
                        None => menu,
                    };
                    builder(menu, window, cx)
                });
                menu_state.update(cx, |state, _| state.menu = Some(menu.clone()));
                menu.focus_handle(cx).focus(window, cx);
                // Weak handles: the listener lives as long as the menu, which the state owns.
                let popover_state = cx.entity().downgrade();
                window
                    .subscribe(&menu, cx, {
                        let menu_state = menu_state.downgrade();
                        move |_, _: &DismissEvent, window, cx| {
                            if let Some(popover_state) = popover_state.upgrade() {
                                popover_state.update(cx, |state, cx| state.dismiss(window, cx));
                            }
                            _ = menu_state.update(cx, |state, _| state.menu = None);
                        }
                    })
                    .detach();
                menu
            })
    }
}
