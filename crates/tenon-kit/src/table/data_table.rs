//! `DataTable`: columns, a sticky header and virtualized rows.

use std::ops::Range;
use std::rc::Rc;

use crate::menu::ContextMenuExt as _;
use gpui_kit::component::scroll::Scrollbar;
use gpui_kit::component::skeleton::Skeleton;
use gpui_kit::component::{ActiveTheme as _, Icon, h_flex, v_flex};
use gpui_kit::{
    AnyElement, App, AppContext as _, ClickEvent, Context, ElementId, FocusHandle,
    InteractiveElement as _, IntoElement, ListHorizontalSizingBehavior, MouseButton,
    MouseDownEvent, ParentElement, Pixels, Rems, Render, RenderOnce, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, UniformListScrollHandle,
    Window, div, prelude::FluentBuilder as _, rems, uniform_list,
};

use super::column::{Align, Column, ColumnWidth};
use super::sort::{ColumnWidths, SortState};
use crate::code::{DiffColors, LineTint};
use crate::foundations::Tint;
use crate::foundations::tokens::{height, icon, space};
use crate::icons::Ph;
use crate::menu::Menu;

type RowRender = Rc<dyn Fn(Range<usize>, &mut Window, &mut App) -> Vec<TableRow>>;
type RowClick = Rc<dyn Fn(usize, &ClickEvent, &mut Window, &mut App)>;
type RowMenu = Rc<dyn Fn(usize, &MouseDownEvent, &mut Window, &mut App)>;
type RowMenuBuilder = Rc<dyn Fn(usize, &mut Window, &mut App) -> Menu>;
type SortHandler = Rc<dyn Fn(usize, &mut Window, &mut App)>;

/// How a comparison shows a whole row: the diff's added, removed and modified line colors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowTint {
    Added,
    Removed,
    Changed,
}

impl RowTint {
    fn line(self) -> LineTint {
        match self {
            RowTint::Added => LineTint::Added,
            RowTint::Removed => LineTint::Removed,
            RowTint::Changed => LineTint::Modified,
        }
    }
}

/// One row's cells, one element per column, in column order.
pub struct TableRow {
    cells: Vec<AnyElement>,
    /// The value a changed cell had before, by cell.
    olds: Vec<Option<SharedString>>,
    label: Option<SharedString>,
    selected: bool,
    tint: Option<RowTint>,
}

impl TableRow {
    pub fn new() -> Self {
        Self {
            cells: Vec::new(),
            olds: Vec::new(),
            label: None,
            selected: false,
            tint: None,
        }
    }

    /// The next cell.
    pub fn cell(mut self, cell: impl IntoElement) -> Self {
        self.cells.push(cell.into_any_element());
        self.olds.push(None);
        self
    }

    /// The next cell, changed: it shows `old` struck through before the new value, on the
    /// diff's changed-word color.
    pub fn changed_cell(mut self, cell: impl IntoElement, old: impl Into<SharedString>) -> Self {
        self.cells.push(cell.into_any_element());
        self.olds.push(Some(old.into()));
        self
    }

    /// Tints the whole row as added, removed or changed (a comparison of two versions of a
    /// table). A selected or hovered row shows its own color instead.
    pub fn tint(mut self, tint: impl Into<Option<RowTint>>) -> Self {
        self.tint = tint.into();
        self
    }

    /// The row's accessible label (usually the first column's text).
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Marks the row selected besides the table's own `.selected` row (several picked rows).
    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }
}

impl Default for TableRow {
    fn default() -> Self {
        Self::new()
    }
}

impl ParentElement for TableRow {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        for element in elements {
            self.cells.push(element);
            self.olds.push(None);
        }
    }
}

/// The skeleton rows a loading table shows.
const LOADING_ROWS: usize = 8;

/// A table: a header row of [`Column`]s (sortable, optionally resizable) that stays put and
/// `count` rows that scroll, of which `rows` makes only the ones in view. Rows are
/// [`TableRow`]s with one cell per column; the table lines the cells up with the header.
///
/// Sorting is the owner's: the table shows the `sort` state and calls `on_sort(column)` when
/// a sortable header is clicked (see [`SortState::toggled`]). Rows have the role `Row` and
/// the accessible label of [`TableRow::label`]; sortable headers have the role `Button`.
/// Enter, Space and Delete are not bound: pass the app's `key_context` and focus handle and
/// bind them there.
///
/// A table of wide content scrolls sideways with [`DataTable::horizontal_scroll`]: the
/// header follows, and every column keeps its width (give them fixed widths).
#[derive(IntoElement)]
pub struct DataTable {
    id: ElementId,
    columns: Vec<Column>,
    count: usize,
    rows: RowRender,
    row_height: Rems,
    sort: Option<SortState>,
    on_sort: Option<SortHandler>,
    selected: Option<usize>,
    focused: bool,
    striped: bool,
    horizontal: bool,
    mono: bool,
    on_row_click: Option<RowClick>,
    on_row_menu: Option<RowMenu>,
    row_menu: Option<RowMenuBuilder>,
    widths: Option<ColumnWidths>,
    scroll: Option<UniformListScrollHandle>,
    empty: Option<AnyElement>,
    loading: bool,
    key_context: Option<&'static str>,
    focus: Option<FocusHandle>,
    aria_label: Option<SharedString>,
}

impl DataTable {
    pub fn new(id: impl Into<ElementId>, columns: Vec<Column>) -> Self {
        Self {
            id: id.into(),
            columns,
            count: 0,
            rows: Rc::new(|_, _, _| Vec::new()),
            row_height: height::ROW,
            sort: None,
            on_sort: None,
            selected: None,
            focused: true,
            striped: false,
            horizontal: false,
            mono: false,
            on_row_click: None,
            on_row_menu: None,
            row_menu: None,
            widths: None,
            scroll: None,
            empty: None,
            loading: false,
            key_context: None,
            focus: None,
            aria_label: None,
        }
    }

    /// `count` rows; `render` makes the ones in `range` as [`TableRow`]s.
    pub fn rows(
        mut self,
        count: usize,
        render: impl Fn(Range<usize>, &mut Window, &mut App) -> Vec<TableRow> + 'static,
    ) -> Self {
        self.count = count;
        self.rows = Rc::new(render);
        self
    }

    /// The row height, [`height::ROW`] by default.
    pub fn row_height(mut self, row_height: Rems) -> Self {
        self.row_height = row_height;
        self
    }

    /// The column the rows are sorted by, shown with an arrow in its header.
    pub fn sort(mut self, sort: impl Into<Option<SortState>>) -> Self {
        self.sort = sort.into();
        self
    }

    /// A sortable header was clicked: the column's index.
    pub fn on_sort(mut self, handler: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_sort = Some(Rc::new(handler));
        self
    }

    pub fn selected(mut self, selected: impl Into<Option<usize>>) -> Self {
        self.selected = selected.into();
        self
    }

    /// Whether the table has keyboard focus (a selected row is stronger then).
    pub fn focused(mut self, focused: bool) -> Self {
        self.focused = focused;
        self
    }

    /// Alternate rows get a faint band. Off by default.
    pub fn striped(mut self, striped: bool) -> Self {
        self.striped = striped;
        self
    }

    /// Scrolls sideways when the columns are wider than the table, with a scrollbar; the
    /// header moves with the rows. Off by default (columns share the width).
    pub fn horizontal_scroll(mut self, horizontal: bool) -> Self {
        self.horizontal = horizontal;
        self
    }

    /// Rows in the code font at `text_xs` (data files, a CSV's cells). The header keeps its
    /// own look.
    pub fn mono(mut self, mono: bool) -> Self {
        self.mono = mono;
        self
    }

    pub fn on_row_click(
        mut self,
        handler: impl Fn(usize, &ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_row_click = Some(Rc::new(handler));
        self
    }

    /// The context menu of row `ix`, built when it opens (a right click, Shift+F10 or the
    /// menu key on a focused row). The kit's way to give rows a menu.
    pub fn row_menu(
        mut self,
        menu: impl Fn(usize, &mut Window, &mut App) -> Menu + 'static,
    ) -> Self {
        self.row_menu = Some(Rc::new(menu));
        self
    }

    /// A right click on a row, for what [`Self::row_menu`] does not cover (selecting the row
    /// first); it runs before the menu opens.
    pub fn on_row_context_menu(
        mut self,
        handler: impl Fn(usize, &MouseDownEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_row_menu = Some(Rc::new(handler));
        self
    }

    /// Lets the user drag the right edge of the columns; `widths` keeps the result.
    pub fn resizable(mut self, widths: ColumnWidths) -> Self {
        self.widths = Some(widths);
        self
    }

    /// Tracks scrolling in `handle`; without it the table keeps its own position.
    pub fn scroll(mut self, handle: &UniformListScrollHandle) -> Self {
        self.scroll = Some(handle.clone());
        self
    }

    /// What the body shows when there are no rows (an [`crate::feedback::EmptyState`]).
    pub fn empty(mut self, empty: impl IntoElement) -> Self {
        self.empty = Some(empty.into_any_element());
        self
    }

    /// Shows skeleton rows instead of the rows.
    pub fn loading(mut self, loading: bool) -> Self {
        self.loading = loading;
        self
    }

    /// The key context of the table, for the app's own bindings.
    pub fn key_context(mut self, context: &'static str) -> Self {
        self.key_context = Some(context);
        self
    }

    pub fn track_focus(mut self, focus: &FocusHandle) -> Self {
        self.focus = Some(focus.clone());
        self
    }

    /// The table's accessible label.
    pub fn aria_label(mut self, label: impl Into<SharedString>) -> Self {
        self.aria_label = Some(label.into());
        self
    }
}

/// What a resize drag carries: the column.
struct ResizeDrag;

struct DragGhost;

impl Render for DragGhost {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_0()
    }
}

/// The layout of a column inside a row or the header: width, alignment, padding.
fn cell_box(column: &Column, ix: usize, widths: Option<&ColumnWidths>) -> gpui_kit::Div {
    let user = widths.and_then(|widths| widths.get(ix));
    let base = div()
        .h_full()
        .min_w_0()
        .overflow_hidden()
        .px(rems(space::XS));
    let base = match (user, column.width) {
        (Some(width), _) => base.flex_none().w(rems(width)),
        (None, ColumnWidth::Fixed(width)) => base.flex_none().w(width),
        (None, ColumnWidth::Flex) => base.flex_1().min_w(column.min_width),
    };
    let base = base.flex().items_center().gap_1p5();
    match column.align {
        Align::Start => base,
        Align::Center => base.justify_center(),
        Align::End => base.justify_end(),
    }
}

/// The row's padding either side of its cells (`pl_2`, `pr_3p5`), in rems.
const ROW_PADDING: f32 = 0.5 + 0.875;

/// The width the columns need side by side: a column's own, fixed or dragged width, or its
/// minimum when it is flexible.
fn content_width(columns: &[Column], widths: Option<&ColumnWidths>) -> Rems {
    let sum: f32 = columns
        .iter()
        .enumerate()
        .map(
            |(ix, column)| match (widths.and_then(|widths| widths.get(ix)), column.width) {
                (Some(width), _) => width,
                (None, ColumnWidth::Fixed(width)) => width.0,
                (None, ColumnWidth::Flex) => column.min_width.0,
            },
        )
        .sum();
    rems(sum + ROW_PADDING)
}

impl DataTable {
    /// `scrolled` is how far the body is scrolled sideways (zero or less).
    fn header(&self, scrolled: Pixels, cx: &App) -> AnyElement {
        let theme = cx.theme();
        let (foreground, muted) = (theme.foreground, theme.muted_foreground);
        let mut header = super::header_text(h_flex(), cx)
            .flex_none()
            .w_full()
            .h(height::PANE_HEADER)
            .pl_2()
            .pr_3p5()
            .bg(theme.background)
            .border_b_1()
            .border_color(theme.border);
        for (ix, column) in self.columns.iter().enumerate() {
            let direction = SortState::direction_of(self.sort, ix);
            let label = column.label.clone();
            let sortable = column.sortable && self.on_sort.is_some();
            let content = h_flex()
                .gap_1()
                .min_w_0()
                .text_color(if direction.is_some() {
                    foreground
                } else {
                    muted
                })
                .child(div().truncate().child(label.clone()))
                .when_some(direction, |this, direction| {
                    this.child(
                        Icon::new(match direction {
                            super::SortDirection::Ascending => Ph::ArrowUp,
                            super::SortDirection::Descending => Ph::ArrowDown,
                        })
                        .size(icon::BADGE)
                        .flex_none(),
                    )
                });
            let mut cell = cell_box(column, ix, self.widths.as_ref())
                .relative()
                .id((SharedString::from(format!("{}-column", self.id)), ix))
                .test_support();
            if sortable {
                let on_sort = self.on_sort.clone();
                cell = cell
                    .role(Role::Button)
                    .aria_label(label)
                    .cursor_pointer()
                    .when_some(on_sort, |this, on_sort| {
                        this.on_click(move |_, window, cx| on_sort(ix, window, cx))
                    });
            }
            let cell = cell.child(content);
            let cell = match &self.widths {
                Some(widths) => cell.child(resize_handle(&self.id, ix, column, widths)),
                None => cell,
            };
            header = header.child(cell);
        }
        if self.horizontal {
            // Wider than the table: it shifts with the body inside a clipping box.
            let width = content_width(&self.columns, self.widths.as_ref());
            return div()
                .flex_none()
                .w_full()
                .overflow_hidden()
                .child(header.min_w(width).ml(scrolled))
                .into_any_element();
        }
        header.into_any_element()
    }

    /// Skeleton rows while the data is on its way.
    fn loading_rows(&self) -> AnyElement {
        let mut rows = v_flex().w_full().pt_1().gap_1p5();
        for row in 0..LOADING_ROWS {
            let mut line = h_flex().h(self.row_height).pl_2().pr_3p5();
            for (ix, column) in self.columns.iter().enumerate() {
                // Varied, deterministic widths so it does not look like a grid.
                let bar = Skeleton::new()
                    .h(rems(0.625))
                    .w(rems(3. + ((row * 7 + ix * 3) % 5) as f32));
                line = line.child(cell_box(column, ix, self.widths.as_ref()).child(bar));
            }
            rows = rows.child(line);
        }
        rows.into_any_element()
    }
}

impl RenderOnce for DataTable {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let scroll = self.scroll.clone().unwrap_or_else(|| {
            let key = SharedString::from(format!("{}-scroll", self.id));
            window
                .use_keyed_state(key, cx, |_, _| UniformListScrollHandle::new())
                .read(cx)
                .clone()
        });
        let scrolled = scroll.0.borrow().base_handle.offset().x;
        let header = self.header(scrolled, cx);
        let diff_colors = DiffColors::get(cx);
        let content = content_width(&self.columns, self.widths.as_ref());
        let horizontal = self.horizontal;
        let mono = self.mono.then(|| cx.theme().mono_font_family.clone());
        let theme = cx.theme();
        let (list_active, sidebar_accent, list_hover, band) = (
            theme.list_active,
            theme.sidebar_accent,
            theme.list_hover,
            Tint::Subtle.of(theme.muted),
        );
        let background = theme.background;
        let id = self.id.clone();
        let body = if self.loading {
            self.loading_rows()
        } else if self.count == 0 {
            match self.empty.take() {
                Some(empty) => div()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(empty)
                    .into_any_element(),
                None => div().into_any_element(),
            }
        } else {
            let columns = Rc::new(self.columns.clone());
            let rows = self.rows.clone();
            let widths = self.widths.clone();
            let (row_height, selected, focused, striped) =
                (self.row_height, self.selected, self.focused, self.striped);
            let (on_click, on_menu) = (self.on_row_click.clone(), self.on_row_menu.clone());
            let row_menu = self.row_menu.clone();
            let name = SharedString::from(format!("{id}-row"));
            let mut list = uniform_list(id.clone(), self.count, move |range, window, cx| {
                let start = range.start;
                rows(range, window, cx)
                    .into_iter()
                    .enumerate()
                    .map(|(offset, row)| {
                        let ix = start + offset;
                        let picked = row.selected || selected == Some(ix);
                        let line = h_flex().w_full().h(row_height).pl_2().pr_3p5();
                        let line = match &mono {
                            Some(family) => line.font_family(family.clone()).text_xs(),
                            None => line.text_sm(),
                        };
                        let line = if horizontal {
                            line.min_w(content)
                        } else {
                            line
                        };
                        let tint = row
                            .tint
                            .and_then(|tint| tint.line().background(&diff_colors));
                        let line = match (picked, focused) {
                            (true, true) => line.bg(list_active),
                            (true, false) => line.bg(sidebar_accent),
                            (false, _) => {
                                let line = match tint {
                                    Some(tint) => line.bg(tint),
                                    None if striped && ix % 2 == 1 => line.bg(band),
                                    None => line,
                                };
                                line.hover(move |style| style.bg(list_hover))
                            }
                        };
                        let on_click = on_click.clone();
                        let on_menu = on_menu.clone();
                        let line = line
                            .id((name.clone(), ix))
                            .test_support()
                            .role(Role::Row)
                            .when_some(row.label, |this, label| this.aria_label(label))
                            .aria_selected(picked)
                            .when(on_click.is_some(), |this| this.cursor_pointer())
                            .when_some(on_click, move |this, handler| {
                                this.on_click(move |event, window, cx| {
                                    handler(ix, event, window, cx)
                                })
                            })
                            .when_some(on_menu, move |this, handler| {
                                this.on_mouse_down(MouseButton::Right, move |event, window, cx| {
                                    handler(ix, event, window, cx)
                                })
                            });
                        let mut olds = row.olds.into_iter();
                        let line =
                            row.cells
                                .into_iter()
                                .enumerate()
                                .fold(line, |line, (column, cell)| {
                                    let old = olds.next().flatten();
                                    let Some(spec) = columns.get(column) else {
                                        return line;
                                    };
                                    let holder = cell_box(spec, column, widths.as_ref());
                                    let holder = match (&old, LineTint::Modified.word(&diff_colors))
                                    {
                                        (Some(_), Some(word)) => holder.bg(word),
                                        _ => holder,
                                    };
                                    line.child(
                                        holder
                                            .when_some(old, |this, old| {
                                                this.child(
                                                    div()
                                                        .flex_none()
                                                        .line_through()
                                                        .text_color(diff_colors.removed_gutter)
                                                        .child(old),
                                                )
                                            })
                                            .child(cell),
                                    )
                                });
                        match row_menu.clone() {
                            Some(menu) => line
                                .context_menu(move |popup, window, cx| {
                                    menu(ix, window, cx).build(popup, window, cx)
                                })
                                .into_any_element(),
                            None => line.into_any_element(),
                        }
                    })
                    .collect::<Vec<_>>()
            })
            .track_scroll(&scroll)
            .size_full();
            if horizontal {
                list = list
                    .with_horizontal_sizing_behavior(ListHorizontalSizingBehavior::Unconstrained);
            }
            let scrollbar = if horizontal {
                Scrollbar::new(&scroll)
            } else {
                Scrollbar::vertical(&scroll)
            };
            div()
                .relative()
                .size_full()
                .child(list)
                .child(scrollbar.id(ElementId::Name(format!("{id}-scrollbar").into())))
                .into_any_element()
        };
        v_flex()
            .id(self.id)
            .size_full()
            .min_h_0()
            .bg(background)
            .when_some(self.key_context, |this, context| this.key_context(context))
            .when_some(self.focus.as_ref(), |this, focus| this.track_focus(focus))
            .role(Role::Table)
            .when_some(self.aria_label, |this, label| this.aria_label(label))
            .child(header)
            .child(div().flex_1().min_h_0().child(body))
    }
}

/// The grip at a header cell's right edge.
fn resize_handle(id: &ElementId, ix: usize, column: &Column, widths: &ColumnWidths) -> AnyElement {
    let min = column.min_width.0;
    let down = widths.clone();
    let current = match (widths.get(ix), column.width) {
        (Some(width), _) => Some(width),
        (None, ColumnWidth::Fixed(width)) => Some(width.0),
        (None, ColumnWidth::Flex) => None,
    };
    let move_widths = widths.clone();
    div()
        .id((SharedString::from(format!("{id}-grip")), ix))
        .absolute()
        .top_0()
        .right_0()
        .h_full()
        .w(rems(space::XS))
        .cursor_col_resize()
        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
            cx.stop_propagation();
            // A flexible column has no width of its own until it is dragged: start from
            // its size in the last layout (a default of 10 rems if unknown).
            let start = current.unwrap_or(10.);
            let _ = window;
            down.begin_drag(ix, start);
        })
        .on_drag(ResizeDrag, |_, _, _, cx| cx.new(|_| DragGhost))
        .on_drag_move::<ResizeDrag>(move |event, window, _| {
            let rem = f32::from(window.rem_size());
            if move_widths.drag_to(f32::from(event.event.position.x), rem, min) {
                window.refresh();
            }
        })
        .into_any_element()
}
