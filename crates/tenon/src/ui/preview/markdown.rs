//! Markdown documents rendered: the new version, or both versions next to each other,
//! with the pictures they link to loaded from the working tree or the web.

use std::cell::Cell;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::component::text::{MarkdownNode, TextView, markdown_ast};
use gpui_kit::component::{ActiveTheme as _, h_flex, scroll::Scrollbar, v_flex};
use gpui_kit::{
    AnyElement, App, Asset, DefiniteLength, FontWeight, ImageAssetLoader, ImageCacheError,
    ImageSource, InteractiveElement as _, IntoElement, ObjectFit, ParentElement as _, Pixels,
    Resource, ScrollHandle, SharedString, StatefulInteractiveElement as _, Styled as _,
    StyledImage as _, canvas, div, img, point, prelude::FluentBuilder as _, px, relative, rems,
};
use tenon_model::{DiffSides, FileDiff};

use crate::i18n::fl;
use crate::preview::html::{self, Align, Block, Inline, Length, Picture};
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

/// The name of the HTML blocks Tenon draws itself (see [`crate::preview::html`]).
const HTML_BLOCK: &str = "tenon-html";

/// One version of the document, rendered, with its pictures from the working tree or
/// the web.
fn document(preview: &MarkdownPreview, id: &'static str, text: SharedString) -> TextView {
    let pictures = Pictures {
        root: preview.root.as_str().into(),
        file: preview.path.as_str().into(),
    };
    TextView::markdown(id, text)
        .selectable(true)
        .image_source({
            let pictures = pictures.clone();
            move |uri| pictures.source(uri.as_ref())
        })
        .markdown_block_parser(|node, _| {
            let markdown_ast::Node::Html(html) = node else {
                return None;
            };
            let blocks = html::blocks_with_pictures(&html.value)?;
            let text = plain_text(&blocks);
            Some(MarkdownNode::new(HTML_BLOCK, blocks).text(text))
        })
        .markdown_block_renderer(HTML_BLOCK, move |node, _, cx| {
            let blocks = node.data::<Vec<Block>>().map_or(&[][..], Vec::as_slice);
            html_blocks(blocks, &pictures, cx)
        })
        .w_full()
        .px_6()
        .py_4()
}

/// Where the pictures of a document are looked up.
#[derive(Clone)]
struct Pictures {
    root: Arc<str>,
    file: Arc<str>,
}

impl Pictures {
    fn source(&self, link: &str) -> ImageSource {
        let resource = match picture_link(&self.root, &self.file, link) {
            Some(PictureLink::File(path)) => Resource::Path(Arc::from(path.as_path())),
            Some(PictureLink::Uri(uri)) if uri.starts_with("https://") => return web_picture(uri),
            Some(PictureLink::Uri(uri)) => Resource::Uri(uri.into()),
            // Not followed; an empty path fails to load.
            None => Resource::Path(Arc::from(Path::new(""))),
        };
        ImageSource::Resource(resource)
    }
}

/// A picture on the web, downloaded through the system's curl (GPUI has no HTTP client
/// here) into the cache, then loaded like a file.
fn web_picture(url: String) -> ImageSource {
    let url = SharedString::from(url);
    ImageSource::Custom(Arc::new(move |window, cx| {
        match window.use_asset::<WebPicture>(&url, cx)? {
            Ok(path) => window.use_asset::<ImageAssetLoader>(&Resource::Path(path), cx),
            Err(err) => Some(Err(ImageCacheError::Asset(err))),
        }
    }))
}

/// Downloads a picture; the asset cache keeps the result for the session.
enum WebPicture {}

impl Asset for WebPicture {
    type Source = SharedString;
    type Output = Result<Arc<Path>, SharedString>;

    // An `async fn` would borrow the `App` for as long as the download runs.
    #[allow(clippy::manual_async_fn)]
    fn load(url: SharedString, _: &mut App) -> impl Future<Output = Self::Output> + Send + 'static {
        async move {
            crate::preview::markdown::download_picture(&url)
                .map(|path| Arc::from(path.as_path()))
                .map_err(|err| {
                    tracing::warn!("picture {url}: {err}");
                    SharedString::from(err)
                })
        }
    }
}

/// The text of `blocks`, for copying and screen readers.
fn plain_text(blocks: &[Block]) -> String {
    let mut out = String::new();
    for block in blocks {
        if !out.is_empty() {
            out.push_str("\n\n");
        }
        for inline in &block.content {
            match inline {
                Inline::Text { text, .. } => out.push_str(text),
                Inline::Picture(picture) => out.push_str(&picture.alt),
                Inline::Break => out.push('\n'),
            }
        }
    }
    out
}

/// HTML blocks with pictures, drawn as a browser lines them up: pictures and text share
/// lines, which wrap and follow the block's `align`.
fn html_blocks(blocks: &[Block], pictures: &Pictures, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let dark = theme.is_dark();
    let mut picture_id = 0;
    v_flex()
        .w_full()
        .gap_3()
        .children(blocks.iter().map(|block| {
            let lines = block
                .content
                .split(|inline| matches!(inline, Inline::Break))
                .map(|line| {
                    h_flex()
                        .w_full()
                        .flex_wrap()
                        .items_center()
                        .map(|this| match block.align {
                            Align::Left => this.justify_start(),
                            Align::Center => this.justify_center(),
                            Align::Right => this.justify_end(),
                        })
                        .children(line.iter().map(|inline| match inline {
                            Inline::Text { text, .. } if text.trim().is_empty() => {
                                div().w(rems(0.3)).into_any_element()
                            }
                            Inline::Text {
                                text,
                                bold,
                                italic,
                                link,
                            } => {
                                let url = link.clone().filter(|url| opens(url));
                                let text = div()
                                    .when(*bold, |this| this.font_weight(FontWeight::BOLD))
                                    .when(*italic, |this| this.italic())
                                    .when(link.is_some(), |this| this.text_color(theme.link))
                                    .child(text.clone());
                                match url {
                                    Some(url) => {
                                        picture_id += 1;
                                        text.id(("html-link", picture_id))
                                            .cursor_pointer()
                                            .hover(|this| this.underline())
                                            .on_click(move |_, _, cx| cx.open_url(&url))
                                            .into_any_element()
                                    }
                                    None => text.into_any_element(),
                                }
                            }
                            Inline::Picture(picture) => {
                                picture_id += 1;
                                html_picture(picture, picture_id, pictures, dark, cx)
                            }
                            Inline::Break => div().into_any_element(),
                        }))
                });
            v_flex()
                .w_full()
                .map(|this| match block.heading {
                    Some(1) => this.text_3xl().font_weight(FontWeight::SEMIBOLD),
                    Some(2) => this.text_2xl().font_weight(FontWeight::SEMIBOLD),
                    Some(3) => this.text_xl().font_weight(FontWeight::SEMIBOLD),
                    Some(_) => this.text_lg().font_weight(FontWeight::SEMIBOLD),
                    None => this,
                })
                .children(lines)
        }))
        .into_any_element()
}

/// Whether clicking a link should open it: web and mail addresses only, not paths in the
/// repository or anchors.
fn opens(url: &str) -> bool {
    ["https://", "http://", "mailto:"]
        .iter()
        .any(|scheme| url.starts_with(scheme))
}

fn html_picture(
    picture: &Picture,
    id: usize,
    pictures: &Pictures,
    dark: bool,
    cx: &App,
) -> AnyElement {
    let alt = picture.alt.clone();
    let muted = cx.theme().muted_foreground;
    let length = |length: Length| -> DefiniteLength {
        match length {
            Length::Pixels(value) => px(value).into(),
            Length::Percent(value) => relative(value / 100.),
        }
    };
    let element = img(pictures.source(picture.src_for(dark)))
        .id(("html-picture", id))
        .object_fit(ObjectFit::Contain)
        .max_w_full()
        .when_some(picture.width, |this, width| this.w(length(width)))
        .when_some(
            picture.height.filter(|_| picture.width.is_none()),
            |this, height| this.h(length(height)),
        )
        .with_fallback(move || {
            div()
                .text_sm()
                .text_color(muted)
                .child(alt.clone())
                .into_any_element()
        });
    match picture.link.clone().filter(|url| opens(url)) {
        Some(url) => div()
            .id(("html-picture-link", id))
            .max_w_full()
            .cursor_pointer()
            .on_click(move |_, _, cx| cx.open_url(&url))
            .child(element)
            .into_any_element(),
        None => element.into_any_element(),
    }
}
