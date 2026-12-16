//! `FilterBar` and `FilterChip`: History's filters (branch, author, path, date) as a
//! strip of chips that open their panels.

use std::rc::Rc;

use gpui_kit::component::{ActiveTheme as _, h_flex};
use gpui_kit::{
    AnyElement, App, Bounds, ClickEvent, ElementId, IntoElement, ParentElement, Pixels, RenderOnce,
    SharedString, Styled as _, Window, canvas, prelude::FluentBuilder as _,
};

use crate::controls::{ActionButton, ButtonKind, IconButton};
use crate::icons::Ph;

type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;
type BoundsHandler = Rc<dyn Fn(Bounds<Pixels>, &mut Window, &mut App)>;

/// One filter: a ghost button with its label and a caret, outlined while it narrows the
/// log, pressed while its panel is open, and a clear button beside it while active.
#[derive(IntoElement)]
pub struct FilterChip {
    id: ElementId,
    label: SharedString,
    active: bool,
    open: bool,
    clear_label: Option<SharedString>,
    on_click: Option<ClickHandler>,
    on_clear: Option<ClickHandler>,
    on_bounds: Option<BoundsHandler>,
}

impl FilterChip {
    /// `label` names the filter and, while active, its value ("Author: 2 people").
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            active: false,
            open: false,
            clear_label: None,
            on_click: None,
            on_clear: None,
            on_bounds: None,
        }
    }

    /// The filter narrows the log: outlined, with a clear button.
    pub fn active(mut self, active: bool) -> Self {
        self.active = active;
        self
    }

    /// Its panel is open: drawn pressed.
    pub fn selected(mut self, open: bool) -> Self {
        self.open = open;
        self
    }

    /// Opens or closes the panel.
    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }

    /// Clears the filter; `label` is the clear button's tooltip and accessible name.
    pub fn on_clear(
        mut self,
        label: impl Into<SharedString>,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.clear_label = Some(label.into());
        self.on_clear = Some(Rc::new(handler));
        self
    }

    /// Told where the chip is each frame, to place its panel under it.
    pub fn on_bounds(
        mut self,
        handler: impl Fn(Bounds<Pixels>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_bounds = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for FilterChip {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let kind = if self.active {
            ButtonKind::Outline
        } else {
            ButtonKind::Ghost
        };
        let trigger = ActionButton::new(self.id.clone(), self.label)
            .kind(kind)
            .xsmall()
            .caret(true)
            .selected(self.open)
            .when_some(self.on_click, |button, handler| {
                button.on_click(move |event, window, cx| handler(event, window, cx))
            });
        let clear = match (self.active, self.on_clear, self.clear_label) {
            (true, Some(handler), Some(label)) => Some(
                IconButton::new(ElementId::from((self.id.clone(), "clear")), Ph::X, label)
                    .on_click(move |event, window, cx| handler(event, window, cx)),
            ),
            _ => None,
        };
        h_flex()
            .relative()
            .flex_none()
            .items_center()
            .child(trigger)
            .children(clear)
            .when_some(self.on_bounds, |this, handler| {
                this.child(
                    canvas(
                        move |bounds, window, cx| handler(bounds, window, cx),
                        |_, _, _, _| {},
                    )
                    .absolute()
                    .size_full(),
                )
            })
    }
}

/// History's filter strip under the toolbar: an optional leading element (a search
/// field), the [`FilterChip`]s wrapping onto more lines, an optional trailing element, and a
/// hairline below.
#[derive(IntoElement)]
pub struct FilterBar {
    leading: Option<AnyElement>,
    trailing: Option<AnyElement>,
    children: Vec<AnyElement>,
}

impl FilterBar {
    pub fn new() -> Self {
        Self {
            leading: None,
            trailing: None,
            children: Vec::new(),
        }
    }

    /// Before the chips (a [`crate::controls::SearchField`]).
    pub fn leading(mut self, leading: impl IntoElement) -> Self {
        self.leading = Some(leading.into_any_element());
        self
    }

    /// At the end of the bar (a reset link, a count).
    pub fn trailing(mut self, trailing: impl IntoElement) -> Self {
        self.trailing = Some(trailing.into_any_element());
        self
    }
}

impl Default for FilterBar {
    fn default() -> Self {
        Self::new()
    }
}

impl ParentElement for FilterBar {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for FilterBar {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let border = cx.theme().border;
        h_flex()
            .flex_none()
            .w_full()
            .gap_2()
            .px_2()
            .py_1()
            .items_center()
            .border_b_1()
            .border_color(border)
            .when_some(self.leading, |this, leading| this.child(leading))
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .flex_wrap()
                    .gap_1()
                    .items_center()
                    .children(self.children),
            )
            .when_some(self.trailing, |this, trailing| this.child(trailing))
    }
}
