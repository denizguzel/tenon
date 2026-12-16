//! `CheckerBoard`: the squares behind pictures that may be transparent.

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::{
    Bounds, IntoElement, Pixels, RenderOnce, Styled as _, Window, canvas, fill, point, px, size,
};

use super::metrics::CHECKER_CELL;

/// A checkerboard that fills its (relatively positioned) parent, so transparent areas of a
/// picture read as transparent. Only the visible squares are painted, and they are counted
/// from the parent's corner, so they do not move when it scrolls.
#[derive(Debug, IntoElement, Default)]
pub struct CheckerBoard;

impl CheckerBoard {
    pub fn new() -> Self {
        Self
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
        // The page's own two surfaces: they stay quiet in both themes.
        let (light, dark) = (theme.background, theme.muted);
        canvas(
            |_, _, _| {},
            move |bounds, (), window, _| {
                window.paint_quad(fill(bounds, light));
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
