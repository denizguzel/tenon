//! Pictures in a diff: their size and frame count, the pixels that changed between two
//! versions, and the zoom steps of the preview.

use std::io::Cursor;

use image::codecs::gif::GifDecoder;
use image::codecs::webp::WebPDecoder;
use image::{AnimationDecoder as _, ImageFormat, ImageReader, Rgba, RgbaImage};

/// Larger pictures are not compared pixel by pixel (time and memory).
const MAX_COMPARED_PIXELS: u64 = 40_000_000;
/// Frames of an animation are counted up to this many.
const MAX_COUNTED_FRAMES: usize = 10_000;
/// The color of changed pixels in a difference picture.
const CHANGED: Rgba<u8> = Rgba([255, 0, 170, 255]);
/// How strongly unchanged pixels show in a difference picture, as a share of their alpha.
const UNCHANGED_ALPHA: f32 = 0.3;

/// A picture's size in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Size {
    pub(crate) width: u32,
    pub(crate) height: u32,
}

/// What the preview shows about one version of a picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Info {
    pub(crate) size: Size,
    /// 1 for a still picture.
    pub(crate) frames: usize,
}

/// The size and frame count of `bytes`, a raster picture or (with `svg`) an SVG file.
pub(crate) fn info(bytes: &[u8], svg: bool) -> Option<Info> {
    if svg {
        let size = svg_size(std::str::from_utf8(bytes).ok()?)?;
        return Some(Info { size, frames: 1 });
    }
    let reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let format = reader.format();
    let (width, height) = reader.into_dimensions().ok()?;
    let frames = match format {
        Some(ImageFormat::Gif) => GifDecoder::new(Cursor::new(bytes))
            .map(|decoder| decoder.into_frames().take(MAX_COUNTED_FRAMES).count())
            .unwrap_or(1),
        Some(ImageFormat::WebP) => WebPDecoder::new(Cursor::new(bytes))
            .ok()
            .filter(WebPDecoder::has_animation)
            .map(|decoder| decoder.into_frames().take(MAX_COUNTED_FRAMES).count())
            .unwrap_or(1),
        _ => 1,
    };
    Some(Info {
        size: Size { width, height },
        frames: frames.max(1),
    })
}

/// The size an SVG file declares: its root element's `width` and `height` in pixels (or
/// without a unit), otherwise its `viewBox`.
pub(crate) fn svg_size(text: &str) -> Option<Size> {
    let start = text.find("<svg")?;
    let tag = &text[start..start + text[start..].find('>')?];
    let pixels = |name: &str| {
        let value = attribute(tag, name)?;
        let number = value.trim().strip_suffix("px").unwrap_or(value.trim());
        number.parse::<f32>().ok().filter(|n| *n > 0.)
    };
    let (width, height) = match (pixels("width"), pixels("height")) {
        (Some(width), Some(height)) => (width, height),
        _ => {
            let view_box: Vec<f32> = attribute(tag, "viewBox")?
                .split(|c: char| c == ',' || c.is_whitespace())
                .filter(|part| !part.is_empty())
                .map(str::parse)
                .collect::<Result<_, _>>()
                .ok()?;
            match view_box[..] {
                [_, _, width, height] if width > 0. && height > 0. => (width, height),
                _ => return None,
            }
        }
    };
    Some(Size {
        width: width.round().max(1.) as u32,
        height: height.round().max(1.) as u32,
    })
}

/// The value of attribute `name` in `tag` (the text of an opening tag).
fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let mut rest = tag;
    while let Some(at) = rest.find(name) {
        let before = rest[..at].chars().next_back();
        let after = rest[at + name.len()..].trim_start();
        rest = &rest[at + name.len()..];
        if !before.is_some_and(char::is_whitespace) {
            continue;
        }
        let Some(value) = after.strip_prefix('=') else {
            continue;
        };
        let value = value.trim_start();
        let quote = value.chars().next()?;
        if quote != '"' && quote != '\'' {
            continue;
        }
        let value = &value[1..];
        return value.find(quote).map(|end| &value[..end]);
    }
    None
}

/// Where two versions of a picture differ.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Difference {
    /// A PNG as large as the larger version: changed pixels in a bright color, the rest
    /// faded to gray.
    pub(crate) png: Vec<u8>,
    pub(crate) size: Size,
    pub(crate) changed: u64,
    /// The smallest rectangle holding every changed pixel: x, y, width, height.
    pub(crate) changed_area: Option<(u32, u32, u32, u32)>,
}

impl Difference {
    /// The changed share of the pixels, from 0 to 1.
    pub(crate) fn changed_share(&self) -> f64 {
        let total = u64::from(self.size.width) * u64::from(self.size.height);
        if total == 0 {
            0.
        } else {
            self.changed as f64 / total as f64
        }
    }
}

/// Safety cap on upscaled pixel count (nearest-neighbor texture) to keep memory modest.
const MAX_UPSCALED_PIXELS: u64 = 24_000_000;
/// Short-side threshold below which a raster picture is treated as small pixel/sprite art
/// in `Auto` crisp mode.
const PIXEL_ART_MAX_SHORT_SIDE: u32 = 256;
/// Small sprites at or below this size on both sides auto-enlarge to a crisp integer scale
/// when fitted.
const SMALL_SPRITE_MAX_SIDE: u32 = 160;
/// Target short-axis height/width in pixels when fitting an extreme aspect-ratio strip.
const STRIP_TARGET_SHORT_SIDE: f32 = 160.;

/// Compares the pixels of two decoded [`RgbaImage`]s. Returns `None` if too large.
pub(crate) fn difference_rgba(old: &RgbaImage, new: &RgbaImage) -> Option<Difference> {
    let width = old.width().max(new.width());
    let height = old.height().max(new.height());
    if u64::from(width) * u64::from(height) > MAX_COMPARED_PIXELS {
        return None;
    }
    let pixel = |picture: &RgbaImage, x: u32, y: u32| {
        (x < picture.width() && y < picture.height()).then(|| *picture.get_pixel(x, y))
    };
    let mut out = RgbaImage::new(width, height);
    let mut changed = 0;
    let (mut left, mut top, mut right, mut bottom) = (u32::MAX, u32::MAX, 0, 0);
    for y in 0..height {
        for x in 0..width {
            let (a, b) = (pixel(old, x, y), pixel(new, x, y));
            let same = match (a, b) {
                (Some(a), Some(b)) => a == b || (a[3] == 0 && b[3] == 0),
                (None, None) => true,
                _ => false,
            };
            let color = if same {
                faded(a.or(b).unwrap_or(Rgba([0, 0, 0, 0])))
            } else {
                changed += 1;
                left = left.min(x);
                top = top.min(y);
                right = right.max(x);
                bottom = bottom.max(y);
                CHANGED
            };
            out.put_pixel(x, y, color);
        }
    }
    let mut png = Vec::new();
    out.write_to(&mut Cursor::new(&mut png), ImageFormat::Png)
        .ok()?;
    Some(Difference {
        png,
        size: Size { width, height },
        changed,
        changed_area: (changed > 0).then(|| (left, top, right - left + 1, bottom - top + 1)),
    })
}

/// Compares the pixels of two versions (the first frame of an animation). `None` when a
/// version cannot be decoded or the pictures are too large.
pub(crate) fn difference(old: &[u8], new: &[u8]) -> Option<Difference> {
    let old = image::load_from_memory(old).ok()?.to_rgba8();
    let new = image::load_from_memory(new).ok()?.to_rgba8();
    difference_rgba(&old, &new)
}

/// Whether `size` looks like pixel art or a sprite/strip where crisp nearest-neighbor
/// rendering is preferable when magnified.
pub(crate) fn is_pixel_art_size(size: Size) -> bool {
    let short = size.width.min(size.height);
    let long = size.width.max(size.height);
    if short == 0 {
        return false;
    }
    // Small icons/sprites or strips with a short sprite axis.
    short <= PIXEL_ART_MAX_SHORT_SIDE && (long <= 512 || long / short >= 4)
}

/// Nearest-neighbor integer upscale of `source` by `factor` (>= 2), clamped so the
/// resulting image stays under [`MAX_UPSCALED_PIXELS`]. Returns `None` if `factor <= 1`
/// or the source itself is too large to upscale.
pub(crate) fn upscale_nearest(source: &RgbaImage, factor: u32) -> Option<RgbaImage> {
    if factor <= 1 {
        return None;
    }
    let (w, h) = source.dimensions();
    if w == 0 || h == 0 {
        return None;
    }
    // Pick the largest integer factor <= `factor` that fits under the pixel cap.
    let mut actual = factor;
    while actual > 1
        && u64::from(w) * u64::from(actual) * u64::from(h) * u64::from(actual) > MAX_UPSCALED_PIXELS
    {
        actual -= 1;
    }
    if actual <= 1 {
        return None;
    }
    let out_w = w * actual;
    let out_h = h * actual;
    let mut out = RgbaImage::new(out_w, out_h);
    let src_raw = source.as_raw();
    let dst_raw: &mut [u8] = out.as_mut();
    let row_bytes = (out_w as usize) * 4;
    for y in 0..h as usize {
        let row_start = y * (actual as usize) * row_bytes;
        // Fill first scaled row.
        for x in 0..w as usize {
            let s = (y * w as usize + x) * 4;
            let px = &src_raw[s..s + 4];
            let base = row_start + x * (actual as usize) * 4;
            for rep in 0..actual as usize {
                let d = base + rep * 4;
                dst_raw[d..d + 4].copy_from_slice(px);
            }
        }
        // Duplicate the scaled row `actual - 1` times.
        let (first_and_before, after) = dst_raw.split_at_mut(row_start + row_bytes);
        let first_row = &first_and_before[row_start..row_start + row_bytes];
        for rep in 1..actual as usize {
            let d = (rep - 1) * row_bytes;
            after[d..d + row_bytes].copy_from_slice(first_row);
        }
    }
    Some(out)
}

/// An unchanged pixel of a difference picture: gray and faint.
fn faded(pixel: Rgba<u8>) -> Rgba<u8> {
    let [r, g, b, a] = pixel.0;
    let gray = (0.299 * f32::from(r) + 0.587 * f32::from(g) + 0.114 * f32::from(b)).round() as u8;
    Rgba([
        gray,
        gray,
        gray,
        (f32::from(a) * UNCHANGED_ALPHA).round() as u8,
    ])
}

/// The zoom levels the preview steps through, 1 being one picture pixel per pixel.
const ZOOM_STEPS: [f32; 13] = [0.1, 0.25, 0.5, 0.75, 1., 1.5, 2., 3., 4., 6., 8., 16., 32.];

/// The next zoom level up from `current`.
pub(crate) fn zoom_in(current: f32) -> f32 {
    ZOOM_STEPS
        .into_iter()
        .find(|step| *step > current * 1.001)
        .unwrap_or(ZOOM_STEPS[ZOOM_STEPS.len() - 1])
}

/// The next zoom level down from `current`.
pub(crate) fn zoom_out(current: f32) -> f32 {
    ZOOM_STEPS
        .into_iter()
        .rev()
        .find(|step| *step < current * 0.999)
        .unwrap_or(ZOOM_STEPS[0])
}

/// The scale that fits `content` into `available` (width, height), never above 1.
pub(crate) fn fit_scale(content: Size, available: (f32, f32)) -> f32 {
    let (width, height) = (content.width.max(1) as f32, content.height.max(1) as f32);
    (available.0 / width)
        .min(available.1 / height)
        .clamp(0.01, 1.)
}

/// Smart fit scale for raster images:
/// - Small sprites (e.g. `32 × 32`) auto-enlarge to a crisp integer scale (`2x`–`8x`) so
///   they are immediately readable instead of a tiny dot.
/// - Extreme aspect-ratio strips (e.g. `3936 × 41`) scale by their short axis to a readable
///   integer factor instead of collapsing to an 11px hairline.
/// - Normal pictures fit without enlarging, identical to [`fit_scale`].
pub(crate) fn smart_fit_scale(content: Size, available: (f32, f32), allow_enlarge: bool) -> f32 {
    let (w, h) = (content.width.max(1), content.height.max(1));
    if !allow_enlarge {
        return fit_scale(content, available);
    }
    let short = w.min(h);
    let long = w.max(h);
    let ratio = (long as f32) / (short as f32);

    // Extreme strip (e.g. 3936 × 41): keep the short axis readable instead of crushing it.
    if ratio >= 4.0 && short <= PIXEL_ART_MAX_SHORT_SIDE {
        let max_by_short = if w >= h {
            available.1 / h as f32
        } else {
            available.0 / w as f32
        };
        let desired = (STRIP_TARGET_SHORT_SIDE / short as f32)
            .min(max_by_short * 0.85)
            .floor()
            .clamp(1., 8.);
        return desired;
    }

    // Small pixel art / icon: enlarge to the largest crisp integer scale within 75% of the pane.
    if w <= SMALL_SPRITE_MAX_SIDE && h <= SMALL_SPRITE_MAX_SIDE {
        let max_scale = ((available.0 * 0.75) / w as f32).min((available.1 * 0.75) / h as f32);
        let integer = max_scale.floor().clamp(1., 8.);
        return integer;
    }

    fit_scale(content, available)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::codecs::gif::GifEncoder;
    use image::{Delay, Frame};

    fn png(width: u32, height: u32, pixel: impl Fn(u32, u32) -> [u8; 4]) -> Vec<u8> {
        let picture = RgbaImage::from_fn(width, height, |x, y| Rgba(pixel(x, y)));
        let mut bytes = Vec::new();
        picture
            .write_to(&mut Cursor::new(&mut bytes), ImageFormat::Png)
            .unwrap();
        bytes
    }

    #[test]
    fn reads_the_size_of_a_raster_picture() {
        let info = info(&png(30, 20, |_, _| [0, 0, 0, 255]), false).unwrap();
        assert_eq!(
            info,
            Info {
                size: Size {
                    width: 30,
                    height: 20
                },
                frames: 1
            }
        );
        assert_eq!(super::info(b"not a picture", false), None);
    }

    #[test]
    fn counts_the_frames_of_a_gif() {
        let mut bytes = Vec::new();
        {
            let mut encoder = GifEncoder::new(&mut bytes);
            for shade in [0, 128, 255] {
                let picture = RgbaImage::from_pixel(4, 4, Rgba([shade, 0, 0, 255]));
                let frame = Frame::from_parts(picture, 0, 0, Delay::from_numer_denom_ms(100, 1));
                encoder.encode_frame(frame).unwrap();
            }
        }
        assert_eq!(info(&bytes, false).unwrap().frames, 3);
    }

    #[test]
    fn reads_svg_sizes() {
        let size = |text| svg_size(text).map(|size| (size.width, size.height));
        assert_eq!(size(r#"<svg width="24" height="16px">"#), Some((24, 16)));
        assert_eq!(
            size(r#"<?xml version="1.0"?><svg xmlns="x" viewBox="0 0 120 80">"#),
            Some((120, 80))
        );
        assert_eq!(
            size(r#"<svg width="100%" height="100%" viewBox="0,0,32,32">"#),
            Some((32, 32))
        );
        // `stroke-width` is not `width`.
        assert_eq!(
            size(r#"<svg stroke-width="2" viewBox="0 0 10 5">"#),
            Some((10, 5))
        );
        assert_eq!(size("<svg>"), None);
        assert_eq!(size("plain text"), None);
    }

    #[test]
    fn finds_changed_pixels() {
        let old = png(10, 10, |_, _| [10, 20, 30, 255]);
        let new = png(10, 10, |x, y| {
            if (3..5).contains(&x) && (6..9).contains(&y) {
                [200, 0, 0, 255]
            } else {
                [10, 20, 30, 255]
            }
        });
        let difference = difference(&old, &new).unwrap();
        assert_eq!(difference.changed, 6);
        assert_eq!(difference.changed_area, Some((3, 6, 2, 3)));
        assert!((difference.changed_share() - 0.06).abs() < 1e-9);
        let picture = image::load_from_memory(&difference.png).unwrap().to_rgba8();
        assert_eq!(*picture.get_pixel(3, 6), CHANGED);
        assert_ne!(*picture.get_pixel(0, 0), CHANGED);
    }

    #[test]
    fn identical_pixels_are_unchanged_even_when_the_files_differ() {
        // Same pixels, different transparent colors: nothing to see.
        let old = png(4, 4, |_, _| [0, 0, 0, 0]);
        let new = png(4, 4, |_, _| [255, 255, 255, 0]);
        let difference = difference(&old, &new).unwrap();
        assert_eq!(difference.changed, 0);
        assert_eq!(difference.changed_area, None);
    }

    #[test]
    fn a_larger_picture_changes_the_pixels_outside_the_smaller_one() {
        let old = png(2, 2, |_, _| [1, 1, 1, 255]);
        let new = png(3, 2, |_, _| [1, 1, 1, 255]);
        let difference = difference(&old, &new).unwrap();
        assert_eq!(
            difference.size,
            Size {
                width: 3,
                height: 2
            }
        );
        assert_eq!(difference.changed, 2);
        assert_eq!(difference.changed_area, Some((2, 0, 1, 2)));
    }

    #[test]
    fn zoom_steps() {
        assert_eq!(zoom_in(1.), 1.5);
        assert_eq!(zoom_in(0.3), 0.5);
        assert_eq!(zoom_in(16.), 32.);
        assert_eq!(zoom_in(32.), 32.);
        assert_eq!(zoom_out(1.), 0.75);
        assert_eq!(zoom_out(0.3), 0.25);
        assert_eq!(zoom_out(0.1), 0.1);
    }

    #[test]
    fn fits_without_enlarging() {
        let size = Size {
            width: 200,
            height: 100,
        };
        assert_eq!(fit_scale(size, (100., 100.)), 0.5);
        assert_eq!(fit_scale(size, (1000., 1000.)), 1.);
    }

    #[test]
    fn smart_fit_enlarges_small_sprites_and_keeps_strips_readable() {
        // 32x32 sprite in 800x600 pane -> crisp 8x.
        assert_eq!(
            smart_fit_scale(
                Size {
                    width: 32,
                    height: 32
                },
                (800., 600.),
                true
            ),
            8.
        );
        // 3936x41 strip in 1000x600 pane -> 3x (123px tall) instead of 0.25x (10px tall).
        assert_eq!(
            smart_fit_scale(
                Size {
                    width: 3936,
                    height: 41
                },
                (1000., 600.),
                true
            ),
            3.
        );
        // Large photo -> normal fit without enlarging.
        assert_eq!(
            smart_fit_scale(
                Size {
                    width: 1200,
                    height: 800
                },
                (600., 600.),
                true
            ),
            0.5
        );
    }

    #[test]
    fn nearest_neighbor_upscale_duplicates_pixels() {
        let mut src = RgbaImage::new(2, 2);
        src.put_pixel(0, 0, Rgba([255, 0, 0, 255]));
        src.put_pixel(1, 0, Rgba([0, 255, 0, 255]));
        src.put_pixel(0, 1, Rgba([0, 0, 255, 255]));
        src.put_pixel(1, 1, Rgba([255, 255, 0, 255]));
        let up = upscale_nearest(&src, 3).unwrap();
        assert_eq!(up.dimensions(), (6, 6));
        assert_eq!(up.get_pixel(0, 0).0, [255, 0, 0, 255]);
        assert_eq!(up.get_pixel(2, 2).0, [255, 0, 0, 255]);
        assert_eq!(up.get_pixel(3, 0).0, [0, 255, 0, 255]);
        assert_eq!(up.get_pixel(5, 5).0, [255, 255, 0, 255]);
    }
}
