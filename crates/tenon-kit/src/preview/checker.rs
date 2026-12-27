//! `CheckerBoard` (with configurable [`Backdrop`]) and [`PixelGrid`] overlay for
//! magnified pixel art and sprites.

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::{
    Bounds, Hsla, IntoElement, Pixels, RenderOnce, Styled as _, Window, canvas, fill, hsla, point,
    px, rgb, size,
};

use super::metrics::CHECKER_CELL;

/// Surface drawn behind a picture so transparent regions and dark/bright pixel art stay
/// legible in both themes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Backdrop {
    /// Theme-aware checkerboard (`background` and `muted`).
    #[default]
    Checker,
    /// Light checkerboard (high contrast for dark pixel art even in dark mode).
    CheckerLight,
    /// Solid dark surface (high contrast for bright particles and glows).
    SolidDark,
    /// Solid light surface (high contrast for dark outlines).
    SolidLight,
    /// Solid neutral mid-gray surface.
    SolidNeutral,
}

/// A backdrop (checkerboard or solid surface) that fills its relatively positioned parent.
/// Only the visible squares are painted, and they are counted from the parent's corner, so
/// they do not move when it scrolls.
#[derive(Debug, IntoElement, Default)]
pub struct CheckerBoard {
    backdrop: Backdrop,
}

impl CheckerBoard {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn backdrop(mut self, backdrop: Backdrop) -> Self {
        self.backdrop = backdrop;
        self
    }
}

/// The squares of one axis that show: the index of the first and how many to paint, for an
/// area of `extent` pixels starting `skipped` pixels before the visible part.
pub(crate) fn visible_cells(skipped: f32, extent: f32, cell: f32) -> (i64, i64) {
    let first = (skipped / cell).floor() as i64;
    let count = (extent / cell).ceil() as i64 + 1;
    (first, count)
}

impl RenderOnce for CheckerBoard {
    fn render(self, _: &mut Window, cx: &mut gpui_kit::App) -> impl IntoElement {
        let theme = cx.theme();
        let colors: (Hsla, Option<Hsla>) = match self.backdrop {
            Backdrop::Checker => (theme.background, Some(theme.muted)),
            Backdrop::CheckerLight => (rgb(0xe8eaef).into(), Some(rgb(0xcbd0da).into())),
            Backdrop::SolidDark => (rgb(0x111216).into(), None),
            Backdrop::SolidLight => (rgb(0xf4f5f8).into(), None),
            Backdrop::SolidNeutral => (rgb(0x6b707c).into(), None),
        };
        canvas(
            |_, _, _| {},
            move |bounds, (), window, _| {
                let (base, dark) = colors;
                window.paint_quad(fill(bounds, base));
                let Some(dark) = dark else {
                    return;
                };
                let visible = bounds.intersect(&window.content_mask().bounds);
                if visible.size.width <= px(0.) || visible.size.height <= px(0.) {
                    return;
                }
                let cell = CHECKER_CELL;
                let (first_column, columns) = visible_cells(
                    f32::from(visible.origin.x - bounds.origin.x),
                    f32::from(visible.size.width),
                    f32::from(cell),
                );
                let (first_row, rows) = visible_cells(
                    f32::from(visible.origin.y - bounds.origin.y),
                    f32::from(visible.size.height),
                    f32::from(cell),
                );
                for row in first_row..first_row + rows {
                    for column in first_column..first_column + columns {
                        if (row + column) % 2 == 0 {
                            continue;
                        }
                        let origin: gpui_kit::Point<Pixels> = point(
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
    }
}

/// Crisp 1px pixel grid painted over a magnified picture when each source pixel is at
/// least `MIN_GRID_SCALE` screen pixels wide. Only visible lines are painted.
#[derive(Debug, IntoElement)]
pub struct PixelGrid {
    scale: f32,
}

/// Minimum screen pixels per source pixel before grid lines are drawn.
pub const MIN_PIXEL_GRID_SCALE: f32 = 4.;

impl PixelGrid {
    pub fn new(scale: f32) -> Self {
        Self { scale }
    }
}

impl RenderOnce for PixelGrid {
    fn render(self, _: &mut Window, _: &mut gpui_kit::App) -> impl IntoElement {
        let scale = self.scale;
        canvas(
            |_, _, _| {},
            move |bounds, (), window, _| {
                if scale < MIN_PIXEL_GRID_SCALE {
                    return;
                }
                let visible = bounds.intersect(&window.content_mask().bounds);
                if visible.size.width <= px(0.) || visible.size.height <= px(0.) {
                    return;
                }
                let line_color = hsla(0., 0., 0.5, 0.28);
                let (first_col, cols) = visible_cells(
                    f32::from(visible.origin.x - bounds.origin.x),
                    f32::from(visible.size.width),
                    scale,
                );
                let (first_row, rows) = visible_cells(
                    f32::from(visible.origin.y - bounds.origin.y),
                    f32::from(visible.size.height),
                    scale,
                );
                for col in first_col.max(1)..first_col + cols {
                    let x = bounds.origin.x + px((col as f32 * scale).round());
                    if x >= bounds.right() {
                        break;
                    }
                    let line = Bounds::new(
                        point(x, visible.origin.y),
                        size(px(1.), visible.size.height),
                    )
                    .intersect(&bounds);
                    window.paint_quad(fill(line, line_color));
                }
                for row in first_row.max(1)..first_row + rows {
                    let y = bounds.origin.y + px((row as f32 * scale).round());
                    if y >= bounds.bottom() {
                        break;
                    }
                    let line =
                        Bounds::new(point(visible.origin.x, y), size(visible.size.width, px(1.)))
                            .intersect(&bounds);
                    window.paint_quad(fill(line, line_color));
                }
            },
        )
        .absolute()
        .size_full()
    }
}

#[cfg(test)]
mod tests {
    use super::visible_cells;

    #[test]
    fn counts_from_the_corner() {
        assert_eq!(visible_cells(0., 16., 8.), (0, 3));
        assert_eq!(visible_cells(20., 16., 8.), (2, 3));
        assert_eq!(visible_cells(0., 0., 8.), (0, 1));
    }
}
