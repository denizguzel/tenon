//! The header under the tabs: groups, separators, labeled buttons, split and dropdown
//! triggers.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, Selectable as _, Sizable as _, StyledExt as _, h_flex,
};
use gpui_kit::{
    AnyElement, AnyView, App, ClickEvent, ElementId, InteractiveElement as _, IntoElement,
    ParentElement as _, RenderOnce, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, TestSupportExt as _, Window, div, prelude::FluentBuilder as _,
};

use super::OnClick;
use super::metrics::TRIGGER_LABEL_MAX_WIDTH;
use crate::foundations::tokens::{height, icon};
use crate::foundations::{CountKind, CountPill, DEFAULT_CAP, Tone, with_count};
use crate::icons::Ph;
use crate::menu::{DropdownMenu as _, Menu, Popover};

/// The toolbar row: items at the start and at the end, a hairline below. Put
/// [`ToolbarSeparator`]s and [`ToolbarGroup`]s among the items.
#[derive(IntoElement)]
pub struct Toolbar {
    id: ElementId,
    start: Vec<AnyElement>,
    end: Vec<AnyElement>,
}

impl Toolbar {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            start: Vec::new(),
            end: Vec::new(),
        }
    }

    /// An item at the start; the start side takes the room the end side leaves.
    pub fn start(mut self, item: impl IntoElement) -> Self {
        self.start.push(item.into_any_element());
        self
    }

    /// An item at the end.
    pub fn end(mut self, item: impl IntoElement) -> Self {
        self.end.push(item.into_any_element());
        self
    }
}

impl RenderOnce for Toolbar {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        h_flex()
            .id(self.id)
            .test_support()
            .role(Role::Toolbar)
            .flex_none()
            .w_full()
            .h(height::TOOLBAR)
            .px_2()
            .gap_1()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(h_flex().flex_1().min_w_0().gap_1().children(self.start))
            .child(
                h_flex()
                    .flex_none()
                    .justify_end()
                    .gap_1()
                    .children(self.end),
            )
    }
}

/// A hairline between two groups of items in a bar: the toolbar, a diff's file header. The
/// kit's one vertical divider for bars.
#[derive(IntoElement)]
pub struct ToolbarSeparator;

impl RenderOnce for ToolbarSeparator {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        div().flex_none().w_px().h_4().mx_1().bg(cx.theme().border)
    }
}

/// Items side by side. Framed, they sit in one hairline box with rounded corners (Open in
/// next to a button).
#[derive(IntoElement)]
pub struct ToolbarGroup {
    framed: bool,
    items: Vec<AnyElement>,
}

impl ToolbarGroup {
    pub fn new() -> Self {
        Self {
            framed: false,
            items: Vec::new(),
        }
    }

    pub fn framed(mut self, framed: bool) -> Self {
        self.framed = framed;
        self
    }

    pub fn child(mut self, item: impl IntoElement) -> Self {
        self.items.push(item.into_any_element());
        self
    }
}

impl Default for ToolbarGroup {
    fn default() -> Self {
        Self::new()
    }
}

impl RenderOnce for ToolbarGroup {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        h_flex()
            .gap_0p5()
            .when(self.framed, |this| {
                this.h(height::CONTROL_SMALL)
                    .gap_0()
                    .rounded(theme.radius)
                    .border_1()
                    .border_color(theme.border)
                    .overflow_hidden()
            })
            .children(self.items)
    }
}

/// A ghost button with an icon, a label and optionally a count over the icon (Pull 2).
/// While [`ToolbarButton::busy`] it shows a spinner instead of the icon and stays
/// clickable, so the click can cancel.
#[derive(IntoElement)]
pub struct ToolbarButton {
    id: ElementId,
    label: SharedString,
    icon: Option<Ph>,
    count: usize,
    busy: bool,
    disabled: bool,
    selected: bool,
    tooltip: Option<SharedString>,
    on_click: Option<OnClick>,
}

impl ToolbarButton {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            icon: None,
            count: 0,
            busy: false,
            disabled: false,
            selected: false,
            tooltip: None,
            on_click: None,
        }
    }

    pub fn icon(mut self, icon: Ph) -> Self {
        self.icon = Some(icon);
        self
    }

    /// A count on the icon; 0 shows none.
    pub fn count(mut self, count: usize) -> Self {
        self.count = count;
        self
    }

    pub fn busy(mut self, busy: bool) -> Self {
        self.busy = busy;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    pub fn tooltip(mut self, tooltip: impl Into<SharedString>) -> Self {
        self.tooltip = Some(tooltip.into());
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(std::rc::Rc::new(handler));
        self
    }
}

/// The button's icon, or its spinner while busy.
fn leading(icon: Option<Ph>, busy: bool) -> Option<AnyElement> {
    if busy {
        return Some(Spinner::new().small().into_any_element());
    }
    icon.map(|icon| Icon::new(icon).small().into_any_element())
}

/// The count after the label, as DESIGN names a sync button: Push 3, Pull 2.
/// `own_tooltip` when the button has none to say a capped count.
fn trailing_count(count: usize, own_tooltip: bool) -> Option<AnyElement> {
    (count > 0).then(|| {
        CountPill::new(count)
            .kind(CountKind::Toolbar)
            .tooltip(own_tooltip)
            .into_any_element()
    })
}

impl RenderOnce for ToolbarButton {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let mut button = Button::new(self.id)
            .ghost()
            .small()
            .disabled(self.disabled)
            .selected(self.selected)
            .accessibility_label(self.label.clone())
            .child(
                h_flex()
                    .gap_1p5()
                    .children(leading(self.icon, self.busy))
                    .child(self.label)
                    .children(trailing_count(self.count, self.tooltip.is_none())),
            );
        if let Some(tooltip) = self.tooltip {
            button = button.tooltip(with_count(tooltip, self.count, DEFAULT_CAP));
        }
        if let Some(handler) = self.on_click {
            button = button.on_click(move |event, window, cx| handler(event, window, cx));
        }
        button
    }
}

/// A button with a caret beside it that opens a menu, in one hairline frame: Sync names what
/// a click does (Push 3, Pull 2, Fetch) and its caret lists the other actions.
#[derive(IntoElement)]
pub struct SplitButton {
    id: ElementId,
    main: ToolbarButton,
    caret_label: SharedString,
    menu: Option<Menu>,
}

impl SplitButton {
    /// `label` names the main action; `caret_label` is the caret's tooltip and accessible
    /// name ("More sync actions").
    pub fn new(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        caret_label: impl Into<SharedString>,
    ) -> Self {
        let id = id.into();
        Self {
            main: ToolbarButton::new((id.clone(), "main".to_string()), label),
            id,
            caret_label: caret_label.into(),
            menu: None,
        }
    }

    pub fn icon(mut self, icon: Ph) -> Self {
        self.main = self.main.icon(icon);
        self
    }

    pub fn count(mut self, count: usize) -> Self {
        self.main = self.main.count(count);
        self
    }

    pub fn busy(mut self, busy: bool) -> Self {
        self.main = self.main.busy(busy);
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.main = self.main.disabled(disabled);
        self
    }

    pub fn tooltip(mut self, tooltip: impl Into<SharedString>) -> Self {
        self.main = self.main.tooltip(tooltip);
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.main = self.main.on_click(handler);
        self
    }

    /// The menu the caret opens.
    pub fn menu(mut self, menu: Menu) -> Self {
        self.menu = Some(menu);
        self
    }
}

impl RenderOnce for SplitButton {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let caret = Button::new((self.id.clone(), "caret".to_string()))
            .ghost()
            .small()
            .icon(Icon::new(Ph::CaretDown).size(icon::BADGE))
            .accessibility_label(self.caret_label.clone())
            .tooltip(self.caret_label);
        let caret = match self.menu {
            Some(menu) => caret
                .dropdown_menu(move |popup, window, cx| menu.build(popup, window, cx))
                .into_any_element(),
            None => caret.into_any_element(),
        };
        h_flex()
            .id(self.id)
            .h(height::CONTROL_SMALL)
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.border)
            .overflow_hidden()
            .child(self.main)
            .child(div().w_px().h_full().bg(theme.border))
            .child(caret)
    }
}

/// A ghost button that opens a menu: Open in ▾, the branch picker (an icon, a long label cut
/// short, a caret) or a checkpoint button with a count. [`DropdownTrigger::icon_only`] is the
/// overflow button (an icon, no caret).
#[derive(IntoElement)]
pub struct DropdownTrigger {
    id: ElementId,
    label: SharedString,
    icon: Option<Ph>,
    icon_tone: Tone,
    icon_only: bool,
    emphasized: bool,
    count: usize,
    disabled: bool,
    tooltip: Option<SharedString>,
    menu: Option<Menu>,
    popover: Option<TriggerPopover>,
}

/// The popover of a [`DropdownTrigger`]: whether it is open, what to tell the caller when
/// that changes, and its content.
struct TriggerPopover {
    open: bool,
    on_open_change: OpenChange,
    content: Option<AnyView>,
}

type OpenChange = std::rc::Rc<dyn Fn(bool, &mut Window, &mut App)>;

impl DropdownTrigger {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            icon: None,
            icon_tone: Tone::Muted,
            icon_only: false,
            emphasized: false,
            count: 0,
            disabled: false,
            tooltip: None,
            menu: None,
            popover: None,
        }
    }

    /// An icon button without label or caret; `label` is its tooltip and accessible name.
    pub fn icon_only(id: impl Into<ElementId>, icon: Ph, label: impl Into<SharedString>) -> Self {
        let label = label.into();
        Self {
            icon: Some(icon),
            icon_only: true,
            tooltip: Some(label.clone()),
            ..Self::new(id, label)
        }
    }

    pub fn icon(mut self, icon: Ph) -> Self {
        self.icon = Some(icon);
        self
    }

    /// The icon's color: muted by default, [`Tone::Accent`] for something that is set.
    pub fn icon_tone(mut self, tone: Tone) -> Self {
        self.icon_tone = tone;
        self
    }

    /// A medium-weight label that is cut short when long (the branch name).
    pub fn emphasized(mut self, emphasized: bool) -> Self {
        self.emphasized = emphasized;
        self
    }

    /// A small count after the label; 0 shows none.
    pub fn count(mut self, count: usize) -> Self {
        self.count = count;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn tooltip(mut self, tooltip: impl Into<SharedString>) -> Self {
        self.tooltip = Some(tooltip.into());
        self
    }

    /// The menu the button opens.
    pub fn menu(mut self, menu: Menu) -> Self {
        self.menu = Some(menu);
        self
    }

    /// A popover instead of a menu, for content with a state of its own (a search field).
    /// The caller keeps `content`: it makes the view when `on_open_change` says the button
    /// was clicked and drops it when the popover closes. The view draws its own surface.
    pub fn popover(
        mut self,
        content: Option<AnyView>,
        on_open_change: impl Fn(bool, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.popover = Some(TriggerPopover {
            open: content.is_some(),
            on_open_change: std::rc::Rc::new(on_open_change),
            content,
        });
        self
    }
}

impl RenderOnce for DropdownTrigger {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let icon_color = self.icon_tone.color(theme);
        let muted = theme.muted_foreground;
        let popover_id = (self.id.clone(), "popover".to_string());
        let mut button = Button::new(self.id)
            .ghost()
            .small()
            .disabled(self.disabled)
            .accessibility_label(self.label.clone());
        button = if self.icon_only {
            button.icon(Icon::new(self.icon.unwrap_or(Ph::DotsThree)))
        } else {
            button.child(
                h_flex()
                    .gap_1p5()
                    .max_w(TRIGGER_LABEL_MAX_WIDTH)
                    .when_some(self.icon, |this, glyph| {
                        this.child(
                            Icon::new(glyph)
                                .size(icon::SMALL)
                                .flex_none()
                                .text_color(icon_color),
                        )
                    })
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .when(self.emphasized, |this| this.font_medium())
                            .child(self.label),
                    )
                    .when(self.count > 0, |this| {
                        this.child(
                            CountPill::new(self.count)
                                .kind(CountKind::Tab)
                                .tooltip(self.tooltip.is_none()),
                        )
                    })
                    .child(
                        Icon::new(Ph::CaretDown)
                            .size(icon::BADGE)
                            .flex_none()
                            .text_color(muted),
                    ),
            )
        };
        if let Some(tooltip) = self.tooltip {
            button = button.tooltip(with_count(tooltip, self.count, DEFAULT_CAP));
        }
        if let Some(TriggerPopover {
            open,
            on_open_change,
            content,
        }) = self.popover
        {
            return Popover::new(popover_id)
                .appearance(false)
                .open(open)
                .on_open_change(move |open, window, cx| on_open_change(*open, window, cx))
                .trigger(button)
                .content(move |_, _, _| div().children(content.clone()))
                .into_any_element();
        }
        match self.menu {
            Some(menu) => button
                .dropdown_menu(move |popup, window, cx| menu.build(popup, window, cx))
                .into_any_element(),
            None => button.into_any_element(),
        }
    }
}
