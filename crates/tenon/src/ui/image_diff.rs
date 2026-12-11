//! Images in a diff: the file before and after the change, side by side on a tinted
//! backdrop, instead of "binary file". Loaded with [`Backend::diff_sides`] in the same
//! background task as the diff, only for paths with an image extension. SVG files are
//! text, so they keep their text diff and get the pictures on a band above it.

use std::sync::Arc;

use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::{
    AnyElement, App, Image, ImageFormat, IntoElement, ObjectFit, ParentElement as _, Styled as _,
    StyledImage as _, div, img,
};
use tenon_backend::Backend;
use tenon_model::{DiffContent, DiffOptions, DiffTarget, FileDiff, RepoId};

use crate::i18n::fl;

/// The format an image path is decoded as, from its extension.
pub(super) fn format(path: &str) -> Option<ImageFormat> {
    let extension = path.rsplit_once('.')?.1.to_ascii_lowercase();
    Some(match extension.as_str() {
        "png" => ImageFormat::Png,
        "jpg" | "jpeg" => ImageFormat::Jpeg,
        "webp" => ImageFormat::Webp,
        "gif" => ImageFormat::Gif,
        "svg" => ImageFormat::Svg,
        "bmp" => ImageFormat::Bmp,
        "tif" | "tiff" => ImageFormat::Tiff,
        "ico" => ImageFormat::Ico,
        _ => return None,
    })
}

/// One side of the change: the image and its size in bytes.
#[derive(Clone)]
struct Side {
    image: Arc<Image>,
    bytes: usize,
}

/// Both sides of an image change; a side is missing when the file was added or deleted.
#[derive(Clone)]
pub(crate) struct ImagePreview {
    old: Option<Side>,
    new: Option<Side>,
}

/// The diff of `target`, and its preview when it is a binary image. Runs on a background
/// thread.
pub(crate) fn diff(
    backend: &dyn Backend,
    repo: RepoId,
    target: DiffTarget,
    options: DiffOptions,
) -> tenon_model::Result<(FileDiff, Option<ImagePreview>)> {
    let diff = backend.diff(repo, target.clone(), options)?;
    let image = match diff.content {
        DiffContent::Binary => load(backend, repo, &target, &diff),
        DiffContent::Text { .. } if format(&diff.path) == Some(ImageFormat::Svg) => {
            load(backend, repo, &target, &diff)
        }
        _ => None,
    };
    Ok((diff, image))
}

/// Reads both sides of `diff` when it is an image. Runs on a background thread.
fn load(
    backend: &dyn Backend,
    repo: RepoId,
    target: &DiffTarget,
    diff: &FileDiff,
) -> Option<ImagePreview> {
    let new_format = format(&diff.path)?;
    let old_format = diff
        .old_path
        .as_deref()
        .and_then(format)
        .unwrap_or(new_format);
    let sides = backend
        .diff_sides(repo, target.clone(), diff.old_path.clone())
        .ok()?;
    let side = |bytes: Option<Vec<u8>>, format| {
        bytes.map(|bytes| Side {
            bytes: bytes.len(),
            image: Arc::new(Image::from_bytes(format, bytes)),
        })
    };
    let preview = ImagePreview {
        old: side(sides.old, old_format),
        new: side(sides.new, new_format),
    };
    (preview.old.is_some() || preview.new.is_some()).then_some(preview)
}

impl ImagePreview {
    pub(crate) fn render(&self, cx: &App) -> AnyElement {
        let both = self.old.is_some() && self.new.is_some();
        let label = |old: bool| match (old, both) {
            (true, true) => fl!("image-before"),
            (false, true) => fl!("image-after"),
            (true, false) => fl!("image-deleted"),
            (false, false) => fl!("image-added"),
        };
        h_flex()
            .size_full()
            .p_4()
            .gap_4()
            .children(self.old.as_ref().map(|side| panel(side, label(true), cx)))
            .children(self.new.as_ref().map(|side| panel(side, label(false), cx)))
            .into_any_element()
    }
}

/// `diff` (a text diff) under a band with the pictures, for SVG files.
pub(crate) fn with_band(
    image: Option<&ImagePreview>,
    diff: impl IntoElement,
    cx: &App,
) -> AnyElement {
    match image {
        None => diff.into_any_element(),
        Some(image) => v_flex()
            .size_full()
            .min_h_0()
            .child(
                div()
                    .flex_none()
                    .h(gpui_kit::rems(14.))
                    .border_b_1()
                    .border_color(cx.theme().border)
                    .child(image.render(cx)),
            )
            .child(v_flex().flex_1().min_h_0().size_full().child(diff))
            .into_any_element(),
    }
}

/// One side: its label and size over the image, fitted into a tinted card.
fn panel(side: &Side, label: String, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let size = crate::text::file_size(side.bytes as u64);
    v_flex()
        .flex_1()
        .min_w_0()
        .h_full()
        .gap_2()
        .child(
            h_flex()
                .gap_2()
                .text_xs()
                .child(div().font_weight(gpui_kit::FontWeight::MEDIUM).child(label))
                .child(div().text_color(theme.muted_foreground).child(size)),
        )
        .child(
            div()
                .flex_1()
                .min_h_0()
                .p_3()
                .rounded(theme.radius_lg)
                .border_1()
                .border_color(theme.border)
                .bg(backdrop(cx))
                .flex()
                .items_center()
                .justify_center()
                .child(
                    img(Arc::clone(&side.image))
                        .max_w_full()
                        .max_h_full()
                        .object_fit(ObjectFit::ScaleDown),
                ),
        )
        .into_any_element()
}

/// The tint behind images, so transparent areas still read as part of the picture.
fn backdrop(cx: &App) -> gpui_kit::Hsla {
    cx.theme().muted.opacity(0.5)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_from_extensions() {
        assert_eq!(format("assets/logo.PNG"), Some(ImageFormat::Png));
        assert_eq!(format("a/b.jpeg"), Some(ImageFormat::Jpeg));
        assert_eq!(format("icon.ico"), Some(ImageFormat::Ico));
        assert_eq!(format("README"), None);
        assert_eq!(format("data.bin"), None);
    }
}
