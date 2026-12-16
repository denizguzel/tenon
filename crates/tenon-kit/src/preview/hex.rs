//! Hex rows: an offset, the bytes and their ASCII, for one version of a file or two side by
//! side with the bytes that differ marked. The formatting helpers are GPUI-free.

use gpui_kit::component::{ActiveTheme as _, h_flex};
use gpui_kit::{
    App, ElementId, Hsla, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce,
    Styled as _, Window, div, prelude::FluentBuilder as _,
};

use super::metrics;
use crate::foundations::tokens::{Tint, height};
use crate::theme::TenonColors;

/// Bytes per row.
pub const ROW_BYTES: usize = 16;

/// The offset column: eight lowercase hex digits.
pub fn offset_text(offset: usize) -> String {
    format!("{offset:08x}")
}

/// A byte as two lowercase hex digits.
pub fn byte_text(byte: u8) -> String {
    format!("{byte:02x}")
}

/// The byte as the ASCII column shows it: printable characters as they are, the rest a dot.
pub fn ascii_char(byte: u8) -> char {
    if byte.is_ascii_graphic() || byte == b' ' {
        char::from(byte)
    } else {
        '·'
    }
}

/// How many rows `len` bytes take.
pub fn row_count(len: usize) -> usize {
    len.div_ceil(ROW_BYTES)
}

/// The bytes of row `row`; empty past the end.
pub fn row_bytes(bytes: &[u8], row: usize) -> &[u8] {
    let start = (row * ROW_BYTES).min(bytes.len());
    &bytes[start..(start + ROW_BYTES).min(bytes.len())]
}

/// The rows whose bytes differ between the two versions, including rows only one of them has.
pub fn changed_rows(old: &[u8], new: &[u8]) -> Vec<usize> {
    (0..row_count(old.len().max(new.len())))
        .filter(|row| row_bytes(old, *row) != row_bytes(new, *row))
        .collect()
}

/// The offset of the first byte of a differing row, as `0x…` text for a summary line.
pub fn offset_label(row: usize) -> String {
    format!("0x{:x}", row * ROW_BYTES)
}

/// One side of a [`HexRow`].
type Side = Option<Vec<u8>>;

/// A row of a hex view: the offset, then the bytes and ASCII of each version shown. With
/// two versions the bytes that differ are marked in the deleted and added colors. Rows are
/// `height::ROW` high, so they fit a virtualized list.
#[derive(IntoElement)]
pub struct HexRow {
    id: ElementId,
    offset: usize,
    before: Side,
    after: Side,
    compare: bool,
}

impl HexRow {
    /// One version's row at `offset` (a multiple of [`ROW_BYTES`]).
    pub fn new(id: impl Into<ElementId>, offset: usize, bytes: &[u8]) -> Self {
        Self {
            id: id.into(),
            offset,
            before: None,
            after: Some(bytes.to_vec()),
            compare: false,
        }
    }

    /// Both versions' bytes of the row at `offset`. A side that is `None` has no such
    /// version (an added or deleted file) and is left out; an empty one is a version that
    /// ends before this row.
    pub fn compare(
        id: impl Into<ElementId>,
        offset: usize,
        before: Option<&[u8]>,
        after: Option<&[u8]>,
    ) -> Self {
        Self {
            id: id.into(),
            offset,
            before: before.map(<[u8]>::to_vec),
            after: after.map(<[u8]>::to_vec),
            compare: before.is_some() && after.is_some(),
        }
    }
}

impl RenderOnce for HexRow {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let colors = TenonColors::get(cx);
        let (muted, border) = (theme.muted_foreground, theme.border);
        let side = |bytes: &Side, other: &Side, mark: Hsla| {
            let bytes = bytes.as_deref().unwrap_or(&[]);
            let other = other.as_deref().unwrap_or(&[]);
            let differs = |at: usize| self.compare && bytes.get(at) != other.get(at);
            let cells = (0..ROW_BYTES).map(|at| {
                div()
                    .w(metrics::HEX_BYTE)
                    .when(at == 8, |cell| cell.ml(metrics::HEX_GROUP_GAP))
                    .when(differs(at) && at < bytes.len(), |cell| cell.bg(mark))
                    .children(bytes.get(at).copied().map(byte_text))
            });
            let ascii = (0..ROW_BYTES).map(|at| {
                div()
                    .w(metrics::HEX_ASCII)
                    .when(differs(at) && at < bytes.len(), |cell| cell.bg(mark))
                    .children(
                        bytes
                            .get(at)
                            .copied()
                            .map(|byte| ascii_char(byte).to_string()),
                    )
            });
            h_flex()
                .gap_4()
                .child(h_flex().children(cells))
                .child(h_flex().text_color(muted).children(ascii))
        };
        let (old_mark, new_mark) = (
            Tint::Strong.of(colors.deleted),
            Tint::Strong.of(colors.added),
        );
        h_flex()
            .id(self.id)
            .h(height::ROW)
            .px_4()
            .gap_6()
            .font_family(theme.mono_font_family.clone())
            .text_xs()
            .child(
                div()
                    .w(metrics::HEX_OFFSET)
                    .text_color(muted)
                    .child(offset_text(self.offset)),
            )
            .when(self.before.is_some(), |row| {
                row.child(side(&self.before, &self.after, old_mark))
            })
            .when(self.compare, |row| {
                row.child(div().w_px().h_full().bg(border))
            })
            .when(self.after.is_some(), |row| {
                row.child(side(&self.after, &self.before, new_mark))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats() {
        assert_eq!(offset_text(0x1f0), "000001f0");
        assert_eq!(byte_text(0x0a), "0a");
        assert_eq!(ascii_char(b'A'), 'A');
        assert_eq!(ascii_char(b' '), ' ');
        assert_eq!(ascii_char(0), '·');
        assert_eq!(ascii_char(0xff), '·');
    }

    #[test]
    fn rows() {
        assert_eq!(row_count(0), 0);
        assert_eq!(row_count(16), 1);
        assert_eq!(row_count(17), 2);
        let bytes: Vec<u8> = (0..20).collect();
        assert_eq!(row_bytes(&bytes, 0).len(), 16);
        assert_eq!(row_bytes(&bytes, 1), &[16, 17, 18, 19]);
        assert!(row_bytes(&bytes, 5).is_empty());
    }

    #[test]
    fn differing_rows() {
        let old = vec![0u8; 48];
        let mut new = old.clone();
        new[20] = 1;
        assert_eq!(changed_rows(&old, &new), vec![1]);
        // A longer version differs in the rows it adds.
        new.extend([0u8; 20]);
        assert_eq!(changed_rows(&old, &new), vec![1, 3, 4]);
        assert!(changed_rows(&old, &old).is_empty());
        assert_eq!(offset_label(2), "0x20");
    }
}
