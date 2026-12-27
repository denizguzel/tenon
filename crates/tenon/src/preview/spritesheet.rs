//! Sprite sheet detection, slicing, contact-sheet (grid) layout and frame-level diffing.
//! GPUI-free.

use image::{Rgba, RgbaImage};

/// Minimum frames for an image to be recognized automatically as a sprite strip.
const MIN_AUTO_STRIP_FRAMES: u32 = 4;
/// Maximum short-axis size for automatic sprite strip detection.
const MAX_STRIP_SHORT_SIDE: u32 = 256;
/// Maximum number of frames sliced from a sheet to keep memory and rendering fast.
pub(crate) const MAX_SHEET_FRAMES: usize = 256;
/// Maximum cells per row in a contact sheet.
const MAX_CONTACT_COLUMNS: u32 = 24;

/// A candidate grid layout for a sprite sheet: frame dimensions and counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SheetGrid {
    pub(crate) frame_width: u32,
    pub(crate) frame_height: u32,
    pub(crate) columns: u32,
    pub(crate) rows: u32,
}

impl SheetGrid {
    pub(crate) fn frame_count(self) -> usize {
        (self.columns as usize).saturating_mul(self.rows as usize)
    }
}

/// What was detected about an image's sprite sheet structure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SheetDetection {
    /// Whether this image looks strongly enough like a sprite strip/sheet to open in Grid
    /// mode by default (e.g., a 3936 × 41 horizontal strip).
    pub(crate) auto_sheet: bool,
    /// Candidate grids, best guess first.
    pub(crate) candidates: Vec<SheetGrid>,
}

/// Analyses `image` for regular sprite sheet frame grids.
///
/// Works best on horizontal and vertical strips (such as `3936 × 41`) and regular 2D
/// sprite sheets. Returns candidate grids ordered by plausibility, using exact divisors,
/// transparent gutter columns/rows and periodic alpha autocorrelation.
pub(crate) fn detect(image: &RgbaImage) -> SheetDetection {
    let (w, h) = image.dimensions();
    if w == 0 || h == 0 {
        return SheetDetection {
            auto_sheet: false,
            candidates: Vec::new(),
        };
    }

    let horizontal_strip =
        w >= h.saturating_mul(MIN_AUTO_STRIP_FRAMES) && h <= MAX_STRIP_SHORT_SIDE;
    let vertical_strip = h >= w.saturating_mul(MIN_AUTO_STRIP_FRAMES) && w <= MAX_STRIP_SHORT_SIDE;

    let mut scored: Vec<(i64, SheetGrid)> = Vec::new();
    let mut push_candidate = |fw: u32, fh: u32, base_score: i64| {
        if fw == 0 || fh == 0 || fw > w || fh > h || w % fw != 0 || h % fh != 0 {
            return;
        }
        let cols = w / fw;
        let rows = h / fh;
        let total = cols.saturating_mul(rows);
        if total < 2 || total as usize > MAX_SHEET_FRAMES {
            return;
        }
        let grid = SheetGrid {
            frame_width: fw,
            frame_height: fh,
            columns: cols,
            rows,
        };
        if scored.iter().any(|(_, existing)| *existing == grid) {
            return;
        }
        let score = base_score + score_grid(image, grid);
        scored.push((score, grid));
    };

    if horizontal_strip {
        // Horizontal strip: rows = 1, frame height = h, frame width divides w.
        // Prefer square frames (fw == h), then multiples/halves of h, then powers of two and
        // clean divisors that yield reasonable frame counts.
        for fw in divisors(w) {
            if fw < 4 || fw > w / 2 {
                continue;
            }
            let cols = w / fw;
            if cols < 2 || cols as usize > MAX_SHEET_FRAMES {
                continue;
            }
            let mut base = 0i64;
            if fw == h {
                base += 400;
            } else if fw == h * 2 || fw * 2 == h {
                base += 200;
            } else if is_nice_sprite_size(fw) {
                base += 120;
            }
            // Prefer aspect ratio near 1:1 (between 1:3 and 3:1).
            let ratio = (fw.max(h) as f32) / (fw.min(h) as f32);
            if ratio <= 2.5 {
                base += 150;
            } else if ratio > 5.0 {
                base -= 200;
            }
            push_candidate(fw, h, base);
        }
    } else if vertical_strip {
        for fh in divisors(h) {
            if fh < 4 || fh > h / 2 {
                continue;
            }
            let rows = h / fh;
            if rows < 2 || rows as usize > MAX_SHEET_FRAMES {
                continue;
            }
            let mut base = 0i64;
            if fh == w {
                base += 400;
            } else if fh == w * 2 || fh * 2 == w {
                base += 200;
            } else if is_nice_sprite_size(fh) {
                base += 120;
            }
            let ratio = (w.max(fh) as f32) / (w.min(fh) as f32);
            if ratio <= 2.5 {
                base += 150;
            } else if ratio > 5.0 {
                base -= 200;
            }
            push_candidate(w, fh, base);
        }
    } else if w <= 2048 && h <= 2048 {
        // 2D sheets or shorter strips: require either a clear strip ratio (>= 2 frames in one
        // row/column) or a 2D sheet large enough (>= 64px) with transparent gutters between tiles,
        // so single small sprites like 24x24 icons are not falsely split.
        if w >= 64 && h >= 64 {
            for size in [16, 24, 32, 48, 64, 96, 128, 256] {
                if w % size == 0 && h % size == 0 && (w / size) * (h / size) >= 4 {
                    let grid = SheetGrid {
                        frame_width: size,
                        frame_height: size,
                        columns: w / size,
                        rows: h / size,
                    };
                    if has_clean_gutters(image, grid) {
                        push_candidate(size, size, 200);
                    }
                }
            }
        }
        // Also try 1-row / 1-column square splits when w is a multiple of h (at least 2 frames).
        if h <= MAX_STRIP_SHORT_SIDE && w % h == 0 && w / h >= 2 {
            push_candidate(h, h, 350);
        }
        if w <= MAX_STRIP_SHORT_SIDE && h % w == 0 && h / w >= 2 {
            push_candidate(w, w, 350);
        }
    }

    scored.sort_by_key(|a| std::cmp::Reverse(a.0));
    scored.truncate(8);

    // If a strip had no exact divisor (e.g. odd padding), fall back to a square-ish chop so
    // the user can still view it wrapped.
    if (horizontal_strip || vertical_strip) && scored.is_empty() {
        if horizontal_strip {
            let cols = (w / h).clamp(2, MAX_SHEET_FRAMES as u32);
            scored.push((
                0,
                SheetGrid {
                    frame_width: (w / cols).max(1),
                    frame_height: h,
                    columns: cols,
                    rows: 1,
                },
            ));
        } else {
            let rows = (h / w).clamp(2, MAX_SHEET_FRAMES as u32);
            scored.push((
                0,
                SheetGrid {
                    frame_width: w,
                    frame_height: (h / rows).max(1),
                    columns: 1,
                    rows,
                },
            ));
        }
    }

    let auto_sheet = (horizontal_strip || vertical_strip)
        && scored
            .first()
            .is_some_and(|(_, grid)| grid.frame_count() >= MIN_AUTO_STRIP_FRAMES as usize);

    SheetDetection {
        auto_sheet,
        candidates: scored.into_iter().map(|(_, g)| g).collect(),
    }
}

/// Scores how well `grid` aligns with transparent boundaries and periodic content in `image`.
fn score_grid(image: &RgbaImage, grid: SheetGrid) -> i64 {
    let (w, h) = image.dimensions();
    let mut score = 0i64;

    // 1. Check whether vertical cut lines between columns pass through empty/transparent pixels.
    if grid.columns > 1 {
        let mut clean_cuts = 0u32;
        let cuts = grid.columns - 1;
        for c in 1..grid.columns {
            let x = c * grid.frame_width;
            let left_empty = column_mostly_empty(image, x.saturating_sub(1), h);
            let right_empty = x < w && column_mostly_empty(image, x, h);
            if left_empty || right_empty {
                clean_cuts += 1;
            }
        }
        // Clean frame boundaries are a very strong signal for the true frame width.
        let ratio = (clean_cuts as f64) / (cuts as f64);
        score += (ratio * 500.) as i64;
        if clean_cuts == cuts {
            score += 150;
        }
    }

    // 2. Same for horizontal cut lines between rows.
    if grid.rows > 1 {
        let mut clean_cuts = 0u32;
        let cuts = grid.rows - 1;
        for r in 1..grid.rows {
            let y = r * grid.frame_height;
            let above_empty = row_mostly_empty(image, y.saturating_sub(1), w);
            let below_empty = y < h && row_mostly_empty(image, y, w);
            if above_empty || below_empty {
                clean_cuts += 1;
            }
        }
        let ratio = (clean_cuts as f64) / (cuts as f64);
        score += (ratio * 500.) as i64;
    }

    // 3. Periodic alpha profile autocorrelation for strips: if the true stride is `fw`,
    // adjacent frames usually have similar horizontal silhouettes (sprites stay centered).
    if grid.rows == 1 && grid.columns >= 3 && w <= 16_384 {
        let col_sums: Vec<u32> = (0..w)
            .map(|x| {
                let mut sum = 0u32;
                let step = (h / 32).max(1);
                let mut y = 0;
                while y < h {
                    sum += u32::from(image.get_pixel(x, y)[3]);
                    y += step;
                }
                sum
            })
            .collect();
        let stride = grid.frame_width as usize;
        let mut dot = 0.0f64;
        let mut norm_a = 0.0f64;
        let mut norm_b = 0.0f64;
        for x in 0..col_sums.len().saturating_sub(stride) {
            let a = f64::from(col_sums[x]);
            let b = f64::from(col_sums[x + stride]);
            dot += a * b;
            norm_a += a * a;
            norm_b += b * b;
        }
        if norm_a > 0. && norm_b > 0. {
            let corr = dot / (norm_a.sqrt() * norm_b.sqrt());
            score += (corr * 260.) as i64;
        }
    }

    score
}

fn column_mostly_empty(image: &RgbaImage, x: u32, height: u32) -> bool {
    let mut opaque = 0u32;
    for y in 0..height {
        if image.get_pixel(x, y)[3] > 8 {
            opaque += 1;
        }
    }
    opaque == 0
}

fn has_clean_gutters(image: &RgbaImage, grid: SheetGrid) -> bool {
    let (w, h) = image.dimensions();
    let mut clean = 0u32;
    let mut total = 0u32;
    for c in 1..grid.columns {
        total += 1;
        let x = c * grid.frame_width;
        if column_mostly_empty(image, x.saturating_sub(1), h)
            || (x < w && column_mostly_empty(image, x, h))
        {
            clean += 1;
        }
    }
    for r in 1..grid.rows {
        total += 1;
        let y = r * grid.frame_height;
        if row_mostly_empty(image, y.saturating_sub(1), w)
            || (y < h && row_mostly_empty(image, y, w))
        {
            clean += 1;
        }
    }
    total > 0 && clean * 4 >= total * 3
}

fn row_mostly_empty(image: &RgbaImage, y: u32, width: u32) -> bool {
    let mut opaque = 0u32;
    for x in 0..width {
        if image.get_pixel(x, y)[3] > 8 {
            opaque += 1;
        }
    }
    opaque == 0
}

fn is_nice_sprite_size(n: u32) -> bool {
    n.is_power_of_two() || matches!(n, 12 | 24 | 48 | 72 | 96 | 120 | 144 | 160 | 192)
}

fn divisors(n: u32) -> Vec<u32> {
    let mut out = Vec::new();
    let mut d = 1u32;
    while d.saturating_mul(d) <= n {
        if n.is_multiple_of(d) {
            out.push(d);
            if d != n / d {
                out.push(n / d);
            }
        }
        d += 1;
    }
    out.sort_unstable();
    out
}

/// Extracts frame `index` (row-major, 0-based) from `sheet` according to `grid`.
pub(crate) fn slice_frame(sheet: &RgbaImage, grid: SheetGrid, index: usize) -> Option<RgbaImage> {
    if grid.columns == 0 || grid.rows == 0 || grid.frame_width == 0 || grid.frame_height == 0 {
        return None;
    }
    let total = grid.frame_count();
    if index >= total {
        return None;
    }
    let col = (index as u32) % grid.columns;
    let row = (index as u32) / grid.columns;
    let x0 = col * grid.frame_width;
    let y0 = row * grid.frame_height;
    let mut out = RgbaImage::new(grid.frame_width, grid.frame_height);
    for y in 0..grid.frame_height {
        let sy = y0 + y;
        if sy >= sheet.height() {
            break;
        }
        for x in 0..grid.frame_width {
            let sx = x0 + x;
            if sx >= sheet.width() {
                break;
            }
            out.put_pixel(x, y, *sheet.get_pixel(sx, sy));
        }
    }
    Some(out)
}

/// Extracts all frames of `sheet` (capped at [`MAX_SHEET_FRAMES`]).
pub(crate) fn slice_all(sheet: &RgbaImage, grid: SheetGrid) -> Vec<RgbaImage> {
    let count = grid.frame_count().min(MAX_SHEET_FRAMES);
    (0..count)
        .filter_map(|index| slice_frame(sheet, grid, index))
        .collect()
}

/// Contact-sheet layout built by wrapping frames into rows that fit a target pixel width.
#[derive(Debug, Clone)]
pub(crate) struct ContactSheet {
    pub(crate) image: RgbaImage,
    pub(crate) columns: u32,
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) rows: u32,
    pub(crate) cell_width: u32,
    pub(crate) cell_height: u32,
    pub(crate) gap: u32,
}

/// Composes `frames` into a wrapped contact sheet (grid) with `scale` (integer >= 1) and
/// subtle dividers. `highlighted` marks changed frame indices with an accent border.
pub(crate) fn build_contact_sheet(
    frames: &[RgbaImage],
    available_width: f32,
    scale: u32,
    highlighted: &[usize],
    border_color: [u8; 4],
    highlight_color: [u8; 4],
) -> Option<ContactSheet> {
    let first = frames.first()?;
    let (fw, fh) = first.dimensions();
    if fw == 0 || fh == 0 {
        return None;
    }
    let scale = scale.max(1);
    let cell_w = fw.saturating_mul(scale);
    let cell_h = fh.saturating_mul(scale);
    let gap = 6u32;
    let pad = 2u32;
    let stride_x = cell_w + pad * 2 + gap;
    let stride_y = cell_h + pad * 2 + gap;
    let count = frames.len() as u32;
    let max_cols = (((available_width.max(stride_x as f32) + gap as f32) / stride_x as f32).floor()
        as u32)
        .clamp(1, MAX_CONTACT_COLUMNS);
    let columns = count.min(max_cols).max(1);
    let rows = count.div_ceil(columns);

    let out_w = columns * (cell_w + pad * 2) + columns.saturating_sub(1) * gap;
    let out_h = rows * (cell_h + pad * 2) + rows.saturating_sub(1) * gap;
    // Cap output texture size to avoid excessive memory on huge sheets at high zoom.
    if u64::from(out_w) * u64::from(out_h) > 32_000_000 {
        return None;
    }

    let mut out = RgbaImage::new(out_w, out_h);
    for (idx, frame) in frames.iter().enumerate() {
        let col = (idx as u32) % columns;
        let row = (idx as u32) / columns;
        let ox = col * stride_x;
        let oy = row * stride_y;
        let box_w = cell_w + pad * 2;
        let box_h = cell_h + pad * 2;
        let changed = highlighted.binary_search(&idx).is_ok();
        let color = if changed {
            Rgba(highlight_color)
        } else {
            Rgba(border_color)
        };
        let thickness = if changed { 2 } else { 1 };
        draw_rect(&mut out, ox, oy, box_w, box_h, thickness, color);

        // Nearest-neighbor blit of `frame` inside the cell.
        let fx_max = frame.width().min(fw);
        let fy_max = frame.height().min(fh);
        for y in 0..fy_max {
            for x in 0..fx_max {
                let pixel = *frame.get_pixel(x, y);
                if pixel[3] == 0 {
                    continue;
                }
                let bx = ox + pad + x * scale;
                let by = oy + pad + y * scale;
                for sy in 0..scale {
                    for sx in 0..scale {
                        out.put_pixel(bx + sx, by + sy, pixel);
                    }
                }
            }
        }
    }

    Some(ContactSheet {
        image: out,
        columns,
        rows,
        cell_width: cell_w + pad * 2,
        cell_height: cell_h + pad * 2,
        gap,
    })
}

fn draw_rect(
    image: &mut RgbaImage,
    x: u32,
    y: u32,
    w: u32,
    h: u32,
    thickness: u32,
    color: Rgba<u8>,
) {
    let t = thickness.min(w / 2).min(h / 2).max(1);
    for dy in 0..t {
        for dx in 0..w {
            image.put_pixel(x + dx, y + dy, color);
            image.put_pixel(x + dx, y + h - 1 - dy, color);
        }
    }
    for dx in 0..t {
        for dy in 0..h {
            image.put_pixel(x + dx, y + dy, color);
            image.put_pixel(x + w - 1 - dx, y + dy, color);
        }
    }
}

/// Returns the sorted 0-based indices of frames that differ between `old_frames` and
/// `new_frames`.
pub(crate) fn changed_frames(old_frames: &[RgbaImage], new_frames: &[RgbaImage]) -> Vec<usize> {
    let total = old_frames.len().max(new_frames.len());
    let mut changed = Vec::new();
    for index in 0..total {
        match (old_frames.get(index), new_frames.get(index)) {
            (Some(a), Some(b)) if frames_equal(a, b) => {}
            _ => changed.push(index),
        }
    }
    changed
}

fn frames_equal(a: &RgbaImage, b: &RgbaImage) -> bool {
    if a.dimensions() != b.dimensions() {
        return false;
    }
    a.pixels()
        .zip(b.pixels())
        .all(|(pa, pb)| pa == pb || (pa[3] == 0 && pb[3] == 0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_strip(frame_w: u32, frame_h: u32, frames: u32) -> RgbaImage {
        let mut img = RgbaImage::new(frame_w * frames, frame_h);
        for f in 0..frames {
            // Put a centered sprite leaving 2px empty margins on each frame edge.
            for y in 4..frame_h.saturating_sub(4) {
                for x in 4..frame_w.saturating_sub(4) {
                    let shade = ((f * 17 + x * 3) % 255) as u8;
                    img.put_pixel(f * frame_w + x, y, Rgba([shade, 120, 80, 255]));
                }
            }
        }
        img
    }

    #[test]
    fn detects_horizontal_strip_like_3936x41() {
        // 41 * 96 = 3936, identical dimensions to fauna_auk_death.png!
        let strip = make_strip(41, 41, 96);
        let detected = detect(&strip);
        assert!(detected.auto_sheet);
        let best = detected.candidates[0];
        assert_eq!(best.frame_width, 41);
        assert_eq!(best.frame_height, 41);
        assert_eq!(best.columns, 96);
        assert_eq!(best.rows, 1);
    }

    #[test]
    fn detects_non_square_horizontal_strip_by_gutters() {
        // 8 frames of 64x32 (wide frames, not square).
        let mut strip = RgbaImage::new(64 * 8, 32);
        for f in 0..8 {
            // Draw across x=2..62 so x=32 is NOT empty, making 32x32 cut through opaque pixels.
            for y in 6..26 {
                for x in 2..62 {
                    strip.put_pixel(f * 64 + x, y, Rgba([200, 100, 50, 255]));
                }
            }
        }
        let detected = detect(&strip);
        assert!(detected.auto_sheet);
        let best = detected.candidates[0];
        assert_eq!(best.frame_width, 64);
        assert_eq!(best.frame_height, 32);
        assert_eq!(best.columns, 8);
    }

    #[test]
    fn slices_and_diffs_frames() {
        let old = make_strip(16, 16, 6);
        let mut new = old.clone();
        // Modify frame 1 and frame 4.
        new.put_pixel(16 + 8, 8, Rgba([255, 255, 255, 255]));
        new.put_pixel(4 * 16 + 8, 8, Rgba([0, 255, 255, 255]));

        let grid = SheetGrid {
            frame_width: 16,
            frame_height: 16,
            columns: 6,
            rows: 1,
        };
        let old_frames = slice_all(&old, grid);
        let new_frames = slice_all(&new, grid);
        assert_eq!(old_frames.len(), 6);
        assert_eq!(changed_frames(&old_frames, &new_frames), vec![1, 4]);
    }

    #[test]
    fn builds_wrapped_contact_sheet() {
        let strip = make_strip(16, 16, 10);
        let grid = SheetGrid {
            frame_width: 16,
            frame_height: 16,
            columns: 10,
            rows: 1,
        };
        let frames = slice_all(&strip, grid);
        let sheet = build_contact_sheet(
            &frames,
            240.,
            2,
            &[2],
            [80, 80, 90, 255],
            [255, 0, 170, 255],
        )
        .unwrap();
        assert!(sheet.rows > 1);
        assert!(sheet.columns * sheet.rows >= 10);
    }
}
