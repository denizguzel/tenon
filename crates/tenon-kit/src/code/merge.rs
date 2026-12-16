//! The three-way merge editor's pieces: the ours | result | theirs columns with their
//! titles, one row across them, the actions beside a conflict, and the merge tints. The
//! rows' virtual list and the synced scrolling stay with the view that owns the merge.

use std::rc::Rc;

use gpui_kit::component::{ActiveTheme as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::{
    AnyElement, App, ClickEvent, ElementId, Hsla, InteractiveElement as _, IntoElement,
    ParentElement as _, RenderOnce, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, TestSupportExt as _, Window, div, prelude::FluentBuilder as _,
};

use super::tokens::MERGE_GUTTER;
use crate::controls::IconButton;
use crate::foundations::Tint;
use crate::foundations::tokens::height;
use crate::icons::Ph;
use crate::theme::TenonColors;

type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// The merge editor's colors for the active theme.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MergeColors {
    /// The current branch's side (ours): its taken lines, its conflict bars.
    pub ours: Hsla,
    /// The incoming side (theirs).
    pub theirs: Hsla,
    /// A conflict still open, on every column.
    pub open: Hsla,
    /// Lines of ours taken into the result ([`Tint::Subtle`] of [`Self::ours`]).
    pub ours_taken: Hsla,
    /// Lines of theirs taken into the result.
    pub theirs_taken: Hsla,
    /// The result's lines of a resolved conflict.
    pub result: Hsla,
    /// Room where a column has no line in this row.
    pub filler: Hsla,
    /// The line above the conflict the previous/next arrows are on.
    pub current: Hsla,
}

impl MergeColors {
    pub fn get(cx: &App) -> Self {
        let theme = cx.theme();
        let colors = TenonColors::get(cx);
        Self {
            ours: theme.success,
            theirs: theme.info,
            open: Tint::Selected.of(colors.conflict),
            ours_taken: Tint::Subtle.of(theme.success),
            theirs_taken: Tint::Subtle.of(theme.info),
            result: Tint::Selected.of(colors.added),
            filler: Tint::Surface.of(theme.muted),
            current: Tint::Faded.of(colors.conflict),
        }
    }
}

/// What a cell of a merge row is, which picks its background.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MergeTint {
    /// Outside any conflict.
    #[default]
    None,
    /// In a conflict still open.
    Open,
    /// Ours, taken into the result.
    OursTaken,
    /// Theirs, taken into the result.
    TheirsTaken,
    /// The result of a resolved conflict.
    Result,
    /// No line on this side in this row.
    Filler,
}

impl MergeTint {
    pub const ALL: [MergeTint; 6] = [
        MergeTint::None,
        MergeTint::Open,
        MergeTint::OursTaken,
        MergeTint::TheirsTaken,
        MergeTint::Result,
        MergeTint::Filler,
    ];

    pub fn background(self, colors: &MergeColors) -> Option<Hsla> {
        match self {
            MergeTint::None => None,
            MergeTint::Open => Some(colors.open),
            MergeTint::OursTaken => Some(colors.ours_taken),
            MergeTint::TheirsTaken => Some(colors.theirs_taken),
            MergeTint::Result => Some(colors.result),
            MergeTint::Filler => Some(colors.filler),
        }
    }
}

/// A column of the merge editor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MergeSide {
    /// The current branch's version, on the left.
    Ours,
    /// The merged result, in the middle.
    Result,
    /// The incoming version, on the right.
    Theirs,
}

/// The merge editor's frame: a title row (each column's name and, muted, what it is: the
/// branch or commit) over `body`, the rows. The gaps between the columns are
/// [`MERGE_GUTTER`] wide, where each row puts its [`HunkActions`].
#[derive(IntoElement)]
pub struct MergeColumns {
    id: ElementId,
    titles: [(SharedString, Option<SharedString>); 3],
    body: Option<AnyElement>,
}

impl MergeColumns {
    /// The three titles ("Current branch", "Result", "Incoming").
    pub fn new(
        id: impl Into<ElementId>,
        ours: impl Into<SharedString>,
        result: impl Into<SharedString>,
        theirs: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            titles: [
                (ours.into(), None),
                (result.into(), None),
                (theirs.into(), None),
            ],
            body: None,
        }
    }

    /// What a column holds, after its title: a branch name, a commit's subject.
    pub fn detail(mut self, side: MergeSide, detail: impl Into<SharedString>) -> Self {
        let detail: SharedString = detail.into();
        let slot = match side {
            MergeSide::Ours => 0,
            MergeSide::Result => 1,
            MergeSide::Theirs => 2,
        };
        self.titles[slot].1 = (!detail.is_empty()).then_some(detail);
        self
    }

    /// The rows, usually a virtual list of [`MergeRow`]s with its scrollbar.
    pub fn body(mut self, body: impl IntoElement) -> Self {
        self.body = Some(body.into_any_element());
        self
    }
}

impl RenderOnce for MergeColumns {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let (border, muted) = (theme.border, theme.muted_foreground);
        let title = |(label, detail): (SharedString, Option<SharedString>)| {
            h_flex()
                .flex_1()
                .min_w_0()
                .gap_1p5()
                .px_2()
                .text_xs()
                .child(div().flex_none().font_semibold().child(label))
                .children(
                    detail.map(|detail| div().min_w_0().truncate().text_color(muted).child(detail)),
                )
        };
        let gap = || {
            div()
                .flex_none()
                .w(MERGE_GUTTER)
                .h_full()
                .border_x_1()
                .border_color(border)
        };
        let [ours, result, theirs] = self.titles;
        v_flex()
            .id(self.id)
            .test_support()
            .role(Role::Group)
            .size_full()
            .min_h_0()
            .bg(theme.background)
            .child(
                h_flex()
                    .flex_none()
                    .h(height::PANE_HEADER)
                    .border_b_1()
                    .border_color(border)
                    .child(title(ours))
                    .child(gap())
                    .child(title(result))
                    .child(gap())
                    .child(title(theirs)),
            )
            .child(div().relative().flex_1().min_h_0().children(self.body))
    }
}

/// One row of the merge editor: the ours cell, the gap with ours' actions, the result
/// cell (with the conflict's edit/reset at its right end), the gap with theirs' actions and
/// the theirs cell. Cells are usually [`super::CodeLine`]s with a one-number gutter, their
/// background from a [`MergeTint`]. `current` draws a line above the row: the first row of
/// the conflict the arrows are on.
#[derive(IntoElement)]
pub struct MergeRow {
    id: ElementId,
    cells: [Option<AnyElement>; 3],
    gutters: [(Option<AnyElement>, MergeTint); 2],
    result_actions: Option<AnyElement>,
    current: bool,
    height: Option<gpui_kit::Pixels>,
}

impl MergeRow {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            cells: [None, None, None],
            gutters: [(None, MergeTint::None), (None, MergeTint::None)],
            result_actions: None,
            current: false,
            height: None,
        }
    }

    /// The row's height: the code line height.
    pub fn height(mut self, height: gpui_kit::Pixels) -> Self {
        self.height = Some(height);
        self
    }

    /// A column's cell.
    pub fn cell(mut self, side: MergeSide, cell: impl IntoElement) -> Self {
        let slot = match side {
            MergeSide::Ours => 0,
            MergeSide::Result => 1,
            MergeSide::Theirs => 2,
        };
        self.cells[slot] = Some(cell.into_any_element());
        self
    }

    /// The gap's content next to `side` (ours or theirs) and its tint (the side's).
    pub fn gutter(
        mut self,
        side: MergeSide,
        tint: MergeTint,
        actions: Option<HunkActions>,
    ) -> Self {
        let slot = usize::from(side == MergeSide::Theirs);
        self.gutters[slot] = (actions.map(IntoElement::into_any_element), tint);
        self
    }

    /// Actions at the result cell's right end (edit, reset).
    pub fn result_actions(mut self, actions: HunkActions) -> Self {
        self.result_actions = Some(actions.into_any_element());
        self
    }

    pub fn current(mut self, current: bool) -> Self {
        self.current = current;
        self
    }
}

impl RenderOnce for MergeRow {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let colors = MergeColors::get(cx);
        let border = theme.border;
        let cell = |content: Option<AnyElement>| {
            div()
                .relative()
                .flex_1()
                .min_w_0()
                .h_full()
                .overflow_hidden()
                .children(content)
        };
        let gap = |(actions, tint): (Option<AnyElement>, MergeTint)| {
            h_flex()
                .flex_none()
                .w(MERGE_GUTTER)
                .h_full()
                .justify_center()
                .border_x_1()
                .border_color(border)
                .when_some(tint.background(&colors), |this, color| this.bg(color))
                .children(actions)
        };
        let [ours, result, theirs] = self.cells;
        let [ours_gap, theirs_gap] = self.gutters;
        h_flex()
            .id(self.id)
            .w_full()
            .when_some(self.height, |this, height| this.h(height))
            .when(self.current, |this| {
                this.border_t_1().border_color(colors.current)
            })
            .child(cell(ours))
            .child(gap(ours_gap))
            .child(cell(result).children(self.result_actions.map(|actions| {
                h_flex()
                    .absolute()
                    .top_0()
                    .right_1()
                    .h_full()
                    .child(actions)
            })))
            .child(gap(theirs_gap))
            .child(cell(theirs))
    }
}

/// The buttons beside a conflict in the merge editor, icon-only with tooltips. Beside
/// ours: ignore (×) and take (»); beside theirs: take («) and ignore; on the result: take
/// both, edit by hand and reset. Each is shown only when its handler is set.
#[derive(IntoElement)]
pub struct HunkActions {
    id: ElementId,
    side: MergeSide,
    take: Option<(SharedString, ClickHandler)>,
    ignore: Option<(SharedString, ClickHandler)>,
    both: Option<(SharedString, ClickHandler)>,
    edit: Option<(SharedString, ClickHandler)>,
    reset: Option<(SharedString, ClickHandler)>,
}

impl HunkActions {
    /// `side` is where they stand: it orders the buttons and turns the take arrow.
    pub fn new(id: impl Into<ElementId>, side: MergeSide) -> Self {
        Self {
            id: id.into(),
            side,
            take: None,
            ignore: None,
            both: None,
            edit: None,
            reset: None,
        }
    }

    /// Takes this side into the result ("Take ours", or "Append ours" when the other side
    /// is in already).
    pub fn on_take(
        mut self,
        label: impl Into<SharedString>,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.take = Some((label.into(), Rc::new(handler)));
        self
    }

    /// Leaves this side out.
    pub fn on_ignore(
        mut self,
        label: impl Into<SharedString>,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.ignore = Some((label.into(), Rc::new(handler)));
        self
    }

    /// Takes both sides, ours first.
    pub fn on_both(
        mut self,
        label: impl Into<SharedString>,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.both = Some((label.into(), Rc::new(handler)));
        self
    }

    /// Edits the conflict's result by hand.
    pub fn on_edit(
        mut self,
        label: impl Into<SharedString>,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.edit = Some((label.into(), Rc::new(handler)));
        self
    }

    /// Puts the conflict back as it was.
    pub fn on_reset(
        mut self,
        label: impl Into<SharedString>,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.reset = Some((label.into(), Rc::new(handler)));
        self
    }
}

/// The order of a set of hunk actions on `side`, by name; for tests and the docs.
pub fn hunk_action_order(side: MergeSide) -> &'static [&'static str] {
    match side {
        MergeSide::Ours => &["ignore", "take"],
        MergeSide::Theirs => &["take", "ignore"],
        MergeSide::Result => &["both", "edit", "reset"],
    }
}

impl RenderOnce for HunkActions {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let take_icon = match self.side {
            MergeSide::Theirs => Ph::CaretDoubleLeft,
            _ => Ph::CaretDoubleRight,
        };
        let mut slots = [
            ("ignore", Ph::X, self.ignore),
            ("take", take_icon, self.take),
            ("both", Ph::ArrowsIn, self.both),
            ("edit", Ph::PencilSimple, self.edit),
            ("reset", Ph::ArrowCounterClockwise, self.reset),
        ]
        .map(Some);
        let id = self.id;
        let mut row = h_flex().id(id.clone()).role(Role::Group).gap_0p5();
        for name in hunk_action_order(self.side) {
            let Some((_, icon, Some((label, handler)))) = slots
                .iter_mut()
                .find(|slot| matches!(slot, Some((each, _, _)) if each == name))
                .and_then(Option::take)
            else {
                continue;
            };
            row = row.child(
                IconButton::new((id.clone(), *name), icon, label)
                    .on_click(move |event, window, cx| handler(event, window, cx)),
            );
        }
        row
    }
}

#[cfg(test)]
mod tests {
    use super::{MergeSide, hunk_action_order};

    #[test]
    fn take_points_at_the_result() {
        // The take button sits next to the result: last on the left, first on the right.
        assert_eq!(hunk_action_order(MergeSide::Ours).last(), Some(&"take"));
        assert_eq!(hunk_action_order(MergeSide::Theirs).first(), Some(&"take"));
        assert!(!hunk_action_order(MergeSide::Result).contains(&"take"));
    }
}
