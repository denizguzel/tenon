//! Table columns.

use gpui_kit::{Rems, SharedString, rems};

/// Where a column's content sits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Align {
    #[default]
    Start,
    Center,
    /// Numbers and durations.
    End,
}

/// How wide a column is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ColumnWidth {
    /// A fixed width.
    Fixed(Rems),
    /// Shares what the fixed columns leave, never narrower than the column's minimum.
    Flex,
}

/// One column of a [`super::DataTable`] (or a [`super::TimingTable`]): its header text,
/// width, alignment and whether its header sorts.
#[derive(Debug, Clone)]
pub struct Column {
    pub(crate) label: SharedString,
    pub(crate) width: ColumnWidth,
    pub(crate) min_width: Rems,
    pub(crate) align: Align,
    pub(crate) sortable: bool,
    pub(crate) descending_first: bool,
}

/// The narrowest a column gets when nothing else is said.
pub const MIN_COLUMN_WIDTH: Rems = rems(3.);

impl Column {
    /// A flexible column titled `label`.
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            width: ColumnWidth::Flex,
            min_width: MIN_COLUMN_WIDTH,
            align: Align::Start,
            sortable: false,
            descending_first: false,
        }
    }

    /// A fixed width.
    pub fn width(mut self, width: Rems) -> Self {
        self.width = ColumnWidth::Fixed(width);
        self
    }

    /// The narrowest the column may get, also when the user resizes it.
    pub fn min_width(mut self, min_width: Rems) -> Self {
        self.min_width = min_width;
        self
    }

    pub fn align(mut self, align: Align) -> Self {
        self.align = align;
        self
    }

    /// Right-aligned, for numbers.
    pub fn end(self) -> Self {
        self.align(Align::End)
    }

    /// Clicking the header asks the table's `on_sort` for this column.
    pub fn sortable(mut self) -> Self {
        self.sortable = true;
        self
    }

    /// The first click sorts descending (dates, sizes), see [`Column::first_direction`].
    pub fn descending_first(mut self) -> Self {
        self.descending_first = true;
        self
    }

    pub fn is_sortable(&self) -> bool {
        self.sortable
    }

    /// The direction a first click on this column sorts in.
    pub fn first_direction(&self) -> super::SortDirection {
        if self.descending_first {
            super::SortDirection::Descending
        } else {
            super::SortDirection::Ascending
        }
    }
}
