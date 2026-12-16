//! Help > About > Licenses: Tenon's license and those of everything it ships, in a
//! searchable list. Each entry opens to its text on a click; the list draws only what is
//! visible, since the texts run to tens of thousands of lines.

use std::collections::HashSet;
use std::rc::Rc;

use gpui_kit::component::{
    ActiveTheme as _, StyledExt as _, WindowExt as _,
    input::{InputEvent, InputState},
    v_flex,
};
use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    Styled as _, Subscription, Window, div,
};
use tenon_kit::controls::{SearchField, SearchSize};
use tenon_kit::dialog::DialogFooter;
use tenon_kit::list::ListRow;
use tenon_kit::table::VirtualList;
use tenon_kit::theme::TenonColors;

use super::icons::Ph;
use crate::i18n::fl;
use crate::licenses::{self, Entry};

/// Opens the licenses over whatever dialog is showing (the About dialog).
pub(super) fn open(window: &mut Window, cx: &mut App) {
    let view = cx.new(|cx| LicensesView::new(window, cx));
    window.open_dialog(cx, move |dialog, _, cx| {
        dialog
            .title(super::dialogs::heading(
                fl!("licenses-title"),
                Some(fl!("licenses-hint").into()),
                cx,
            ))
            .w(super::theme::zoomed(760., cx))
            .child(view.clone())
            .footer(DialogFooter::close(fl!("dialog-close")))
    });
}

/// One line of the flattened list: an entry's header, or one line of its opened text.
#[derive(Clone, Copy)]
enum Line {
    Header(usize),
    Text(usize, usize),
}

struct LicensesView {
    entries: Rc<Vec<Entry>>,
    /// The search, lowercase.
    filter: String,
    /// Entries (by index into `entries`) showing their text.
    opened: HashSet<usize>,
    /// What the list draws: the matching entries, each followed by its text when opened.
    /// Every row has one height, so the text is one row per line.
    lines: Rc<Vec<Line>>,
    query: Entity<InputState>,
    _subscription: Subscription,
}

impl LicensesView {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let entries = Rc::new(licenses::entries());
        let query = cx.new(|cx| InputState::new(window, cx).placeholder(fl!("licenses-search")));
        let subscription = cx.subscribe(&query, |this: &mut Self, query, event, cx| {
            if matches!(event, InputEvent::Change) {
                this.filter = query.read(cx).value().trim().to_lowercase();
                this.rebuild();
                cx.notify();
            }
        });
        let mut this = Self {
            entries,
            filter: String::new(),
            opened: HashSet::new(),
            lines: Rc::default(),
            query,
            _subscription: subscription,
        };
        this.rebuild();
        this
    }

    fn rebuild(&mut self) {
        let mut lines = Vec::new();
        for (index, entry) in self.entries.iter().enumerate() {
            if !entry.matches(&self.filter) {
                continue;
            }
            lines.push(Line::Header(index));
            if self.opened.contains(&index) {
                lines.extend((0..entry.text.lines().count()).map(|line| Line::Text(index, line)));
            }
        }
        self.lines = Rc::new(lines);
    }

    fn toggle(&mut self, index: usize, cx: &mut Context<Self>) {
        if !self.opened.remove(&index) {
            self.opened.insert(index);
        }
        self.rebuild();
        cx.notify();
    }
}

impl Render for LicensesView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (entries, lines, view) = (
            Rc::clone(&self.entries),
            Rc::clone(&self.lines),
            cx.entity(),
        );
        let opened = self.opened.clone();
        let list = VirtualList::new("licenses-list", self.lines.len(), move |range, _, cx| {
            range
                .filter_map(|ix| {
                    let line = *lines.get(ix)?;
                    Some(row(&entries, line, &opened, &view, cx))
                })
                .collect()
        });
        v_flex()
            .h(super::theme::zoomed(480., cx))
            .gap_2()
            .child(SearchField::new(&self.query, fl!("licenses-search")).size(SearchSize::Medium))
            .child(div().flex_1().min_h_0().child(list))
    }
}

/// One row of the list: an entry (what it covers and its note) or a line of its text.
fn row(
    entries: &[Entry],
    line: Line,
    opened: &HashSet<usize>,
    view: &Entity<LicensesView>,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme();
    match line {
        Line::Header(index) => {
            let Some(entry) = entries.get(index) else {
                return div().into_any_element();
            };
            let has_text = !entry.text.is_empty();
            let open = has_text && opened.contains(&index);
            let mut row = ListRow::new(("license", index))
                .accessible_label(entry.covers.clone())
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .font_semibold()
                        .child(entry.covers.clone()),
                );
            if !entry.note.is_empty() {
                row = row.child(
                    div()
                        .flex_none()
                        .max_w_1_2()
                        .truncate()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(entry.note.clone()),
                );
            }
            if has_text {
                row = row
                    .icon(if open { Ph::CaretDown } else { Ph::CaretRight })
                    .expanded(open)
                    .on_click({
                        let view = view.clone();
                        move |_, _, cx| view.update(cx, |this, cx| this.toggle(index, cx))
                    });
            }
            row.into_any_element()
        }
        Line::Text(index, ix) => {
            let text = entries
                .get(index)
                .and_then(|entry| entry.text.lines().nth(ix))
                .unwrap_or_default();
            // An empty line keeps its height.
            let text = if text.is_empty() { " " } else { text };
            div()
                .size_full()
                .pl_8()
                .pr_2()
                .text_xs()
                .font_family(theme.mono_font_family.clone())
                .bg(TenonColors::get(cx).well)
                .truncate()
                .child(text.to_owned())
                .into_any_element()
        }
    }
}
