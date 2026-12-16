//! Pictures in a diff: the versions before and after a change, compared side by side, by
//! swiping a handle across them, as onion skin or by their changed pixels, with zoom and
//! (for animations) play and pause. Only for paths with an image extension. SVG files are
//! text, so they keep their text diff and get the pictures on a band above it.
//!
//! [`ImagePreview`] is what the background task loads; [`ImageView`] shows it and keeps
//! the zoom and handles while it is on screen. The comparison mode is a diff setting.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::{
    AnyElement, App, AppContext as _, Bounds, Context, Entity, Image, ImageFormat,
    InteractiveElement as _, IntoElement, ObjectFit, ParentElement as _, Pixels, Rems, Render,
    ScrollDelta, ScrollEvent, Styled as _, StyledImage as _, Task, Window, canvas, div, img, point,
    px, rems, size,
};
use tenon_kit::code::CodeFrame;
use tenon_kit::controls::{IconButton, Segment};
use tenon_kit::foundations::tokens::space;
use tenon_kit::preview::{
    CompareMode, ComparePicture, CompareState, ImageCompare, OpacitySlider, PictureLabel,
    PreviewFrame, ZoomBar, ZoomLabels, ZoomStep, metrics,
};
use tenon_model::{DiffSides, FileDiff};

use crate::i18n::fl;
use crate::preview::image::{self as picture, Info};
use crate::settings::ImageMode;
use crate::ui::diff_settings;
use crate::ui::icons::Ph;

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

/// One version of the picture: the image, its size in bytes and what could be read from
/// it.
#[derive(Clone)]
struct Side {
    image: Arc<Image>,
    bytes: usize,
    info: Option<Info>,
}

/// Both versions of a changed picture; a version is missing when the file was added or
/// deleted. Loaded on a background thread.
#[derive(Clone)]
pub(crate) struct ImagePreview {
    path: String,
    old: Option<Side>,
    new: Option<Side>,
}

impl ImagePreview {
    /// Whether `other` shows the same pictures, so a refresh can keep the view.
    fn same_pictures(&self, other: &ImagePreview) -> bool {
        let id = |side: &Option<Side>| side.as_ref().map(|side| side.image.id);
        id(&self.old) == id(&other.old) && id(&self.new) == id(&other.new)
    }

    /// Whether the two versions can be compared pixel by pixel.
    fn comparable(&self) -> bool {
        let raster = |side: &Option<Side>| {
            side.as_ref()
                .is_some_and(|side| side.image.format != ImageFormat::Svg && side.info.is_some())
        };
        raster(&self.old) && raster(&self.new)
    }

    /// The view showing these pictures.
    pub(crate) fn into_view(self, cx: &mut App) -> Entity<ImageView> {
        cx.new(|_| ImageView::new(self))
    }
}

/// The pictures of `diff`, from the file's two versions. Runs on a background thread.
pub(super) fn load(diff: &FileDiff, sides: DiffSides) -> Option<ImagePreview> {
    let new_format = format(&diff.path)?;
    let old_format = diff
        .old_path
        .as_deref()
        .and_then(format)
        .unwrap_or(new_format);
    let side = |bytes: Option<Vec<u8>>, format| {
        bytes.map(|bytes| Side {
            bytes: bytes.len(),
            info: picture::info(&bytes, format == ImageFormat::Svg),
            image: Arc::new(Image::from_bytes(format, bytes)),
        })
    };
    let preview = ImagePreview {
        path: diff.path.clone(),
        old: side(sides.old, old_format),
        new: side(sides.new, new_format),
    };
    (preview.old.is_some() || preview.new.is_some()).then_some(preview)
}

/// An SVG's pictures on a band above its text diff.
pub(super) fn with_band(image: &Entity<ImageView>, diff: AnyElement, _cx: &App) -> AnyElement {
    CodeFrame::new("svg-preview")
        .pictures(image.clone())
        .body(diff)
        .into_any_element()
}

/// The changed pixels, once compared.
enum Difference {
    NotStarted,
    Comparing(#[allow(dead_code)] Task<()>),
    /// `None` when the pictures could not be compared.
    Done(Option<Rc<Compared>>),
}

/// The result of comparing the pixels.
struct Compared {
    image: Arc<Image>,
    result: picture::Difference,
}

/// Shows an [`ImagePreview`]: the comparison chosen in the settings, the zoom, the swipe
/// handle and the onion skin's opacity.
pub(crate) struct ImageView {
    preview: ImagePreview,
    /// `None` fits the pictures into the pane.
    zoom: Option<f32>,
    /// Where the swipe handle is, from 0 (left edge) to 1.
    split: f32,
    /// The new version's opacity in the onion skin, from 0 to 1.
    opacity: f32,
    playing: bool,
    difference: Difference,
    /// The pane's size, measured while painting; the layout depends on it.
    stage: Rc<Cell<Bounds<Pixels>>>,
    /// The room for one picture (or the overlaid pair) in the pane, width and height.
    area: (f32, f32),
}

impl ImageView {
    /// Whether the pictures are SVG (text, shown above their diff).
    pub(super) fn is_svg(&self) -> bool {
        format(&self.preview.path) == Some(ImageFormat::Svg)
    }

    fn new(preview: ImagePreview) -> Self {
        Self {
            preview,
            zoom: None,
            split: 0.5,
            opacity: 0.5,
            playing: true,
            difference: Difference::NotStarted,
            stage: Rc::default(),
            area: (0., 0.),
        }
    }

    /// Shows `preview` instead. A refresh of the same file keeps the zoom and handles;
    /// another file starts afresh.
    pub(crate) fn set_preview(&mut self, preview: ImagePreview, cx: &mut Context<Self>) {
        if self.preview.same_pictures(&preview) && self.preview.path == preview.path {
            return;
        }
        if self.preview.path != preview.path {
            self.zoom = None;
            self.split = 0.5;
            self.playing = true;
        }
        self.preview = preview;
        self.difference = Difference::NotStarted;
        cx.notify();
    }

    /// The comparison shown: the setting, when both versions are there and it applies.
    fn mode(&self, cx: &App) -> Option<ImageMode> {
        if self.preview.old.is_none() || self.preview.new.is_none() {
            return None;
        }
        Some(match diff_settings::get(cx).image_mode {
            ImageMode::Difference if !self.preview.comparable() => ImageMode::SideBySide,
            mode => mode,
        })
    }

    /// Starts comparing the pixels the first time the difference is shown.
    fn ensure_difference(&mut self, cx: &mut Context<Self>) {
        if !matches!(self.difference, Difference::NotStarted) {
            return;
        }
        let (Some(old), Some(new)) = (&self.preview.old, &self.preview.new) else {
            return;
        };
        let (old, new) = (Arc::clone(&old.image), Arc::clone(&new.image));
        let compare = cx.background_spawn(async move {
            picture::difference(&old.bytes, &new.bytes).map(|mut result| {
                let png = std::mem::take(&mut result.png);
                Compared {
                    image: Arc::new(Image::from_bytes(ImageFormat::Png, png)),
                    result,
                }
            })
        });
        let task = cx.spawn(async move |this, cx| {
            let compared = compare.await;
            let _ = this.update(cx, |this, cx| {
                this.difference = Difference::Done(compared.map(Rc::new));
                cx.notify();
            });
        });
        self.difference = Difference::Comparing(task);
    }

    fn set_zoom(&mut self, zoom: Option<f32>, cx: &mut Context<Self>) {
        self.zoom = zoom;
        cx.notify();
    }

    /// The zoom in effect, also when fitting (`fit` is the scale that fits).
    fn scale(&self, fit: f32) -> f32 {
        self.zoom.unwrap_or(fit)
    }

    /// The largest width and height of the shown versions, in picture pixels.
    fn content_size(&self, mode: Option<ImageMode>, compared: Option<&Compared>) -> Option<Size> {
        if mode == Some(ImageMode::Difference) {
            return compared.map(|compared| compared.result.size.into());
        }
        let sizes: Vec<Size> = [&self.preview.old, &self.preview.new]
            .into_iter()
            .flatten()
            .map(|side| side.info.map(|info| info.size.into()))
            .collect::<Option<_>>()?;
        Some(Size {
            width: sizes.iter().map(|size| size.width).fold(0., f32::max),
            height: sizes.iter().map(|size| size.height).fold(0., f32::max),
        })
    }
}

/// A width and height in picture pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Size {
    width: f32,
    height: f32,
}

impl From<picture::Size> for Size {
    fn from(size: picture::Size) -> Self {
        Self {
            width: size.width as f32,
            height: size.height as f32,
        }
    }
}

impl Size {
    fn scaled(self, scale: f32) -> (Pixels, Pixels) {
        (px(self.width * scale), px(self.height * scale))
    }

    fn as_picture(self) -> picture::Size {
        picture::Size {
            width: self.width as u32,
            height: self.height as u32,
        }
    }
}

impl Render for ImageView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mode = self.mode(cx);
        if mode == Some(ImageMode::Difference) {
            self.ensure_difference(cx);
        }
        let compared = match &self.difference {
            Difference::Done(compared) => compared.clone(),
            _ => None,
        };
        let stage = self.stage.get();
        // The kit lays the pictures out in rems; the fit needs the same room in pixels.
        let rem = window.rem_size();
        let to_px = |length: Rems| f32::from(length.to_pixels(rem));
        let (padding, gap, label) = (
            to_px(rems(space::L)),
            to_px(metrics::PICTURE_GAP),
            to_px(metrics::PICTURE_LABEL),
        );
        let (width, height) = (
            f32::from(stage.size.width) - 2. * padding,
            f32::from(stage.size.height) - 2. * padding,
        );
        let content = self.content_size(mode, compared.as_deref());
        // Side by side, each picture gets half the width and a label row.
        let available = match mode {
            None | Some(ImageMode::SideBySide)
                if self.preview.old.is_some() && self.preview.new.is_some() =>
            {
                ((width - gap) / 2., height - label)
            }
            None | Some(ImageMode::SideBySide) => (width, height - label),
            Some(ImageMode::Swipe | ImageMode::Onion) => (width, height - label),
            Some(ImageMode::Difference) => (width, height),
        };
        self.area = (available.0.max(0.), available.1.max(0.));
        let fit = content.map_or(1., |content| {
            picture::fit_scale(
                content.as_picture(),
                (available.0.max(1.), available.1.max(1.)),
            )
        });
        let scale = self.scale(fit);

        let body = match (mode, content) {
            (Some(ImageMode::Swipe | ImageMode::Onion), Some(_)) => {
                self.render_overlay(mode == Some(ImageMode::Swipe), scale, cx)
            }
            (Some(ImageMode::Difference), _) => self.render_difference(compared.clone(), scale, cx),
            _ => self.render_side_by_side(content.map(|_| scale), cx),
        };

        let stage_cell = Rc::clone(&self.stage);
        let stage = div()
            .id("image-stage")
            .relative()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .on_scroll(cx.listener(|this, event: &ScrollEvent, _, cx| {
                if !event.modifiers.secondary(cx) {
                    return;
                }
                let up = match event.delta {
                    ScrollDelta::Pixels(delta) => f32::from(delta.y) > 0.,
                    ScrollDelta::Lines(delta) => delta.y > 0.,
                };
                let current = this.zoom.unwrap_or(1.);
                let zoom = if up {
                    picture::zoom_in(current)
                } else {
                    picture::zoom_out(current)
                };
                this.set_zoom(Some(zoom), cx);
                cx.stop_propagation();
            }))
            .child(
                canvas(
                    move |bounds, window, _| {
                        if stage_cell.get().size != bounds.size {
                            stage_cell.set(bounds);
                            window.request_animation_frame();
                        }
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .size_full(),
            )
            .child(body);
        self.render_frame(mode, fit, compared.as_deref(), stage, cx)
    }
}

impl ImageView {
    /// The pane: the switch between the comparison modes, what the mode adds, play and the
    /// zoom over the stage.
    fn render_frame(
        &self,
        mode: Option<ImageMode>,
        fit: f32,
        compared: Option<&Compared>,
        stage: impl IntoElement,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let animated = [&self.preview.old, &self.preview.new]
            .into_iter()
            .flatten()
            .any(|side| side.info.is_some_and(|info| info.frames > 1));
        let current = self.scale(fit);
        let this = cx.entity();
        let mut frame = PreviewFrame::new("image-preview");
        if let Some(mode) = mode {
            let comparable = self.preview.comparable();
            let modes: Vec<(ImageMode, String)> = [
                (ImageMode::SideBySide, fl!("image-mode-side-by-side")),
                (ImageMode::Swipe, fl!("image-mode-swipe")),
                (ImageMode::Onion, fl!("image-mode-onion")),
                (ImageMode::Difference, fl!("image-mode-difference")),
            ]
            .into_iter()
            .filter(|(each, _)| comparable || *each != ImageMode::Difference)
            .collect();
            let selected = modes.iter().position(|(each, _)| *each == mode);
            let order: Vec<ImageMode> = modes.iter().map(|(each, _)| *each).collect();
            frame = frame
                .modes(modes.into_iter().map(|(_, label)| Segment::new(label)))
                .mode(selected)
                .on_change(move |index, _, cx| {
                    if let Some(each) = order.get(index).copied() {
                        diff_settings::update(cx, |preferences| {
                            preferences.image_mode = each;
                        });
                    }
                });
        }
        frame = match mode {
            Some(ImageMode::Onion) => {
                let slider_view = this.clone();
                frame.meta(
                    OpacitySlider::new("image-opacity", fl!("image-opacity"), self.opacity)
                        .ends(fl!("image-before"), fl!("image-after"))
                        .on_change(move |opacity, _, cx| {
                            slider_view.update(cx, |this, cx| {
                                this.opacity = opacity;
                                cx.notify();
                            });
                        }),
                )
            }
            Some(ImageMode::Difference) => {
                let text = match (&self.difference, compared) {
                    (_, Some(compared)) if compared.result.changed == 0 => {
                        fl!("image-difference-none")
                    }
                    (_, Some(compared)) => fl!(
                        "image-difference-changed",
                        count = compared.result.changed,
                        percent = percent(compared.result.changed_share())
                    ),
                    (Difference::Done(None), _) => fl!("image-difference-unavailable"),
                    _ => fl!("image-difference-comparing"),
                };
                frame.meta(text)
            }
            _ => frame,
        };
        if animated {
            let (icon, label) = if self.playing {
                (Ph::Pause, fl!("image-pause"))
            } else {
                (Ph::Play, fl!("image-play"))
            };
            frame = frame.action(
                IconButton::new("image-play", icon, label).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.playing = !this.playing;
                        cx.notify();
                    },
                )),
            );
        }
        let labels = ZoomLabels {
            fit: fl!("image-zoom-fit").into(),
            zoom_in: fl!("image-zoom-in").into(),
            zoom_out: fl!("image-zoom-out").into(),
            toggle: crate::i18n::fl_os!("image-zoom-toggle", "image-zoom-toggle-macos").into(),
        };
        frame
            .action(
                ZoomBar::new("image-zoom", self.zoom)
                    .labels(labels)
                    .on_change(move |step, _, cx| {
                        this.update(cx, |this, cx| {
                            let zoom = match step {
                                ZoomStep::Out => Some(picture::zoom_out(current)),
                                ZoomStep::In => Some(picture::zoom_in(current)),
                                ZoomStep::Toggle if this.zoom.is_none() => Some(1.),
                                ZoomStep::Toggle => None,
                            };
                            this.set_zoom(zoom, cx);
                        });
                    }),
            )
            .body(stage)
            .into_any_element()
    }

    /// One version as the kit lays it out: `scale` times its size (the pane's room when
    /// `None`, where the image is fitted into it). Animations play while `playing`.
    fn picture(
        &self,
        id: &'static str,
        side: &Side,
        scale: Option<f32>,
        title: String,
        changed_size: bool,
    ) -> ComparePicture {
        let image = img(Arc::clone(&side.image)).size_full();
        // GPUI keeps an image's frame between renders only when it has an id: without one
        // an animation stays on its first frame.
        let image = if self.playing {
            image.id(id).into_any_element()
        } else {
            image.into_any_element()
        };
        let label = picture_label(side, title, changed_size);
        match (scale, side.info) {
            (Some(scale), Some(info)) => {
                let (width, height) = Size::from(info.size).scaled(scale);
                ComparePicture::new(image, width, height).label(label)
            }
            _ => {
                let (width, height) = (px(self.area.0), px(self.area.1));
                let fitted = img(Arc::clone(&side.image))
                    .size_full()
                    .object_fit(ObjectFit::ScaleDown);
                ComparePicture::new(fitted, width, height).label(label)
            }
        }
    }

    /// The comparison's element: the state it keeps goes back to this view.
    fn compare(
        &self,
        mode: CompareMode,
        before: Option<ComparePicture>,
        after: Option<ComparePicture>,
        cx: &mut Context<Self>,
    ) -> ImageCompare {
        let this = cx.entity();
        ImageCompare::new("image-compare", mode, before, after)
            .handle_label(fl!("image-swipe-position"))
            .state(
                CompareState::default()
                    .split(self.split)
                    .opacity(self.opacity),
            )
            .on_split(move |split, _, cx| {
                this.update(cx, |this, cx| {
                    this.split = split.clamp(0., 1.);
                    cx.notify();
                });
            })
    }

    /// Before and after next to each other (or the one version there is), each with its
    /// label. `scale` is `None` when the pictures' sizes are unknown: they are then fitted
    /// by the layout.
    fn render_side_by_side(&self, scale: Option<f32>, cx: &mut Context<Self>) -> AnyElement {
        let both = self.preview.old.is_some() && self.preview.new.is_some();
        let title = |old: bool| match (old, both) {
            (true, true) => fl!("image-before"),
            (false, true) => fl!("image-after"),
            (true, false) => fl!("image-deleted"),
            (false, false) => fl!("image-added"),
        };
        let other_size = |old: bool| {
            let other = if old {
                &self.preview.new
            } else {
                &self.preview.old
            };
            other
                .as_ref()
                .and_then(|side| side.info)
                .map(|info| info.size)
        };
        let column = |old: bool, side: &Side| {
            let id = if old { "image-old" } else { "image-new" };
            let changed_size = side
                .info
                .zip(other_size(old))
                .is_some_and(|(info, other)| info.size != other);
            self.picture(id, side, scale, title(old), changed_size)
        };
        let before = self.preview.old.as_ref().map(|side| column(true, side));
        let after = self.preview.new.as_ref().map(|side| column(false, side));
        div()
            .absolute()
            .inset_0()
            .child(
                self.compare(CompareMode::SideBySide, before, after, cx)
                    .checkered(scale.is_some()),
            )
            .into_any_element()
    }

    /// Both versions in one place: the new one cut at the swipe handle, or laid over the
    /// old one see-through (onion skin).
    fn render_overlay(&self, swipe: bool, scale: f32, cx: &mut Context<Self>) -> AnyElement {
        let (Some(old), Some(new)) = (&self.preview.old, &self.preview.new) else {
            return div().into_any_element();
        };
        let changed_size = old
            .info
            .zip(new.info)
            .is_some_and(|(old, new)| old.size != new.size);
        let before = self.picture("image-old", old, Some(scale), fl!("image-before"), false);
        let after = self.picture(
            "image-new",
            new,
            Some(scale),
            fl!("image-after"),
            changed_size,
        );
        let mode = if swipe {
            CompareMode::Swipe
        } else {
            CompareMode::Onion
        };
        div()
            .absolute()
            .inset_0()
            .child(self.compare(mode, Some(before), Some(after), cx))
            .into_any_element()
    }

    /// The changed pixels in a bright color over a faded copy of the picture, with a frame
    /// around the changed area so small changes are found.
    fn render_difference(
        &self,
        compared: Option<Rc<Compared>>,
        scale: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(compared) = compared else {
            return div().into_any_element();
        };
        let content: Size = compared.result.size.into();
        let (width, height) = content.scaled(scale);
        let mark = compared.result.changed_area.map(|(x, y, w, h)| {
            // At least a few pixels around, so a single changed pixel still shows.
            let margin = px(4.);
            Bounds::new(
                point(px(x as f32 * scale) - margin, px(y as f32 * scale) - margin),
                size(
                    px(w as f32 * scale) + margin * 2.,
                    px(h as f32 * scale) + margin * 2.,
                ),
            )
        });
        let after =
            ComparePicture::new(img(Arc::clone(&compared.image)).size_full(), width, height);
        let compare = self.compare(CompareMode::Difference, None, Some(after), cx);
        let compare = match mark {
            Some(mark) => compare.mark(mark),
            None => compare,
        };
        div().absolute().inset_0().child(compare).into_any_element()
    }
}

/// A share as a percentage for messages: no decimals from 10, one from 0.1, two below,
/// and "<0.01" for the smallest.
fn percent(share: f64) -> String {
    let percent = share * 100.;
    if percent >= 10. {
        format!("{percent:.0}")
    } else if percent >= 0.1 {
        format!("{percent:.1}")
    } else if percent >= 0.01 {
        format!("{percent:.2}")
    } else {
        "<0.01".to_owned()
    }
}

/// The label over a version: Before or After, its size in pixels and bytes, and its frame
/// count when animated. `changed_size` marks a size that differs from the other version.
fn picture_label(side: &Side, title: String, changed_size: bool) -> PictureLabel {
    let mut label = PictureLabel::new(title);
    if let Some(info) = side.info {
        let size = fl!(
            "image-size",
            width = info.size.width,
            height = info.size.height
        );
        label = if changed_size {
            label.changed_detail(size)
        } else {
            label.detail(size)
        };
        if info.frames > 1 {
            label = label.detail(fl!("image-frames", count = info.frames));
        }
    }
    label.detail(crate::text::file_size(side.bytes as u64))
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

    #[test]
    fn percentages() {
        assert_eq!(percent(0.5), "50");
        assert_eq!(percent(0.0123), "1.2");
        assert_eq!(percent(0.000_4), "0.04");
        assert_eq!(percent(0.000_000_1), "<0.01");
    }
}
