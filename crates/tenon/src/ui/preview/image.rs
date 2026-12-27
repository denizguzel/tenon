//! Pictures in a diff: the versions before and after a change, compared side by side, by
//! swiping a handle across them, as onion skin or by their changed pixels, with crisp
//! pixel-art magnification, configurable backdrops, pixel grid, drag-to-pan, synchronized
//! scrolling, sprite sheet contact-sheet/flipbook views and native `.aseprite` previews.
//!
//! [`ImagePreview`] is what the background task loads; [`ImageView`] shows it and keeps
//! the zoom, sheet mode, playback and handles while it is on screen.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::{
    AnyElement, App, AppContext as _, Bounds, Context, Entity, Image, ImageFormat,
    InteractiveElement as _, IntoElement, ObjectFit, ParentElement as _, Pixels, Rems, Render,
    RenderImage, ScrollDelta, ScrollEvent, ScrollHandle, Styled as _, StyledImage as _, Task,
    Window, canvas, div, img, point, px, rems, size,
};
use image::{Frame as ImageFrame, RgbaImage};
use tenon_kit::code::CodeFrame;
use tenon_kit::controls::{ActionButton, IconButton, Segment, Segmented};
use tenon_kit::foundations::tokens::space;
use tenon_kit::preview::{
    Backdrop, CompareMode, ComparePicture, CompareState, ImageCompare, MIN_PIXEL_GRID_SCALE,
    OpacitySlider, PictureLabel, PreviewFrame, ZoomBar, ZoomLabels, ZoomStep, metrics,
};
use tenon_model::{DiffSides, FileDiff};

use crate::i18n::fl;
use crate::preview::aseprite::{self, AsepriteDocument};
use crate::preview::image::{self as picture, Info};
use crate::preview::spritesheet::{self, ContactSheet, SheetDetection, SheetGrid};
use crate::settings::{ImageBackdrop, ImageMode, ImagePixelMode};
use crate::ui::diff_settings;
use crate::ui::icons::Ph;

/// Maximum pixel count eagerly decoded into RGBA on the background thread for crisp
/// pixel-art upscaling and sprite sheet analysis.
const MAX_EAGER_DECODE_PIXELS: u64 = 16_000_000;
/// Maximum cached GPU [`RenderImage`]s per view before oldest entries are dropped.
const MAX_RENDER_CACHE: usize = 12;
/// Preset frame rates for sprite sheet flipbook playback.
const FPS_PRESETS: [u32; 5] = [6, 8, 12, 16, 24];
/// Default index into [`FPS_PRESETS`] (`12 fps`).
const DEFAULT_FPS_INDEX: usize = 2;

static NEXT_SIDE_ID: AtomicU64 = AtomicU64::new(1);

/// The raster/vector format an image path is decoded as, from its extension.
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

/// Whether `path` is handled by the image preview (standard images plus `.aseprite`/`.ase`).
pub(super) fn is_supported(path: &str) -> bool {
    format(path).is_some() || aseprite::is_aseprite(path)
}

/// One version of the picture: raw encoded bytes (when standard), decoded RGBA pixels,
/// optional Aseprite document, sprite sheet detection and metadata.
#[derive(Clone)]
struct Side {
    id: u64,
    image: Option<Arc<Image>>,
    rgba: Option<Arc<RgbaImage>>,
    aseprite: Option<Arc<AsepriteDocument>>,
    sheet: Option<SheetDetection>,
    bytes: usize,
    info: Option<Info>,
    is_svg: bool,
}

impl Side {
    /// Whether this side is a native multi-frame GIF/WebP animation (played by GPUI).
    fn is_native_animation(&self) -> bool {
        self.aseprite.is_none() && self.info.is_some_and(|info| info.frames > 1)
    }

    /// Whether crisp nearest-neighbor rendering makes sense for this picture in `Auto` mode.
    fn is_pixel_art(&self) -> bool {
        if self.is_svg {
            return false;
        }
        if self.aseprite.is_some() {
            return true;
        }
        if self.sheet.as_ref().is_some_and(|s| s.auto_sheet) {
            return true;
        }
        self.info
            .is_some_and(|info| picture::is_pixel_art_size(info.size))
    }

    /// Frame count for a chosen sprite grid (or native Aseprite frames).
    fn frame_count(&self, grid: Option<SheetGrid>) -> usize {
        if let Some(doc) = &self.aseprite {
            return doc.frames.len();
        }
        if let Some(grid) = grid {
            return grid.frame_count().min(spritesheet::MAX_SHEET_FRAMES);
        }
        1
    }

    /// Extracts all frames for contact-sheet layout or frame diffing.
    fn extract_frames(&self, grid: Option<SheetGrid>) -> Vec<RgbaImage> {
        if let Some(doc) = &self.aseprite {
            return doc.frames.iter().map(|f| f.image.clone()).collect();
        }
        if let (Some(rgba), Some(grid)) = (&self.rgba, grid) {
            return spritesheet::slice_all(rgba, grid);
        }
        Vec::new()
    }

    /// Extracts one frame by index (clamped if needed).
    fn frame_at(&self, index: usize, grid: Option<SheetGrid>) -> Option<RgbaImage> {
        if let Some(doc) = &self.aseprite {
            return doc.frames.get(index).map(|f| f.image.clone());
        }
        if let (Some(rgba), Some(grid)) = (&self.rgba, grid) {
            return spritesheet::slice_frame(rgba, grid, index);
        }
        None
    }

    /// Frame duration in milliseconds for Aseprite animations, or `None` for sprite sheets.
    fn frame_duration_ms(&self, index: usize) -> Option<u32> {
        self.aseprite
            .as_ref()
            .and_then(|doc| doc.frames.get(index))
            .map(|frame| frame.duration_ms)
    }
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
        let same_side = |a: &Option<Side>, b: &Option<Side>| match (a, b) {
            (None, None) => true,
            (Some(a), Some(b)) => {
                if a.bytes != b.bytes || a.info != b.info {
                    return false;
                }
                match (&a.image, &b.image) {
                    (Some(ia), Some(ib)) => ia.id == ib.id,
                    (None, None) => match (&a.rgba, &b.rgba) {
                        (Some(ra), Some(rb)) => ra.as_raw() == rb.as_raw(),
                        _ => false,
                    },
                    _ => false,
                }
            }
            _ => false,
        };
        same_side(&self.old, &other.old) && same_side(&self.new, &other.new)
    }

    /// Whether the two versions can be compared pixel by pixel.
    fn comparable(&self) -> bool {
        let raster = |side: &Option<Side>| {
            side.as_ref()
                .is_some_and(|side| !side.is_svg && (side.rgba.is_some() || side.image.is_some()))
        };
        raster(&self.old) && raster(&self.new)
    }

    /// The primary side used to inspect sheet candidates and Aseprite metadata (prefers `new`).
    fn primary(&self) -> Option<&Side> {
        self.new.as_ref().or(self.old.as_ref())
    }

    fn is_aseprite(&self) -> bool {
        self.primary().is_some_and(|side| side.aseprite.is_some())
    }

    fn is_pixel_art(&self) -> bool {
        [&self.old, &self.new]
            .into_iter()
            .flatten()
            .any(Side::is_pixel_art)
    }

    fn sheet_candidates(&self) -> &[SheetGrid] {
        self.primary()
            .and_then(|side| side.sheet.as_ref())
            .map_or(&[], |sheet| sheet.candidates.as_slice())
    }

    /// Whether the secondary sprite/animation strip bar should be shown.
    fn has_sheet_controls(&self) -> bool {
        if let Some(doc) = self.primary().and_then(|s| s.aseprite.as_ref()) {
            return doc.frames.len() > 1 || !doc.tags.is_empty();
        }
        !self.sheet_candidates().is_empty()
    }

    /// Initial view mode when opening this file.
    fn initial_sheet_view(&self) -> SheetView {
        if let Some(doc) = self.primary().and_then(|s| s.aseprite.as_ref()) {
            if doc.frames.len() > 1 {
                return SheetView::Animate;
            }
            return SheetView::Image;
        }
        if self
            .primary()
            .and_then(|s| s.sheet.as_ref())
            .is_some_and(|sheet| sheet.auto_sheet)
        {
            return SheetView::Grid;
        }
        SheetView::Image
    }

    /// The view showing these pictures.
    pub(crate) fn into_view(self, cx: &mut App) -> Entity<ImageView> {
        cx.new(|cx| ImageView::new(self, cx))
    }
}

/// Decodes one version of a picture on a background thread.
fn load_side(bytes: Vec<u8>, path: &str, fallback_format: Option<ImageFormat>) -> Option<Side> {
    let byte_len = bytes.len();
    let id = NEXT_SIDE_ID.fetch_add(1, Ordering::Relaxed);

    if aseprite::is_aseprite(path) {
        let doc = aseprite::decode(&bytes)?;
        let info = Info {
            size: picture::Size {
                width: doc.width,
                height: doc.height,
            },
            frames: doc.frames.len(),
        };
        let first_rgba = doc.frames.first().map(|f| Arc::new(f.image.clone()));
        return Some(Side {
            id,
            image: None,
            rgba: first_rgba,
            aseprite: Some(Arc::new(doc)),
            sheet: None,
            bytes: byte_len,
            info: Some(info),
            is_svg: false,
        });
    }

    let fmt = format(path).or(fallback_format)?;
    let is_svg = fmt == ImageFormat::Svg;
    let info = picture::info(&bytes, is_svg);

    let (rgba, sheet) = if !is_svg
        && info.is_some_and(|i| {
            i.frames <= 1
                && u64::from(i.size.width) * u64::from(i.size.height) <= MAX_EAGER_DECODE_PIXELS
        }) {
        if let Ok(decoded) = image::load_from_memory(&bytes) {
            let rgba = decoded.to_rgba8();
            let detected = spritesheet::detect(&rgba);
            (Some(Arc::new(rgba)), Some(detected))
        } else {
            (None, None)
        }
    } else {
        (None, None)
    };

    Some(Side {
        id,
        image: Some(Arc::new(Image::from_bytes(fmt, bytes))),
        rgba,
        aseprite: None,
        sheet,
        bytes: byte_len,
        info,
        is_svg,
    })
}

/// The pictures of `diff`, from the file's two versions. Runs on a background thread.
pub(super) fn load(diff: &FileDiff, sides: DiffSides) -> Option<ImagePreview> {
    if !is_supported(&diff.path) {
        return None;
    }
    let new_format = format(&diff.path);
    let old_path = diff.old_path.as_deref().unwrap_or(&diff.path);
    let old = sides
        .old
        .and_then(|bytes| load_side(bytes, old_path, new_format));
    let new = sides
        .new
        .and_then(|bytes| load_side(bytes, &diff.path, new_format));
    let preview = ImagePreview {
        path: diff.path.clone(),
        old,
        new,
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

/// How a sprite sheet or multi-frame Aseprite document is presented.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SheetView {
    /// Full raw picture (with smart fit, crisp pixels, pan and zoom).
    Image,
    /// Wrapped contact sheet of all frames.
    Grid,
    /// Single-frame flipbook animation player.
    Animate,
}

impl SheetView {
    const ALL: [SheetView; 3] = [SheetView::Image, SheetView::Grid, SheetView::Animate];

    fn index(self) -> usize {
        Self::ALL.iter().position(|v| *v == self).unwrap_or(0)
    }

    fn from_index(index: usize) -> Self {
        Self::ALL.get(index).copied().unwrap_or(SheetView::Image)
    }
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
    rgba: Option<Arc<RgbaImage>>,
    result: picture::Difference,
}

/// Key for a cached GPU [`RenderImage`] generated by crisp upscaling, contact-sheet
/// composition, or flipbook frame rendering.
#[derive(Debug, Clone, PartialEq, Eq)]
enum CacheKey {
    /// Full image (or difference map) upscaled by an integer factor.
    Crisp { side_id: u64, factor: u32 },
    /// Single frame in `Animate` mode (optionally upscaled).
    Frame {
        side_id: u64,
        grid: Option<SheetGrid>,
        frame: usize,
        factor: u32,
    },
    /// Difference image of one frame in `Animate` mode.
    FrameDiff {
        old_id: u64,
        new_id: u64,
        grid: Option<SheetGrid>,
        frame: usize,
        factor: u32,
    },
    /// Wrapped contact sheet for `Grid` mode.
    Contact {
        side_id: u64,
        grid: Option<SheetGrid>,
        scale: u32,
        bucket_width: u32,
        dark_theme: bool,
        highlighted_len: usize,
    },
}

struct CachedRender {
    key: CacheKey,
    render: Arc<RenderImage>,
    /// Contact sheet geometry when `key` is [`CacheKey::Contact`].
    sheet_meta: Option<ContactMeta>,
}

#[derive(Debug, Clone, Copy)]
struct ContactMeta {
    width: u32,
    height: u32,
    columns: u32,
    cell_width: u32,
    cell_height: u32,
    gap: u32,
}

/// Shows an [`ImagePreview`]: comparison mode, crisp pixel rendering, backdrop, pixel
/// grid, zoom, drag-to-pan, sprite sheet Grid/Animate views, and `.aseprite` playback.
pub(crate) struct ImageView {
    preview: ImagePreview,
    /// `None` fits the pictures into the pane (smart-fit for small sprites and strips).
    zoom: Option<f32>,
    /// Last effective scale used while rendering (so Ctrl+wheel zooms from it cleanly).
    last_scale: f32,
    /// Where the swipe handle is, from 0 (left edge) to 1.
    split: f32,
    /// The new version's opacity in the onion skin, from 0 to 1.
    opacity: f32,
    playing: bool,
    /// Current view mode for sprite sheets / Aseprite documents.
    sheet_view: SheetView,
    /// Index into `preview.sheet_candidates()`.
    sheet_grid_index: usize,
    /// Active frame index in `Animate` mode (0-based).
    frame_index: usize,
    /// Index into [`FPS_PRESETS`] for raster sprite sheet playback.
    fps_index: usize,
    /// Active Aseprite tag index (`None` plays all frames).
    active_tag: Option<usize>,
    /// Sorted list of 0-based frame indices that differ between old and new versions.
    changed_frames: Vec<usize>,
    /// Cursor for cycling through `changed_frames`.
    changed_cursor: usize,
    /// Background flipbook playback timer task.
    playback_task: Option<Task<()>>,
    difference: Difference,
    /// Cached GPU [`RenderImage`]s (evicted via `cx.drop_image`).
    render_cache: Vec<CachedRender>,
    /// Contact sheet geometry from the most recent `Grid` render (for jump-to-frame).
    last_contact_meta: Option<ContactMeta>,
    /// Scroll handles owned by the view (primary + secondary for synced SideBySide).
    primary_scroll: ScrollHandle,
    secondary_scroll: ScrollHandle,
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

    fn new(preview: ImagePreview, cx: &mut Context<Self>) -> Self {
        let sheet_view = preview.initial_sheet_view();
        let mut view = Self {
            preview,
            zoom: None,
            last_scale: 1.,
            split: 0.5,
            opacity: 0.5,
            playing: true,
            sheet_view,
            sheet_grid_index: 0,
            frame_index: 0,
            fps_index: DEFAULT_FPS_INDEX,
            active_tag: None,
            changed_frames: Vec::new(),
            changed_cursor: 0,
            playback_task: None,
            difference: Difference::NotStarted,
            render_cache: Vec::new(),
            last_contact_meta: None,
            primary_scroll: ScrollHandle::new(),
            secondary_scroll: ScrollHandle::new(),
            stage: Rc::default(),
            area: (0., 0.),
        };
        view.recompute_changed_frames();
        view.sync_playback(cx);
        view
    }

    /// Shows `preview` instead. A refresh of the same file keeps the zoom and handles;
    /// another file starts afresh.
    pub(crate) fn set_preview(&mut self, preview: ImagePreview, cx: &mut Context<Self>) {
        if self.preview.same_pictures(&preview) && self.preview.path == preview.path {
            return;
        }
        self.clear_render_cache(cx);
        if self.preview.path != preview.path {
            self.zoom = None;
            self.split = 0.5;
            self.playing = true;
            self.sheet_view = preview.initial_sheet_view();
            self.sheet_grid_index = 0;
            self.frame_index = 0;
            self.active_tag = None;
            self.changed_cursor = 0;
            self.primary_scroll.set_offset(point(px(0.), px(0.)));
            self.secondary_scroll.set_offset(point(px(0.), px(0.)));
        }
        self.preview = preview;
        self.difference = Difference::NotStarted;
        self.last_contact_meta = None;
        self.recompute_changed_frames();
        self.clamp_frame_index();
        self.sync_playback(cx);
        cx.notify();
    }

    fn clear_render_cache(&mut self, cx: &mut App) {
        for entry in self.render_cache.drain(..) {
            cx.drop_image(entry.render, None);
        }
    }

    /// Currently active sprite sheet grid (for raster sheets; `None` for Aseprite).
    fn active_grid(&self) -> Option<SheetGrid> {
        if self.preview.is_aseprite() {
            return None;
        }
        let candidates = self.preview.sheet_candidates();
        candidates
            .get(self.sheet_grid_index)
            .or_else(|| candidates.first())
            .copied()
    }

    /// Total frames available across old/new in Grid/Animate modes.
    fn total_frames(&self) -> usize {
        let grid = self.active_grid();
        [&self.preview.old, &self.preview.new]
            .into_iter()
            .flatten()
            .map(|side| side.frame_count(grid))
            .max()
            .unwrap_or(1)
            .max(1)
    }

    /// Active playback frame range `(start, end)` inclusive, respecting Aseprite tags.
    fn frame_range(&self) -> (usize, usize) {
        let last = self.total_frames().saturating_sub(1);
        if let Some(tag_idx) = self.active_tag
            && let Some(tag) = self
                .preview
                .primary()
                .and_then(|s| s.aseprite.as_ref())
                .and_then(|doc| doc.tags.get(tag_idx))
        {
            return (tag.from.min(last), tag.to.min(last));
        }
        (0, last)
    }

    fn clamp_frame_index(&mut self) {
        let (start, end) = self.frame_range();
        if self.frame_index < start || self.frame_index > end {
            self.frame_index = start;
        }
    }

    fn recompute_changed_frames(&mut self) {
        let (Some(old), Some(new)) = (&self.preview.old, &self.preview.new) else {
            self.changed_frames.clear();
            return;
        };
        if !self.preview.has_sheet_controls() {
            self.changed_frames.clear();
            return;
        }
        let grid = self.active_grid();
        let old_frames = old.extract_frames(grid);
        let new_frames = new.extract_frames(grid);
        if old_frames.is_empty() && new_frames.is_empty() {
            self.changed_frames.clear();
            return;
        }
        self.changed_frames = spritesheet::changed_frames(&old_frames, &new_frames);
        self.changed_cursor = 0;
    }

    fn is_flipbook_active(&self) -> bool {
        self.sheet_view == SheetView::Animate && self.total_frames() > 1
    }

    fn current_frame_delay_ms(&self) -> u64 {
        if let Some(ms) = self
            .preview
            .primary()
            .and_then(|s| s.frame_duration_ms(self.frame_index))
        {
            return u64::from(ms).max(16);
        }
        let fps = FPS_PRESETS[self.fps_index % FPS_PRESETS.len()].max(1);
        (1000 / u64::from(fps)).max(16)
    }

    /// Starts or stops the flipbook animation timer according to `sheet_view` and `playing`.
    fn sync_playback(&mut self, cx: &mut Context<Self>) {
        self.playback_task = None;
        if !self.playing || !self.is_flipbook_active() {
            return;
        }
        let delay = Duration::from_millis(self.current_frame_delay_ms());
        let task = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(delay).await;
            let _ = this.update(cx, |this, cx| {
                if !this.playing || !this.is_flipbook_active() {
                    return;
                }
                let (start, end) = this.frame_range();
                this.frame_index = if this.frame_index >= end {
                    start
                } else {
                    this.frame_index + 1
                };
                this.sync_playback(cx);
                cx.notify();
            });
        });
        self.playback_task = Some(task);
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

    /// Whether crisp nearest-neighbor scaling is active for the current picture & settings.
    fn crisp_active(&self, cx: &App) -> bool {
        match diff_settings::get(cx).image_pixel_mode {
            ImagePixelMode::Crisp => true,
            ImagePixelMode::Smooth => false,
            ImagePixelMode::Auto => self.preview.is_pixel_art(),
        }
    }

    /// Starts comparing the pixels the first time the difference is shown.
    fn ensure_difference(&mut self, cx: &mut Context<Self>) {
        if !matches!(self.difference, Difference::NotStarted) {
            return;
        }
        let (Some(old), Some(new)) = (&self.preview.old, &self.preview.new) else {
            return;
        };
        let old_rgba = old.rgba.clone();
        let new_rgba = new.rgba.clone();
        let old_img = old.image.clone();
        let new_img = new.image.clone();

        let compare = cx.background_spawn(async move {
            let diff = match (old_rgba, new_rgba) {
                (Some(a), Some(b)) => picture::difference_rgba(&a, &b),
                _ => match (old_img, new_img) {
                    (Some(a), Some(b)) => picture::difference(&a.bytes, &b.bytes),
                    _ => None,
                },
            };
            diff.map(|mut result| {
                let png = std::mem::take(&mut result.png);
                let rgba = image::load_from_memory(&png)
                    .ok()
                    .map(|img| Arc::new(img.to_rgba8()));
                Compared {
                    image: Arc::new(Image::from_bytes(ImageFormat::Png, png)),
                    rgba,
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

    /// The largest width and height of the shown versions, in picture pixels (for Image or
    /// Animate mode).
    fn content_size(&self, mode: Option<ImageMode>, compared: Option<&Compared>) -> Option<Size> {
        if self.sheet_view == SheetView::Animate
            && let Some(grid) = self.active_grid()
        {
            return Some(Size {
                width: grid.frame_width as f32,
                height: grid.frame_height as f32,
            });
        }
        if mode == Some(ImageMode::Difference) && self.sheet_view == SheetView::Image {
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

    /// Scrolls the viewport(s) to center `(target_x, target_y)` in content pixels.
    fn scroll_to_point(&self, target_x: f32, target_y: f32) {
        for handle in [&self.primary_scroll, &self.secondary_scroll] {
            let max = handle.max_offset();
            let bounds = handle.bounds();
            let vw = f32::from(bounds.size.width).max(self.area.0).max(1.);
            let vh = f32::from(bounds.size.height).max(self.area.1).max(1.);
            let ox = -(target_x - vw / 2.);
            let oy = -(target_y - vh / 2.);
            let min_x = -f32::from(max.x).max(0.);
            let min_y = -f32::from(max.y).max(0.);
            handle.set_offset(point(px(ox.clamp(min_x, 0.)), px(oy.clamp(min_y, 0.))));
        }
    }

    /// Focuses the changed pixel area in `Difference` mode (zooming in if tiny).
    fn jump_to_changed_area(&mut self, cx: &mut Context<Self>) {
        let area = match &self.difference {
            Difference::Done(Some(compared)) => compared.result.changed_area,
            _ => None,
        };
        let Some((x, y, w, h)) = area else {
            return;
        };
        let target_scale = if self.last_scale < 2. && w.max(h) < 160 {
            let desired = 4.0f32
                .min((self.area.0 / w.max(1) as f32).min(self.area.1 / h.max(1) as f32) * 0.5)
                .max(2.);
            self.zoom = Some(desired.round().max(2.));
            desired.round().max(2.)
        } else {
            self.last_scale
        };
        let cx_pt = (x as f32 + w as f32 / 2.) * target_scale;
        let cy_pt = (y as f32 + h as f32 / 2.) * target_scale;
        self.scroll_to_point(cx_pt, cy_pt);
        cx.notify();
    }

    /// Jumps to the next changed frame in `Animate` or `Grid` mode.
    fn jump_to_next_changed_frame(&mut self, cx: &mut Context<Self>) {
        if self.changed_frames.is_empty() {
            return;
        }
        let target = self.changed_frames[self.changed_cursor % self.changed_frames.len()];
        self.changed_cursor = (self.changed_cursor + 1) % self.changed_frames.len();
        match self.sheet_view {
            SheetView::Animate => {
                self.playing = false;
                self.active_tag = None;
                self.frame_index = target;
                self.sync_playback(cx);
            }
            SheetView::Grid => {
                if let Some(meta) = self.last_contact_meta {
                    let col = (target as u32) % meta.columns.max(1);
                    let row = (target as u32) / meta.columns.max(1);
                    let stride_x = meta.cell_width + meta.gap;
                    let stride_y = meta.cell_height + meta.gap;
                    let cx_pt = (col * stride_x + meta.cell_width / 2) as f32;
                    let cy_pt = (row * stride_y + meta.cell_height / 2) as f32;
                    self.scroll_to_point(cx_pt, cy_pt);
                }
            }
            SheetView::Image => {
                self.jump_to_changed_area(cx);
                return;
            }
        }
        cx.notify();
    }

    /// Looks up or builds a cached GPU [`RenderImage`], dropping evicted images cleanly.
    fn get_or_build_render(
        &mut self,
        key: CacheKey,
        cx: &mut App,
        build: impl FnOnce() -> Option<(RgbaImage, Option<ContactMeta>)>,
    ) -> Option<(Arc<RenderImage>, Option<ContactMeta>)> {
        if let Some(entry) = self.render_cache.iter().find(|e| e.key == key) {
            return Some((Arc::clone(&entry.render), entry.sheet_meta));
        }
        let (rgba, meta) = build()?;
        let render = rgba_to_render_image(&rgba);
        if self.render_cache.len() >= MAX_RENDER_CACHE {
            let evicted = self.render_cache.remove(0);
            cx.drop_image(evicted.render, None);
        }
        self.render_cache.push(CachedRender {
            key,
            render: Arc::clone(&render),
            sheet_meta: meta,
        });
        Some((render, meta))
    }

    /// Integer scale used for contact-sheet cells in `Grid` mode.
    fn grid_cell_scale(&self) -> u32 {
        if let Some(zoom) = self.zoom {
            return (zoom.round() as u32).clamp(1, 8);
        }
        let frame_h = self
            .active_grid()
            .map(|g| g.frame_height)
            .or_else(|| {
                self.preview
                    .primary()
                    .and_then(|s| s.info)
                    .map(|i| i.size.height)
            })
            .unwrap_or(32)
            .max(1);
        // Aim for ~72-96px cells so frames are legible while fitting many per row.
        ((84. / frame_h as f32).round() as u32).clamp(1, 4)
    }
}

/// Converts an `RgbaImage` directly into a GPUI [`RenderImage`] (BGRA byte order).
fn rgba_to_render_image(source: &RgbaImage) -> Arc<RenderImage> {
    let mut bgra = source.clone();
    for pixel in bgra.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    Arc::new(RenderImage::new(vec![ImageFrame::new(bgra)]))
}

fn to_kit_backdrop(backdrop: ImageBackdrop) -> Backdrop {
    match backdrop {
        ImageBackdrop::Checker => Backdrop::Checker,
        ImageBackdrop::CheckerLight => Backdrop::CheckerLight,
        ImageBackdrop::SolidDark => Backdrop::SolidDark,
        ImageBackdrop::SolidLight => Backdrop::SolidLight,
        ImageBackdrop::SolidNeutral => Backdrop::SolidNeutral,
    }
}

fn backdrop_label(backdrop: ImageBackdrop) -> String {
    match backdrop {
        ImageBackdrop::Checker => fl!("image-backdrop-checker"),
        ImageBackdrop::CheckerLight => fl!("image-backdrop-checker-light"),
        ImageBackdrop::SolidDark => fl!("image-backdrop-solid-dark"),
        ImageBackdrop::SolidLight => fl!("image-backdrop-solid-light"),
        ImageBackdrop::SolidNeutral => fl!("image-backdrop-solid-neutral"),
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
        if mode == Some(ImageMode::Difference) && self.sheet_view == SheetView::Image {
            self.ensure_difference(cx);
        }
        let compared = match &self.difference {
            Difference::Done(compared) => compared.clone(),
            _ => None,
        };
        let stage = self.stage.get();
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

        let allow_smart_enlarge = !self.is_svg();
        let fit = if self.sheet_view == SheetView::Grid {
            self.grid_cell_scale() as f32
        } else {
            content.map_or(1., |content| {
                picture::smart_fit_scale(
                    content.as_picture(),
                    (available.0.max(1.), available.1.max(1.)),
                    allow_smart_enlarge,
                )
            })
        };
        let scale = self.scale(fit);
        self.last_scale = scale;

        let crisp = self.crisp_active(cx);
        let prefs = diff_settings::get(cx);
        let backdrop = to_kit_backdrop(prefs.image_backdrop);
        let pixel_grid = (prefs.image_pixel_grid
            && self.sheet_view != SheetView::Grid
            && scale >= MIN_PIXEL_GRID_SCALE)
            .then_some(scale);

        let body = match self.sheet_view {
            SheetView::Grid => self.render_grid_view(mode, backdrop, cx),
            SheetView::Animate => {
                self.render_animate_view(mode, scale, crisp, backdrop, pixel_grid, cx)
            }
            SheetView::Image => match (mode, content) {
                (Some(ImageMode::Swipe | ImageMode::Onion), Some(_)) => self.render_overlay(
                    mode == Some(ImageMode::Swipe),
                    scale,
                    crisp,
                    backdrop,
                    pixel_grid,
                    cx,
                ),
                (Some(ImageMode::Difference), _) => {
                    self.render_difference(compared.clone(), scale, crisp, backdrop, pixel_grid, cx)
                }
                _ => self.render_side_by_side(
                    content.map(|_| scale),
                    crisp,
                    backdrop,
                    pixel_grid,
                    cx,
                ),
            },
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
                let current = this.last_scale;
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

        let stage_with_sheet_bar = if self.preview.has_sheet_controls() {
            v_flex()
                .size_full()
                .min_h_0()
                .min_w_0()
                .child(self.render_sheet_bar(cx))
                .child(stage)
                .into_any_element()
        } else {
            stage.into_any_element()
        };

        self.render_frame(mode, fit, compared.as_deref(), stage_with_sheet_bar, cx)
    }
}

impl ImageView {
    /// Secondary compact bar for sprite sheets and multi-frame `.aseprite` files:
    /// `[Image | Grid | Animate]`, detected frame size / Aseprite tags, changed-frame jump
    /// and flipbook playback controls.
    fn render_sheet_bar(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let this = cx.entity();
        let view_switch = Segmented::new(
            "image-sheet-view",
            [
                Segment::new(fl!("image-view-image")),
                Segment::new(fl!("image-view-grid")),
                Segment::new(fl!("image-view-animate")),
            ],
        )
        .small()
        .selected(self.sheet_view.index())
        .on_change(move |index, _, cx| {
            this.update(cx, |this, cx| {
                let next = SheetView::from_index(index);
                if this.sheet_view != next {
                    this.sheet_view = next;
                    this.zoom = None;
                    this.primary_scroll.set_offset(point(px(0.), px(0.)));
                    this.secondary_scroll.set_offset(point(px(0.), px(0.)));
                    this.sync_playback(cx);
                    cx.notify();
                }
            });
        });

        let mut bar = h_flex()
            .flex_none()
            .px_3()
            .py_1()
            .gap_2()
            .border_b_1()
            .border_color(theme.border)
            .bg(theme.muted.opacity(0.35))
            .items_center()
            .child(view_switch);

        // Raster sprite sheet grid size cycler (when Grid or Animate is active).
        if let Some(grid) = self.active_grid()
            && self.sheet_view != SheetView::Image
        {
            let candidates = self.preview.sheet_candidates();
            let label = fl!(
                "image-sheet-grid",
                width = grid.frame_width,
                height = grid.frame_height,
                count = grid.frame_count().min(spritesheet::MAX_SHEET_FRAMES)
            );
            bar = bar.child(
                ActionButton::ghost("image-sheet-grid-size", label)
                    .xsmall()
                    .tooltip(fl!("image-sheet-grid-tooltip"))
                    .disabled(candidates.len() <= 1)
                    .on_click(cx.listener(|this, _, _, cx| {
                        let len = this.preview.sheet_candidates().len();
                        if len > 1 {
                            this.sheet_grid_index = (this.sheet_grid_index + 1) % len;
                            this.frame_index = 0;
                            this.clear_render_cache(cx);
                            this.recompute_changed_frames();
                            this.clamp_frame_index();
                            this.sync_playback(cx);
                            cx.notify();
                        }
                    })),
            );
        }

        // Aseprite tags switcher (when tags exist).
        if let Some(doc) = self.preview.primary().and_then(|s| s.aseprite.as_ref())
            && !doc.tags.is_empty()
        {
            let tag_label = self
                .active_tag
                .and_then(|idx| doc.tags.get(idx))
                .map_or_else(|| fl!("image-tag-all"), |tag| tag.name.clone());
            let tag_count = doc.tags.len();
            bar = bar.child(
                ActionButton::ghost("image-aseprite-tag", tag_label)
                    .xsmall()
                    .icon(Ph::Tag)
                    .selected(self.active_tag.is_some())
                    .tooltip(fl!("image-tag-tooltip"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.active_tag = match this.active_tag {
                            None => Some(0),
                            Some(idx) if idx + 1 < tag_count => Some(idx + 1),
                            Some(_) => None,
                        };
                        this.clamp_frame_index();
                        this.sync_playback(cx);
                        cx.notify();
                    })),
            );
        }

        // Changed frame count + jump button when comparing two versions.
        if !self.changed_frames.is_empty() && self.sheet_view != SheetView::Image {
            bar = bar
                .child(div().text_xs().text_color(theme.warning).child(fl!(
                    "image-changed-frames",
                    count = self.changed_frames.len()
                )))
                .child(
                    IconButton::new(
                        "image-next-changed-frame",
                        Ph::Crosshair,
                        fl!("image-next-changed-frame"),
                    )
                    .xsmall()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.jump_to_next_changed_frame(cx);
                    })),
                );
        }

        bar = bar.child(div().flex_1());

        // Flipbook playback controls in Animate mode.
        if self.sheet_view == SheetView::Animate {
            let total = self.total_frames();
            let (play_icon, play_label) = if self.playing {
                (Ph::Pause, fl!("image-pause"))
            } else {
                (Ph::Play, fl!("image-play"))
            };
            bar = bar
                .child(
                    IconButton::new("image-prev-frame", Ph::SkipBack, fl!("image-prev-frame"))
                        .xsmall()
                        .disabled(total <= 1)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.playing = false;
                            let (start, end) = this.frame_range();
                            this.frame_index = if this.frame_index <= start {
                                end
                            } else {
                                this.frame_index - 1
                            };
                            this.sync_playback(cx);
                            cx.notify();
                        })),
                )
                .child(
                    IconButton::new("image-flipbook-play", play_icon, play_label)
                        .xsmall()
                        .disabled(total <= 1)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.playing = !this.playing;
                            this.sync_playback(cx);
                            cx.notify();
                        })),
                )
                .child(
                    IconButton::new("image-next-frame", Ph::SkipForward, fl!("image-next-frame"))
                        .xsmall()
                        .disabled(total <= 1)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.playing = false;
                            let (start, end) = this.frame_range();
                            this.frame_index = if this.frame_index >= end {
                                start
                            } else {
                                this.frame_index + 1
                            };
                            this.sync_playback(cx);
                            cx.notify();
                        })),
                )
                .child(div().text_xs().text_color(theme.muted_foreground).child({
                    let current = self.frame_index + 1;
                    fl!("image-frame-counter", current = current, total = total)
                }));

            if !self.preview.is_aseprite() {
                let fps = FPS_PRESETS[self.fps_index % FPS_PRESETS.len()];
                bar = bar.child(
                    ActionButton::ghost("image-fps", fl!("image-fps", fps = fps))
                        .xsmall()
                        .tooltip(fl!("image-fps-tooltip"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.fps_index = (this.fps_index + 1) % FPS_PRESETS.len();
                            this.sync_playback(cx);
                            cx.notify();
                        })),
                );
            }
        }

        bar.into_any_element()
    }

    /// The top bar: comparison modes, onion/diff meta, crisp/grid/backdrop toggles, play
    /// (for native GIF/WebP) and zoom.
    fn render_frame(
        &self,
        mode: Option<ImageMode>,
        fit: f32,
        compared: Option<&Compared>,
        stage: impl IntoElement,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let native_animated = [&self.preview.old, &self.preview.new]
            .into_iter()
            .flatten()
            .any(Side::is_native_animation);
        let current = self.scale(fit);
        let this = cx.entity();
        let prefs = diff_settings::get(cx);
        let crisp = self.crisp_active(cx);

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
            Some(ImageMode::Difference) if self.sheet_view == SheetView::Image => {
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
                frame = frame.meta(text);
                if compared.is_some_and(|c| c.result.changed_area.is_some()) {
                    frame = frame.meta(
                        IconButton::new(
                            "image-jump-change",
                            Ph::Crosshair,
                            fl!("image-jump-change"),
                        )
                        .xsmall()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.jump_to_changed_area(cx);
                        })),
                    );
                }
                frame
            }
            _ => frame,
        };

        if native_animated {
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

        // Crisp nearest-neighbor pixel toggle (for raster & Aseprite files).
        if !self.is_svg() {
            let crisp_label = if crisp {
                fl!("image-pixel-crisp")
            } else {
                fl!("image-pixel-smooth")
            };
            frame = frame
                .action(
                    IconButton::new("image-crisp", Ph::SquaresFour, crisp_label)
                        .selected(crisp)
                        .on_click(move |_, _, cx| {
                            diff_settings::update(cx, |preferences| {
                                preferences.image_pixel_mode = if crisp {
                                    ImagePixelMode::Smooth
                                } else {
                                    ImagePixelMode::Crisp
                                };
                            });
                        }),
                )
                .action(
                    IconButton::new("image-pixel-grid", Ph::GridFour, fl!("image-pixel-grid"))
                        .selected(prefs.image_pixel_grid)
                        .on_click(move |_, _, cx| {
                            diff_settings::update(cx, |preferences| {
                                preferences.image_pixel_grid = !preferences.image_pixel_grid;
                            });
                        }),
                );
        }

        // Backdrop cycler (checkerboard / light checker / dark / light / gray).
        frame = frame.action(
            IconButton::new(
                "image-backdrop",
                Ph::Checkerboard,
                backdrop_label(prefs.image_backdrop),
            )
            .selected(prefs.image_backdrop != ImageBackdrop::Checker)
            .on_click(move |_, _, cx| {
                diff_settings::update(cx, |preferences| {
                    preferences.image_backdrop = preferences.image_backdrop.next();
                });
            }),
        );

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

    /// Renders one version of the full picture (`Image` mode), using crisp nearest-neighbor
    /// upscaling when `crisp` is active and `scale > 1`.
    fn picture(
        &mut self,
        id: &'static str,
        side: &Side,
        scale: Option<f32>,
        crisp: bool,
        label: PictureLabel,
        cx: &mut App,
    ) -> ComparePicture {
        let factor = scale
            .filter(|&s| crisp && s > 1.001 && !side.is_native_animation())
            .map(|s| (s.ceil() as u32).clamp(2, 16));

        let element: AnyElement = if let (Some(factor), Some(rgba)) = (factor, &side.rgba) {
            let rgba = Arc::clone(rgba);
            let key = CacheKey::Crisp {
                side_id: side.id,
                factor,
            };
            if let Some((render, _)) = self.get_or_build_render(key, cx, || {
                let up = picture::upscale_nearest(&rgba, factor).unwrap_or_else(|| (*rgba).clone());
                Some((up, None))
            }) {
                img(render).size_full().into_any_element()
            } else {
                div().into_any_element()
            }
        } else if let Some(image) = &side.image {
            let el = img(Arc::clone(image)).size_full();
            if self.playing {
                el.id(id).into_any_element()
            } else {
                el.into_any_element()
            }
        } else if let Some(rgba) = &side.rgba {
            let rgba = Arc::clone(rgba);
            let key = CacheKey::Crisp {
                side_id: side.id,
                factor: 1,
            };
            if let Some((render, _)) =
                self.get_or_build_render(key, cx, || Some(((*rgba).clone(), None)))
            {
                img(render).size_full().into_any_element()
            } else {
                div().into_any_element()
            }
        } else {
            div().into_any_element()
        };

        match (scale, side.info) {
            (Some(scale), Some(info)) => {
                let (width, height) = Size::from(info.size).scaled(scale);
                ComparePicture::new(element, width, height).label(label)
            }
            _ => {
                let (width, height) = (px(self.area.0), px(self.area.1));
                let fitted = if let Some(image) = &side.image {
                    img(Arc::clone(image))
                        .size_full()
                        .object_fit(ObjectFit::ScaleDown)
                        .into_any_element()
                } else {
                    element
                };
                ComparePicture::new(fitted, width, height).label(label)
            }
        }
    }

    /// The comparison's element: passes state, backdrop, pixel grid and owned scroll handles.
    fn compare(
        &self,
        mode: CompareMode,
        before: Option<ComparePicture>,
        after: Option<ComparePicture>,
        backdrop: Backdrop,
        pixel_grid: Option<f32>,
        cx: &mut Context<Self>,
    ) -> ImageCompare {
        let this = cx.entity();
        ImageCompare::new("image-compare", mode, before, after)
            .handle_label(fl!("image-swipe-position"))
            .backdrop(backdrop)
            .pixel_grid(pixel_grid)
            .scroll_handles(self.primary_scroll.clone(), self.secondary_scroll.clone())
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

    /// Renders `Grid` (Contact Sheet) mode: wraps all frames into crisp rows.
    fn render_grid_view(
        &mut self,
        mode: Option<ImageMode>,
        backdrop: Backdrop,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let grid = self.active_grid();
        let cell_scale = self.grid_cell_scale();
        let bucket_width = (((self.area.0.max(200.) / 32.).floor() as u32) * 32).max(200);
        let dark_theme = cx.theme().is_dark();
        let border_color = if dark_theme {
            [95, 100, 114, 150]
        } else {
            [150, 156, 170, 170]
        };
        let highlight_color = [255, 0, 170, 255];
        let total = self.total_frames();
        // Highlight individual changed frames only when a subset differs; when every frame
        // changed (e.g., a whole-sprite palette tweak), subtle neutral borders stay cleaner.
        let highlighted = if self.changed_frames.len() < total {
            self.changed_frames.clone()
        } else {
            Vec::new()
        };

        let both = self.preview.old.is_some() && self.preview.new.is_some();
        let title = |old: bool| match (old, both) {
            (true, true) => fl!("image-before"),
            (false, true) => fl!("image-after"),
            (true, false) => fl!("image-deleted"),
            (false, false) => fl!("image-added"),
        };

        let old_side = self.preview.old.clone();
        let new_side = self.preview.new.clone();

        let mut make_contact = |side: &Side, is_old: bool| -> Option<ComparePicture> {
            let key = CacheKey::Contact {
                side_id: side.id,
                grid,
                scale: cell_scale,
                bucket_width,
                dark_theme,
                highlighted_len: highlighted.len(),
            };
            let (render, meta) = self.get_or_build_render(key, cx, || {
                let frames = side.extract_frames(grid);
                let sheet: ContactSheet = spritesheet::build_contact_sheet(
                    &frames,
                    bucket_width as f32,
                    cell_scale,
                    &highlighted,
                    border_color,
                    highlight_color,
                )?;
                let meta = ContactMeta {
                    width: sheet.image.width(),
                    height: sheet.image.height(),
                    columns: sheet.columns,
                    cell_width: sheet.cell_width,
                    cell_height: sheet.cell_height,
                    gap: sheet.gap,
                };
                Some((sheet.image, Some(meta)))
            })?;
            let meta = meta?;
            self.last_contact_meta = Some(meta);
            let label = picture_label(side, title(is_old), false);
            Some(
                ComparePicture::new(
                    img(render).size_full(),
                    px(meta.width as f32),
                    px(meta.height as f32),
                )
                .label(label),
            )
        };

        let before = old_side.as_ref().and_then(|s| make_contact(s, true));
        let after = new_side.as_ref().and_then(|s| make_contact(s, false));

        let compare_mode = match mode {
            Some(ImageMode::Swipe) => CompareMode::Swipe,
            Some(ImageMode::Onion) => CompareMode::Onion,
            _ => CompareMode::SideBySide,
        };
        div()
            .absolute()
            .inset_0()
            .child(self.compare(compare_mode, before, after, backdrop, None, cx))
            .into_any_element()
    }

    /// Renders `Animate` (Flipbook) mode: active frame with synchronized before/after
    /// comparison across Side by side, Swipe, Onion skin and Difference.
    fn render_animate_view(
        &mut self,
        mode: Option<ImageMode>,
        scale: f32,
        crisp: bool,
        backdrop: Backdrop,
        pixel_grid: Option<f32>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let grid = self.active_grid();
        let frame_idx = self.frame_index;
        let factor = if crisp && scale > 1.001 {
            (scale.ceil() as u32).clamp(2, 16)
        } else {
            1
        };

        let old_side = self.preview.old.clone();
        let new_side = self.preview.new.clone();

        if mode == Some(ImageMode::Difference)
            && let (Some(old), Some(new)) = (&old_side, &new_side)
        {
            let key = CacheKey::FrameDiff {
                old_id: old.id,
                new_id: new.id,
                grid,
                frame: frame_idx,
                factor,
            };
            let old_frame = old.frame_at(frame_idx, grid);
            let new_frame = new.frame_at(frame_idx, grid);
            let diff = match (&old_frame, &new_frame) {
                (Some(a), Some(b)) => picture::difference_rgba(a, b),
                _ => None,
            };
            if let Some(diff) = diff {
                let diff_png = diff.png.clone();
                let diff_size: Size = diff.size.into();
                let (w, h) = diff_size.scaled(scale);
                if let Some((render, _)) = self.get_or_build_render(key, cx, || {
                    let rgba = image::load_from_memory(&diff_png).ok()?.to_rgba8();
                    let out = if factor > 1 {
                        picture::upscale_nearest(&rgba, factor).unwrap_or(rgba)
                    } else {
                        rgba
                    };
                    Some((out, None))
                }) {
                    let mark = diff.changed_area.map(|(x, y, cw, ch)| {
                        let margin = px(4.);
                        Bounds::new(
                            point(px(x as f32 * scale) - margin, px(y as f32 * scale) - margin),
                            size(
                                px(cw as f32 * scale) + margin * 2.,
                                px(ch as f32 * scale) + margin * 2.,
                            ),
                        )
                    });
                    let after = ComparePicture::new(img(render).size_full(), w, h);
                    let mut compare = self.compare(
                        CompareMode::Difference,
                        None,
                        Some(after),
                        backdrop,
                        pixel_grid,
                        cx,
                    );
                    if let Some(mark) = mark {
                        compare = compare.mark(mark);
                    }
                    return div().absolute().inset_0().child(compare).into_any_element();
                }
            }
        }

        let both = old_side.is_some() && new_side.is_some();
        let title = |old: bool| match (old, both) {
            (true, true) => fl!("image-before"),
            (false, true) => fl!("image-after"),
            (true, false) => fl!("image-deleted"),
            (false, false) => fl!("image-added"),
        };

        let mut make_frame_pic = |side: &Side, is_old: bool| -> Option<ComparePicture> {
            let key = CacheKey::Frame {
                side_id: side.id,
                grid,
                frame: frame_idx,
                factor,
            };
            let frame_size = grid
                .map(|g| Size {
                    width: g.frame_width as f32,
                    height: g.frame_height as f32,
                })
                .or_else(|| side.info.map(|i| i.size.into()))?;
            let (w, h) = frame_size.scaled(scale);
            let (render, _) = self.get_or_build_render(key, cx, || {
                let raw = side.frame_at(frame_idx, grid)?;
                let out = if factor > 1 {
                    picture::upscale_nearest(&raw, factor).unwrap_or(raw)
                } else {
                    raw
                };
                Some((out, None))
            })?;
            let label = picture_label(side, title(is_old), false);
            Some(ComparePicture::new(img(render).size_full(), w, h).label(label))
        };

        let before = old_side.as_ref().and_then(|s| make_frame_pic(s, true));
        let after = new_side.as_ref().and_then(|s| make_frame_pic(s, false));
        let compare_mode = match mode {
            Some(ImageMode::Swipe) => CompareMode::Swipe,
            Some(ImageMode::Onion) => CompareMode::Onion,
            _ => CompareMode::SideBySide,
        };
        div()
            .absolute()
            .inset_0()
            .child(self.compare(compare_mode, before, after, backdrop, pixel_grid, cx))
            .into_any_element()
    }

    /// Before and after next to each other (or the one version there is), each with its
    /// label.
    fn render_side_by_side(
        &mut self,
        scale: Option<f32>,
        crisp: bool,
        backdrop: Backdrop,
        pixel_grid: Option<f32>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let old_side = self.preview.old.clone();
        let new_side = self.preview.new.clone();
        let both = old_side.is_some() && new_side.is_some();
        let title = |old: bool| match (old, both) {
            (true, true) => fl!("image-before"),
            (false, true) => fl!("image-after"),
            (true, false) => fl!("image-deleted"),
            (false, false) => fl!("image-added"),
        };
        let old_size = old_side.as_ref().and_then(|s| s.info).map(|i| i.size);
        let new_size = new_side.as_ref().and_then(|s| s.info).map(|i| i.size);

        let before = old_side.as_ref().map(|side| {
            let changed_size = old_size.zip(new_size).is_some_and(|(a, b)| a != b);
            let label = picture_label(side, title(true), changed_size);
            self.picture("image-old", side, scale, crisp, label, cx)
        });
        let after = new_side.as_ref().map(|side| {
            let changed_size = new_size.zip(old_size).is_some_and(|(a, b)| a != b);
            let label = picture_label(side, title(false), changed_size);
            self.picture("image-new", side, scale, crisp, label, cx)
        });
        div()
            .absolute()
            .inset_0()
            .child(
                self.compare(
                    CompareMode::SideBySide,
                    before,
                    after,
                    backdrop,
                    pixel_grid,
                    cx,
                )
                .checkered(scale.is_some()),
            )
            .into_any_element()
    }

    /// Both versions in one place: the new one cut at the swipe handle, or laid over the
    /// old one see-through (onion skin).
    fn render_overlay(
        &mut self,
        swipe: bool,
        scale: f32,
        crisp: bool,
        backdrop: Backdrop,
        pixel_grid: Option<f32>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (Some(old), Some(new)) = (self.preview.old.clone(), self.preview.new.clone()) else {
            return div().into_any_element();
        };
        let changed_size = old
            .info
            .zip(new.info)
            .is_some_and(|(old, new)| old.size != new.size);
        let before = self.picture(
            "image-old",
            &old,
            Some(scale),
            crisp,
            picture_label(&old, fl!("image-before"), false),
            cx,
        );
        let after = self.picture(
            "image-new",
            &new,
            Some(scale),
            crisp,
            picture_label(&new, fl!("image-after"), changed_size),
            cx,
        );
        let mode = if swipe {
            CompareMode::Swipe
        } else {
            CompareMode::Onion
        };
        div()
            .absolute()
            .inset_0()
            .child(self.compare(mode, Some(before), Some(after), backdrop, pixel_grid, cx))
            .into_any_element()
    }

    /// The changed pixels in a bright color over a faded copy of the picture, with a frame
    /// around the changed area so small changes are found.
    fn render_difference(
        &mut self,
        compared: Option<Rc<Compared>>,
        scale: f32,
        crisp: bool,
        backdrop: Backdrop,
        pixel_grid: Option<f32>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(compared) = compared else {
            return div().into_any_element();
        };
        let content: Size = compared.result.size.into();
        let (width, height) = content.scaled(scale);
        let mark = compared.result.changed_area.map(|(x, y, w, h)| {
            let margin = px(4.);
            Bounds::new(
                point(px(x as f32 * scale) - margin, px(y as f32 * scale) - margin),
                size(
                    px(w as f32 * scale) + margin * 2.,
                    px(h as f32 * scale) + margin * 2.,
                ),
            )
        });
        let element: AnyElement = if crisp
            && scale > 1.001
            && let Some(rgba) = &compared.rgba
        {
            let factor = (scale.ceil() as u32).clamp(2, 16);
            let key = CacheKey::Crisp {
                side_id: compared.image.id,
                factor,
            };
            let rgba = Arc::clone(rgba);
            if let Some((render, _)) = self.get_or_build_render(key, cx, || {
                let up = picture::upscale_nearest(&rgba, factor).unwrap_or_else(|| (*rgba).clone());
                Some((up, None))
            }) {
                img(render).size_full().into_any_element()
            } else {
                img(Arc::clone(&compared.image))
                    .size_full()
                    .into_any_element()
            }
        } else {
            img(Arc::clone(&compared.image))
                .size_full()
                .into_any_element()
        };
        let after = ComparePicture::new(element, width, height);
        let compare = self.compare(
            CompareMode::Difference,
            None,
            Some(after),
            backdrop,
            pixel_grid,
            cx,
        );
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

/// The label over a version: Before or After, its size in pixels and bytes, frame count
/// when animated, and layer count for Aseprite files.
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
    if let Some(doc) = &side.aseprite
        && !doc.layers.is_empty()
    {
        label = label.detail(fl!("image-layers", count = doc.layers.len()));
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
        assert!(is_supported("Art/tusker.aseprite"));
        assert!(is_supported("Art/tusker.ase"));
        assert!(!is_supported("data.bin"));
    }

    #[test]
    fn percentages() {
        assert_eq!(percent(0.5), "50");
        assert_eq!(percent(0.0123), "1.2");
        assert_eq!(percent(0.000_4), "0.04");
        assert_eq!(percent(0.000_000_1), "<0.01");
    }
}
