//! `VirtualList`: a long single-column list.

use std::ops::Range;
use std::rc::Rc;

use gpui_kit::component::scroll::Scrollbar;
use gpui_kit::{
    AbsoluteLength, AnyElement, App, ElementId, IntoElement, ParentElement as _, RenderOnce,
    SharedString, Styled as _, UniformListScrollHandle, Window, div, uniform_list,
};

use crate::foundations::tokens::height;

type RenderRows = Rc<dyn Fn(Range<usize>, &mut Window, &mut App) -> Vec<AnyElement>>;

/// A thin wrapper over `uniform_list` with the kit's scrollbar: `count` rows of one fixed
/// `row_height`, of which `render` makes only the ones in view. The height is a parameter
/// because History's graph rows keep their own and code rows follow the code font size in
/// pixels; the default is [`height::ROW`]. Rows are the
/// caller's elements (usually [`crate::list::ListRow`]s); the list does not select or focus.
/// Without `.scroll` the list keeps its own scroll position while it stays on screen.
#[derive(IntoElement)]
pub struct VirtualList {
    id: ElementId,
    count: usize,
    row_height: AbsoluteLength,
    render: RenderRows,
    scroll: Option<UniformListScrollHandle>,
}

impl VirtualList {
    /// `render` gets the range of rows in view and returns one element per row.
    pub fn new(
        id: impl Into<ElementId>,
        count: usize,
        render: impl Fn(Range<usize>, &mut Window, &mut App) -> Vec<AnyElement> + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            count,
            row_height: height::ROW.into(),
            render: Rc::new(render),
            scroll: None,
        }
    }

    /// The height every row has (rows are wrapped in a box of exactly this height): rems
    /// (`height::COMMIT_ROW`) or pixels, which code rows need, since their height follows
    /// the code font size (`CodeMetrics::line_height`).
    pub fn row_height(mut self, row_height: impl Into<AbsoluteLength>) -> Self {
        self.row_height = row_height.into();
        self
    }

    /// Tracks scrolling in `handle`, so the owner can scroll to a row or keep the position.
    pub fn scroll(mut self, handle: &UniformListScrollHandle) -> Self {
        self.scroll = Some(handle.clone());
        self
    }
}

impl RenderOnce for VirtualList {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let handle = self.scroll.unwrap_or_else(|| {
            let key = SharedString::from(format!("{}-scroll", self.id));
            window
                .use_keyed_state(key, cx, |_, _| UniformListScrollHandle::new())
                .read(cx)
                .clone()
        });
        let render = self.render;
        let row_height = self.row_height;
        let list = uniform_list(self.id, self.count, move |range, window, cx| {
            render(range, window, cx)
                .into_iter()
                .map(|row| div().w_full().h(row_height).child(row).into_any_element())
                .collect::<Vec<_>>()
        })
        .track_scroll(&handle)
        .size_full();
        div()
            .relative()
            .size_full()
            .min_h_0()
            .child(list)
            .child(Scrollbar::vertical(&handle))
    }
}
