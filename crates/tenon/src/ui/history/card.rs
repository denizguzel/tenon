//! The card a commit shows when the pointer rests on its row: the full message, the
//! author, the date, the id and the refs, without selecting the commit.
//!
//! The card shows after [`SHOW_DELAY`] on one row; moving to another row switches its
//! content at once, and leaving the list, scrolling or pressing a button hides it. The
//! rows only hold the first line of the message, so the full one is read lazily through
//! the backend and cached; the first line shows until it arrives.

use std::collections::HashMap;
use std::time::Duration;

use gpui_kit::component::{ActiveTheme as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::{
    Anchor, AnyElement, Context, InteractiveElement as _, IntoElement, ParentElement as _, Pixels,
    Point, Styled as _, Task, Window, anchored, deferred, div, point, prelude::FluentBuilder as _,
    px,
};
use tenon_model::CommitId;

use super::{HistoryView, paint};
use crate::commits::{self, Age};
use crate::i18n::fl;
use crate::ui::theme::{TenonColors, zoomed};
use crate::ui::{avatars, history::CommitRow};

/// How long the pointer rests on a row before its card shows.
const SHOW_DELAY: Duration = Duration::from_millis(500);
/// How long a row stays "hovered" after the pointer left it, so that moving to the next
/// row does not hide the card for a moment.
const LEAVE_GRACE: Duration = Duration::from_millis(80);
/// The most lines and characters of a message the card shows.
const MAX_LINES: usize = 14;
const MAX_CHARS: usize = 1200;
/// Messages kept for rows that were hovered; cleared when it grows past this.
const CACHE_LIMIT: usize = 200;
/// The card's width and the room it needs below the pointer, in logical pixels.
const WIDTH: f32 = 400.;
const HEIGHT: f32 = 260.;

#[derive(Default)]
pub(super) struct HoverCard {
    /// The commit the pointer is on, and where.
    hover: Option<(CommitId, Point<Pixels>)>,
    /// The commit whose card is showing, and where the pointer was when it appeared.
    shown: Option<(CommitId, Point<Pixels>)>,
    /// Full messages by commit, for the commits that were shown.
    messages: HashMap<CommitId, String>,
    requested: Vec<CommitId>,
    show_task: Option<Task<()>>,
    leave_task: Option<Task<()>>,
}

/// The message the card shows: the full one when it is known, else the row's first line,
/// cut to a size that fits a card.
pub(super) fn card_message(summary: &str, full: Option<&str>) -> String {
    clip(full.unwrap_or(summary).trim())
}

fn clip(message: &str) -> String {
    let mut lines: Vec<&str> = message.lines().collect();
    let mut cut = lines.len() > MAX_LINES;
    lines.truncate(MAX_LINES);
    let mut text = lines.join("\n");
    if text.chars().count() > MAX_CHARS {
        text = text.chars().take(MAX_CHARS).collect();
        cut = true;
    }
    let mut text = text.trim_end().to_owned();
    if cut {
        text.push('…');
    }
    text
}

/// Splits a message into its subject and the rest, without the blank lines between.
pub(super) fn split_message(message: &str) -> (&str, &str) {
    match message.split_once('\n') {
        Some((subject, body)) => (subject.trim_end(), body.trim_matches('\n')),
        None => (message, ""),
    }
}

fn signed(count: u64) -> i64 {
    i64::try_from(count).unwrap_or(i64::MAX)
}

fn age_text(age: Age) -> String {
    match age {
        Age::JustNow => fl!("age-just-now"),
        Age::Minutes(count) => fl!("age-minutes", count = signed(count)),
        Age::Hours(count) => fl!("age-hours", count = signed(count)),
        Age::Days(count) => fl!("age-days", count = signed(count)),
        Age::Months(count) => fl!("age-months", count = signed(count)),
        Age::Years(count) => fl!("age-years", count = signed(count)),
    }
}

impl HistoryView {
    /// The pointer moved over the row of commit `id`.
    pub(super) fn card_pointer(
        &mut self,
        id: &CommitId,
        position: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        let card = &mut self.card;
        card.leave_task = None;
        if card
            .hover
            .as_ref()
            .is_some_and(|(hovered, _)| hovered == id)
        {
            return;
        }
        card.hover = Some((id.clone(), position));
        if let Some((_, at)) = card.shown.as_mut() {
            // Switching rows: the card stays and shows the other commit.
            card.shown = Some((id.clone(), *at));
            card.show_task = None;
            self.card_load(id, cx);
            cx.notify();
            return;
        }
        let id = id.clone();
        card.show_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SHOW_DELAY).await;
            let _ = this.update(cx, |this, cx| {
                let card = &mut this.card;
                if let Some((hovered, position)) = card.hover.clone()
                    && hovered == id
                {
                    card.shown = Some((hovered, position));
                    this.card_load(&id, cx);
                    cx.notify();
                }
            });
        }));
    }

    /// The pointer left the row of commit `id`; the card goes unless another row takes
    /// over within a moment.
    pub(super) fn card_left(&mut self, id: &CommitId, cx: &mut Context<Self>) {
        let id = id.clone();
        self.card.leave_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(LEAVE_GRACE).await;
            let _ = this.update(cx, |this, cx| {
                if this
                    .card
                    .hover
                    .as_ref()
                    .is_some_and(|(hovered, _)| *hovered == id)
                {
                    this.card_reset(cx);
                }
            });
        }));
    }

    /// Hides the card and forgets the hovered row, until the pointer moves to another.
    pub(super) fn card_reset(&mut self, cx: &mut Context<Self>) {
        let card = &mut self.card;
        let was_shown = card.shown.take().is_some();
        card.hover = None;
        card.show_task = None;
        card.leave_task = None;
        if was_shown {
            cx.notify();
        }
    }

    /// Hides the card but keeps the row as hovered, so it does not come back until the
    /// pointer has been on another row (after a click or a right click).
    pub(super) fn card_dismiss(&mut self, cx: &mut Context<Self>) {
        let card = &mut self.card;
        card.show_task = None;
        if card.shown.take().is_some() {
            cx.notify();
        }
    }

    /// Reads the full message of `id` unless it is known or being read.
    fn card_load(&mut self, id: &CommitId, cx: &mut Context<Self>) {
        if self.card.messages.contains_key(id) || self.card.requested.contains(id) {
            return;
        }
        if let Some(message) = self.known_message(id) {
            self.card.messages.insert(id.clone(), message);
            return;
        }
        let card = &mut self.card;
        if card.messages.len() > CACHE_LIMIT {
            card.messages.clear();
        }
        card.requested.push(id.clone());
        let query = id.clone();
        let task = self
            .repo
            .call(cx, move |backend, repo| backend.commit_details(repo, query));
        let id = id.clone();
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.card.requested.retain(|requested| *requested != id);
                if let Ok(data) = result {
                    this.card.messages.insert(id.clone(), data.message);
                    if this
                        .card
                        .shown
                        .as_ref()
                        .is_some_and(|(shown, _)| *shown == id)
                    {
                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }

    /// The selected commit's message when its details were read already.
    fn known_message(&self, id: &CommitId) -> Option<String> {
        match &self.details {
            Some(details) if &details.id == id => match &details.data {
                super::Loadable::Ready(data) => Some(data.message.clone()),
                _ => None,
            },
            _ => None,
        }
    }

    /// The card, drawn at the view's root: inside the list it would be squeezed into it.
    pub(super) fn render_card(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let (id, at) = self.card.shown.clone()?;
        let row = self.rows.iter().find(|row| row.summary.id == id)?;
        let theme = cx.theme().clone();
        let colors = TenonColors::get(cx);
        let width = zoomed(WIDTH, cx);
        // Below the pointer, or above it near the window's bottom.
        let above = at.y + zoomed(HEIGHT, cx) > window.viewport_size().height;
        let (anchor, position) = if above {
            (Anchor::BottomLeft, point(at.x, at.y - px(10.)))
        } else {
            (Anchor::TopLeft, point(at.x, at.y + px(22.)))
        };
        let content = self.card_content(row, colors, cx);
        Some(
            deferred(
                anchored()
                    .anchor(anchor)
                    .position(position)
                    .snap_to_window_with_margin(px(8.))
                    .child(
                        div()
                            .id("history-commit-card")
                            .w(width)
                            .p_3()
                            .rounded(theme.radius)
                            .border_1()
                            .border_color(theme.border)
                            .bg(theme.popover)
                            .text_color(theme.popover_foreground)
                            .shadow_md()
                            .text_sm()
                            .child(content),
                    ),
            )
            .with_priority(2)
            .into_any_element(),
        )
    }

    fn card_content(
        &self,
        row: &CommitRow,
        colors: TenonColors,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let summary = &row.summary;
        let author = &summary.author;
        let full = self.card.messages.get(&summary.id).map(String::as_str);
        let message = card_message(&summary.summary, full);
        let (subject, body) = split_message(&message);
        let when = fl!(
            "card-when",
            date = commits::format_date(author),
            offset = commits::format_offset(author),
            age = age_text(commits::age(author.time, super::now()))
        );
        let labels = self
            .labels
            .get(&summary.id)
            .map(Vec::as_slice)
            .unwrap_or_default();
        let badges = paint::ref_badges(labels, colors, &theme, 6, "card", None);
        v_flex()
            .gap_2()
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(avatars::avatar(
                        &author.name,
                        &author.email,
                        zoomed(32., cx),
                        cx,
                    ))
                    .child(
                        v_flex()
                            .min_w_0()
                            .child(div().truncate().font_semibold().child(author.name.clone()))
                            .child(
                                div()
                                    .truncate()
                                    .text_xs()
                                    .text_color(theme.muted_foreground)
                                    .child(author.email.clone()),
                            ),
                    ),
            )
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(
                        div()
                            .flex_none()
                            .font_family(theme.mono_font_family.clone())
                            .child(row.sha.clone()),
                    )
                    .child(div().min_w_0().truncate().child(when)),
            )
            .when(!badges.is_empty(), |this| {
                this.child(h_flex().flex_wrap().gap_1().children(badges))
            })
            .child(div().font_semibold().child(subject.to_owned()))
            .when(!body.is_empty(), |this| {
                this.child(
                    div()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(body.to_owned()),
                )
            })
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn card_message_prefers_the_full_message() {
        assert_eq!(card_message("Fix", None), "Fix");
        assert_eq!(card_message("Fix", Some("Fix\n\nWhy\n")), "Fix\n\nWhy");
    }

    #[test]
    fn long_messages_are_cut_with_an_ellipsis() {
        let many = (0..40)
            .map(|n| format!("line {n}"))
            .collect::<Vec<_>>()
            .join("\n");
        let text = card_message("x", Some(&many));
        assert_eq!(text.lines().count(), MAX_LINES);
        assert!(text.ends_with('…'));
        let wide = "é".repeat(MAX_CHARS + 50);
        let text = card_message("x", Some(&wide));
        assert_eq!(text.chars().count(), MAX_CHARS + 1);
        assert!(!card_message("x", Some("short")).ends_with('…'));
    }

    #[test]
    fn split_message_drops_the_blank_lines_between() {
        assert_eq!(split_message("A\n\nB\nC"), ("A", "B\nC"));
        assert_eq!(split_message("A"), ("A", ""));
    }
}
