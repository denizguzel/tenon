//! The frame around a file's diff or preview: a bar with the switch between the changes and
//! the preview, a band of facts or pictures over the body, and before/after columns.

use gpui_kit::component::{ActiveTheme as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::{
    AnyElement, App, ElementId, InteractiveElement as _, IntoElement, ParentElement as _,
    RenderOnce, Role, SharedString, StatefulInteractiveElement as _, Styled as _,
    TestSupportExt as _, Window, div, prelude::FluentBuilder as _,
};

use super::tokens::PICTURE_BAND;

/// A pane of code or a preview: from the top, an optional `bar` (a segmented switch:
/// Changes | Preview | Before and after), `band`s (facts about the file, one line each:
/// its mode, link target, Git LFS), an optional `pictures` band of fixed height (an SVG
/// over its text), then the body filling the rest. Each part above the body has a
/// hairline below it. [`CodeFrame::bordered`] draws it as a card (a dialog's content).
#[derive(IntoElement)]
pub struct CodeFrame {
    id: ElementId,
    bar: Option<AnyElement>,
    bands: Vec<AnyElement>,
    pictures: Option<AnyElement>,
    body: Option<AnyElement>,
    bordered: bool,
}

impl CodeFrame {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            bar: None,
            bands: Vec::new(),
            pictures: None,
            body: None,
            bordered: false,
        }
    }

    /// The switch row at the top.
    pub fn bar(mut self, bar: impl IntoElement) -> Self {
        self.bar = Some(bar.into_any_element());
        self
    }

    /// One line of the facts band (`text_sm`).
    pub fn band(mut self, line: impl IntoElement) -> Self {
        self.bands.push(line.into_any_element());
        self
    }

    /// A band of pictures above the body.
    pub fn pictures(mut self, pictures: impl IntoElement) -> Self {
        self.pictures = Some(pictures.into_any_element());
        self
    }

    /// The diff, the code or the preview.
    pub fn body(mut self, body: impl IntoElement) -> Self {
        self.body = Some(body.into_any_element());
        self
    }

    /// A hairline frame with the control radius around it all.
    pub fn bordered(mut self, bordered: bool) -> Self {
        self.bordered = bordered;
        self
    }
}

impl RenderOnce for CodeFrame {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let border = theme.border;
        v_flex()
            .id(self.id)
            .test_support()
            .role(Role::Group)
            .size_full()
            .min_h_0()
            .bg(theme.background)
            .when(self.bordered, |this| {
                this.border_1()
                    .border_color(border)
                    .rounded(theme.radius)
                    .overflow_hidden()
            })
            .when_some(self.bar, |this, bar| {
                this.child(
                    h_flex()
                        .flex_none()
                        .px_3()
                        .py_1()
                        .border_b_1()
                        .border_color(border)
                        .child(bar),
                )
            })
            .when(!self.bands.is_empty(), |this| {
                this.child(
                    v_flex()
                        .flex_none()
                        .px_4()
                        .py_2()
                        .gap_1p5()
                        .border_b_1()
                        .border_color(border)
                        .text_sm()
                        .children(self.bands),
                )
            })
            .when_some(self.pictures, |this, pictures| {
                this.child(
                    div()
                        .flex_none()
                        .h(PICTURE_BAND)
                        .border_b_1()
                        .border_color(border)
                        .child(pictures),
                )
            })
            .child(v_flex().flex_1().min_h_0().size_full().children(self.body))
    }
}

/// Two versions side by side (a rendered document before and after): each column has its
/// label above it (`text_xs`, medium, muted) and a hairline between them.
#[derive(IntoElement)]
pub struct BeforeAfter {
    id: ElementId,
    columns: Vec<(SharedString, AnyElement)>,
}

impl BeforeAfter {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            columns: Vec::new(),
        }
    }

    /// A column, left to right ("Before", then "After").
    pub fn column(mut self, label: impl Into<SharedString>, content: impl IntoElement) -> Self {
        self.columns
            .push((label.into(), content.into_any_element()));
        self
    }
}

impl RenderOnce for BeforeAfter {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let (border, muted) = (theme.border, theme.muted_foreground);
        h_flex()
            .id(self.id)
            .test_support()
            .role(Role::Group)
            .size_full()
            .min_h_0()
            .items_start()
            .children(
                self.columns
                    .into_iter()
                    .enumerate()
                    .map(|(ix, (label, content))| {
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .when(ix > 0, |this| this.border_l_1().border_color(border))
                            .child(
                                div()
                                    .flex_none()
                                    .px_6()
                                    .pt_3()
                                    .text_xs()
                                    .font_medium()
                                    .text_color(muted)
                                    .child(label),
                            )
                            .child(div().relative().flex_1().min_h_0().child(content))
                    }),
            )
    }
}
