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

use gpui_kit::component::{
    ActiveTheme as _, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    scroll::ScrollableElement as _,
    slider::{Slider, SliderEvent, SliderState},
    v_flex,
};
use gpui_kit::{
    AnyElement, App, AppContext as _, Bounds, Context, Entity, Hsla, Image, ImageFormat,
    InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, ObjectFit,
    ParentElement as _, Pixels, Render, ScrollDelta, ScrollEvent, StatefulInteractiveElement as _,
    Styled as _, StyledImage as _, Subscription, Task, Window, canvas, div, fill, img, point,
    prelude::FluentBuilder as _, px, size,
};
use tenon_model::{DiffSides, FileDiff};

use crate::i18n::fl;
use crate::preview::image::{self as picture, Info};
use crate::settings::ImageMode;
use crate::ui::diff_settings;
use crate::ui::icons::Ph;

/// Space around the pictures inside the pane.
const PADDING: f32 = 16.;
/// Space between the two pictures side by side.
const GAP: f32 = 16.;
/// Height of a picture's label row side by side.
const LABEL: f32 = 22.;
/// Side of a checkerboard square behind transparent pictures.
const CHECKER: f32 = 8.;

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
        cx.new(|cx| ImageView::new(self, cx))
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
pub(super) fn with_band(image: &Entity<ImageView>, diff: AnyElement, cx: &App) -> AnyElement {
    v_flex()
        .size_full()
        .min_h_0()
        .child(
            div()
                .flex_none()
                .h(gpui_kit::rems(18.))
                .border_b_1()
                .border_color(cx.theme().border)
                .child(image.clone()),
        )
        .child(v_flex().flex_1().min_h_0().size_full().child(diff))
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
    opacity: Entity<SliderState>,
    playing: bool,
    difference: Difference,
    /// The pane's size, measured while painting; the layout depends on it.
    stage: Rc<Cell<Bounds<Pixels>>>,
    /// Where the overlaid pictures are, for the swipe handle.
    overlay: Rc<Cell<Bounds<Pixels>>>,
    /// The room for one picture (or the overlaid pair) in the pane, width and height.
    area: (f32, f32),
    _subscription: Subscription,
}

impl ImageView {
    /// Whether the pictures are SVG (text, shown above their diff).
    pub(super) fn is_svg(&self) -> bool {
        format(&self.preview.path) == Some(ImageFormat::Svg)
    }

    fn new(preview: ImagePreview, cx: &mut Context<Self>) -> Self {
        let opacity = cx.new(|_| {
            SliderState::new()
                .min(0.)
                .max(1.)
                .step(0.01)
                .default_value(0.5)
        });
        let subscription = cx.subscribe(&opacity, |_, _, _: &SliderEvent, cx| cx.notify());
        Self {
            preview,
            zoom: None,
            split: 0.5,
            opacity,
            playing: true,
            difference: Difference::NotStarted,
            stage: Rc::default(),
            overlay: Rc::default(),
            area: (0., 0.),
            _subscription: subscription,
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
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mode = self.mode(cx);
        if mode == Some(ImageMode::Difference) {
            self.ensure_difference(cx);
        }
        let compared = match &self.difference {
            Difference::Done(compared) => compared.clone(),
            _ => None,
        };
        let stage = self.stage.get();
        let (width, height) = (
            f32::from(stage.size.width) - 2. * PADDING,
            f32::from(stage.size.height) - 2. * PADDING,
        );
        let content = self.content_size(mode, compared.as_deref());
        // Side by side, each picture gets half the width and a label row.
        let available = match mode {
            None | Some(ImageMode::SideBySide)
                if self.preview.old.is_some() && self.preview.new.is_some() =>
            {
                ((width - GAP) / 2., height - LABEL)
            }
            None | Some(ImageMode::SideBySide) => (width, height - LABEL),
            Some(ImageMode::Swipe | ImageMode::Onion) => (width, height - LABEL),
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
            (Some(ImageMode::Swipe | ImageMode::Onion), Some(content)) => {
                self.render_overlay(mode == Some(ImageMode::Swipe), content, scale, cx)
            }
            (Some(ImageMode::Difference), _) => self.render_difference(compared.clone(), scale, cx),
            _ => self.render_side_by_side(content.map(|_| scale), cx),
        };

        let stage_cell = Rc::clone(&self.stage);
        v_flex()
            .size_full()
            .min_h_0()
            .child(self.render_toolbar(mode, fit, compared.as_deref(), cx))
            .child(
                div()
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
                    .child(body),
            )
    }
}

impl ImageView {
    fn render_toolbar(
        &self,
        mode: Option<ImageMode>,
        fit: f32,
        compared: Option<&Compared>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let animated = [&self.preview.old, &self.preview.new]
            .into_iter()
            .flatten()
            .any(|side| side.info.is_some_and(|info| info.frames > 1));
        let zoom_label = match self.zoom {
            None => fl!("image-zoom-fit"),
            Some(zoom) => fl!(
                "image-zoom-percent",
                percent = format!("{:.0}", zoom * 100.)
            ),
        };
        let current = self.scale(fit);
        let switch = mode.map(|mode| {
            let modes = [
                (ImageMode::SideBySide, fl!("image-mode-side-by-side")),
                (ImageMode::Swipe, fl!("image-mode-swipe")),
                (ImageMode::Onion, fl!("image-mode-onion")),
                (ImageMode::Difference, fl!("image-mode-difference")),
            ];
            let comparable = self.preview.comparable();
            crate::ui::style::segmented(cx)
                .h(gpui_kit::rems(1.625))
                .children(
                    modes
                        .into_iter()
                        .filter(|(each, _)| comparable || *each != ImageMode::Difference)
                        .map(|(each, label)| {
                            crate::ui::style::segment(
                                div().id(mode_id(each)).flex().items_center().on_click(
                                    move |_, _, cx| {
                                        diff_settings::update(cx, |preferences| {
                                            preferences.image_mode = each;
                                        });
                                    },
                                ),
                                each == mode,
                                cx,
                            )
                            .text_xs()
                            .px_2()
                            .child(label)
                        }),
                )
        });
        let detail = match mode {
            Some(ImageMode::Onion) => Some(
                h_flex()
                    .gap_2()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(fl!("image-before"))
                    .child(
                        div()
                            .w(gpui_kit::rems(8.))
                            .child(Slider::new(&self.opacity)),
                    )
                    .child(fl!("image-after"))
                    .into_any_element(),
            ),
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
                Some(
                    div()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(text)
                        .into_any_element(),
                )
            }
            _ => None,
        };
        h_flex()
            .flex_none()
            .px_3()
            .py_1()
            .gap_3()
            .border_b_1()
            .border_color(theme.border)
            .children(switch)
            .children(detail)
            .child(div().flex_1())
            .when(animated, |this| {
                let (icon, tooltip) = if self.playing {
                    (Ph::Pause, fl!("image-pause"))
                } else {
                    (Ph::Play, fl!("image-play"))
                };
                this.child(
                    Button::new("image-play")
                        .ghost()
                        .xsmall()
                        .icon(icon)
                        .tooltip(tooltip)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.playing = !this.playing;
                            cx.notify();
                        })),
                )
            })
            .child(
                h_flex()
                    .gap_0p5()
                    .child(
                        Button::new("image-zoom-out")
                            .ghost()
                            .xsmall()
                            .icon(Ph::MagnifyingGlassMinus)
                            .tooltip(fl!("image-zoom-out"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.set_zoom(Some(picture::zoom_out(current)), cx);
                            })),
                    )
                    .child(
                        Button::new("image-zoom-toggle")
                            .ghost()
                            .xsmall()
                            .label(zoom_label)
                            .tooltip(crate::i18n::fl_os!(
                                "image-zoom-toggle",
                                "image-zoom-toggle-macos"
                            ))
                            .on_click(cx.listener(|this, _, _, cx| {
                                let zoom = if this.zoom.is_none() { Some(1.) } else { None };
                                this.set_zoom(zoom, cx);
                            })),
                    )
                    .child(
                        Button::new("image-zoom-in")
                            .ghost()
                            .xsmall()
                            .icon(Ph::MagnifyingGlassPlus)
                            .tooltip(fl!("image-zoom-in"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.set_zoom(Some(picture::zoom_in(current)), cx);
                            })),
                    ),
            )
            .into_any_element()
    }

    /// Before and after next to each other (or the one version there is), each with its
    /// label. `scale` is `None` when the pictures' sizes are unknown: they are then fitted
    /// by the layout.
    fn render_side_by_side(&self, scale: Option<f32>, cx: &mut Context<Self>) -> AnyElement {
        let both = self.preview.old.is_some() && self.preview.new.is_some();
        let label = |old: bool| match (old, both) {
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
        let column = |old: bool, side: &Side, cx: &mut Context<Self>| {
            let id = if old { "image-old" } else { "image-new" };
            let changed_size = side
                .info
                .zip(other_size(old))
                .is_some_and(|(info, other)| info.size != other);
            v_flex()
                .flex_1()
                .min_w_0()
                .h_full()
                .child(side_label(side, label(old), changed_size, cx))
                .child(
                    div()
                        .id(id)
                        .flex_1()
                        .min_h_0()
                        .overflow_scrollbar()
                        .child(self.centered(self.picture(id, side, scale, true, cx))),
                )
        };
        h_flex()
            .absolute()
            .inset_0()
            .p(px(PADDING))
            .gap(px(GAP))
            .children(self.preview.old.as_ref().map(|side| column(true, side, cx)))
            .children(
                self.preview
                    .new
                    .as_ref()
                    .map(|side| column(false, side, cx)),
            )
            .into_any_element()
    }

    /// One version on a checkerboard, `scale` times its size (fitted by the layout when
    /// `None`). Animations play while `playing`.
    fn picture(
        &self,
        id: &'static str,
        side: &Side,
        scale: Option<f32>,
        checkered: bool,
        cx: &App,
    ) -> AnyElement {
        let image = img(Arc::clone(&side.image)).size_full();
        // GPUI keeps an image's frame between renders only when it has an id: without one
        // an animation stays on its first frame.
        let image = if self.playing {
            image.id(id).into_any_element()
        } else {
            image.into_any_element()
        };
        match (scale, side.info) {
            (Some(scale), Some(info)) => {
                let (width, height) = Size::from(info.size).scaled(scale);
                div()
                    .relative()
                    .flex_none()
                    .w(width)
                    .h(height)
                    .when(checkered, |this| this.child(checkerboard(cx)))
                    .child(div().absolute().inset_0().child(image))
                    .into_any_element()
            }
            _ => img(Arc::clone(&side.image))
                .max_w_full()
                .max_h_full()
                .object_fit(ObjectFit::ScaleDown)
                .into_any_element(),
        }
    }

    /// Both versions in one place: the new one cut at the swipe handle, or laid over the
    /// old one see-through (onion skin).
    fn render_overlay(
        &self,
        swipe: bool,
        content: Size,
        scale: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (Some(old), Some(new)) = (&self.preview.old, &self.preview.new) else {
            return div().into_any_element();
        };
        let (width, height) = content.scaled(scale);
        // Each version is centered on the larger one.
        let placed = |side: &Side, id: &'static str| {
            let size = side.info.map_or(content, |info| info.size.into());
            let (w, h) = size.scaled(scale);
            div()
                .absolute()
                .left((width - w) / 2.)
                .top((height - h) / 2.)
                .child(self.picture(id, side, Some(scale), false, cx))
        };
        let theme = cx.theme().clone();
        let split = width * self.split;
        let overlay_cell = Rc::clone(&self.overlay);
        let mut layers = div()
            .id("image-overlay")
            .relative()
            .flex_none()
            .w(width)
            .h(height)
            // One checkerboard under both versions, so the onion skin does not show it
            // twice.
            .child(checkerboard(cx))
            .child(placed(old, "image-old"))
            .child(
                canvas(
                    move |bounds, _, _| overlay_cell.set(bounds),
                    |_, _, _, _| {},
                )
                .absolute()
                .size_full(),
            );
        if swipe {
            layers = layers
                .cursor_col_resize()
                .child(
                    // The new version, shown right of the handle.
                    div()
                        .absolute()
                        .top_0()
                        .left(split)
                        .w(width - split)
                        .h(height)
                        .overflow_hidden()
                        .child(
                            div()
                                .absolute()
                                .top_0()
                                .left(-split)
                                .w(width)
                                .h(height)
                                .child(placed(new, "image-new")),
                        ),
                )
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .left(split - px(1.))
                        .w(px(2.))
                        .h(height)
                        .bg(theme.foreground)
                        .shadow_sm(),
                )
                .child(
                    div()
                        .absolute()
                        .left(split - px(11.))
                        .top(height / 2. - px(11.))
                        .size(px(22.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .border_2()
                        .border_color(theme.foreground)
                        .bg(theme.background)
                        .shadow_md()
                        .child(
                            gpui_kit::component::Icon::new(Ph::ArrowsLeftRight)
                                .xsmall()
                                .text_color(theme.foreground),
                        ),
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, event: &MouseDownEvent, _, cx| {
                        this.move_split(event.position.x, cx);
                    }),
                )
                .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                    if event.pressed_button == Some(MouseButton::Left) {
                        this.move_split(event.position.x, cx);
                    }
                }));
        } else {
            let opacity = self.opacity.read(cx).value().start();
            layers = layers.child(
                div()
                    .absolute()
                    .inset_0()
                    .opacity(opacity)
                    .child(placed(new, "image-new")),
            );
        }
        let (Some(old_info), Some(new_info)) = (old.info, new.info) else {
            return self.centered(layers).into_any_element();
        };
        let changed_size = old_info.size != new_info.size;
        v_flex()
            .absolute()
            .inset_0()
            .p(px(PADDING))
            .child(
                div()
                    .id("image-overlay-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_scrollbar()
                    .child(self.centered(layers)),
            )
            .child(
                h_flex()
                    .flex_none()
                    .justify_center()
                    .gap_4()
                    .h(px(LABEL))
                    .child(side_label(old, fl!("image-before"), false, cx))
                    .child(side_label(new, fl!("image-after"), changed_size, cx)),
            )
            .into_any_element()
    }

    /// `child` in the middle of an area at least as large as the pictures' scroll
    /// container, so a small picture is centered and a large one scrolls from its top left
    /// corner.
    fn centered(&self, child: impl IntoElement) -> gpui_kit::Div {
        div()
            .min_w(px(self.area.0))
            .min_h(px(self.area.1))
            .flex()
            .items_center()
            .justify_center()
            .child(child)
    }

    /// Moves the swipe handle under the pointer at `x` (window coordinates).
    fn move_split(&mut self, x: Pixels, cx: &mut Context<Self>) {
        let bounds = self.overlay.get();
        let width = f32::from(bounds.size.width);
        if width <= 0. {
            return;
        }
        self.split = (f32::from(x - bounds.origin.x) / width).clamp(0., 1.);
        cx.notify();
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
        let frame = compared.result.changed_area.map(|(x, y, w, h)| {
            // At least a few pixels around, so a single changed pixel still shows.
            let margin = px(4.);
            div()
                .absolute()
                .left(px(x as f32 * scale) - margin)
                .top(px(y as f32 * scale) - margin)
                .w(px(w as f32 * scale) + margin * 2.)
                .h(px(h as f32 * scale) + margin * 2.)
                .border_1()
                .border_color(Hsla::from(gpui_kit::rgb(0xff00aa)))
                .rounded(px(2.))
        });
        let layers = div()
            .relative()
            .flex_none()
            .w(width)
            .h(height)
            .child(checkerboard(cx))
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .child(img(Arc::clone(&compared.image)).size_full()),
            )
            .children(frame);
        div()
            .absolute()
            .inset_0()
            .p(px(PADDING))
            .child(
                div()
                    .id("image-difference-scroll")
                    .size_full()
                    .overflow_scrollbar()
                    .child(self.centered(layers)),
            )
            .into_any_element()
    }
}

/// The element id of a mode's segment in the switch.
fn mode_id(mode: ImageMode) -> &'static str {
    match mode {
        ImageMode::SideBySide => "image-mode-side-by-side",
        ImageMode::Swipe => "image-mode-swipe",
        ImageMode::Onion => "image-mode-onion",
        ImageMode::Difference => "image-mode-difference",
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
fn side_label(side: &Side, label: String, changed_size: bool, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let muted = theme.muted_foreground;
    let mut details = Vec::new();
    if let Some(info) = side.info {
        let size = fl!(
            "image-size",
            width = info.size.width,
            height = info.size.height
        );
        details.push(
            div()
                .when(changed_size, |this| {
                    this.text_color(theme.warning)
                        .font_weight(gpui_kit::FontWeight::MEDIUM)
                })
                .child(size)
                .into_any_element(),
        );
        if info.frames > 1 {
            details.push(
                div()
                    .child(fl!("image-frames", count = info.frames))
                    .into_any_element(),
            );
        }
    }
    details.push(
        div()
            .child(crate::text::file_size(side.bytes as u64))
            .into_any_element(),
    );
    h_flex()
        .flex_none()
        .h(px(LABEL))
        .gap_2()
        .text_xs()
        .child(div().font_weight(gpui_kit::FontWeight::MEDIUM).child(label))
        .child(h_flex().gap_2().text_color(muted).children(details))
        .into_any_element()
}

/// A checkerboard filling its parent, so transparent areas read as transparent. Only the
/// visible squares are painted.
fn checkerboard(cx: &App) -> AnyElement {
    let theme = cx.theme();
    let (light, dark) = if theme.is_dark() {
        (
            Hsla::from(gpui_kit::rgb(0x303236)),
            Hsla::from(gpui_kit::rgb(0x26282b)),
        )
    } else {
        (
            Hsla::from(gpui_kit::rgb(0xffffff)),
            Hsla::from(gpui_kit::rgb(0xe8e8e8)),
        )
    };
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            window.paint_quad(fill(bounds, light));
            let visible = bounds.intersect(&window.content_mask().bounds);
            if visible.size.width <= px(0.) || visible.size.height <= px(0.) {
                return;
            }
            let cell = px(CHECKER);
            let first_column = ((visible.origin.x - bounds.origin.x) / cell).floor() as i64;
            let first_row = ((visible.origin.y - bounds.origin.y) / cell).floor() as i64;
            let columns = (visible.size.width / cell).ceil() as i64 + 1;
            let rows = (visible.size.height / cell).ceil() as i64 + 1;
            // Squares are counted from the picture's corner, so they do not move when it
            // scrolls.
            for row in first_row..first_row + rows {
                for column in first_column..first_column + columns {
                    if (row + column) % 2 == 0 {
                        continue;
                    }
                    let origin = point(
                        bounds.origin.x + cell * column as f32,
                        bounds.origin.y + cell * row as f32,
                    );
                    let square = Bounds::new(origin, size(cell, cell)).intersect(&bounds);
                    window.paint_quad(fill(square, dark));
                }
            }
        },
    )
    .absolute()
    .size_full()
    .into_any_element()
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
