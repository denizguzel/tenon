use gpui_kit::component::{ActiveTheme as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::{
    App, ClickEvent, ElementId, InteractiveElement as _, IntoElement, ParentElement as _,
    RenderOnce, Role, SharedString, StatefulInteractiveElement as _, Styled as _,
    TestSupportExt as _, Window, div, prelude::FluentBuilder as _,
};

use super::loading::{ProgressBar, clamp_fraction};
use crate::controls::ActionButton;

type Handler = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// A running task: a title, a quieter detail (the repository, the step, the speed), the
/// percent when known, a bar and a Cancel. Used in the task list, the fetch, pull and push
/// dialogs and the update download.
#[derive(IntoElement)]
pub struct TaskProgress {
    id: ElementId,
    title: SharedString,
    detail: Option<SharedString>,
    fraction: Option<f32>,
    percent_text: Option<SharedString>,
    cancel: Option<(SharedString, Handler)>,
}

impl TaskProgress {
    /// Indeterminate until [`Self::fraction`] is set.
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            detail: None,
            fraction: None,
            percent_text: None,
            cancel: None,
        }
    }

    pub fn detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    /// `0.0..=1.0`, `None` while unknown.
    pub fn fraction(mut self, fraction: Option<f32>) -> Self {
        self.fraction = fraction.and_then(clamp_fraction);
        self
    }

    /// The localized "42%" on the right; the caller formats it (the kit has no i18n).
    pub fn percent_text(mut self, text: impl Into<SharedString>) -> Self {
        self.percent_text = Some(text.into());
        self
    }

    /// Shows a small Cancel button reading `label`.
    pub fn on_cancel(
        mut self,
        label: impl Into<SharedString>,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.cancel = Some((label.into(), Box::new(handler)));
        self
    }
}

impl RenderOnce for TaskProgress {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let id = self.id.clone();
        v_flex()
            .id(self.id)
            .test_support()
            .role(Role::Group)
            .aria_label(self.title.clone())
            .w_full()
            .gap_1p5()
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .gap_2()
                    .text_sm()
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(div().truncate().font_medium().child(self.title))
                            .when_some(self.detail, |col, detail| {
                                col.child(
                                    div()
                                        .truncate()
                                        .text_xs()
                                        .text_color(theme.muted_foreground)
                                        .child(detail),
                                )
                            }),
                    )
                    .when_some(self.percent_text, |row, text| {
                        row.child(
                            div()
                                .flex_none()
                                .text_xs()
                                .text_color(theme.muted_foreground)
                                .child(text),
                        )
                    })
                    .when_some(self.cancel, |row, (label, handler)| {
                        row.child(
                            ActionButton::ghost((id.clone(), "cancel"), label)
                                .small()
                                .on_click(move |event, window, cx| handler(event, window, cx)),
                        )
                    }),
            )
            .child(ProgressBar::new((id, "bar")).maybe_fraction(self.fraction))
    }
}
