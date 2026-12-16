//! `MarkdownBody`: the look of a rendered Markdown document.

use gpui_kit::component::text::TextView;
use gpui_kit::{App, ElementId, IntoElement, RenderOnce, SharedString, Styled as _, Window};

/// A Markdown document drawn by gpui-kit's renderer with the preview's padding, selectable
/// text and full width. The app adds what is its own (picture lookup, HTML blocks) in
/// [`Self::configure`] and decides about scrolling.
#[derive(IntoElement)]
pub struct MarkdownBody {
    id: ElementId,
    text: SharedString,
    scrollable: bool,
    configure: Option<Box<dyn FnOnce(TextView) -> TextView>>,
}

impl MarkdownBody {
    pub fn new(id: impl Into<ElementId>, text: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            text: text.into(),
            scrollable: false,
            configure: None,
        }
    }

    /// The view scrolls itself (a single document in a pane); off when a parent scrolls it.
    pub fn scrollable(mut self, scrollable: bool) -> Self {
        self.scrollable = scrollable;
        self
    }

    /// Adjusts the renderer: `image_source`, block parsers and renderers.
    pub fn configure(mut self, configure: impl FnOnce(TextView) -> TextView + 'static) -> Self {
        self.configure = Some(Box::new(configure));
        self
    }
}

impl RenderOnce for MarkdownBody {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let view = TextView::markdown(self.id, self.text).selectable(true);
        let view = match self.configure {
            Some(configure) => configure(view),
            None => view,
        };
        view.scrollable(self.scrollable).w_full().px_6().py_4()
    }
}
