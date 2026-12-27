//! Radio rows and radio cards: pick one of a few options.

use std::rc::Rc;

use super::ClickHandler;
use crate::foundations::Tint;
use crate::foundations::tokens::height;
use gpui_kit::TestSupportExt as _;
use gpui_kit::base::actions::Confirm;
use gpui_kit::component::{ActiveTheme as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::{
    AnyElement, App, ClickEvent, ElementId, InteractiveElement as _, IntoElement, ParentElement,
    RenderOnce, Role, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
    prelude::FluentBuilder as _,
};

type ChangeHandler = Rc<dyn Fn(usize, &mut Window, &mut App)>;

/// A radio button's circle: 16 px, `primary` ring and dot when on.
fn radio_mark(selected: bool, disabled: bool, cx: &App) -> impl IntoElement {
    let theme = cx.theme();
    div()
        .flex_none()
        .size_4()
        .rounded_full()
        .border_1()
        .border_color(if selected { theme.primary } else { theme.input })
        .flex()
        .items_center()
        .justify_center()
        .when(disabled, |this| this.opacity(Tint::Disabled.alpha()))
        .when(selected, |this| {
            this.child(div().size_2().rounded_full().bg(theme.primary))
        })
}

/// One option of a [`ChoiceList`]: a radio, a title, an optional description under it and an
/// optional trailing element (a [`crate::foundations::Badge`] such as "Found"). Build it,
/// then hand it to the list, which sets its id, selection and click.
#[derive(IntoElement)]
pub struct ChoiceRow {
    id: Option<ElementId>,
    title: SharedString,
    description: Option<AnyElement>,
    trailing: Option<AnyElement>,
    selected: bool,
    disabled: bool,
    divided: bool,
    on_click: Option<ClickHandler>,
}

impl ChoiceRow {
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            id: None,
            title: title.into(),
            description: None,
            trailing: None,
            selected: false,
            disabled: false,
            divided: false,
            on_click: None,
        }
    }

    /// A line of muted text under the title.
    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        let description: SharedString = description.into();
        self.description = Some(div().child(description).into_any_element());
        self
    }

    /// A description made of elements (a mono path inside the sentence); the caller sets
    /// its text style.
    pub fn description_element(mut self, description: impl IntoElement) -> Self {
        self.description = Some(description.into_any_element());
        self
    }

    /// An element at the end of the row (a [`crate::foundations::Badge`]).
    pub fn trailing(mut self, trailing: impl IntoElement) -> Self {
        self.trailing = Some(trailing.into_any_element());
        self
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    /// A disabled row is dimmed and cannot be picked.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Only for a row used on its own; a [`ChoiceList`] sets its own.
    pub fn id(mut self, id: impl Into<ElementId>) -> Self {
        self.id = Some(id.into());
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

impl RenderOnce for ChoiceRow {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let id = self.id.unwrap_or_else(|| ElementId::from("kit-choice-row"));
        let clickable = !self.disabled && self.on_click.is_some();
        // A row that can be picked takes Tab, then Enter or Space.
        let focus = clickable.then(|| {
            window
                .use_keyed_state(id.clone(), cx, |_, cx| cx.focus_handle().tab_stop(true))
                .read(cx)
                .clone()
        });
        let focus_visible = focus
            .as_ref()
            .is_some_and(|focus| focus.is_focused(window) && window.last_input_was_keyboard());
        let theme = cx.theme();
        let ring = theme.ring;
        let (selected, disabled) = (self.selected, self.disabled);
        let hover = theme.list_hover;
        let divided = self.divided;
        h_flex()
            .id(id)
            .test_support()
            .role(Role::RadioButton)
            .aria_label(self.title.clone())
            .aria_selected(selected)
            .w_full()
            .gap_3()
            .map(|this| {
                if divided {
                    // A setting row's padding; the radio alone shows the choice.
                    this.min_h(height::SETTING_ROW).px_4().py_2()
                } else {
                    this.px_2()
                        .py_1p5()
                        .rounded(theme.radius)
                        .when(selected, |this| this.bg(Tint::Subtle.of(theme.primary)))
                        .when(!selected && !disabled, |this| {
                            this.hover(move |style| style.bg(hover))
                        })
                }
            })
            .when(disabled, |this| this.opacity(Tint::Disabled.alpha()))
            .when(clickable, |this| this.cursor_pointer())
            .when_some(focus, |this, focus| this.track_focus(&focus))
            .when(focus_visible, |this| {
                this.relative().child(
                    div()
                        .absolute()
                        .inset_0()
                        .border_1()
                        .border_color(ring)
                        .rounded(theme.radius),
                )
            })
            .child(radio_mark(selected, false, cx))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(div().text_sm().truncate().child(self.title))
                    .when_some(self.description, |this, description| {
                        this.child(
                            div()
                                .text_xs()
                                .text_color(theme.muted_foreground)
                                .child(description),
                        )
                    }),
            )
            .when_some(self.trailing, |this, trailing| this.child(trailing))
            .when_some(self.on_click.filter(|_| !disabled), |this, handler| {
                let confirm = handler.clone();
                this.on_click(move |event, window, cx| handler(event, window, cx))
                    // In a dialog, Enter is its confirm action: the focused row takes it.
                    .on_action(move |_: &Confirm, window, cx| {
                        confirm(&ClickEvent::default(), window, cx)
                    })
            })
    }
}

/// [`ChoiceRow`]s with one selected index. `on_change` gets the index of the row picked;
/// the caller stores it and passes it back as `selected`.
///
/// Standalone, rows are rounded and the selected one is tinted. [`Self::divided`] lays them
/// out as the rows of a settings card instead (setting row padding, hairlines between, no
/// fills); put such a list in a [`crate::setting::SettingsGroup`] with
/// `GroupRow::bare`.
#[derive(IntoElement)]
pub struct ChoiceList {
    id: ElementId,
    rows: Vec<ChoiceRow>,
    selected: Option<usize>,
    divided: bool,
    on_change: Option<ChangeHandler>,
}

impl ChoiceList {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            rows: Vec::new(),
            selected: None,
            divided: false,
            on_change: None,
        }
    }

    pub fn row(mut self, row: ChoiceRow) -> Self {
        self.rows.push(row);
        self
    }

    /// The selected row, or `None`.
    pub fn selected(mut self, selected: impl Into<Option<usize>>) -> Self {
        self.selected = selected.into();
        self
    }

    /// Rows of a settings card: padded like setting rows, hairlines between, no fills.
    pub fn divided(mut self, divided: bool) -> Self {
        self.divided = divided;
        self
    }

    pub fn on_change(mut self, handler: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for ChoiceList {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let border = cx.theme().border;
        let Self {
            id,
            rows,
            selected,
            divided,
            on_change,
        } = self;
        v_flex()
            .id(id.clone())
            .w_full()
            .when(!divided, |this| this.gap_0p5())
            .children(rows.into_iter().enumerate().map(|(ix, mut row)| {
                row.divided = divided;
                let mut row = row
                    .id((id.clone(), format!("row-{ix}")))
                    .selected(selected == Some(ix));
                if let Some(on_change) = on_change.clone() {
                    row = row.on_click(move |_, window, cx| on_change(ix, window, cx));
                }
                div()
                    .w_full()
                    .when(divided && ix > 0, |this| {
                        this.border_t_1().border_color(border)
                    })
                    .child(row)
            }))
    }
}

/// Two or three cards side by side, each a title and a two-line hint; the selected one has
/// an accent border.
#[derive(IntoElement)]
pub struct RadioCards {
    id: ElementId,
    cards: Vec<(SharedString, SharedString)>,
    selected: Option<usize>,
    on_change: Option<ChangeHandler>,
}

impl RadioCards {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            cards: Vec::new(),
            selected: None,
            on_change: None,
        }
    }

    pub fn card(mut self, title: impl Into<SharedString>, hint: impl Into<SharedString>) -> Self {
        self.cards.push((title.into(), hint.into()));
        self
    }

    /// The selected card, or `None`.
    pub fn selected(mut self, selected: impl Into<Option<usize>>) -> Self {
        self.selected = selected.into();
        self
    }

    pub fn on_change(mut self, handler: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for RadioCards {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let Self {
            id,
            cards,
            selected,
            on_change,
        } = self;
        h_flex()
            .id(id.clone())
            .w_full()
            .gap_2()
            .items_stretch()
            .children(cards.into_iter().enumerate().map(|(ix, (title, hint))| {
                let on = selected == Some(ix);
                let hover = theme.list_hover;
                v_flex()
                    .id((id.clone(), format!("card-{ix}")))
                    .test_support()
                    .role(Role::RadioButton)
                    .aria_label(title.clone())
                    .aria_selected(on)
                    .flex_1()
                    .min_w_0()
                    .gap_1()
                    .p_3()
                    .rounded(theme.radius_lg)
                    .border_1()
                    .border_color(if on { theme.primary } else { theme.border })
                    .when(on, |this| this.bg(Tint::Subtle.of(theme.primary)))
                    .when(!on, |this| this.hover(move |style| style.bg(hover)))
                    .child(div().text_sm().font_medium().truncate().child(title))
                    .child(
                        div()
                            .text_xs()
                            .line_clamp(2)
                            .text_color(theme.muted_foreground)
                            .child(hint),
                    )
                    .when_some(on_change.clone(), |this, on_change| {
                        this.cursor_pointer()
                            .on_click(move |_, window, cx| on_change(ix, window, cx))
                    })
            }))
    }
}
