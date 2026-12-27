//! [`SettingRow`]: one setting in a group, with its control, value or link on the right.

use gpui_kit::base::actions::Confirm;
use gpui_kit::component::{ActiveTheme as _, Icon, h_flex, v_flex};
use std::rc::Rc;

use gpui_kit::{
    AnyElement, App, ClickEvent, Div, ElementId, InteractiveElement as _, IntoElement,
    ParentElement as _, Rems, RenderOnce, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, TestSupportExt as _, Window, div, prelude::FluentBuilder as _, relative, rems,
};

use super::highlight::marked;
use crate::foundations::Tint;
use crate::foundations::tokens::{height, icon, width};
use crate::icons::Ph;

/// The description under a title: plain text (also given to screen readers) or an element.
pub(super) enum Description {
    Text(SharedString),
    Element(AnyElement),
}

impl Description {
    pub(super) fn text(&self) -> Option<SharedString> {
        match self {
            Description::Text(text) => Some(text.clone()),
            Description::Element(_) => None,
        }
    }
}

/// A setting's title (with the matches of `query` marked) and its description under it.
pub(super) fn caption(
    title: SharedString,
    query: Option<&SharedString>,
    description: Option<Description>,
    cx: &App,
) -> Div {
    let muted = cx.theme().muted_foreground;
    v_flex()
        .min_w_0()
        .child(div().text_sm().child(marked(title, query, cx)))
        .when_some(description, |this, description| {
            this.child(
                div()
                    .text_xs()
                    .line_height(relative(1.35))
                    .text_color(muted)
                    .map(|this| match description {
                        Description::Text(text) => this.child(text),
                        Description::Element(element) => this.child(element),
                    }),
            )
        })
}

/// The narrowest a title column gets beside a control.
const TITLE_MIN: Rems = rems(9.);

type ClickHandler = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

/// One setting in a [`super::SettingsGroup`]: the title (`text_sm`) with an optional
/// description (`text_xs`, muted) under it, 38 px high (about 50 with a description), and
/// on the right either a control ([`Self::control`]), a muted value ([`Self::value`]), or
/// nothing. With [`Self::on_click`] the whole row is a link to a subpage: it shows a chevron
/// after the value, tints on hover and takes Enter and Space. With [`Self::on_toggle`] a row
/// whose control is a switch or checkbox flips it from anywhere on the row.
///
/// The title wraps; a long value is cut short with an ellipsis.
///
/// ```ignore
/// SettingRow::new("fetch", "Fetch automatically")
///     .control(select)
/// SettingRow::new("folders", "Source folders")
///     .description("The command palette lists the repositories in these folders.")
///     .value("3 folders")
///     .on_click(|_, window, cx| open_folders(window, cx))
/// ```
#[derive(IntoElement)]
pub struct SettingRow {
    id: ElementId,
    title: SharedString,
    description: Option<Description>,
    on_toggle: Option<ClickHandler>,
    control: Option<AnyElement>,
    value: Option<SharedString>,
    on_click: Option<ClickHandler>,
    disabled: bool,
    highlighted: bool,
    query: Option<SharedString>,
}

impl SettingRow {
    /// A row titled `title`; `id` must be unique on the page.
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            description: None,
            on_toggle: None,
            control: None,
            value: None,
            on_click: None,
            disabled: false,
            highlighted: false,
            query: None,
        }
    }

    /// One or more lines under the title saying what the setting does.
    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(Description::Text(description.into()));
        self
    }

    /// A description that is more than text: a [`crate::foundations::StatusDot`], a colored
    /// warning, a sentence with a [`crate::controls::Link`].
    pub fn rich_description(mut self, description: impl IntoElement) -> Self {
        self.description = Some(Description::Element(description.into_any_element()));
        self
    }

    /// Makes the row flip its on/off control: a click anywhere on the row (the title, the
    /// description, empty space) and Enter or Space on the focused row call `handler`, which
    /// must do what the control's own handler does. A click on the control itself only
    /// reaches the control, so nothing toggles twice. Give the row the switch or checkbox
    /// as its [`Self::control`].
    pub fn on_toggle(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_toggle = Some(Box::new(handler));
        self
    }

    /// The control on the right: a switch, a select, a segmented control, an input.
    pub fn control(mut self, control: impl IntoElement) -> Self {
        self.control = Some(control.into_any_element());
        self
    }

    /// The setting's current value, muted on the right; with [`Self::on_click`] the
    /// chevron follows it. Ignored when the row has a control.
    pub fn value(mut self, value: impl Into<SharedString>) -> Self {
        self.value = Some(value.into());
        self
    }

    /// Makes the row a link, usually to the setting's subpage.
    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Box::new(handler));
        self
    }

    /// Dims the row and ignores the mouse on it. Disable the control as well, so the
    /// keyboard cannot reach it either.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Tints the whole row, e.g. the setting a search result led to.
    pub fn highlighted(mut self, highlighted: bool) -> Self {
        self.highlighted = highlighted;
        self
    }

    /// Marks where `query` occurs in the title (ignoring case), for search results.
    pub fn highlight_matches(mut self, query: impl Into<SharedString>) -> Self {
        self.query = Some(query.into());
        self
    }
}

impl RenderOnce for SettingRow {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let toggle = self.on_toggle.is_some();
        let link = self.on_click.is_some();
        let on_click = self.on_click.or(self.on_toggle).map(Rc::new);
        let active = on_click.is_some() && !self.disabled;
        let focus = active.then(|| {
            window
                .use_keyed_state(self.id.clone(), cx, |_, cx| {
                    cx.focus_handle().tab_stop(true)
                })
                .read(cx)
                .clone()
        });
        let focus_visible = focus
            .as_ref()
            .is_some_and(|focus| focus.is_focused(window) && window.last_input_was_keyboard());

        let theme = cx.theme();
        let (muted, hover, tint, ring, radius) = (
            theme.muted_foreground,
            theme.list_hover,
            theme.list_active,
            theme.ring,
            theme.radius,
        );
        let description_text = self.description.as_ref().and_then(Description::text);
        let aria_description = self.value.clone().or(description_text);

        let trailing = match (self.control, self.value, link) {
            (Some(control), _, _) => Some(
                div()
                    .id("setting-control")
                    .relative()
                    .flex_none()
                    .ml_auto()
                    // The control keeps its clicks, so the row's toggle does not run too.
                    .when(toggle, |this| {
                        this.on_click(|_, _, cx| cx.stop_propagation())
                    })
                    .child(control)
                    // A disabled row ignores the mouse on its control too.
                    .when(self.disabled, |this| {
                        this.child(div().absolute().inset_0().occlude())
                    })
                    .into_any_element(),
            ),
            (None, value, link) if value.is_some() || link => Some(
                h_flex()
                    .flex_none()
                    .gap_1p5()
                    .text_sm()
                    .text_color(muted)
                    .when_some(value, |this, value| {
                        this.child(div().max_w(width::SETTING_VALUE).truncate().child(value))
                    })
                    .when(link, |this| {
                        this.child(
                            Icon::new(Ph::CaretRight)
                                .size(icon::SMALL)
                                .text_color(muted),
                        )
                    })
                    .into_any_element(),
            ),
            _ => None,
        };

        h_flex()
            .id(self.id)
            .test_support()
            .role(if on_click.is_some() {
                Role::Button
            } else {
                Role::Group
            })
            .aria_label(self.title.clone())
            .when_some(aria_description, |this, text| this.aria_description(text))
            .relative()
            .w_full()
            .min_h(height::SETTING_ROW)
            .px_2()
            .py_1()
            .gap_x_3p5()
            .gap_y_1()
            // A control too wide for what is left beside the title goes under it, rather
            // than squeezing the title into a column of letters.
            .flex_wrap()
            .rounded(radius)
            .when(self.highlighted, |this| this.bg(tint))
            .when(self.disabled, |this| this.opacity(Tint::Disabled.alpha()))
            .child(
                caption(self.title, self.query.as_ref(), self.description, cx)
                    .flex_1()
                    .min_w(TITLE_MIN),
            )
            .children(trailing)
            .when_some(focus, |this, focus| this.track_focus(&focus))
            .when_some(on_click.filter(|_| active), |this, on_click| {
                this.cursor_pointer()
                    .hover(move |this| this.bg(hover))
                    // A click must not move the keyboard focus, as with buttons.
                    .on_any_mouse_down(|_, window, _| window.prevent_default())
                    .on_click({
                        let on_click = on_click.clone();
                        move |event, window, cx| on_click(event, window, cx)
                    })
                    // In a dialog, Enter is its confirm action: the focused row takes it.
                    .on_action(move |_: &Confirm, window, cx| {
                        on_click(&ClickEvent::default(), window, cx)
                    })
            })
            .when(focus_visible, |this| {
                this.child(
                    div()
                        .absolute()
                        .inset_0()
                        .border_1()
                        .border_color(ring)
                        .rounded(radius),
                )
            })
    }
}
