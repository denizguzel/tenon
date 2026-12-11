//! Help > About > Licenses: Tenon's license and those of everything it ships, in a
//! searchable list. Each entry opens to its text on a click; the list draws only what is
//! visible, since the texts run to tens of thousands of lines.

use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;

use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _, StyledExt as _, WindowExt as _,
    button::{Button, ButtonVariants as _},
    dialog::{DialogClose, DialogFooter},
    h_flex,
    input::{Input, InputEvent, InputState},
    scroll::Scrollbar,
    v_flex,
};
use gpui_kit::{
    AnyElement, App, AppContext as _, Context, ElementId, Entity, InteractiveElement as _,
    IntoElement, ListAlignment, ListState, ParentElement as _, Render, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, Window, div, list,
    prelude::FluentBuilder as _, px,
};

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
            .footer(super::dialogs::bar(
                DialogFooter::new()
                    .child(super::dialogs::slot(DialogClose::new().child(
                        Button::new("close").label(fl!("dialog-close")).primary(),
                    ))),
            ))
    });
}

struct LicensesView {
    entries: Rc<Vec<Entry>>,
    /// Indices into `entries` that match the search, in order.
    shown: Rc<RefCell<Vec<usize>>>,
    /// Entries (by index into `entries`) showing their text.
    opened: Rc<RefCell<HashSet<usize>>>,
    list: ListState,
    query: Entity<InputState>,
    _subscription: Subscription,
}

impl LicensesView {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let entries = Rc::new(licenses::entries());
        let shown = Rc::new(RefCell::new((0..entries.len()).collect::<Vec<_>>()));
        let list = ListState::new(entries.len(), ListAlignment::Top, px(600.));
        let query = cx.new(|cx| InputState::new(window, cx).placeholder(fl!("licenses-search")));
        let subscription = cx.subscribe(&query, |this: &mut Self, query, event, cx| {
            if matches!(event, InputEvent::Change) {
                let text = query.read(cx).value().trim().to_lowercase();
                this.filter(&text);
                cx.notify();
            }
        });
        Self {
            entries,
            shown,
            opened: Rc::default(),
            list,
            query,
            _subscription: subscription,
        }
    }

    fn filter(&mut self, query: &str) {
        let matching: Vec<usize> = self
            .entries
            .iter()
            .enumerate()
            .filter(|(_, entry)| entry.matches(query))
            .map(|(ix, _)| ix)
            .collect();
        self.list.reset(matching.len());
        *self.shown.borrow_mut() = matching;
    }
}

impl Render for LicensesView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let (entries, shown, opened, state) = (
            Rc::clone(&self.entries),
            Rc::clone(&self.shown),
            Rc::clone(&self.opened),
            self.list.clone(),
        );
        let rows = list(self.list.clone(), move |ix, _, cx| {
            let Some(index) = shown.borrow().get(ix).copied() else {
                return div().into_any_element();
            };
            let Some(entry) = entries.get(index) else {
                return div().into_any_element();
            };
            row(entry, ix, index, &opened, &state, cx)
        })
        .size_full();
        v_flex()
            .h(super::theme::zoomed(480., cx))
            .gap_2()
            .child(
                Input::new(&self.query)
                    .prefix(Icon::new(Ph::MagnifyingGlass).small().text_color(muted)),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .relative()
                    .child(rows)
                    .child(Scrollbar::vertical(&self.list)),
            )
    }
}

/// The entry at `ix` in the list (`index` in the entries): what it covers and its note,
/// then its text when opened.
fn row(
    entry: &Entry,
    ix: usize,
    index: usize,
    opened: &Rc<RefCell<HashSet<usize>>>,
    state: &ListState,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme();
    let has_text = !entry.text.is_empty();
    let open = has_text && opened.borrow().contains(&index);
    let (toggle, state) = (Rc::clone(opened), state.clone());
    v_flex()
        .w_full()
        .pr_4()
        .py_1p5()
        .border_b_1()
        .border_color(theme.border)
        .child(
            h_flex()
                .id(ElementId::from(("license", ix)))
                .items_start()
                .gap_2()
                .when(has_text, |this| {
                    this.cursor_pointer().on_click(move |_, _, cx| {
                        let mut opened = toggle.borrow_mut();
                        if !opened.remove(&index) {
                            opened.insert(index);
                        }
                        // The row changes height; measure it again.
                        state.splice(ix..ix + 1, 1);
                        cx.refresh_windows();
                    })
                })
                .child(div().flex_none().w_4().pt_0p5().when(has_text, |this| {
                    this.child(
                        Icon::new(if open { Ph::CaretDown } else { Ph::CaretRight })
                            .small()
                            .text_color(theme.muted_foreground),
                    )
                }))
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .text_sm()
                                .font_semibold()
                                .child(SharedString::from(entry.covers.clone())),
                        )
                        .when(!entry.note.is_empty(), |this| {
                            this.child(
                                div()
                                    .text_xs()
                                    .text_color(theme.muted_foreground)
                                    .child(SharedString::from(entry.note.clone())),
                            )
                        }),
                ),
        )
        .when(open, |this| {
            this.child(
                v_flex()
                    .mt_2()
                    .ml_6()
                    .p_2()
                    .rounded(theme.radius)
                    .bg(theme.muted)
                    .text_xs()
                    .font_family(theme.mono_font_family.clone())
                    .children(entry.text.lines().map(|line| {
                        // An empty line keeps its height.
                        let line = if line.is_empty() { " " } else { line };
                        div().child(SharedString::from(line.to_owned()))
                    })),
            )
        })
        .into_any_element()
}
