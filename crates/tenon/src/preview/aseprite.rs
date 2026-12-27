//! Pure-Rust reader for Aseprite (`.aseprite`, `.ase`) files.
//!
//! Decodes header metadata, palettes, layers (including group visibility), cels (raw,
//! zlib-compressed and linked), blend modes, frame durations and animation tags, and
//! composites every frame into an [`RgbaImage`]. GPUI-free.

use std::io::Read as _;

use flate2::read::ZlibDecoder;
use image::{Rgba, RgbaImage};

/// Aseprite file header magic (`0xA5E0`).
const HEADER_MAGIC: u16 = 0xA5E0;
/// Frame header magic (`0xF1FA`).
const FRAME_MAGIC: u16 = 0xF1FA;
/// Safety limit on decoded canvas pixels (width * height).
const MAX_CANVAS_PIXELS: u64 = 16_000_000;
/// Safety limit on decoded frames per file.
const MAX_FRAMES: usize = 512;
/// Safety limit on decompressed cel payload bytes.
const MAX_CEL_BYTES: u64 = 32 * 1024 * 1024;

const CHUNK_OLD_PALETTE_4: u16 = 0x0004;
const CHUNK_OLD_PALETTE_11: u16 = 0x0011;
const CHUNK_LAYER: u16 = 0x2004;
const CHUNK_CEL: u16 = 0x2005;
const CHUNK_TAGS: u16 = 0x2018;
const CHUNK_PALETTE: u16 = 0x2019;

/// A single composited frame of an Aseprite document.
#[derive(Debug, Clone)]
pub(crate) struct AsepriteFrame {
    pub(crate) image: RgbaImage,
    /// Duration of this frame in milliseconds (at least 10 ms).
    pub(crate) duration_ms: u32,
}

/// Metadata for one layer in an Aseprite file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AsepriteLayer {
    pub(crate) name: String,
    pub(crate) visible: bool,
    pub(crate) is_group: bool,
    pub(crate) is_background: bool,
    pub(crate) child_level: u16,
    pub(crate) blend_mode: u16,
    pub(crate) opacity: u8,
}

/// An animation tag naming a range of frames (inclusive, 0-based).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AsepriteTag {
    pub(crate) name: String,
    pub(crate) from: usize,
    pub(crate) to: usize,
}

/// A decoded Aseprite document: composited frames plus layer and tag metadata.
#[derive(Debug, Clone)]
pub(crate) struct AsepriteDocument {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) frames: Vec<AsepriteFrame>,
    pub(crate) layers: Vec<AsepriteLayer>,
    pub(crate) tags: Vec<AsepriteTag>,
}

/// Whether `path` has an Aseprite extension (`.aseprite` or `.ase`).
pub(crate) fn is_aseprite(path: &str) -> bool {
    path.rsplit_once('.').is_some_and(|(_, ext)| {
        ext.eq_ignore_ascii_case("aseprite") || ext.eq_ignore_ascii_case("ase")
    })
}

/// Reads an Aseprite file from `bytes`. Returns `None` if the data is not a valid
/// Aseprite document or exceeds safety limits.
pub(crate) fn decode(bytes: &[u8]) -> Option<AsepriteDocument> {
    if bytes.len() < 128 {
        return None;
    }
    let magic = u16_le(bytes, 4)?;
    if magic != HEADER_MAGIC {
        return None;
    }
    let frame_count = usize::from(u16_le(bytes, 6)?);
    let width = u32::from(u16_le(bytes, 8)?);
    let height = u32::from(u16_le(bytes, 10)?);
    let color_depth = u16_le(bytes, 12)?;
    let flags = u32_le(bytes, 14)?;
    let default_speed = u32::from(u16_le(bytes, 18)?);
    let transparent_index = *bytes.get(28)?;

    if width == 0
        || height == 0
        || frame_count == 0
        || u64::from(width) * u64::from(height) > MAX_CANVAS_PIXELS
        || !matches!(color_depth, 8 | 16 | 32)
    {
        return None;
    }

    let layer_opacity_valid = (flags & 1) != 0;
    let decoded_frame_count = frame_count.min(MAX_FRAMES);

    let mut palette = [[0u8; 4]; 256];
    let mut layers: Vec<AsepriteLayer> = Vec::new();
    let mut tags: Vec<AsepriteTag> = Vec::new();
    let mut raw_frames: Vec<RawFrame> = Vec::with_capacity(decoded_frame_count);

    let mut offset = 128usize;
    for _ in 0..decoded_frame_count {
        if offset + 16 > bytes.len() {
            break;
        }
        let frame_bytes = usize::try_from(u32_le(bytes, offset)?).ok()?;
        let frame_magic = u16_le(bytes, offset + 4)?;
        if frame_magic != FRAME_MAGIC || frame_bytes < 16 || offset + frame_bytes > bytes.len() {
            break;
        }
        let old_chunks = u32::from(u16_le(bytes, offset + 6)?);
        let duration_ms = u32::from(u16_le(bytes, offset + 8)?);
        let new_chunks = u32_le(bytes, offset + 12)?;
        let chunk_count = if new_chunks == 0 {
            old_chunks
        } else {
            new_chunks
        };

        let frame_end = offset + frame_bytes;
        let mut chunk_offset = offset + 16;
        let mut cels: Vec<RawCel> = Vec::new();

        for _ in 0..chunk_count {
            if chunk_offset + 6 > frame_end {
                break;
            }
            let chunk_size = usize::try_from(u32_le(bytes, chunk_offset)?).ok()?;
            let chunk_type = u16_le(bytes, chunk_offset + 4)?;
            if chunk_size < 6 || chunk_offset + chunk_size > frame_end {
                break;
            }
            let data = &bytes[chunk_offset + 6..chunk_offset + chunk_size];
            match chunk_type {
                CHUNK_OLD_PALETTE_4 => parse_old_palette(data, &mut palette, true),
                CHUNK_OLD_PALETTE_11 => parse_old_palette(data, &mut palette, false),
                CHUNK_PALETTE => parse_palette(data, &mut palette),
                CHUNK_LAYER => {
                    if let Some(layer) = parse_layer(data) {
                        layers.push(layer);
                    }
                }
                CHUNK_CEL => {
                    if let Some(cel) = parse_cel(data, color_depth) {
                        cels.push(cel);
                    }
                }
                CHUNK_TAGS => parse_tags(data, &mut tags),
                _ => {}
            }
            chunk_offset += chunk_size;
        }

        let duration = if duration_ms > 0 {
            duration_ms
        } else if default_speed > 0 {
            default_speed
        } else {
            100
        };
        raw_frames.push(RawFrame {
            duration_ms: duration.max(10),
            cels,
        });
        offset = frame_end;
    }

    if raw_frames.is_empty() {
        return None;
    }

    let visible_layers = compute_effective_visibility(&layers);

    // Resolve linked cels and composite every frame.
    let mut frames = Vec::with_capacity(raw_frames.len());
    for frame_index in 0..raw_frames.len() {
        let mut canvas = RgbaImage::new(width, height);

        // Sort cels by layer index + z-index order.
        let mut order: Vec<(usize, i32, usize)> = raw_frames[frame_index]
            .cels
            .iter()
            .enumerate()
            .map(|(idx, cel)| {
                let order_val = i32::from(cel.layer_index) + i32::from(cel.z_index);
                (idx, order_val, usize::from(cel.layer_index))
            })
            .collect();
        order.sort_by_key(|&(_, order_val, layer_idx)| (order_val, layer_idx));

        for (cel_idx, _, layer_idx) in order {
            let Some(layer) = layers.get(layer_idx) else {
                continue;
            };
            if !visible_layers.get(layer_idx).copied().unwrap_or(false) || layer.is_group {
                continue;
            }
            let cel = &raw_frames[frame_index].cels[cel_idx];
            let (cel_x, cel_y, cel_opacity, resolved) = match &cel.content {
                CelContent::Image(img) => (cel.x, cel.y, cel.opacity, Some(img)),
                CelContent::Linked(target_frame) => {
                    let target = usize::from(*target_frame);
                    let linked = raw_frames.get(target).and_then(|f| {
                        f.cels
                            .iter()
                            .find(|c| usize::from(c.layer_index) == layer_idx)
                    });
                    match linked {
                        Some(src) => match &src.content {
                            CelContent::Image(img) => (src.x, src.y, cel.opacity, Some(img)),
                            CelContent::Linked(_) => (cel.x, cel.y, cel.opacity, None),
                        },
                        None => (cel.x, cel.y, cel.opacity, None),
                    }
                }
            };
            let Some(cel_img) = resolved else {
                continue;
            };
            let layer_opacity = if layer_opacity_valid {
                layer.opacity
            } else {
                255
            };
            let combined_opacity = mul_u8(layer_opacity, cel_opacity);
            if combined_opacity == 0 {
                continue;
            }
            composite_cel(
                &mut canvas,
                cel_img,
                cel_x,
                cel_y,
                color_depth,
                &palette,
                transparent_index,
                layer.is_background,
                layer.blend_mode,
                combined_opacity,
            );
        }

        frames.push(AsepriteFrame {
            image: canvas,
            duration_ms: raw_frames[frame_index].duration_ms,
        });
    }

    // Clamp tag bounds to the decoded frame count.
    let last_frame = frames.len().saturating_sub(1);
    for tag in &mut tags {
        tag.from = tag.from.min(last_frame);
        tag.to = tag.to.min(last_frame).max(tag.from);
    }

    Some(AsepriteDocument {
        width,
        height,
        frames,
        layers,
        tags,
    })
}

struct RawFrame {
    duration_ms: u32,
    cels: Vec<RawCel>,
}

struct RawCel {
    layer_index: u16,
    x: i16,
    y: i16,
    opacity: u8,
    z_index: i16,
    content: CelContent,
}

enum CelContent {
    Image(RawCelImage),
    Linked(u16),
}

struct RawCelImage {
    width: u32,
    height: u32,
    pixels: Vec<u8>,
}

fn u16_le(bytes: &[u8], offset: usize) -> Option<u16> {
    let slice: [u8; 2] = bytes.get(offset..offset + 2)?.try_into().ok()?;
    Some(u16::from_le_bytes(slice))
}

fn i16_le(bytes: &[u8], offset: usize) -> Option<i16> {
    let slice: [u8; 2] = bytes.get(offset..offset + 2)?.try_into().ok()?;
    Some(i16::from_le_bytes(slice))
}

fn u32_le(bytes: &[u8], offset: usize) -> Option<u32> {
    let slice: [u8; 4] = bytes.get(offset..offset + 4)?.try_into().ok()?;
    Some(u32::from_le_bytes(slice))
}

fn read_string(bytes: &[u8], offset: usize) -> Option<(String, usize)> {
    let len = usize::from(u16_le(bytes, offset)?);
    let end = offset + 2 + len;
    let slice = bytes.get(offset + 2..end)?;
    Some((String::from_utf8_lossy(slice).into_owned(), end))
}

fn parse_old_palette(data: &[u8], palette: &mut [[u8; 4]; 256], six_bit: bool) {
    let Some(packets) = u16_le(data, 0) else {
        return;
    };
    let mut offset = 2usize;
    let mut index = 0usize;
    for _ in 0..packets {
        let Some(&skip) = data.get(offset) else {
            break;
        };
        let Some(&count_byte) = data.get(offset + 1) else {
            break;
        };
        offset += 2;
        index += usize::from(skip);
        let count = if count_byte == 0 {
            256
        } else {
            usize::from(count_byte)
        };
        for _ in 0..count {
            let Some(rgb) = data.get(offset..offset + 3) else {
                return;
            };
            offset += 3;
            if index < 256 {
                let scale = |v: u8| if six_bit { (v << 2) | (v >> 4) } else { v };
                palette[index] = [scale(rgb[0]), scale(rgb[1]), scale(rgb[2]), 255];
            }
            index += 1;
        }
    }
}

fn parse_palette(data: &[u8], palette: &mut [[u8; 4]; 256]) {
    let (Some(first), Some(last)) = (u32_le(data, 4), u32_le(data, 8)) else {
        return;
    };
    let mut offset = 20usize;
    for index in first..=last {
        if offset + 6 > data.len() {
            break;
        }
        let Some(entry_flags) = u16_le(data, offset) else {
            break;
        };
        let r = data[offset + 2];
        let g = data[offset + 3];
        let b = data[offset + 4];
        let a = data[offset + 5];
        offset += 6;
        if (entry_flags & 1) != 0 {
            let Some((_, next)) = read_string(data, offset) else {
                break;
            };
            offset = next;
        }
        if let Ok(slot) = usize::try_from(index)
            && slot < 256
        {
            palette[slot] = [r, g, b, a];
        }
    }
}

fn parse_layer(data: &[u8]) -> Option<AsepriteLayer> {
    if data.len() < 18 {
        return None;
    }
    let flags = u16_le(data, 0)?;
    let layer_type = u16_le(data, 2)?;
    let child_level = u16_le(data, 4)?;
    let blend_mode = u16_le(data, 10)?;
    let opacity = *data.get(12)?;
    let (name, _) = read_string(data, 16)?;
    Some(AsepriteLayer {
        name,
        visible: (flags & 1) != 0,
        is_group: layer_type == 1,
        is_background: (flags & 8) != 0,
        child_level,
        blend_mode,
        opacity,
    })
}

fn parse_cel(data: &[u8], color_depth: u16) -> Option<RawCel> {
    if data.len() < 16 {
        return None;
    }
    let layer_index = u16_le(data, 0)?;
    let x = i16_le(data, 2)?;
    let y = i16_le(data, 4)?;
    let opacity = *data.get(6)?;
    let cel_type = u16_le(data, 7)?;
    let z_index = i16_le(data, 9)?;
    let payload = data.get(16..)?;
    let bytes_per_pixel = usize::from(color_depth / 8);

    let content = match cel_type {
        0 => {
            let width = u32::from(u16_le(payload, 0)?);
            let height = u32::from(u16_le(payload, 2)?);
            let expected = (width as usize)
                .checked_mul(height as usize)?
                .checked_mul(bytes_per_pixel)?;
            if expected as u64 > MAX_CEL_BYTES {
                return None;
            }
            let pixels = payload.get(4..4 + expected)?.to_vec();
            CelContent::Image(RawCelImage {
                width,
                height,
                pixels,
            })
        }
        1 => {
            let linked_frame = u16_le(payload, 0)?;
            CelContent::Linked(linked_frame)
        }
        2 => {
            let width = u32::from(u16_le(payload, 0)?);
            let height = u32::from(u16_le(payload, 2)?);
            let expected = (width as usize)
                .checked_mul(height as usize)?
                .checked_mul(bytes_per_pixel)?;
            if expected as u64 > MAX_CEL_BYTES {
                return None;
            }
            let compressed = payload.get(4..)?;
            let mut decoder = ZlibDecoder::new(compressed).take(MAX_CEL_BYTES + 1);
            let mut pixels = Vec::with_capacity(expected.min(1024 * 1024));
            decoder.read_to_end(&mut pixels).ok()?;
            if pixels.len() < expected {
                return None;
            }
            pixels.truncate(expected);
            CelContent::Image(RawCelImage {
                width,
                height,
                pixels,
            })
        }
        _ => return None,
    };

    Some(RawCel {
        layer_index,
        x,
        y,
        opacity,
        z_index,
        content,
    })
}

fn parse_tags(data: &[u8], tags: &mut Vec<AsepriteTag>) {
    let Some(count) = u16_le(data, 0) else {
        return;
    };
    let mut offset = 10usize;
    for _ in 0..count {
        if offset + 17 > data.len() {
            break;
        }
        let Some(from) = u16_le(data, offset) else {
            break;
        };
        let Some(to) = u16_le(data, offset + 2) else {
            break;
        };
        let Some((name, next)) = read_string(data, offset + 17) else {
            break;
        };
        tags.push(AsepriteTag {
            name,
            from: usize::from(from),
            to: usize::from(to),
        });
        offset = next;
    }
}

/// Computes whether each layer is effectively visible, taking enclosing group layers into
/// account.
fn compute_effective_visibility(layers: &[AsepriteLayer]) -> Vec<bool> {
    let mut result = Vec::with_capacity(layers.len());
    // Stack of (child_level, group_visible).
    let mut groups: Vec<(u16, bool)> = Vec::new();
    for layer in layers {
        while groups
            .last()
            .is_some_and(|&(level, _)| level >= layer.child_level)
        {
            groups.pop();
        }
        let parent_visible = groups.iter().all(|&(_, vis)| vis);
        let visible = parent_visible && layer.visible;
        result.push(visible);
        if layer.is_group {
            groups.push((layer.child_level, visible));
        }
    }
    result
}

#[allow(clippy::too_many_arguments)]
fn composite_cel(
    canvas: &mut RgbaImage,
    cel: &RawCelImage,
    cel_x: i16,
    cel_y: i16,
    color_depth: u16,
    palette: &[[u8; 4]; 256],
    transparent_index: u8,
    is_background: bool,
    blend_mode: u16,
    opacity: u8,
) {
    let cw = canvas.width() as i32;
    let ch = canvas.height() as i32;
    let bpp = usize::from(color_depth / 8);

    for py in 0..cel.height {
        let dy = i32::from(cel_y) + py as i32;
        if dy < 0 || dy >= ch {
            continue;
        }
        for px in 0..cel.width {
            let dx = i32::from(cel_x) + px as i32;
            if dx < 0 || dx >= cw {
                continue;
            }
            let idx = ((py * cel.width + px) as usize) * bpp;
            let src = match color_depth {
                32 => [
                    cel.pixels[idx],
                    cel.pixels[idx + 1],
                    cel.pixels[idx + 2],
                    cel.pixels[idx + 3],
                ],
                16 => {
                    let v = cel.pixels[idx];
                    let a = cel.pixels[idx + 1];
                    [v, v, v, a]
                }
                8 => {
                    let entry = cel.pixels[idx];
                    if !is_background && entry == transparent_index {
                        continue;
                    }
                    let mut color = palette[usize::from(entry)];
                    if is_background {
                        color[3] = 255;
                    }
                    color
                }
                _ => continue,
            };
            let src_a = mul_u8(src[3], opacity);
            if src_a == 0 {
                continue;
            }
            let dst = canvas.get_pixel(dx as u32, dy as u32).0;
            let out = blend_pixel(dst, [src[0], src[1], src[2], src_a], blend_mode);
            canvas.put_pixel(dx as u32, dy as u32, Rgba(out));
        }
    }
}

fn mul_u8(a: u8, b: u8) -> u8 {
    ((u16::from(a) * u16::from(b) + 127) / 255) as u8
}

/// Blends `src` over `dst` using Aseprite's blend mode table.
fn blend_pixel(dst: [u8; 4], src: [u8; 4], mode: u16) -> [u8; 4] {
    let sa = f32::from(src[3]) / 255.;
    let da = f32::from(dst[3]) / 255.;
    let out_a = sa + da * (1. - sa);
    if out_a <= 0. {
        return [0, 0, 0, 0];
    }
    let mix = |d: u8, s: u8| -> u8 {
        let df = f32::from(d) / 255.;
        let sf = f32::from(s) / 255.;
        let blended = match mode {
            // Multiply
            1 => df * sf,
            // Screen
            2 => 1. - (1. - df) * (1. - sf),
            // Overlay
            3 => {
                if df < 0.5 {
                    2. * df * sf
                } else {
                    1. - 2. * (1. - df) * (1. - sf)
                }
            }
            // Darken
            4 => df.min(sf),
            // Lighten
            5 => df.max(sf),
            // Addition
            14 => (df + sf).min(1.),
            // Subtract
            15 => (df - sf).max(0.),
            // Normal (0) and fallback
            _ => sf,
        };
        let composed = if da == 0. {
            sf
        } else {
            // Porter-Duff source-over with blend function on overlapping area.
            ((1. - da) * sa * sf + da * (1. - sa) * df + da * sa * blended) / out_a
        };
        (composed.clamp(0., 1.) * 255.).round() as u8
    };
    [
        mix(dst[0], src[0]),
        mix(dst[1], src[1]),
        mix(dst[2], src[2]),
        (out_a.clamp(0., 1.) * 255.).round() as u8,
    ]
}

#[cfg(test)]
mod tests {
    use std::io::Write as _;

    use flate2::Compression;
    use flate2::write::ZlibEncoder;

    use super::*;

    fn chunk(kind: u16, payload: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(6 + payload.len());
        out.extend_from_slice(&((6 + payload.len()) as u32).to_le_bytes());
        out.extend_from_slice(&kind.to_le_bytes());
        out.extend_from_slice(payload);
        out
    }

    fn write_string(out: &mut Vec<u8>, text: &str) {
        out.extend_from_slice(&(text.len() as u16).to_le_bytes());
        out.extend_from_slice(text.as_bytes());
    }

    fn layer_chunk(name: &str, visible: bool, opacity: u8) -> Vec<u8> {
        let mut payload = Vec::new();
        let flags: u16 = if visible { 1 } else { 0 };
        payload.extend_from_slice(&flags.to_le_bytes());
        payload.extend_from_slice(&0u16.to_le_bytes()); // normal image layer
        payload.extend_from_slice(&0u16.to_le_bytes()); // child level
        payload.extend_from_slice(&0u16.to_le_bytes()); // default width
        payload.extend_from_slice(&0u16.to_le_bytes()); // default height
        payload.extend_from_slice(&0u16.to_le_bytes()); // normal blend
        payload.push(opacity);
        payload.extend_from_slice(&[0u8; 3]);
        write_string(&mut payload, name);
        chunk(CHUNK_LAYER, &payload)
    }

    fn compressed_cel_chunk(layer: u16, x: i16, y: i16, w: u16, h: u16, rgba: &[u8]) -> Vec<u8> {
        let mut payload = Vec::new();
        payload.extend_from_slice(&layer.to_le_bytes());
        payload.extend_from_slice(&x.to_le_bytes());
        payload.extend_from_slice(&y.to_le_bytes());
        payload.push(255); // opacity
        payload.extend_from_slice(&2u16.to_le_bytes()); // compressed image
        payload.extend_from_slice(&0i16.to_le_bytes()); // z-index
        payload.extend_from_slice(&[0u8; 5]);
        payload.extend_from_slice(&w.to_le_bytes());
        payload.extend_from_slice(&h.to_le_bytes());
        let mut enc = ZlibEncoder::new(Vec::new(), Compression::default());
        enc.write_all(rgba).unwrap();
        payload.extend_from_slice(&enc.finish().unwrap());
        chunk(CHUNK_CEL, &payload)
    }

    fn linked_cel_chunk(layer: u16, target_frame: u16) -> Vec<u8> {
        let mut payload = Vec::new();
        payload.extend_from_slice(&layer.to_le_bytes());
        payload.extend_from_slice(&0i16.to_le_bytes());
        payload.extend_from_slice(&0i16.to_le_bytes());
        payload.push(255);
        payload.extend_from_slice(&1u16.to_le_bytes()); // linked
        payload.extend_from_slice(&0i16.to_le_bytes());
        payload.extend_from_slice(&[0u8; 5]);
        payload.extend_from_slice(&target_frame.to_le_bytes());
        chunk(CHUNK_CEL, &payload)
    }

    fn tags_chunk(tags: &[(&str, u16, u16)]) -> Vec<u8> {
        let mut payload = Vec::new();
        payload.extend_from_slice(&(tags.len() as u16).to_le_bytes());
        payload.extend_from_slice(&[0u8; 8]);
        for &(name, from, to) in tags {
            payload.extend_from_slice(&from.to_le_bytes());
            payload.extend_from_slice(&to.to_le_bytes());
            payload.push(0); // forward
            payload.extend_from_slice(&0u16.to_le_bytes()); // repeat
            payload.extend_from_slice(&[0u8; 6]);
            payload.extend_from_slice(&[0u8; 3]); // rgb
            payload.push(0); // extra
            write_string(&mut payload, name);
        }
        chunk(CHUNK_TAGS, &payload)
    }

    fn build_aseprite(width: u16, height: u16, frames: &[(u16, Vec<Vec<u8>>)]) -> Vec<u8> {
        let mut body = Vec::new();
        for (duration, chunks) in frames {
            let mut frame_data = Vec::new();
            for ch in chunks {
                frame_data.extend_from_slice(ch);
            }
            let frame_len = (16 + frame_data.len()) as u32;
            body.extend_from_slice(&frame_len.to_le_bytes());
            body.extend_from_slice(&FRAME_MAGIC.to_le_bytes());
            body.extend_from_slice(&(chunks.len() as u16).to_le_bytes());
            body.extend_from_slice(&duration.to_le_bytes());
            body.extend_from_slice(&[0u8; 2]);
            body.extend_from_slice(&(chunks.len() as u32).to_le_bytes());
            body.extend_from_slice(&frame_data);
        }
        let mut header = vec![0u8; 128];
        let total = (128 + body.len()) as u32;
        header[0..4].copy_from_slice(&total.to_le_bytes());
        header[4..6].copy_from_slice(&HEADER_MAGIC.to_le_bytes());
        header[6..8].copy_from_slice(&(frames.len() as u16).to_le_bytes());
        header[8..10].copy_from_slice(&width.to_le_bytes());
        header[10..12].copy_from_slice(&height.to_le_bytes());
        header[12..14].copy_from_slice(&32u16.to_le_bytes()); // RGBA
        header[14..18].copy_from_slice(&1u32.to_le_bytes()); // layer opacity valid
        header[18..20].copy_from_slice(&100u16.to_le_bytes());
        header.extend_from_slice(&body);
        header
    }

    #[test]
    fn decodes_layers_linked_cels_and_tags() {
        let red = [255, 0, 0, 255];
        let green = [0, 255, 0, 255];
        let blue = [0, 0, 255, 255];
        let file = build_aseprite(
            4,
            4,
            &[
                (
                    120,
                    vec![
                        layer_chunk("Body", true, 255),
                        layer_chunk("Hidden", false, 255),
                        layer_chunk("FX", true, 255),
                        tags_chunk(&[("Idle", 0, 1)]),
                        compressed_cel_chunk(0, 1, 1, 1, 1, &red),
                        compressed_cel_chunk(1, 0, 0, 1, 1, &blue),
                        compressed_cel_chunk(2, 2, 2, 1, 1, &green),
                    ],
                ),
                (
                    80,
                    vec![
                        linked_cel_chunk(0, 0),
                        compressed_cel_chunk(2, 3, 3, 1, 1, &green),
                    ],
                ),
            ],
        );

        let doc = decode(&file).unwrap();
        assert_eq!((doc.width, doc.height), (4, 4));
        assert_eq!(doc.frames.len(), 2);
        assert_eq!(doc.frames[0].duration_ms, 120);
        assert_eq!(doc.frames[1].duration_ms, 80);
        assert_eq!(doc.layers.len(), 3);
        assert_eq!(doc.tags.len(), 1);
        assert_eq!(doc.tags[0].name, "Idle");

        // Frame 0: Body visible at (1,1), Hidden skipped at (0,0), FX at (2,2).
        assert_eq!(doc.frames[0].image.get_pixel(1, 1).0, red);
        assert_eq!(doc.frames[0].image.get_pixel(0, 0).0, [0, 0, 0, 0]);
        assert_eq!(doc.frames[0].image.get_pixel(2, 2).0, green);

        // Frame 1: Body linked from frame 0 at (1,1), FX moved to (3,3).
        assert_eq!(doc.frames[1].image.get_pixel(1, 1).0, red);
        assert_eq!(doc.frames[1].image.get_pixel(2, 2).0, [0, 0, 0, 0]);
        assert_eq!(doc.frames[1].image.get_pixel(3, 3).0, green);
    }

    #[test]
    fn rejects_invalid_data() {
        assert!(decode(b"not an aseprite file").is_none());
        assert!(is_aseprite("Art/tusker.aseprite"));
        assert!(is_aseprite("Art/tusker.ASE"));
        assert!(!is_aseprite("Art/tusker.png"));
    }
}
