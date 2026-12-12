//! Markdown documents rendered: the new version, or both versions next to each other,
//! with the pictures they link to loaded from the working tree.

use std::cell::Cell;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::component::{ActiveTheme as _, h_flex, scroll::Scrollbar, text::TextView, v_flex};
use gpui_kit::{
    AnyElement, App, ImageSource, InteractiveElement as _, IntoElement, ParentElement as _, Pixels,
    Resource, ScrollHandle, SharedString, StatefulInteractiveElement as _, Styled as _, canvas,
    div, point, px,
};
use tenon_model::{DiffSides, FileDiff};

use crate::i18n::fl;
use crate::preview::markdown::{MAX_RENDERED_BYTES, PictureLink, picture_link};
use crate::settings::PreviewMode;

/// Both versions of a changed Markdown document; a version is missing when the file was
/// added or deleted, or is too large to render.
pub(crate) struct MarkdownPreview {
    path: String,
    /// The repository as opened, where linked pictures are looked up.
    root: String,
    old: Option<SharedString>,
    new: Option<SharedString>,
}

/// A Markdown preview on screen. Before and after scroll together: the scroll positions
/// live here, so a refresh of the same file keeps them.
pub(crate) struct MarkdownView {
    preview: MarkdownPreview,
    old_scroll: ScrollHandle,
    new_scroll: ScrollHandle,
    /// The vertical offsets last seen, old and new, to tell which side was scrolled.
    seen: Rc<Cell<(Pixels, Pixels)>>,
}

impl MarkdownView {
    /// Shows `preview`, of a file in the repository at `root`. `previous`, the Markdown
    /// view on screen, hands over its scroll positions when it shows the same file.
    pub(super) fn new(
        mut preview: MarkdownPreview,
        root: &str,
        previous: Option<&MarkdownView>,
    ) -> Self {
        root.clone_into(&mut preview.root);
        match previous.filter(|previous| previous.preview.path == preview.path) {
            Some(previous) => Self {
                preview,
                old_scroll: previous.old_scroll.clone(),
                new_scroll: previous.new_scroll.clone(),
                seen: Rc::clone(&previous.seen),
            },
            None => Self {
                preview,
                old_scroll: ScrollHandle::new(),
                new_scroll: ScrollHandle::new(),
                seen: Rc::default(),
            },
        }
    }
}

/// The two versions of `diff`'s document. Runs on a background thread.
pub(super) fn load(diff: &FileDiff, sides: DiffSides) -> Option<MarkdownPreview> {
    let text = |bytes: Option<Vec<u8>>| {
        bytes
            .filter(|bytes| bytes.len() <= MAX_RENDERED_BYTES)
            .map(|bytes| SharedString::from(String::from_utf8_lossy(&bytes).into_owned()))
    };
    let preview = MarkdownPreview {
        path: diff.path.clone(),
        root: String::new(),
        old: text(sides.old),
        new: text(sides.new),
    };
    (preview.old.is_some() || preview.new.is_some()).then_some(preview)
}

/// The document's pane: its text diff, or its rendered versions.
pub(super) fn with_diff(view: &MarkdownView, diff: AnyElement, cx: &App) -> AnyElement {
    let preview = &view.preview;
    let both = preview.old.is_some() && preview.new.is_some();
    let mode = super::mode(both, cx);
    let body = match mode {
        PreviewMode::Changes => diff,
        PreviewMode::Preview => {
            let text = preview
                .new
                .clone()
                .or_else(|| preview.old.clone())
                .unwrap_or_default();
            div()
                .size_full()
                .child(document(preview, "markdown-new", text).scrollable(true))
                .into_any_element()
        }
        PreviewMode::BeforeAfter => {
            let theme = cx.theme();
            let column = |label: String,
                          id: &'static str,
                          text: &Option<SharedString>,
                          scroll: &ScrollHandle| {
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .child(
                        div()
                            .flex_none()
                            .px_6()
                            .pt_3()
                            .text_xs()
                            .font_weight(gpui_kit::FontWeight::MEDIUM)
                            .text_color(theme.muted_foreground)
                            .child(label),
                    )
                    .child(
                        div()
                            .relative()
                            .flex_1()
                            .min_h_0()
                            .child(
                                div()
                                    .id(id)
                                    .size_full()
                                    .overflow_y_scroll()
                                    .track_scroll(scroll)
                                    .child(document(preview, id, text.clone().unwrap_or_default())),
                            )
                            .child(Scrollbar::vertical(scroll)),
                    )
            };
            h_flex()
                .size_full()
                .relative()
                .child(column(
                    fl!("image-before"),
                    "markdown-old",
                    &preview.old,
                    &view.old_scroll,
                ))
                .child(div().w(px(1.)).h_full().bg(theme.border))
                .child(column(
                    fl!("image-after"),
                    "markdown-new",
                    &preview.new,
                    &view.new_scroll,
                ))
                .child(scroll_together(view))
                .into_any_element()
        }
    };
    let mut modes = vec![
        (PreviewMode::Changes, fl!("preview-changes")),
        (PreviewMode::Preview, fl!("preview-rendered")),
    ];
    if both {
        modes.push((PreviewMode::BeforeAfter, fl!("preview-before-after")));
    }
    super::pane(mode, &modes, body, cx)
}

/// Keeps before and after at the same place: when one side has scrolled since the last
/// frame, the other follows to the same share of its length (the versions differ in
/// length, so their offsets cannot simply be copied).
fn scroll_together(view: &MarkdownView) -> AnyElement {
    let (old, new) = (view.old_scroll.clone(), view.new_scroll.clone());
    let seen = Rc::clone(&view.seen);
    canvas(
        move |_, window, _| {
            let (seen_old, seen_new) = seen.get();
            let (old_y, new_y) = (old.offset().y, new.offset().y);
            let follow = |from: &ScrollHandle, to: &ScrollHandle| {
                let from_max = from.max_offset().y;
                let share = if from_max > px(0.) {
                    (-from.offset().y / from_max).clamp(0., 1.)
                } else {
                    0.
                };
                let y = -(to.max_offset().y * share);
                to.set_offset(point(to.offset().x, y));
                y
            };
            if old_y != seen_old {
                let new_y = follow(&old, &new);
                seen.set((old_y, new_y));
                window.request_animation_frame();
            } else if new_y != seen_new {
                let old_y = follow(&new, &old);
                seen.set((old_y, new_y));
                window.request_animation_frame();
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .size_0()
    .into_any_element()
}

/// One version of the document, rendered, with its pictures from the working tree.
fn document(preview: &MarkdownPreview, id: &'static str, text: SharedString) -> TextView {
    let root = preview.root.clone();
    let file = preview.path.clone();
    TextView::markdown(id, text)
        .selectable(true)
        .image_source(move |uri| {
            let link = uri.to_string();
            let resource = match picture_link(&root, &file, &link) {
                Some(PictureLink::File(path)) => Resource::Path(Arc::from(path.as_path())),
                Some(PictureLink::Uri(uri)) => Resource::Uri(uri.into()),
                // Not followed; an empty path fails to load.
                None => Resource::Path(Arc::from(Path::new(""))),
            };
            ImageSource::Resource(resource)
        })
        .w_full()
        .px_6()
        .py_4()
}
