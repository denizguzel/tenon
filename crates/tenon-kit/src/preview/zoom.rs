//! `ZoomBar`: fit, 100%, in, out and the percentage.

use std::rc::Rc;

use gpui_kit::component::h_flex;
use gpui_kit::{
    App, ElementId, IntoElement, ParentElement as _, RenderOnce, SharedString, Styled as _, Window,
};

use crate::controls::{ActionButton, IconButton};
use crate::icons::Ph;

/// What the user asked of a [`ZoomBar`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZoomStep {
    /// The magnifier with a minus.
    Out,
    /// The magnifier with a plus.
    In,
    /// The middle button: from fit to 100%, and from any zoom back to fit.
    Toggle,
}

/// The texts of a [`ZoomBar`]; the app localizes them.
#[derive(Debug, Clone)]
pub struct ZoomLabels {
    /// The middle button while the picture is fitted ("Fit").
    pub fit: SharedString,
    pub zoom_in: SharedString,
    pub zoom_out: SharedString,
    /// The middle button's tooltip ("Toggle between fit and 100%").
    pub toggle: SharedString,
}

impl Default for ZoomLabels {
    fn default() -> Self {
        Self {
            fit: "Fit".into(),
            zoom_in: "Zoom in".into(),
            zoom_out: "Zoom out".into(),
            toggle: "Toggle between fit and 100%".into(),
        }
    }
}

/// `1.5` as `150%`.
pub fn percent_text(zoom: f32) -> String {
    format!("{:.0}%", zoom * 100.)
}

type StepHandler = Rc<dyn Fn(ZoomStep, &mut Window, &mut App)>;

/// Zoom out, the current zoom and zoom in, as ghost buttons. `zoom` is `None` while the
/// picture is fitted; the app keeps it and works out the next one.
#[derive(IntoElement)]
pub struct ZoomBar {
    id: ElementId,
    zoom: Option<f32>,
    labels: ZoomLabels,
    disabled: bool,
    on_change: Option<StepHandler>,
}

impl ZoomBar {
    pub fn new(id: impl Into<ElementId>, zoom: Option<f32>) -> Self {
        Self {
            id: id.into(),
            zoom,
            labels: ZoomLabels::default(),
            disabled: false,
            on_change: None,
        }
    }

    pub fn labels(mut self, labels: ZoomLabels) -> Self {
        self.labels = labels;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn on_change(
        mut self,
        handler: impl Fn(ZoomStep, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for ZoomBar {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let step = |step: ZoomStep| {
            let handler = self.on_change.clone();
            move |_: &gpui_kit::ClickEvent, window: &mut Window, cx: &mut App| {
                if let Some(handler) = &handler {
                    handler(step, window, cx);
                }
            }
        };
        let current = self
            .zoom
            .map_or_else(|| self.labels.fit.to_string(), percent_text);
        h_flex()
            .gap_0p5()
            .child(
                IconButton::new(
                    (self.id.clone(), "out"),
                    Ph::MagnifyingGlassMinus,
                    self.labels.zoom_out,
                )
                .disabled(self.disabled)
                .on_click(step(ZoomStep::Out)),
            )
            .child(
                ActionButton::ghost((self.id.clone(), "toggle"), current)
                    .xsmall()
                    .tooltip(self.labels.toggle)
                    .disabled(self.disabled)
                    .on_click(step(ZoomStep::Toggle)),
            )
            .child(
                IconButton::new(
                    (self.id, "in"),
                    Ph::MagnifyingGlassPlus,
                    self.labels.zoom_in,
                )
                .disabled(self.disabled)
                .on_click(step(ZoomStep::In)),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::percent_text;

    #[test]
    fn percentages() {
        assert_eq!(percent_text(1.), "100%");
        assert_eq!(percent_text(0.125), "12%");
        assert_eq!(percent_text(4.), "400%");
    }
}
