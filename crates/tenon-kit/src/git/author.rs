//! `AuthorLine`, `AuthorChip` and `AuthorStrip`: who wrote a commit, and History's strip of
//! the most active authors.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::{
    AnyElement, App, ClickEvent, ElementId, ImageSource, InteractiveElement as _, IntoElement,
    ParentElement as _, RenderOnce, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, TestSupportExt as _, Window, canvas, div, prelude::FluentBuilder as _,
};

use super::avatar::{Avatar, AvatarSize};
use super::sha::marked;
use crate::controls::ActionButton;
use crate::foundations::Tint;
use crate::foundations::tokens::height;

/// The widest an [`AuthorChip`]'s name grows before it is cut.
pub const CHIP_NAME_MAX_WIDTH: gpui_kit::Rems = gpui_kit::rems(10.);

/// How much an [`AuthorLine`] says.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AuthorSize {
    /// One line in a list: a small, quiet avatar and the name in the muted color.
    #[default]
    Small,
    /// The hover card: a large avatar, the name in semibold over the email.
    Medium,
    /// The commit details: the largest avatar, the name and `<email>` on one line, the date
    /// and any further lines (who committed it) under them.
    Large,
}

/// An author: their avatar and name, and in the larger sizes their email and lines under
/// it (the date, "Committed by …").
#[derive(IntoElement)]
pub struct AuthorLine {
    name: SharedString,
    email: SharedString,
    image: Option<ImageSource>,
    size: AuthorSize,
    lines: Vec<SharedString>,
    matches: Vec<std::ops::Range<usize>>,
    avatar: Option<AnyElement>,
}

impl AuthorLine {
    pub fn new(name: impl Into<SharedString>) -> Self {
        Self {
            name: name.into(),
            email: SharedString::default(),
            image: None,
            size: AuthorSize::default(),
            lines: Vec::new(),
            matches: Vec::new(),
            avatar: None,
        }
    }

    pub fn email(mut self, email: impl Into<SharedString>) -> Self {
        self.email = email.into();
        self
    }

    /// The avatar's picture, when the app has one.
    pub fn image(mut self, image: Option<impl Into<ImageSource>>) -> Self {
        self.image = image.map(Into::into);
        self
    }

    pub fn size(mut self, size: AuthorSize) -> Self {
        self.size = size;
        self
    }

    /// A muted `text_xs` line under the name (the date, who committed it); not in
    /// [`AuthorSize::Small`].
    pub fn line(mut self, line: impl Into<SharedString>) -> Self {
        self.lines.push(line.into());
        self
    }

    /// Byte ranges of the name a search matched.
    pub fn matches(mut self, matches: Vec<std::ops::Range<usize>>) -> Self {
        self.matches = matches;
        self
    }

    /// An avatar of the app's own instead of the default one (an [`Avatar`] with
    /// [`Avatar::on_shuffle`]).
    pub fn avatar(mut self, avatar: impl IntoElement) -> Self {
        self.avatar = Some(avatar.into_any_element());
        self
    }
}

impl RenderOnce for AuthorLine {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let avatar_size = match self.size {
            AuthorSize::Small => AvatarSize::Small,
            AuthorSize::Medium => AvatarSize::Large,
            AuthorSize::Large => AvatarSize::XLarge,
        };
        let avatar = self.avatar.unwrap_or_else(|| {
            Avatar::new(self.name.clone())
                .email(self.email.clone())
                .image_opt(self.image)
                .size(avatar_size)
                .quiet(self.size == AuthorSize::Small)
                .into_any_element()
        });
        let name = marked(self.name, &self.matches, cx);
        let lines = self.lines.into_iter().map(move |line| {
            div()
                .min_w_0()
                .truncate()
                .text_xs()
                .text_color(muted)
                .child(line)
        });
        match self.size {
            AuthorSize::Small => h_flex()
                .min_w_0()
                .gap_1p5()
                .child(avatar)
                .child(div().min_w_0().truncate().text_color(muted).child(name))
                .into_any_element(),
            AuthorSize::Medium => h_flex()
                .min_w_0()
                .gap_2()
                .items_center()
                .child(avatar)
                .child(
                    v_flex()
                        .min_w_0()
                        .child(div().truncate().font_semibold().child(name))
                        .when(!self.email.is_empty(), |this| {
                            this.child(
                                div()
                                    .truncate()
                                    .text_xs()
                                    .text_color(muted)
                                    .child(self.email.clone()),
                            )
                        })
                        .children(lines),
                )
                .into_any_element(),
            AuthorSize::Large => h_flex()
                .min_w_0()
                .gap_3()
                .items_center()
                .child(avatar)
                .child(
                    v_flex()
                        .min_w_0()
                        .child(
                            h_flex()
                                .min_w_0()
                                .gap_2()
                                .child(div().flex_none().text_sm().font_semibold().child(name))
                                .when(!self.email.is_empty(), |this| {
                                    this.child(
                                        div()
                                            .min_w_0()
                                            .truncate()
                                            .text_sm()
                                            .text_color(muted)
                                            .child(format!("<{}>", self.email)),
                                    )
                                }),
                        )
                        .children(lines),
                )
                .into_any_element(),
        }
    }
}

type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// An author to pick in History's strip: a tiny avatar, the name and their commit count;
/// on the accent tint with an accent border while picked.
#[derive(IntoElement)]
pub struct AuthorChip {
    id: ElementId,
    name: SharedString,
    email: SharedString,
    image: Option<ImageSource>,
    count: SharedString,
    label: Option<SharedString>,
    selected: bool,
    tooltip: Option<SharedString>,
    on_click: Option<ClickHandler>,
}

impl AuthorChip {
    /// `count` is the commit count as the app writes it (`1,204`).
    pub fn new(
        id: impl Into<ElementId>,
        name: impl Into<SharedString>,
        count: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            email: SharedString::default(),
            image: None,
            count: count.into(),
            label: None,
            selected: false,
            tooltip: None,
            on_click: None,
        }
    }

    /// The accessible label, when the app words it (plurals) instead of `name count`.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn email(mut self, email: impl Into<SharedString>) -> Self {
        self.email = email.into();
        self
    }

    pub fn image(mut self, image: Option<impl Into<ImageSource>>) -> Self {
        self.image = image.map(Into::into);
        self
    }

    /// Picked: the log shows only this author (with the others picked).
    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    /// The tooltip (name and email).
    pub fn tooltip(mut self, tooltip: impl Into<SharedString>) -> Self {
        self.tooltip = Some(tooltip.into());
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

impl RenderOnce for AuthorChip {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let (primary, hover, muted, foreground) = (
            theme.primary,
            theme.list_hover,
            theme.muted_foreground,
            theme.foreground,
        );
        let label = self
            .label
            .unwrap_or_else(|| format!("{} {}", self.name, self.count).into());
        h_flex()
            .id(self.id)
            .test_support()
            .role(Role::Button)
            .aria_label(label)
            .aria_selected(self.selected)
            .flex_none()
            .h(height::ICON_BUTTON_SMALL)
            .px_1()
            .gap_1()
            .items_center()
            .rounded(theme.radius)
            .border_1()
            .text_xs()
            .cursor_pointer()
            .map(|this| {
                if self.selected {
                    this.border_color(primary)
                        .bg(Tint::Subtle.of(primary))
                        .text_color(foreground)
                } else {
                    this.border_color(gpui_kit::transparent_black())
                        .text_color(muted)
                        .hover(move |style| style.bg(hover))
                }
            })
            .when_some(self.tooltip, |this, tooltip| {
                this.tooltip(move |window, cx| Tooltip::new(tooltip.clone()).build(window, cx))
            })
            .when_some(self.on_click, |this, handler| {
                this.on_click(move |event, window, cx| handler(event, window, cx))
            })
            .child(
                Avatar::new(self.name.clone())
                    .email(self.email)
                    .image_opt(self.image)
                    .xsmall(),
            )
            .child(
                div()
                    .max_w(CHIP_NAME_MAX_WIDTH)
                    .truncate()
                    .when(self.selected, |this| this.font_medium())
                    .child(self.name),
            )
            .child(div().flex_none().text_color(muted).child(self.count))
    }
}

/// How many chips fit in `available`, given where each one ends, measured from the start
/// of the line (so the gaps between them count).
pub fn fitting(ends: &[f32], available: f32) -> usize {
    ends.iter().take_while(|end| **end <= available).count()
}

/// How many chips to show when `shown` show now: fewer as soon as they no longer fit, more
/// only when they fit with `slack` to spare. The "+N more" button beside them changes
/// width with N, which changes the room left; the slack keeps the two from taking turns.
pub fn settle(shown: usize, ends: &[f32], available: f32, slack: f32) -> usize {
    let fit = fitting(ends, available);
    if fit > shown {
        fitting(ends, available - slack).max(shown)
    } else {
        fit
    }
}

/// The most authors an [`AuthorStrip`] lays out; the line rarely has room for more.
pub const STRIP_MAX: usize = 24;

/// One author of an [`AuthorStrip`].
#[derive(Clone)]
pub struct StripAuthor {
    pub name: SharedString,
    pub email: SharedString,
    pub image: Option<ImageSource>,
    /// The commit count as the app writes it.
    pub count: SharedString,
    /// The chip's accessible label, when the app words it itself (`name count` otherwise).
    pub label: Option<SharedString>,
    /// The chip's tooltip.
    pub tooltip: SharedString,
    pub selected: bool,
}

/// Where the chips ended last frame, and how many show.
#[derive(Default)]
struct StripState {
    ends: Rc<RefCell<Vec<f32>>>,
    shown: Rc<Cell<Option<usize>>>,
}

type ToggleHandler = Rc<dyn Fn(usize, &mut Window, &mut App)>;

/// History's strip of the most active authors (at most [`STRIP_MAX`]): as many
/// [`AuthorChip`]s as fit on one line, then a "+N more" button for the rest. A chip
/// toggles its author ([`AuthorStrip::on_toggle`] gets its index). How many fit is
/// measured while drawing and settles over a frame or two.
#[derive(IntoElement)]
pub struct AuthorStrip {
    id: ElementId,
    authors: Vec<StripAuthor>,
    total: usize,
    more_label: Option<Rc<dyn Fn(usize) -> SharedString>>,
    more_tooltip: Option<SharedString>,
    on_toggle: Option<ToggleHandler>,
    on_more: Option<ClickHandler>,
}

impl AuthorStrip {
    /// The authors, most commits first; only the first [`STRIP_MAX`] are laid out.
    pub fn new(id: impl Into<ElementId>, authors: Vec<StripAuthor>) -> Self {
        let total = authors.len();
        Self {
            id: id.into(),
            authors,
            total,
            more_label: None,
            more_tooltip: None,
            on_toggle: None,
            on_more: None,
        }
    }

    /// How many authors there are in all, when more than were passed.
    pub fn total(mut self, total: usize) -> Self {
        self.total = total.max(self.authors.len());
        self
    }

    /// The text of the button for the `N` authors not shown ("+N more…").
    pub fn more_label(mut self, label: impl Fn(usize) -> SharedString + 'static) -> Self {
        self.more_label = Some(Rc::new(label));
        self
    }

    pub fn more_tooltip(mut self, tooltip: impl Into<SharedString>) -> Self {
        self.more_tooltip = Some(tooltip.into());
        self
    }

    /// A chip was clicked: the index of its author.
    pub fn on_toggle(mut self, handler: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_toggle = Some(Rc::new(handler));
        self
    }

    /// The "+N more" button was clicked.
    pub fn on_more(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_more = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for AuthorStrip {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = window.use_keyed_state(self.id.clone(), cx, |_, _| StripState::default());
        let (ends, shown_cell) = {
            let state = state.read(cx);
            (state.ends.clone(), state.shown.clone())
        };
        let count = self.authors.len().min(STRIP_MAX);
        let visible = shown_cell.get().unwrap_or(0).min(count);
        {
            let mut ends = ends.borrow_mut();
            ends.clear();
            ends.resize(count, f32::MAX);
        }
        let slack = f32::from(crate::theme::zoomed(24., cx));
        let mut chips: Vec<AnyElement> = Vec::with_capacity(count + 1);
        for (ix, author) in self.authors.into_iter().take(count).enumerate() {
            let toggle = self.on_toggle.clone();
            let record = ends.clone();
            chips.push(
                div()
                    .relative()
                    .flex_none()
                    // Laid out but not drawn until it is known to fit.
                    .when(ix >= visible, |this| this.invisible())
                    .child(
                        AuthorChip::new(
                            ElementId::from((self.id.clone(), ix.to_string())),
                            author.name,
                            author.count,
                        )
                        .email(author.email)
                        .image(author.image)
                        .when_some(author.label, |chip, label| chip.label(label))
                        .selected(author.selected)
                        .tooltip(author.tooltip)
                        .when_some(toggle, |chip, toggle| {
                            chip.on_click(move |_, window, cx| toggle(ix, window, cx))
                        }),
                    )
                    .child(
                        canvas(
                            move |bounds, _, _| {
                                if let Some(end) = record.borrow_mut().get_mut(ix) {
                                    *end = f32::from(bounds.right());
                                }
                            },
                            |_, _, _, _| {},
                        )
                        .absolute()
                        .size_full(),
                    )
                    .into_any_element(),
            );
        }
        // Last, so every chip has recorded where it ends: works out how many fit and, when
        // that changed, draws again (a redraw asked for while drawing is dropped).
        let measure = ends.clone();
        let settle_cell = shown_cell.clone();
        chips.push(
            canvas(
                move |bounds, window, _| {
                    let start = f32::from(bounds.left());
                    let ends: Vec<f32> = measure.borrow().iter().map(|end| end - start).collect();
                    let current = settle_cell.get();
                    let next = settle(
                        current.unwrap_or(0),
                        &ends,
                        f32::from(bounds.size.width),
                        slack,
                    );
                    if current != Some(next) {
                        settle_cell.set(Some(next));
                        window.on_next_frame(|window, _| window.refresh());
                    }
                },
                |_, _, _, _| {},
            )
            .absolute()
            .size_full()
            .into_any_element(),
        );
        let more = self.total - visible;
        let more_button = (more > 0).then(|| {
            let label = match &self.more_label {
                Some(label) => label(more),
                None => format!("+{more}").into(),
            };
            let mut button =
                ActionButton::ghost(ElementId::from((self.id.clone(), "more")), label).xsmall();
            if let Some(tooltip) = self.more_tooltip.clone() {
                button = button.tooltip(tooltip);
            }
            if let Some(handler) = self.on_more.clone() {
                button = button.on_click(move |event, window, cx| handler(event, window, cx));
            }
            div().flex_none().child(button)
        });
        h_flex()
            .id(self.id)
            .w_full()
            .min_w_0()
            .gap_1()
            .items_center()
            .overflow_hidden()
            .child(
                h_flex()
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .gap_1()
                    .items_center()
                    .overflow_hidden()
                    .children(chips),
            )
            .children(more_button)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chips_fit_until_the_line_is_full() {
        // Chips 50, 40 and 60 wide, 4 apart.
        let ends = [50., 94., 158.];
        assert_eq!(fitting(&ends, 0.), 0);
        assert_eq!(fitting(&ends, 50.), 1);
        assert_eq!(fitting(&ends, 93.), 1);
        assert_eq!(fitting(&ends, 94.), 2);
        assert_eq!(fitting(&ends, 158.), 3);
        assert_eq!(fitting(&ends, 1_000.), 3);
        assert_eq!(fitting(&[], 100.), 0);
    }

    #[test]
    fn settling_shrinks_at_once_and_grows_with_room_to_spare() {
        let ends = [50., 94., 158.];
        assert_eq!(settle(2, &ends, 80., 10.), 1);
        assert_eq!(settle(1, &ends, 98., 10.), 1);
        assert_eq!(settle(1, &ends, 104., 10.), 2);
        assert_eq!(settle(1, &ends, 160., 10.), 2);
        assert_eq!(settle(3, &ends, 158., 10.), 3);
        assert_eq!(settle(0, &ends, 1_000., 10.), 3);
    }
}
