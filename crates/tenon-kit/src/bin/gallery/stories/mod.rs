//! The stories: one page per component (or group of small ones), showing every state.
//!
//! Each area of the kit has one file here with a `stories()` function, owned by whoever
//! owns that area; [`all`] puts them together. A story is plain data ([`Story`]); its
//! `build` makes the view the gallery shows on the right. Stateless stories render from a
//! function through [`stateless`]; stories with state (inputs, toggles) build an entity of
//! their own and return it as an `AnyView`.
//!
//! Page layout: [`specimen`] blocks (title, description, content), and [`variants`] grids
//! that label each variant or state.
//!
//! ```ignore
//! pub(crate) fn stories() -> Vec<Story> {
//!     vec![Story {
//!         id: "controls.button",
//!         section: "Controls",
//!         title: "Button",
//!         build: |_, cx| stateless(buttons, cx),
//!     }]
//! }
//!
//! fn buttons(_: &mut Window, _: &mut App) -> AnyElement {
//!     specimen(
//!         "Presets",
//!         "Primary for the one action a view is about; ghost in toolbars.",
//!         variants()
//!             .variant("Primary", Button::new("primary").primary().label("Commit"))
//!             .variant("Disabled", Button::new("disabled").label("Commit").disabled(true)),
//!     )
//!     .into_any_element()
//! }
//! ```

pub(crate) mod chrome;
pub(crate) mod code;
pub(crate) mod controls;
pub(crate) mod dialog;
pub(crate) mod feedback;
pub(crate) mod form;
pub(crate) mod foundations;
pub(crate) mod git;
pub(crate) mod layout;
pub(crate) mod list;
pub(crate) mod menu;
pub(crate) mod navigation;
pub(crate) mod preferences;
pub(crate) mod preview;
pub(crate) mod setting;
pub(crate) mod table;
pub(crate) mod tree;

use gpui_kit::component::{ActiveTheme as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::{
    AnyElement, AnyView, App, AppContext as _, Context, IntoElement, ParentElement, Render,
    RenderOnce, SharedString, Styled as _, Window, div, prelude::FluentBuilder as _, rems,
};

/// One page of the gallery.
#[derive(Clone, Copy)]
pub(crate) struct Story {
    /// Unique and stable, `<area>.<name>` such as `controls.button`; `--story` takes it.
    pub(crate) id: &'static str,
    /// The heading the story is listed under, usually the area's name ("Controls").
    pub(crate) section: &'static str,
    /// The name in the list and above the page.
    pub(crate) title: &'static str,
    /// Makes the page's view; called each time the story is opened.
    pub(crate) build: fn(&mut Window, &mut App) -> AnyView,
}

/// Every story, area by area, in the order the gallery lists them.
pub(crate) fn all() -> Vec<Story> {
    let mut stories = Vec::new();
    stories.extend(foundations::stories());
    stories.extend(controls::stories());
    stories.extend(setting::stories());
    stories.extend(navigation::stories());
    stories.extend(feedback::stories());
    stories.extend(list::stories());
    stories.extend(dialog::stories());
    stories.extend(layout::stories());
    stories.extend(form::stories());
    stories.extend(chrome::stories());
    stories.extend(menu::stories());
    stories.extend(tree::stories());
    stories.extend(git::stories());
    stories.extend(code::stories());
    stories.extend(table::stories());
    stories.extend(preview::stories());
    stories.extend(preferences::stories());
    stories
}

/// A view that renders `render` every time it is drawn: a story without state of its own.
/// Use it from a non-capturing closure: `build: |_, cx| stateless(my_page, cx)`.
pub(crate) fn stateless(render: fn(&mut Window, &mut App) -> AnyElement, cx: &mut App) -> AnyView {
    cx.new(|_| Stateless { render }).into()
}

struct Stateless {
    render: fn(&mut Window, &mut App) -> AnyElement,
}

impl Render for Stateless {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        (self.render)(window, cx)
    }
}

/// A placeholder page for an area that has no stories yet.
pub(crate) fn coming_soon(_: &mut Window, _: &mut App) -> AnyElement {
    specimen("Coming soon", "This area has no components yet.", div()).into_any_element()
}

/// A block of a story page: a title, a line saying what it shows, and the content.
pub(crate) fn specimen(
    title: impl Into<SharedString>,
    description: impl Into<SharedString>,
    content: impl IntoElement,
) -> Specimen {
    Specimen {
        title: title.into(),
        description: description.into(),
        content: content.into_any_element(),
    }
}

/// See [`specimen`].
#[derive(IntoElement)]
pub(crate) struct Specimen {
    title: SharedString,
    description: SharedString,
    content: AnyElement,
}

impl RenderOnce for Specimen {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        v_flex()
            .w_full()
            .gap_3()
            .pb_8()
            .child(
                v_flex()
                    .gap_0p5()
                    .child(div().text_base().font_semibold().child(self.title))
                    .when(!self.description.is_empty(), |this| {
                        this.child(
                            div()
                                .text_sm()
                                .text_color(theme.muted_foreground)
                                .child(self.description),
                        )
                    }),
            )
            .child(self.content)
    }
}

/// A grid of labeled variants or states (Default, Hover, Selected, Disabled, …).
pub(crate) fn variants() -> Variants {
    Variants {
        columns: None,
        items: Vec::new(),
    }
}

/// See [`variants`].
#[derive(IntoElement)]
pub(crate) struct Variants {
    columns: Option<usize>,
    items: Vec<(SharedString, AnyElement)>,
}

impl Variants {
    /// Adds a cell: `content` with `label` under it.
    pub(crate) fn variant(
        mut self,
        label: impl Into<SharedString>,
        content: impl IntoElement,
    ) -> Self {
        self.items.push((label.into(), content.into_any_element()));
        self
    }

    /// Lays the cells out in `columns` equal columns instead of wrapping them by width.
    pub(crate) fn columns(mut self, columns: usize) -> Self {
        self.columns = Some(columns.max(1));
        self
    }
}

impl RenderOnce for Variants {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let (border, muted, background, radius) = (
            theme.border,
            theme.muted_foreground,
            theme.background,
            theme.radius_lg,
        );
        let cell = move |label: SharedString, content: AnyElement, fill: bool| {
            v_flex()
                .gap_2()
                .p_3()
                .map(|this| {
                    if fill {
                        this.w_full()
                    } else {
                        this.min_w(rems(10.))
                    }
                })
                .rounded(radius)
                .border_1()
                .border_color(border)
                .bg(background)
                .child(h_flex().min_h(rems(2.)).items_center().child(content))
                .child(
                    div()
                        .w_full()
                        .truncate()
                        .text_xs()
                        .text_color(muted)
                        .child(label),
                )
        };
        match self.columns {
            Some(columns) => {
                let mut rows = v_flex().w_full().gap_3();
                let mut items = self.items.into_iter().peekable();
                while items.peek().is_some() {
                    let mut row = h_flex().w_full().gap_3().items_start();
                    for _ in 0..columns {
                        row = match items.next() {
                            Some((label, content)) => row
                                .child(div().flex_1().min_w_0().child(cell(label, content, true))),
                            None => row.child(div().flex_1()),
                        };
                    }
                    rows = rows.child(row);
                }
                rows.into_any_element()
            }
            None => h_flex()
                .w_full()
                .flex_wrap()
                .gap_3()
                .items_start()
                .children(
                    self.items
                        .into_iter()
                        .map(|(label, content)| cell(label, content, false)),
                )
                .into_any_element(),
        }
    }
}
