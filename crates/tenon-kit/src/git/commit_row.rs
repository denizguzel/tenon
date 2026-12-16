//! `CommitRow`, `UncommittedRow` and `CommitRowSkeleton`: History's rows.

use std::ops::Range;
use std::rc::Rc;

use gpui_kit::component::skeleton::Skeleton;
use gpui_kit::component::{ActiveTheme as _, StyledExt as _, h_flex};
use gpui_kit::{
    AnyElement, App, ClickEvent, ElementId, Hsla, ImageSource, InteractiveElement as _,
    IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, ParentElement as _, Rems, RenderOnce,
    Role, SharedString, StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, Window,
    div, prelude::FluentBuilder as _, rems,
};

use super::author::{AuthorLine, AuthorSize};
use super::graph::{GraphCell, GraphLanes, GraphNode};
use super::ref_badge::{ROW_MAX_REFS, RefBadges, RefLabel};
use super::sha::{SHORT_SHA, ShortSha, marked, short_sha};
use crate::foundations::Tint;
use crate::foundations::tokens::{height, width};

/// A commit row's height.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CommitRowSize {
    /// [`height::ROW`] (`h_6`): compact lists (file history, blame, compare).
    Small,
    /// [`height::COMMIT_ROW`] (`h_7`): History.
    #[default]
    Medium,
}

impl CommitRowSize {
    pub fn height(self) -> Rems {
        match self {
            CommitRowSize::Small => height::ROW,
            CommitRowSize::Medium => height::COMMIT_ROW,
        }
    }
}

/// The fill of a row in a list: the accent tint while selected in the focused list, the
/// neutral one while selected otherwise, none (hover adds `list_hover`) when not selected.
pub fn row_fill(selected: bool, focused: bool, cx: &App) -> Option<Hsla> {
    let theme = cx.theme();
    match (selected, focused) {
        (true, true) => Some(theme.list_active),
        (true, false) => Some(theme.sidebar_accent),
        (false, _) => None,
    }
}

type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;
type MouseDownHandler = Rc<dyn Fn(&MouseDownEvent, &mut Window, &mut App)>;
type MoveHandler = Rc<dyn Fn(&MouseMoveEvent, &mut Window, &mut App)>;
type HoverHandler = Rc<dyn Fn(bool, &mut Window, &mut App)>;
type RefClick = Rc<dyn Fn(&RefLabel, &mut Window, &mut App)>;

/// The author shown in a row.
#[derive(Clone, Default)]
pub struct RowAuthor {
    pub name: SharedString,
    pub email: SharedString,
    pub image: Option<ImageSource>,
}

impl RowAuthor {
    pub fn new(name: impl Into<SharedString>, email: impl Into<SharedString>) -> Self {
        Self {
            name: name.into(),
            email: email.into(),
            image: None,
        }
    }

    pub fn image(mut self, image: Option<impl Into<ImageSource>>) -> Self {
        self.image = image.map(Into::into);
        self
    }
}

/// Search matches to mark in a row.
#[derive(Debug, Clone, Default)]
pub struct RowMatches {
    /// Byte ranges of the subject.
    pub subject: Vec<Range<usize>>,
    /// Byte ranges of the author's name.
    pub author: Vec<Range<usize>>,
    /// Characters at the start of the id (ids match by their start).
    pub sha: usize,
}

/// A commit in History: `[graph] [ref badges] subject ... [avatar author] [sha] [date]`,
/// full bleed, no separators. Selected on `list_active` while the list has focus and on
/// `sidebar_accent` otherwise, `list_hover` under the pointer. The HEAD commit's subject is
/// medium. Rows outside the branch filter are [`CommitRow::dimmed`].
#[derive(IntoElement)]
pub struct CommitRow {
    id: ElementId,
    lanes: GraphLanes,
    graph_columns: usize,
    head: bool,
    subject: SharedString,
    refs: Vec<RefLabel>,
    max_refs: usize,
    more_refs: Option<Rc<dyn Fn(usize) -> SharedString>>,
    author: Option<RowAuthor>,
    sha: Option<SharedString>,
    date: Option<AnyElement>,
    matches: RowMatches,
    size: CommitRowSize,
    selected: bool,
    focused: bool,
    dimmed: bool,
    on_click: Option<ClickHandler>,
    on_primary_down: Option<MouseDownHandler>,
    on_secondary: Option<MouseDownHandler>,
    on_mouse_move: Option<MoveHandler>,
    on_hover: Option<HoverHandler>,
    on_ref_double_click: Option<RefClick>,
}

impl CommitRow {
    /// A row with its graph cell's `lanes`.
    pub fn new(id: impl Into<ElementId>, lanes: GraphLanes) -> Self {
        Self {
            id: id.into(),
            graph_columns: lanes.width(),
            lanes,
            head: false,
            subject: SharedString::default(),
            refs: Vec::new(),
            max_refs: ROW_MAX_REFS,
            more_refs: None,
            author: None,
            sha: None,
            date: None,
            matches: RowMatches::default(),
            size: CommitRowSize::default(),
            selected: false,
            focused: true,
            dimmed: false,
            on_click: None,
            on_primary_down: None,
            on_secondary: None,
            on_mouse_move: None,
            on_hover: None,
            on_ref_double_click: None,
        }
    }

    /// The graph column's width in lanes: the most any row of the list has.
    pub fn graph_columns(mut self, columns: usize) -> Self {
        self.graph_columns = columns.max(1);
        self
    }

    /// The checked-out commit: a framed node and a medium subject.
    pub fn head(mut self, head: bool) -> Self {
        self.head = head;
        self
    }

    /// The first line of the message; also the row's accessible label.
    pub fn subject(mut self, subject: impl Into<SharedString>) -> Self {
        self.subject = subject.into();
        self
    }

    /// The commit's refs, before the subject: at most [`ROW_MAX_REFS`], then `+N`.
    pub fn refs(mut self, refs: impl IntoIterator<Item = RefLabel>) -> Self {
        self.refs = refs.into_iter().collect();
        self
    }

    pub fn max_refs(mut self, max: usize) -> Self {
        self.max_refs = max;
        self
    }

    /// The `+N` text for refs past the most.
    pub fn more_refs(mut self, label: impl Fn(usize) -> SharedString + 'static) -> Self {
        self.more_refs = Some(Rc::new(label));
        self
    }

    /// The author column (left out without it).
    pub fn author(mut self, author: RowAuthor) -> Self {
        self.author = Some(author);
        self
    }

    /// The whole id, shown short (left out without it).
    pub fn sha(mut self, sha: impl Into<SharedString>) -> Self {
        self.sha = Some(sha.into());
        self
    }

    /// The date column, usually a [`super::DateText`] (left out without it).
    pub fn date(mut self, date: impl IntoElement) -> Self {
        self.date = Some(date.into_any_element());
        self
    }

    /// Where a search matched.
    pub fn matches(mut self, matches: RowMatches) -> Self {
        self.matches = matches;
        self
    }

    pub fn size(mut self, size: CommitRowSize) -> Self {
        self.size = size;
        self
    }

    /// Shorthand for [`CommitRowSize::Small`].
    pub fn compact(self) -> Self {
        self.size(CommitRowSize::Small)
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    /// Whether the list has keyboard focus (on by default).
    pub fn focused(mut self, focused: bool) -> Self {
        self.focused = focused;
        self
    }

    /// Outside the branch filter: the whole row at [`Tint::Dimmed`].
    pub fn dimmed(mut self, dimmed: bool) -> Self {
        self.dimmed = dimmed;
        self
    }

    /// A click (`click_count` 2 for a double click, which checks the commit out).
    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }

    /// The left button went down (before the click completes: hides a hover card).
    pub fn on_primary_mouse_down(
        mut self,
        handler: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_primary_down = Some(Rc::new(handler));
        self
    }

    /// The right button went down (select before the context menu opens).
    pub fn on_secondary_mouse_down(
        mut self,
        handler: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_secondary = Some(Rc::new(handler));
        self
    }

    /// The pointer moved over the row (the hover card follows it).
    pub fn on_mouse_move(
        mut self,
        handler: impl Fn(&MouseMoveEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_mouse_move = Some(Rc::new(handler));
        self
    }

    /// The pointer entered (`true`) or left (`false`) the row.
    pub fn on_hover(mut self, handler: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_hover = Some(Rc::new(handler));
        self
    }

    /// A double click on a branch, remote branch or tag badge.
    pub fn on_ref_double_click(
        mut self,
        handler: impl Fn(&RefLabel, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_ref_double_click = Some(Rc::new(handler));
        self
    }
}

/// The frame every History row shares: height, fill, hover and accessibility.
fn row_frame(
    id: ElementId,
    size: CommitRowSize,
    selected: bool,
    focused: bool,
    cx: &App,
) -> (gpui_kit::Stateful<gpui_kit::Div>, Hsla) {
    let theme = cx.theme();
    let fill = row_fill(selected, focused, cx);
    // What framed nodes are filled with: the row's visible background.
    let behind = fill.map_or(theme.background, |fill| theme.background.blend(fill));
    let hover = theme.list_hover;
    // `test_support` comes last at the call sites, since the driver feature changes the type.
    let frame = h_flex()
        .id(id)
        .role(Role::ListItem)
        .aria_selected(selected)
        .w_full()
        .h(size.height())
        .pr_2()
        .items_center()
        .text_sm()
        .map(|this| match fill {
            Some(fill) => this.bg(fill),
            None => this.hover(move |style| style.bg(hover)),
        });
    (frame, behind)
}

impl RenderOnce for CommitRow {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let (frame, behind) =
            row_frame(self.id.clone(), self.size, self.selected, self.focused, cx);
        let theme = cx.theme();
        let mono_muted = theme.muted_foreground;
        let node = GraphNode::of(self.head, self.lanes.is_merge);
        let badges = (!self.refs.is_empty()).then(|| {
            let mut badges = RefBadges::new(ElementId::from((self.id.clone(), "refs")), self.refs)
                .max(self.max_refs);
            if let Some(label) = self.more_refs {
                badges = badges.more_label(move |n| label(n));
            }
            if let Some(handler) = self.on_ref_double_click {
                badges =
                    badges.on_double_click(move |label, window, cx| handler(label, window, cx));
            }
            badges
        });
        let subject = marked(self.subject.clone(), &self.matches.subject, cx);
        frame
            .aria_label(self.subject)
            .when(self.dimmed, |this| this.opacity(Tint::Dimmed.alpha()))
            .when_some(self.on_click, |this, handler| {
                this.on_click(move |event, window, cx| handler(event, window, cx))
            })
            .when_some(self.on_primary_down, |this, handler| {
                this.on_mouse_down(MouseButton::Left, move |event, window, cx| {
                    handler(event, window, cx)
                })
            })
            .when_some(self.on_secondary, |this, handler| {
                this.on_mouse_down(MouseButton::Right, move |event, window, cx| {
                    handler(event, window, cx)
                })
            })
            .when_some(self.on_mouse_move, |this, handler| {
                this.on_mouse_move(move |event, window, cx| handler(event, window, cx))
            })
            .when_some(self.on_hover, |this, handler| {
                this.on_hover(move |hovered, window, cx| handler(*hovered, window, cx))
            })
            .child(
                GraphCell::new(self.lanes)
                    .node(node)
                    .columns(self.graph_columns)
                    .row_height(self.size.height())
                    .background(behind),
            )
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_1p5()
                    .overflow_hidden()
                    .children(badges)
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .when(self.head, |this| this.font_medium())
                            .child(subject),
                    ),
            )
            .when_some(self.author, |this, author| {
                this.child(
                    div().w(width::AUTHOR_COLUMN).flex_none().pl_2().child(
                        AuthorLine::new(author.name)
                            .email(author.email)
                            .image(author.image)
                            .size(AuthorSize::Small)
                            .matches(self.matches.author.clone()),
                    ),
                )
            })
            .when_some(self.sha, |this, sha| {
                this.child(
                    div()
                        .w(width::SHA_COLUMN)
                        .flex_none()
                        .pl_2()
                        .text_color(mono_muted)
                        .child(
                            ShortSha::new(ElementId::from((self.id.clone(), "sha")), sha)
                                .matched(self.matches.sha),
                        ),
                )
            })
            .when_some(self.date, |this, date| {
                this.child(
                    h_flex()
                        .w(width::DATE_COLUMN)
                        .flex_none()
                        .justify_end()
                        .child(date),
                )
            })
            .test_support()
    }
}

/// A commit as a flat row without a graph: where a list shows commits one after another
/// (file history, a submodule's moved commits). One line is `[leading] sha subject author`
/// in [`height::COMMIT_ROW`]; [`CommitLine::two_lines`] puts the subject over a muted line
/// `author date sha` in [`CommitLine::TWO_LINE_HEIGHT`]. Selected on `list_active` while the
/// list has focus and on `sidebar_accent` otherwise, `list_hover` under the pointer; the
/// subject is the accessible label.
#[derive(IntoElement)]
pub struct CommitLine {
    id: ElementId,
    subject: SharedString,
    leading: Option<AnyElement>,
    author: Option<SharedString>,
    sha: Option<SharedString>,
    sha_length: usize,
    date: Option<SharedString>,
    two_lines: bool,
    selected: bool,
    focused: bool,
    on_click: Option<ClickHandler>,
}

impl CommitLine {
    /// The height of a two-line row.
    pub const TWO_LINE_HEIGHT: Rems = rems(2.5);

    pub fn new(id: impl Into<ElementId>, subject: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            subject: subject.into(),
            leading: None,
            author: None,
            sha: None,
            sha_length: SHORT_SHA,
            date: None,
            two_lines: false,
            selected: false,
            focused: true,
            on_click: None,
        }
    }

    /// Something before the id on a one-line row (a badge saying added or removed).
    pub fn leading(mut self, leading: impl IntoElement) -> Self {
        self.leading = Some(leading.into_any_element());
        self
    }

    /// The author's name, as text.
    pub fn author(mut self, name: impl Into<SharedString>) -> Self {
        self.author = Some(name.into());
        self
    }

    /// The whole id, cut to [`CommitLine::sha_length`].
    pub fn sha(mut self, sha: impl Into<SharedString>) -> Self {
        self.sha = Some(sha.into());
        self
    }

    /// How many characters of the id show ([`SHORT_SHA`] by default).
    pub fn sha_length(mut self, length: usize) -> Self {
        self.sha_length = length;
        self
    }

    /// The date as the app words it; shown on two-line rows only.
    pub fn date(mut self, date: impl Into<SharedString>) -> Self {
        self.date = Some(date.into());
        self
    }

    /// The subject over a second line with the author, date and id.
    pub fn two_lines(mut self, two_lines: bool) -> Self {
        self.two_lines = two_lines;
        self
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    /// Whether the list has keyboard focus (on by default).
    pub fn focused(mut self, focused: bool) -> Self {
        self.focused = focused;
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for CommitLine {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let (muted, hover, mono) = (
            theme.muted_foreground,
            theme.list_hover,
            theme.mono_font_family.clone(),
        );
        let fill = row_fill(self.selected, self.focused, cx);
        let sha: Option<SharedString> = self
            .sha
            .map(|sha| short_sha(&sha, self.sha_length).to_owned().into());
        let frame = div()
            .id(self.id)
            .role(Role::ListItem)
            .aria_selected(self.selected)
            .aria_label(self.subject.clone())
            .w_full()
            .map(|this| match fill {
                Some(fill) => this.bg(fill),
                None => this.hover(move |style| style.bg(hover)),
            })
            .when_some(self.on_click, |this, handler| {
                this.on_click(move |event, window, cx| handler(event, window, cx))
            });
        let sha = sha.map(|sha| {
            div()
                .flex_none()
                .font_family(mono)
                .text_xs()
                .text_color(muted)
                .child(sha)
        });
        if self.two_lines {
            frame
                .flex()
                .flex_col()
                .h(CommitLine::TWO_LINE_HEIGHT)
                .px_2()
                .justify_center()
                .child(div().truncate().text_sm().child(self.subject))
                .child(
                    h_flex()
                        .w_full()
                        .gap_2()
                        .text_xs()
                        .text_color(muted)
                        .child(div().flex_1().min_w_0().truncate().children(self.author))
                        .children(self.date.map(|date| div().flex_none().child(date)))
                        .children(sha),
                )
                .test_support()
        } else {
            frame
                .flex()
                .items_center()
                .h(height::COMMIT_ROW)
                .px_4()
                .gap_3()
                .text_sm()
                .children(self.leading)
                .children(sha)
                .child(div().min_w_0().truncate().child(self.subject))
                .children(
                    self.author
                        .map(|author| div().flex_none().text_xs().text_color(muted).child(author)),
                )
                .test_support()
        }
    }
}

/// The row on top of History that stands for the uncommitted changes: a hollow node above
/// the HEAD commit's lane, the text muted, and an action (Show Local Changes) shown while
/// hovered or selected.
#[derive(IntoElement)]
pub struct UncommittedRow {
    id: ElementId,
    label: SharedString,
    column: usize,
    color: usize,
    graph_columns: usize,
    size: CommitRowSize,
    selected: bool,
    focused: bool,
    action: Option<AnyElement>,
    on_click: Option<ClickHandler>,
}

impl UncommittedRow {
    /// `label` says how many files changed; `column` and `color` are the HEAD commit's.
    pub fn new(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        column: usize,
        color: usize,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            column,
            color,
            graph_columns: column + 1,
            size: CommitRowSize::default(),
            selected: false,
            focused: true,
            action: None,
            on_click: None,
        }
    }

    pub fn graph_columns(mut self, columns: usize) -> Self {
        self.graph_columns = columns.max(1);
        self
    }

    pub fn size(mut self, size: CommitRowSize) -> Self {
        self.size = size;
        self
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    pub fn focused(mut self, focused: bool) -> Self {
        self.focused = focused;
        self
    }

    /// The button at the end, shown while the row is hovered or selected.
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.action = Some(action.into_any_element());
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for UncommittedRow {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let (frame, behind) =
            row_frame(self.id.clone(), self.size, self.selected, self.focused, cx);
        let muted = cx.theme().muted_foreground;
        let group = SharedString::from(format!("kit-uncommitted-{}", self.id));
        let selected = self.selected;
        frame
            .group(group.clone())
            .aria_label(self.label.clone())
            .when_some(self.on_click, |this, handler| {
                this.on_click(move |event, window, cx| handler(event, window, cx))
            })
            .child(
                GraphCell::new(GraphLanes::uncommitted(self.column, self.color))
                    .node(GraphNode::Uncommitted)
                    .columns(self.graph_columns)
                    .row_height(self.size.height())
                    .background(behind),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(muted)
                    .child(self.label),
            )
            .when_some(self.action, |this, action| {
                this.child(
                    div()
                        .flex_none()
                        .when(!selected, |this| {
                            this.invisible().group_hover(group, |style| style.visible())
                        })
                        .child(action),
                )
            })
            .test_support()
    }
}

/// A placeholder row while History's first rows load (or a row being fetched): a graph
/// mark, a subject bar whose width varies with `index`, and a date bar.
#[derive(IntoElement)]
pub struct CommitRowSkeleton {
    index: usize,
    size: CommitRowSize,
}

impl CommitRowSkeleton {
    pub fn new(index: usize) -> Self {
        Self {
            index,
            size: CommitRowSize::default(),
        }
    }

    pub fn size(mut self, size: CommitRowSize) -> Self {
        self.size = size;
        self
    }
}

impl RenderOnce for CommitRowSkeleton {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        h_flex()
            .w_full()
            .h(self.size.height())
            .px_2()
            .gap_3()
            .items_center()
            .child(Skeleton::new().w_4().h_3())
            .child(
                Skeleton::new()
                    .w(rems(14. + (self.index % 3) as f32 * 8.))
                    .h_3(),
            )
            .child(div().flex_1())
            .child(Skeleton::new().w(rems(6.)).h_3())
    }
}
