//! The chips under History's search box (Author, Branch, Time, File type, Path, Match) and
//! the line with the result count, the time the query took and the order; and the strip of
//! top authors under them, whose chips pick authors for the Author chip.
//!
//! A chip opens a small panel under it; the panel stays open while several authors or
//! file types are picked and closes when the pointer goes down outside it. Every change
//! reads the log again from the start (`HistoryView::filters_changed`).

use std::time::{Duration, Instant};
use tenon_kit::menu::ContextMenuExt as _;

use gpui_kit::component::{ActiveTheme as _, Icon, ThemeStyled as _, h_flex, v_flex};
use gpui_kit::{
    AnyElement, Context, ElementId, Focusable as _, InteractiveElement as _, IntoElement,
    ParentElement as _, StatefulInteractiveElement as _, Styled as _, Window, deferred, div,
    prelude::FluentBuilder as _, px,
};
use tenon_kit::controls::{IconButton, SearchField};
use tenon_kit::form::TextInput;
use tenon_kit::foundations::tokens::{height, icon};
use tenon_kit::git::{
    AuthorStrip as KitAuthorStrip, FilterBar, FilterChip, STRIP_MAX, StripAuthor,
};
use tenon_kit::menu::{Menu, MenuItem};
use tenon_model::{LogOrder, LogSearchIn, RefsSnapshot};

use super::HistoryView;
use crate::i18n::fl;
use crate::ui::avatars;
use crate::ui::icons::Ph;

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
    /// Whether the log leaves commits out between the ones it lists (everything but the
    /// branch filter, which keeps whole histories). Their parents are then often not
    /// listed, so the graph's lines would lead nowhere.
    pub(super) fn skips_commits(&self) -> bool {
        !self.authors.is_empty()
            || self.time != TimeRange::Any
            || !self.file_types.is_empty()
            || self.path.is_some()
    }

    /// Whether any chip narrows the log. The search text and where it is matched do not
    /// count: the search box has its own state.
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

/// What the author strip keeps between frames (the kit's strip measures how many chips fit
/// itself).
#[derive(Debug, Default)]
pub(super) struct AuthorStrip {
    /// The authors were asked for; they are read once (the Author panel reads them again
    /// when it opens).
    requested: bool,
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
    /// The funnel button at the end of the search box that shows or hides the chips. While
    /// they are hidden, a dot on it says some of them still narrow the log.
    pub(super) fn render_filters_toggle(&self) -> IconButton {
        let shown = self.view.filters_shown;
        let label = if shown {
            fl!("history-filters-hide")
        } else {
            fl!("history-filters-show")
        };
        IconButton::new("history-filters-toggle", Ph::Funnel, label)
            .small()
            .selected(shown)
            .dot(!shown && self.filters.narrows())
            .on_click(|_, _, cx| {
                crate::ui::update_view_options(cx, |view| view.filters_shown = !view.filters_shown);
            })
    }

    pub(super) fn render_chips(&self, cx: &mut Context<Self>) -> AnyElement {
        let view = cx.entity();
        FilterBar::new()
            .children(Chip::ALL.into_iter().map(|chip| {
                let (label, active) = self.chip_label(chip);
                let open = self.chip_open == Some(chip);
                let (toggle_view, clear_view) = (view.clone(), view.clone());
                // Records where the chip is for `render_open_panel`; when the open chip
                // moves, the view draws again so its panel follows.
                let cell = self.chip_bounds.clone();
                let index = chip.index();
                FilterChip::new(chip.id(), label)
                    .active(active)
                    .selected(open)
                    .on_click(move |_, window, cx| {
                        toggle_view.update(cx, |this, cx| this.toggle_chip(chip, window, cx));
                    })
                    .on_clear(fl!("history-filter-clear"), move |_, window, cx| {
                        clear_view.update(cx, |this, cx| this.clear_chip(chip, window, cx));
                    })
                    .on_bounds(move |bounds, window, _| {
                        let mut all = cell.get();
                        let moved = all[index] != Some(bounds);
                        all[index] = Some(bounds);
                        cell.set(all);
                        if moved && open {
                            window.refresh();
                        }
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
            .h(height::COMMIT_ROW)
            .px_2()
            .gap_1()
            .items_center()
            .overflow_hidden()
            .text_xs()
            .border_b_1()
            .border_color(theme.border)
            .context_menu(|popup, window, cx| {
                Menu::new()
                    .item(
                        MenuItem::new(fl!("history-authors-hide"))
                            .icon(Ph::EyeSlash)
                            .on_click(|_, _, cx| {
                                crate::ui::update_view_options(cx, |view| {
                                    view.author_strip_hidden = true;
                                });
                            }),
                    )
                    .build(popup, window, cx)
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

        let separator = fl!("number-group-separator");
        let top = &self.authors[..self.authors.len().min(STRIP_MAX)];
        let authors: Vec<StripAuthor> = top
            .iter()
            .map(|author| {
                let active = self
                    .filters
                    .authors
                    .iter()
                    .any(|a| a.eq_ignore_ascii_case(&author.email));
                StripAuthor {
                    name: author.name.clone().into(),
                    email: author.email.clone().into(),
                    image: avatars::image(&author.email, cx).map(Into::into),
                    count: crate::commits::group_digits(author.commits.into(), &separator).into(),
                    label: Some(
                        fl!(
                            "history-author-chip",
                            name = author.name.clone(),
                            count = author.commits
                        )
                        .into(),
                    ),
                    tooltip: fl!(
                        "history-author-chip-tooltip",
                        name = author.name.clone(),
                        email = author.email.clone()
                    )
                    .into(),
                    selected: active,
                }
            })
            .collect();
        let emails: Vec<String> = top.iter().map(|author| author.email.clone()).collect();
        let view = cx.entity();
        let toggle_view = view.clone();
        let more_view = view;
        let total = self.authors.len();
        Some(
            strip
                .child(
                    div().flex_1().min_w_0().child(
                        KitAuthorStrip::new("history-authors", authors)
                            .total(total)
                            .more_label(move |count| {
                                let count = crate::commits::group_digits(count as u64, &separator);
                                fl!("history-authors-more", count = count).into()
                            })
                            .more_tooltip(fl!("history-authors-more-tooltip"))
                            .on_toggle(move |ix, _, cx| {
                                if let Some(email) = emails.get(ix) {
                                    toggle_view
                                        .update(cx, |this, cx| this.toggle_author(email, cx));
                                }
                            })
                            .on_more(move |_, window, cx| {
                                // The Author panel hangs under its chip, so the chips show.
                                if !more_view.read(cx).view.filters_shown {
                                    crate::ui::update_view_options(cx, |view| {
                                        view.filters_shown = true;
                                    });
                                }
                                more_view.update(cx, |this, cx| {
                                    if this.chip_open != Some(Chip::Author) {
                                        this.toggle_chip(Chip::Author, window, cx);
                                    }
                                });
                            }),
                    ),
                )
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
                tenon_kit::menu::Floating::new(gpui_kit::Anchor::TopLeft, bounds).child(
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
            .h(height::ROW)
            .px_2()
            .gap_2()
            .rounded(theme.radius)
            .text_sm()
            .cursor_pointer()
            .hover(move |style| style.bg(hover))
            .child(div().w(icon::DEFAULT).flex_none().when(checked, |this| {
                this.child(
                    Icon::new(Ph::Check)
                        .size(icon::SMALL)
                        .text_color(theme.primary),
                )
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
                    .child(SearchField::new(
                        &self.author_search,
                        fl!("history-author-placeholder"),
                    ))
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
                    .child(
                        TextInput::new(
                            "history-type-input",
                            &self.type_input,
                            fl!("history-filter-type"),
                        )
                        .small()
                        .mono(true),
                    )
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
                .child(
                    TextInput::new(
                        "history-path-input",
                        &self.path_input,
                        fl!("history-filter-path"),
                    )
                    .small()
                    .mono(true)
                    .clearable(true),
                )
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
                .h(height::ROW)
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
