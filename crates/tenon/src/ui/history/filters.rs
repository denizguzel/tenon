//! The chips under History's search box (Author, Branch, Time, File type, Path, Match) and
//! the line with the result count, the time the query took and the order; and the strip of
//! top authors under them, whose chips pick authors for the Author chip.
//!
//! A chip opens a small panel under it; the panel stays open while several authors or
//! file types are picked and closes when the pointer goes down outside it. Every change
//! reads the log again from the start (`HistoryView::filters_changed`).

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui_kit::TestSupportExt as _;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Selectable as _, Sizable as _, StyledExt as _, ThemeStyled as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    input::Input,
    menu::{ContextMenuExt as _, PopupMenuItem},
    tooltip::Tooltip,
    v_flex,
};
use gpui_kit::{
    AnyElement, Context, ElementId, Focusable as _, InteractiveElement as _, IntoElement,
    ParentElement as _, Role, StatefulInteractiveElement as _, Styled as _, Window, anchored,
    canvas, deferred, div, point, prelude::FluentBuilder as _, px, rems,
};
use tenon_model::{LogOrder, LogSearchIn, RefsSnapshot};

use super::HistoryView;
use crate::authors;
use crate::i18n::fl;
use crate::ui::icons::Ph;
use crate::ui::{avatars, theme::zoomed};

/// Where each chip was drawn, in `Chip::ALL`'s order.
pub(super) type ChipBounds =
    std::rc::Rc<std::cell::Cell<[Option<gpui_kit::Bounds<gpui_kit::Pixels>>; Chip::ALL.len()]>>;

/// Extensions offered in the File type panel next to the ones typed.
const COMMON_TYPES: [&str; 16] = [
    "rs", "ts", "tsx", "js", "py", "go", "java", "cs", "c", "cpp", "h", "md", "json", "toml",
    "yml", "css",
];

/// How far back the Time chip looks.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum TimeRange {
    #[default]
    Any,
    Week,
    Month,
    Quarter,
    Year,
}

impl TimeRange {
    const ALL: [TimeRange; 5] = [
        TimeRange::Any,
        TimeRange::Week,
        TimeRange::Month,
        TimeRange::Quarter,
        TimeRange::Year,
    ];

    fn label(self) -> String {
        match self {
            TimeRange::Any => fl!("history-time-any"),
            TimeRange::Week => fl!("history-time-week"),
            TimeRange::Month => fl!("history-time-month"),
            TimeRange::Quarter => fl!("history-time-quarter"),
            TimeRange::Year => fl!("history-time-year"),
        }
    }

    /// The start of the range, in seconds since the Unix epoch.
    pub(super) fn since(self, now: i64) -> Option<i64> {
        let days = match self {
            TimeRange::Any => return None,
            TimeRange::Week => 7,
            TimeRange::Month => 30,
            TimeRange::Quarter => 90,
            TimeRange::Year => 365,
        };
        Some(now - days * 86_400)
    }
}

/// What the chips select. The default selects nothing.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Filters {
    /// Emails (the log matches names too, but the list offers emails).
    pub(super) authors: Vec<String>,
    /// A full ref name; it replaces the sidebar's branch filter.
    pub(super) branch: Option<String>,
    pub(super) time: TimeRange,
    /// Extensions without the dot, lowercase.
    pub(super) file_types: Vec<String>,
    pub(super) path: Option<String>,
    pub(super) search_in: LogSearchIn,
}

impl Filters {
    /// Whether any chip narrows the log. The search text and where it is matched do not
    /// count: the search box has its own state.
    /// Whether the log leaves commits out between the ones it lists (everything but the
    /// branch filter, which keeps whole histories). Their parents are then often not
    /// listed, so the graph's lines would lead nowhere.
    pub(super) fn skips_commits(&self) -> bool {
        !self.authors.is_empty()
            || self.time != TimeRange::Any
            || !self.file_types.is_empty()
            || self.path.is_some()
    }

    pub(super) fn narrows(&self) -> bool {
        !self.authors.is_empty()
            || self.branch.is_some()
            || self.time != TimeRange::Any
            || !self.file_types.is_empty()
            || self.path.is_some()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Chip {
    Author,
    Branch,
    Time,
    FileType,
    Path,
    Match,
}

impl Chip {
    pub(super) const ALL: [Chip; 6] = [
        Chip::Author,
        Chip::Branch,
        Chip::Time,
        Chip::FileType,
        Chip::Path,
        Chip::Match,
    ];

    /// Its place in [`Chip::ALL`].
    fn index(self) -> usize {
        self as usize
    }

    fn id(self) -> &'static str {
        match self {
            Chip::Author => "history-chip-author",
            Chip::Branch => "history-chip-branch",
            Chip::Time => "history-chip-time",
            Chip::FileType => "history-chip-type",
            Chip::Path => "history-chip-path",
            Chip::Match => "history-chip-match",
        }
    }
}

/// The author strip's measurements, kept between frames: the chips are laid out once to
/// learn how many fit, and the next frame shows that many.
#[derive(Debug, Default)]
pub(super) struct AuthorStrip {
    /// The authors were asked for; they are read once (the Author panel reads them again
    /// when it opens).
    requested: bool,
    /// How many chips show; `None` until the strip was first measured.
    shown: Rc<Cell<Option<usize>>>,
    /// Where each chip laid out ended (in window coordinates) on the last frame.
    ends: Rc<RefCell<Vec<f32>>>,
}

/// A click that closed a panel by going down outside it is the same click that lands on
/// its chip; the chip must not reopen what that click just closed.
const REOPEN_GUARD: Duration = Duration::from_millis(300);

impl HistoryView {
    // State changes

    fn toggle_chip(&mut self, chip: Chip, window: &mut Window, cx: &mut Context<Self>) {
        if self
            .chip_closed
            .is_some_and(|(closed, at)| closed == chip && at.elapsed() < REOPEN_GUARD)
        {
            self.chip_closed = None;
            return;
        }
        if self.chip_open == Some(chip) {
            self.chip_open = None;
        } else {
            self.chip_open = Some(chip);
            match chip {
                Chip::Author => {
                    self.load_authors(cx);
                    self.author_search.focus_handle(cx).focus(window, cx);
                }
                Chip::FileType => self.type_input.focus_handle(cx).focus(window, cx),
                Chip::Path => self.path_input.focus_handle(cx).focus(window, cx),
                _ => {}
            }
        }
        cx.notify();
    }

    fn close_chip(&mut self, chip: Chip, cx: &mut Context<Self>) {
        if self.chip_open == Some(chip) {
            self.chip_open = None;
            self.chip_closed = Some((chip, Instant::now()));
            cx.notify();
        }
    }

    /// Reads the log again with the changed chips.
    pub(super) fn filters_changed(&mut self, cx: &mut Context<Self>) {
        self.reload(cx);
        cx.notify();
    }

    fn toggle_author(&mut self, email: &str, cx: &mut Context<Self>) {
        match self.filters.authors.iter().position(|a| a == email) {
            Some(index) => {
                self.filters.authors.remove(index);
            }
            None => self.filters.authors.push(email.to_owned()),
        }
        self.filters_changed(cx);
    }

    fn toggle_file_type(&mut self, ext: &str, cx: &mut Context<Self>) {
        let ext = ext.trim().trim_start_matches('.').to_lowercase();
        if ext.is_empty() {
            return;
        }
        match self.filters.file_types.iter().position(|t| *t == ext) {
            Some(index) => {
                self.filters.file_types.remove(index);
            }
            None => self.filters.file_types.push(ext),
        }
        self.filters_changed(cx);
    }

    /// Enter in the File type panel's input adds the typed extension.
    pub(super) fn add_typed_file_type(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.type_input.read(cx).value().to_string();
        self.type_input
            .update(cx, |input, cx| input.set_value("", window, cx));
        let ext = text.trim().trim_start_matches('.').to_lowercase();
        if !ext.is_empty() && !self.filters.file_types.contains(&ext) {
            self.toggle_file_type(&ext, cx);
        }
    }

    /// Enter in the Path panel's input sets (or, when empty, clears) the path.
    pub(super) fn apply_typed_path(&mut self, cx: &mut Context<Self>) {
        let text = self.path_input.read(cx).value().trim().replace('\\', "/");
        let path = text.trim_matches('/');
        let path = (!path.is_empty()).then(|| path.to_owned());
        if path != self.filters.path {
            self.filters.path = path;
            self.filters_changed(cx);
        }
        self.chip_open = None;
        cx.notify();
    }

    fn clear_chip(&mut self, chip: Chip, window: &mut Window, cx: &mut Context<Self>) {
        match chip {
            Chip::Author => self.filters.authors.clear(),
            Chip::Branch => self.filters.branch = None,
            Chip::Time => self.filters.time = TimeRange::Any,
            Chip::FileType => self.filters.file_types.clear(),
            Chip::Path => {
                self.filters.path = None;
                self.path_input
                    .update(cx, |input, cx| input.set_value("", window, cx));
            }
            Chip::Match => self.filters.search_in = LogSearchIn::Message,
        }
        self.chip_open = None;
        self.filters_changed(cx);
    }

    /// Reads the authors and their counts; the Author panel shows the old list meanwhile.
    fn load_authors(&mut self, cx: &mut Context<Self>) {
        let task = self
            .repo
            .call(cx, move |backend, id| backend.log_authors(id));
        self.authors_task = Some(cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.authors_task = None;
                match result {
                    Ok(authors) => this.authors = authors,
                    Err(error) => tracing::warn!("reading the authors failed: {error}"),
                }
                cx.notify();
            });
        }));
    }

    // Labels

    fn author_label(&self, email: &str) -> String {
        self.authors
            .iter()
            .find(|a| a.email.eq_ignore_ascii_case(email))
            .map_or_else(|| email.to_owned(), |a| a.name.clone())
    }

    /// The branch's short name for a full ref name.
    fn branch_label(full: &str) -> &str {
        full.strip_prefix("refs/heads/")
            .or_else(|| full.strip_prefix("refs/remotes/"))
            .unwrap_or(full)
    }

    /// The chip's text, and whether it has a value.
    fn chip_label(&self, chip: Chip) -> (String, bool) {
        let f = &self.filters;
        match chip {
            Chip::Author => match f.authors.as_slice() {
                [] => (fl!("history-filter-author"), false),
                [one] => (
                    fl!(
                        "history-filter-author-value",
                        value = self.author_label(one)
                    ),
                    true,
                ),
                [first, rest @ ..] => (
                    fl!(
                        "history-filter-author-more",
                        value = self.author_label(first),
                        count = rest.len()
                    ),
                    true,
                ),
            },
            Chip::Branch => match &f.branch {
                None => (fl!("history-filter-branch"), false),
                Some(branch) => (
                    fl!(
                        "history-filter-branch-value",
                        value = Self::branch_label(branch)
                    ),
                    true,
                ),
            },
            Chip::Time => match f.time {
                TimeRange::Any => (fl!("history-filter-time"), false),
                range => (
                    fl!("history-filter-time-value", value = range.label()),
                    true,
                ),
            },
            Chip::FileType => match f.file_types.as_slice() {
                [] => (fl!("history-filter-type"), false),
                types => (
                    fl!("history-filter-type-value", value = types.join(", ")),
                    true,
                ),
            },
            Chip::Path => match &f.path {
                None => (fl!("history-filter-path"), false),
                Some(path) => (
                    fl!("history-filter-path-value", value = path.as_str()),
                    true,
                ),
            },
            Chip::Match => match f.search_in {
                LogSearchIn::Message => (fl!("history-filter-match-message"), false),
                LogSearchIn::Diff => (fl!("history-filter-match-diff"), true),
            },
        }
    }

    // Rendering

    /// The row of chips.
    pub(super) fn render_chips(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let view = cx.entity();
        h_flex()
            .flex_none()
            .flex_wrap()
            .gap_1()
            .px_2()
            .py_1()
            .border_b_1()
            .border_color(theme.border)
            .children(Chip::ALL.into_iter().map(|chip| {
                let (label, active) = self.chip_label(chip);
                let open = self.chip_open == Some(chip);
                let toggle = {
                    let view = view.clone();
                    move |_: &gpui_kit::ClickEvent, window: &mut Window, cx: &mut gpui_kit::App| {
                        view.update(cx, |this, cx| this.toggle_chip(chip, window, cx));
                    }
                };
                let trigger = Button::new(chip.id())
                    .xsmall()
                    .when(active, |b| b.outline())
                    .when(!active, |b| b.ghost())
                    .selected(open)
                    .label(label.clone())
                    .accessibility_label(label)
                    .child(Icon::new(Ph::CaretDown).size_3())
                    .on_click(toggle);
                let clear = active.then(|| {
                    let view = view.clone();
                    Button::new(ElementId::from((chip.id(), 1u32)))
                        .xsmall()
                        .ghost()
                        .icon(Ph::X)
                        .accessibility_label(fl!("history-filter-clear"))
                        .tooltip(fl!("history-filter-clear"))
                        .on_click(move |_, window, cx| {
                            view.update(cx, |this, cx| this.clear_chip(chip, window, cx));
                        })
                });
                h_flex()
                    .relative()
                    .items_center()
                    .child(trigger)
                    .children(clear)
                    .child({
                        // Records where the chip is for `render_open_panel`; when the open
                        // chip moves, the view draws again so its panel follows.
                        let cell = self.chip_bounds.clone();
                        let index = chip.index();
                        canvas(
                            move |bounds, window, _| {
                                let mut all = cell.get();
                                let moved = all[index] != Some(bounds);
                                all[index] = Some(bounds);
                                cell.set(all);
                                if moved && open {
                                    window.refresh();
                                }
                            },
                            |_, _, _, _| {},
                        )
                        .absolute()
                        .size_full()
                    })
            }))
            .into_any_element()
    }

    /// The strip of top authors over the commit list (unless the View options hide it): one
    /// line of chips with avatar, name and commit count, as many as fit, then "+N more…",
    /// which opens the Author panel. A chip picks or drops its author in the Author chip.
    /// The counts cover every branch, whatever the log shows.
    pub(super) fn render_author_strip(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.view.author_strip_hidden {
            return None;
        }
        if !self.author_strip.requested {
            self.author_strip.requested = true;
            self.load_authors(cx);
        }
        let theme = cx.theme().clone();
        let strip = h_flex()
            .id("history-author-strip")
            .flex_none()
            .h_7()
            .px_2()
            .gap_1()
            .items_center()
            .overflow_hidden()
            .text_xs()
            .border_b_1()
            .border_color(theme.border)
            .context_menu(|menu, _, _| {
                menu.item(
                    PopupMenuItem::new(fl!("history-authors-hide"))
                        .icon(Ph::EyeSlash)
                        .on_click(|_, _, cx| {
                            crate::ui::update_view_options(cx, |view| {
                                view.author_strip_hidden = true;
                            });
                        }),
                )
            });
        if self.authors.len() < 2 {
            // One author has nothing to pick between; no authors at all once read.
            return (self.authors.is_empty() && self.authors_task.is_some()).then(|| {
                strip
                    .text_color(theme.muted_foreground)
                    .child(fl!("history-authors-loading"))
                    .into_any_element()
            });
        }

        let top = &self.authors[..self.authors.len().min(authors::STRIP_MAX)];
        let visible = self.author_strip.shown.get().unwrap_or(0).min(top.len());
        {
            let mut ends = self.author_strip.ends.borrow_mut();
            ends.clear();
            ends.resize(top.len(), f32::MAX);
        }
        let separator = fl!("number-group-separator");
        let hover = theme.list_hover;
        let avatar_size = zoomed(14., cx);
        let mut chips = Vec::with_capacity(top.len() + 1);
        for (ix, author) in top.iter().enumerate() {
            let active = self
                .filters
                .authors
                .iter()
                .any(|a| a.eq_ignore_ascii_case(&author.email));
            let label = fl!(
                "history-author-chip",
                name = author.name.clone(),
                count = author.commits
            );
            let tooltip = fl!(
                "history-author-chip-tooltip",
                name = author.name.clone(),
                email = author.email.clone()
            );
            let email = author.email.clone();
            let ends = self.author_strip.ends.clone();
            chips.push(
                h_flex()
                    .id(ElementId::from(("history-author-chip", ix)))
                    .test_support()
                    .role(Role::Button)
                    .aria_label(label)
                    .aria_selected(active)
                    .relative()
                    .flex_none()
                    .h_5()
                    .px_1()
                    .gap_1()
                    .items_center()
                    .rounded(theme.radius)
                    .border_1()
                    .cursor_pointer()
                    .when(active, |this| {
                        this.border_color(theme.primary)
                            .bg(theme.primary.opacity(0.12))
                            .text_color(theme.foreground)
                    })
                    .when(!active, |this| {
                        this.border_color(gpui_kit::transparent_black())
                            .text_color(theme.muted_foreground)
                            .hover(move |style| style.bg(hover))
                    })
                    // Laid out but not drawn until it is known to fit.
                    .when(ix >= visible, |this| this.invisible())
                    .tooltip(move |window, cx| Tooltip::new(tooltip.clone()).build(window, cx))
                    .on_click(cx.listener(move |this, _, _, cx| this.toggle_author(&email, cx)))
                    .child(div().flex_none().child(avatars::avatar(
                        &author.name,
                        &author.email,
                        avatar_size,
                        cx,
                    )))
                    .child(
                        div()
                            .max_w(rems(10.))
                            .truncate()
                            .when(active, |this| this.font_medium())
                            .child(author.name.clone()),
                    )
                    .child(div().flex_none().text_color(theme.muted_foreground).child(
                        crate::commits::group_digits(author.commits.into(), &separator),
                    ))
                    .child(
                        canvas(
                            move |bounds, _, _| {
                                if let Some(end) = ends.borrow_mut().get_mut(ix) {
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
        let ends = self.author_strip.ends.clone();
        let shown_cell = self.author_strip.shown.clone();
        let slack = f32::from(zoomed(24., cx));
        chips.push(
            canvas(
                move |bounds, window, _| {
                    let start = f32::from(bounds.left());
                    let ends: Vec<f32> = ends.borrow().iter().map(|end| end - start).collect();
                    let current = shown_cell.get();
                    let next = authors::settle(
                        current.unwrap_or(0),
                        &ends,
                        f32::from(bounds.size.width),
                        slack,
                    );
                    if current != Some(next) {
                        shown_cell.set(Some(next));
                        window.on_next_frame(|window, _| window.refresh());
                    }
                },
                |_, _, _, _| {},
            )
            .absolute()
            .size_full()
            .into_any_element(),
        );

        let more = self.authors.len() - visible;
        let more_chip = (more > 0).then(|| {
            let count = crate::commits::group_digits(more as u64, &separator);
            Button::new("history-authors-more")
                .xsmall()
                .ghost()
                .flex_none()
                .label(fl!("history-authors-more", count = count))
                .tooltip(fl!("history-authors-more-tooltip"))
                .on_click(cx.listener(|this, _, window, cx| {
                    if this.chip_open != Some(Chip::Author) {
                        this.toggle_chip(Chip::Author, window, cx);
                    }
                }))
        });
        Some(
            strip
                .child(
                    h_flex()
                        .relative()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .gap_1()
                        .items_center()
                        .overflow_hidden()
                        .children(chips),
                )
                .children(more_chip)
                .into_any_element(),
        )
    }

    /// The open chip's panel, under the chip, drawn above everything else in the view.
    pub(super) fn render_open_panel(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let chip = self.chip_open?;
        let bounds = self.chip_bounds.get()[chip.index()]?;
        let panel = self.render_panel(chip, window, cx);
        let view = cx.entity();
        Some(
            deferred(
                anchored()
                    .position(point(bounds.left(), bounds.bottom() + px(4.)))
                    .snap_to_window_with_margin(px(8.))
                    .child(
                        div()
                            .id(ElementId::from((chip.id(), 2u32)))
                            .occlude()
                            .on_mouse_down_out(move |_, _, cx| {
                                view.update(cx, |this, cx| this.close_chip(chip, cx));
                            })
                            .child(panel),
                    ),
            )
            .with_priority(1)
            .into_any_element(),
        )
    }

    /// A pickable row of a panel; `checked` rows show a check mark.
    fn panel_row(
        &self,
        id: impl Into<ElementId>,
        label: String,
        detail: Option<String>,
        checked: bool,
        on_click: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let hover = theme.list_hover;
        h_flex()
            .id(id)
            .h_6()
            .px_2()
            .gap_2()
            .rounded(theme.radius)
            .text_sm()
            .cursor_pointer()
            .hover(move |style| style.bg(hover))
            .child(div().w_4().flex_none().when(checked, |this| {
                this.child(Icon::new(Ph::Check).size_3p5().text_color(theme.primary))
            }))
            .child(div().flex_1().min_w_0().truncate().child(label))
            .children(detail.map(|detail| {
                div()
                    .flex_none()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(detail)
            }))
            .on_click(cx.listener(move |this, _, window, cx| on_click(this, window, cx)))
            .into_any_element()
    }

    fn panel_frame(&self, width: f32, cx: &mut Context<Self>) -> gpui_kit::Div {
        v_flex()
            .w(px(width))
            .max_h(px(320.))
            .p_1()
            .gap_0p5()
            .popover_style(cx)
    }

    fn render_panel(&self, chip: Chip, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let _ = window;
        let theme = cx.theme().clone();
        match chip {
            Chip::Author => {
                let needle = self.author_search.read(cx).value().trim().to_lowercase();
                let rows: Vec<AnyElement> = self
                    .authors
                    .iter()
                    .filter(|a| {
                        needle.is_empty()
                            || a.name.to_lowercase().contains(&needle)
                            || a.email.to_lowercase().contains(&needle)
                    })
                    .enumerate()
                    .map(|(ix, author)| {
                        let email = author.email.clone();
                        let checked = self
                            .filters
                            .authors
                            .iter()
                            .any(|a| a.eq_ignore_ascii_case(&author.email));
                        self.panel_row(
                            ElementId::from(("history-author", ix)),
                            author.name.clone(),
                            Some(author.commits.to_string()),
                            checked,
                            move |this, _, cx| this.toggle_author(&email, cx),
                            cx,
                        )
                    })
                    .collect();
                let empty = rows.is_empty();
                self.panel_frame(300., cx)
                    .child(
                        Input::new(&self.author_search)
                            .small()
                            .cleanable(true)
                            .prefix(
                                Icon::new(Ph::MagnifyingGlass)
                                    .size_3p5()
                                    .text_color(theme.muted_foreground),
                            ),
                    )
                    .child(
                        v_flex()
                            .id("history-authors")
                            .max_h(px(240.))
                            .overflow_y_scroll()
                            .children(rows)
                            .when(empty, |this| {
                                this.child(
                                    div()
                                        .px_2()
                                        .py_1()
                                        .text_sm()
                                        .text_color(theme.muted_foreground)
                                        .child(fl!("history-author-none")),
                                )
                            }),
                    )
                    .child(div().h_px().my_0p5().bg(theme.border))
                    .child(self.panel_row(
                        "history-authors-strip-toggle",
                        fl!("history-authors-show"),
                        None,
                        !self.view.author_strip_hidden,
                        |_, _, cx| {
                            crate::ui::update_view_options(cx, |view| {
                                view.author_strip_hidden = !view.author_strip_hidden;
                            });
                        },
                        cx,
                    ))
                    .into_any_element()
            }
            Chip::Branch => {
                let mut rows = vec![self.panel_row(
                    "history-branch-all",
                    fl!("history-branch-all"),
                    None,
                    self.filters.branch.is_none(),
                    |this, _, cx| {
                        this.filters.branch = None;
                        this.chip_open = None;
                        this.filters_changed(cx);
                    },
                    cx,
                )];
                for (ix, full) in self.branch_choices().into_iter().enumerate() {
                    let checked = self.filters.branch.as_deref() == Some(full.as_str());
                    let label = Self::branch_label(&full).to_owned();
                    rows.push(self.panel_row(
                        ElementId::from(("history-branch", ix)),
                        label,
                        None,
                        checked,
                        move |this, _, cx| {
                            this.filters.branch = Some(full.clone());
                            this.chip_open = None;
                            this.filters_changed(cx);
                        },
                        cx,
                    ));
                }
                self.panel_frame(260., cx)
                    .child(
                        v_flex()
                            .id("history-branches")
                            .max_h(px(300.))
                            .overflow_y_scroll()
                            .children(rows),
                    )
                    .into_any_element()
            }
            Chip::Time => {
                let rows: Vec<AnyElement> = TimeRange::ALL
                    .into_iter()
                    .enumerate()
                    .map(|(ix, range)| {
                        self.panel_row(
                            ElementId::from(("history-time", ix)),
                            range.label(),
                            None,
                            self.filters.time == range,
                            move |this, _, cx| {
                                this.filters.time = range;
                                this.chip_open = None;
                                this.filters_changed(cx);
                            },
                            cx,
                        )
                    })
                    .collect();
                self.panel_frame(200., cx).children(rows).into_any_element()
            }
            Chip::FileType => {
                let mut types: Vec<String> = self.filters.file_types.clone();
                let more: Vec<String> = COMMON_TYPES
                    .iter()
                    .filter(|t| !types.iter().any(|x| x == *t))
                    .map(|t| (*t).to_owned())
                    .collect();
                types.extend(more);
                let rows: Vec<AnyElement> = types
                    .into_iter()
                    .enumerate()
                    .map(|(ix, ext)| {
                        let checked = self.filters.file_types.contains(&ext);
                        let label = format!(".{ext}");
                        self.panel_row(
                            ElementId::from(("history-type", ix)),
                            label,
                            None,
                            checked,
                            move |this, _, cx| this.toggle_file_type(&ext, cx),
                            cx,
                        )
                    })
                    .collect();
                self.panel_frame(220., cx)
                    .child(Input::new(&self.type_input).small())
                    .child(
                        v_flex()
                            .id("history-types")
                            .max_h(px(240.))
                            .overflow_y_scroll()
                            .children(rows),
                    )
                    .into_any_element()
            }
            Chip::Path => self
                .panel_frame(300., cx)
                .child(Input::new(&self.path_input).small().cleanable(true))
                .child(
                    div()
                        .px_2()
                        .py_0p5()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(fl!("history-path-hint")),
                )
                .into_any_element(),
            Chip::Match => {
                let rows: Vec<AnyElement> = [
                    (
                        LogSearchIn::Message,
                        fl!("history-match-message"),
                        "history-match-message",
                    ),
                    (
                        LogSearchIn::Diff,
                        fl!("history-match-diff"),
                        "history-match-diff",
                    ),
                ]
                .into_iter()
                .map(|(mode, label, id)| {
                    self.panel_row(
                        id,
                        label,
                        None,
                        self.filters.search_in == mode,
                        move |this, _, cx| {
                            this.filters.search_in = mode;
                            this.chip_open = None;
                            this.filters_changed(cx);
                        },
                        cx,
                    )
                })
                .collect();
                self.panel_frame(280., cx)
                    .children(rows)
                    .child(
                        div()
                            .px_2()
                            .py_0p5()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(fl!("history-match-diff-hint")),
                    )
                    .into_any_element()
            }
        }
    }

    /// Full ref names the Branch chip offers: local branches, then remote ones.
    fn branch_choices(&self) -> Vec<String> {
        let Some(refs): Option<&RefsSnapshot> = self.refs.as_ref() else {
            return Vec::new();
        };
        let local = refs
            .branches
            .iter()
            .map(|b| crate::ui::repo_view::local_ref(&b.name));
        let remote = refs
            .remote_branches
            .iter()
            .map(|b| format!("refs/remotes/{}/{}", b.remote, b.name));
        local.chain(remote).collect()
    }

    /// "372 commits · 104 ms" on the left, the order on the right.
    pub(super) fn render_result_line(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let took = self.took?;
        let theme = cx.theme().clone();
        let count = self.rows.len();
        let ms = took.as_millis() as u64;
        let shown = super::walk::number(count as u64);
        let result = if self.has_more {
            fl!("history-result-more", shown = shown, ms = ms)
        } else {
            fl!("history-result", count = count, shown = shown, ms = ms)
        };
        let order = match self.order {
            LogOrder::Date => fl!("history-order-date"),
            LogOrder::Topological => fl!("history-order-topological"),
        };
        Some(
            h_flex()
                .flex_none()
                .h_6()
                .px_2()
                .justify_between()
                .text_xs()
                .text_color(theme.muted_foreground)
                .border_b_1()
                .border_color(theme.border)
                .child(div().child(result))
                .child(div().child(order))
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn time_ranges_start_that_many_days_back() {
        assert_eq!(TimeRange::Any.since(1_000_000), None);
        assert_eq!(
            TimeRange::Week.since(1_000_000),
            Some(1_000_000 - 7 * 86_400)
        );
        assert_eq!(
            TimeRange::Year.since(1_000_000),
            Some(1_000_000 - 365 * 86_400)
        );
    }

    #[test]
    fn only_chips_count_as_narrowing() {
        let mut filters = Filters::default();
        assert!(!filters.narrows());
        filters.search_in = LogSearchIn::Diff;
        assert!(!filters.narrows());
        filters.file_types.push("rs".into());
        assert!(filters.narrows());
    }
}
