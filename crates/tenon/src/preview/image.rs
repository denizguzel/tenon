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

/// Compares the pixels of two versions (the first frame of an animation). `None` when a
/// version cannot be decoded or the pictures are too large.
pub(crate) fn difference(old: &[u8], new: &[u8]) -> Option<Difference> {
    let old = image::load_from_memory(old).ok()?.to_rgba8();
    let new = image::load_from_memory(new).ok()?.to_rgba8();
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
            let (a, b) = (pixel(&old, x, y), pixel(&new, x, y));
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
const ZOOM_STEPS: [f32; 12] = [0.1, 0.25, 0.5, 0.75, 1., 1.5, 2., 3., 4., 6., 8., 16.];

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
        assert_eq!(zoom_in(16.), 16.);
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
}
