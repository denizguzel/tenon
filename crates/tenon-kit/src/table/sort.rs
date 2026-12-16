//! GPUI-free table logic: sort state and resizable column widths.

use std::cell::RefCell;
use std::cmp::Ordering;
use std::rc::Rc;

/// The direction of a sort.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SortDirection {
    #[default]
    Ascending,
    Descending,
}

impl SortDirection {
    /// The other direction.
    pub fn flipped(self) -> Self {
        match self {
            SortDirection::Ascending => SortDirection::Descending,
            SortDirection::Descending => SortDirection::Ascending,
        }
    }

    /// `ordering` as this direction sees it (reversed when descending).
    pub fn apply(self, ordering: Ordering) -> Ordering {
        match self {
            SortDirection::Ascending => ordering,
            SortDirection::Descending => ordering.reverse(),
        }
    }
}

/// Which column a table is sorted by and in which direction. The table only shows it; the
/// owner sorts its rows (see [`SortState::sort_by`]) when `on_sort` fires.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SortState {
    pub column: usize,
    pub direction: SortDirection,
}

impl SortState {
    pub fn new(column: usize, direction: SortDirection) -> Self {
        Self { column, direction }
    }

    /// The state after a click on `column`'s header: the sorted column flips, another column
    /// starts ascending, or in `first` when a column's natural order is descending (dates,
    /// sizes).
    pub fn toggled(current: Option<SortState>, column: usize, first: SortDirection) -> SortState {
        match current {
            Some(state) if state.column == column => SortState {
                column,
                direction: state.direction.flipped(),
            },
            _ => SortState {
                column,
                direction: first,
            },
        }
    }

    /// Sorts `rows` by `compare` in this direction; stable, so equal rows keep their order.
    pub fn sort_by<T>(&self, rows: &mut [T], mut compare: impl FnMut(&T, &T) -> Ordering) {
        rows.sort_by(|a, b| self.direction.apply(compare(a, b)));
    }

    /// What a header at `column` announces: the direction if sorted by it.
    pub fn direction_of(state: Option<SortState>, column: usize) -> Option<SortDirection> {
        state
            .filter(|state| state.column == column)
            .map(|state| state.direction)
    }
}

/// The widths (in rems) of resizable columns, shared between the table and its owner so the
/// widths survive redraws and can be saved. Clones share one list.
#[derive(Debug, Clone, Default)]
pub struct ColumnWidths(Rc<RefCell<Widths>>);

#[derive(Debug, Default)]
struct Widths {
    rems: Vec<Option<f32>>,
    /// The pointer's x (pixels) and the width (rems) when the current drag began.
    drag: Option<(usize, f32, f32)>,
}

impl ColumnWidths {
    pub fn new() -> Self {
        Self::default()
    }

    /// The width set for `column`, if the user (or [`ColumnWidths::set`]) gave it one.
    pub fn get(&self, column: usize) -> Option<f32> {
        self.0.borrow().rems.get(column).copied().flatten()
    }

    /// Sets `column`'s width, at least `min` rems.
    pub fn set(&self, column: usize, rems: f32, min: f32) {
        let mut widths = self.0.borrow_mut();
        if widths.rems.len() <= column {
            widths.rems.resize(column + 1, None);
        }
        widths.rems[column] = Some(rems.max(min));
    }

    /// Forgets every user width.
    pub fn reset(&self) {
        let mut widths = self.0.borrow_mut();
        widths.rems.clear();
        widths.drag = None;
    }

    /// Begins a drag of `column`'s edge from `start_width` rems.
    pub(crate) fn begin_drag(&self, column: usize, start_width: f32) {
        self.0.borrow_mut().drag = Some((column, f32::NAN, start_width));
    }

    /// The pointer is at `x` pixels; `rem` is the pixel size of a rem. Resizes the dragged
    /// column and says whether anything changed. The first call only records where the drag
    /// began.
    pub(crate) fn drag_to(&self, x: f32, rem: f32, min: f32) -> bool {
        let (column, start_x, start_width) = match self.0.borrow().drag {
            Some(drag) => drag,
            None => return false,
        };
        if start_x.is_nan() {
            self.0.borrow_mut().drag = Some((column, x, start_width));
            return false;
        }
        let width = (start_width + (x - start_x) / rem.max(1.)).max(min);
        let changed = self.get(column) != Some(width);
        self.set(column, width, min);
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toggling_flips_the_same_column_and_restarts_on_another() {
        let first = SortState::toggled(None, 1, SortDirection::Ascending);
        assert_eq!(first, SortState::new(1, SortDirection::Ascending));
        let flipped = SortState::toggled(Some(first), 1, SortDirection::Ascending);
        assert_eq!(flipped.direction, SortDirection::Descending);
        let other = SortState::toggled(Some(flipped), 2, SortDirection::Descending);
        assert_eq!(other, SortState::new(2, SortDirection::Descending));
    }

    #[test]
    fn sort_by_respects_direction_and_is_stable() {
        let mut rows = vec![(2, 'a'), (1, 'b'), (2, 'c'), (1, 'd')];
        SortState::new(0, SortDirection::Ascending).sort_by(&mut rows, |a, b| a.0.cmp(&b.0));
        assert_eq!(rows, [(1, 'b'), (1, 'd'), (2, 'a'), (2, 'c')]);
        SortState::new(0, SortDirection::Descending).sort_by(&mut rows, |a, b| a.0.cmp(&b.0));
        assert_eq!(rows, [(2, 'a'), (2, 'c'), (1, 'b'), (1, 'd')]);
    }

    #[test]
    fn direction_of_only_answers_for_the_sorted_column() {
        let state = Some(SortState::new(0, SortDirection::Descending));
        assert_eq!(
            SortState::direction_of(state, 0),
            Some(SortDirection::Descending)
        );
        assert_eq!(SortState::direction_of(state, 1), None);
        assert_eq!(SortState::direction_of(None, 0), None);
    }

    #[test]
    fn dragging_resizes_with_a_minimum() {
        let widths = ColumnWidths::new();
        widths.begin_drag(0, 10.);
        assert!(
            !widths.drag_to(100., 16., 4.),
            "the first move only anchors"
        );
        assert!(widths.drag_to(132., 16., 4.));
        assert_eq!(widths.get(0), Some(12.));
        widths.drag_to(-1000., 16., 4.);
        assert_eq!(widths.get(0), Some(4.));
        widths.reset();
        assert!(!widths.drag_to(0., 16., 4.));
    }

    #[test]
    fn widths_are_shared_between_clones() {
        let widths = ColumnWidths::new();
        let other = widths.clone();
        other.set(2, 3., 5.);
        assert_eq!(widths.get(2), Some(5.));
        assert_eq!(widths.get(0), None);
        widths.reset();
        assert_eq!(other.get(2), None);
    }
}
