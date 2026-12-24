//! `PreviewCard`: what a file is and how it changed, for binary files, media headers and
//! git facts (mode, link target, submodule, LFS).

use gpui_kit::component::{ActiveTheme as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::{
    AnyElement, App, ElementId, InteractiveElement as _, IntoElement, ParentElement as _,
    RenderOnce, SharedString, Styled as _, Window, div, prelude::FluentBuilder as _,
};

use super::metrics;
use crate::foundations::{Badge, IconTile, Tone};
use crate::icons::Ph;
use crate::theme::TenonColors;

/// Which way a value moved, which picks the color of its change text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Delta {
    /// Bigger or newer: the added color.
    Up,
    /// Smaller or older: the deleted color.
    Down,
}

/// A value and what it became: `before → after`, or just the value when they are equal or
/// one side is missing. With [`Self::delta`] it ends with a colored change text.
#[derive(IntoElement)]
pub struct Transition {
    before: Option<SharedString>,
    after: Option<SharedString>,
    delta: Option<(SharedString, Delta)>,
    colored: bool,
    mono: bool,
    single_line: bool,
}

/// In a single line, values up to this many characters are never cut short.
const SHORT_VALUE: usize = 16;

impl Transition {
    pub fn new(before: Option<SharedString>, after: Option<SharedString>) -> Self {
        Self {
            before,
            after,
            delta: None,
            colored: false,
            mono: false,
            single_line: false,
        }
    }

    /// A value that did not change, or has only one version.
    pub fn value(value: impl Into<SharedString>) -> Self {
        Self::new(None, Some(value.into()))
    }

    /// The change in words ("+2 KB (+16%)"), colored by `delta`.
    pub fn delta(mut self, text: impl Into<SharedString>, delta: Delta) -> Self {
        self.delta = Some((text.into(), delta));
        self
    }

    /// The old value in the deleted color, struck out, and the new one in the added color
    /// (data and lockfile changes).
    pub fn colored(mut self, colored: bool) -> Self {
        self.colored = colored;
        self
    }

    /// The values as code chips in the code font (modes, commits, link targets).
    pub fn mono(mut self, mono: bool) -> Self {
        self.mono = mono;
        self
    }

    /// Long values share one line and are cut short, instead of the new one going to a line
    /// of its own: for rows of a fixed height.
    pub fn single_line(mut self, single_line: bool) -> Self {
        self.single_line = single_line;
        self
    }
}

impl RenderOnce for Transition {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let colors = TenonColors::get(cx);
        let mono = theme.mono_font_family.clone();
        let value = |text: SharedString, color: Option<gpui_kit::Hsla>, struck: bool| {
            let shrinks = self.single_line && text.chars().count() > SHORT_VALUE;
            let element = div()
                .map(|this| {
                    if shrinks {
                        this.min_w_0()
                    } else {
                        this.flex_none()
                    }
                })
                .max_w(metrics::CHANGE_VALUE)
                .truncate()
                .when_some(color, |this, color| this.text_color(color))
                .when(struck, |this| this.line_through())
                .when(self.mono, |this| {
                    this.font_family(mono.clone())
                        .text_xs()
                        .px_1()
                        .rounded(theme.radius / 2.)
                        .bg(TenonColors::of(theme).well)
                })
                .child(text);
            element.into_any_element()
        };
        let arrow = || {
            div()
                .flex_none()
                .text_color(theme.muted_foreground)
                .child("→")
        };
        let (old_color, new_color) = if self.colored {
            (Some(colors.deleted), Some(colors.added))
        } else {
            (None, None)
        };
        let row = h_flex()
            .gap_2()
            .items_center()
            .when(!self.single_line, |this| this.flex_wrap());
        let row = match (self.before, self.after) {
            (Some(before), Some(after)) if before != after => row
                .child(value(before, old_color, self.colored))
                .child(arrow())
                .child(value(after, new_color, false)),
            (Some(only), None) => row.child(value(only, old_color, self.colored)),
            (_, Some(only)) => row.child(value(only, new_color, false)),
            (None, None) => row,
        };
        row.when_some(self.delta, |this, (text, delta)| {
            let color = match delta {
                Delta::Up => colors.added,
                Delta::Down => colors.deleted,
            };
            this.child(div().text_color(color).child(text))
        })
    }
}

/// One fact of a [`PreviewCard`]: a label and its value (a [`Transition`], a text or any
/// element), with an optional badge ("Now executable").
#[derive(IntoElement)]
pub struct FactRow {
    label: SharedString,
    value: Option<AnyElement>,
    badge: Option<Badge>,
}

impl FactRow {
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            value: None,
            badge: None,
        }
    }

    pub fn value(mut self, value: impl IntoElement) -> Self {
        self.value = Some(value.into_any_element());
        self
    }

    /// A badge after the value.
    pub fn badge(mut self, badge: Badge) -> Self {
        self.badge = Some(badge);
        self
    }
}

impl RenderOnce for FactRow {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        h_flex()
            .gap_2()
            .items_start()
            .text_sm()
            .child(
                div()
                    .flex_none()
                    .w(metrics::FACT_LABEL)
                    .text_color(cx.theme().muted_foreground)
                    .child(self.label),
            )
            .child(
                h_flex()
                    .min_w_0()
                    .gap_2()
                    .flex_wrap()
                    .children(self.value)
                    .children(self.badge),
            )
    }
}

/// What a file is: an icon tile, a title ("PDF document"), a summary beside it (sizes
/// before and after) and one [`FactRow`] per fact. Sits at the top of a binary file's
/// preview, with the tabs or the hex rows below, or over a diff for git facts.
#[derive(IntoElement)]
pub struct PreviewCard {
    id: ElementId,
    icon: Ph,
    tone: Tone,
    title: SharedString,
    summary: Option<AnyElement>,
    rows: Vec<FactRow>,
    bordered: bool,
}

impl PreviewCard {
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            icon: Ph::File,
            tone: Tone::Neutral,
            title: title.into(),
            summary: None,
            rows: Vec::new(),
            bordered: true,
        }
    }

    pub fn icon(mut self, icon: Ph) -> Self {
        self.icon = icon;
        self
    }

    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }

    /// Next to the title: usually a [`Transition`] of the file's sizes.
    pub fn summary(mut self, summary: impl IntoElement) -> Self {
        self.summary = Some(summary.into_any_element());
        self
    }

    pub fn row(mut self, row: FactRow) -> Self {
        self.rows.push(row);
        self
    }

    pub fn rows(mut self, rows: impl IntoIterator<Item = FactRow>) -> Self {
        self.rows.extend(rows);
        self
    }

    /// A hairline under the card (on by default), where it sits over other content.
    pub fn bordered(mut self, bordered: bool) -> Self {
        self.bordered = bordered;
        self
    }
}

impl RenderOnce for PreviewCard {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        v_flex()
            .id(self.id)
            .flex_none()
            .px_4()
            .py_3()
            .gap_2()
            .when(self.bordered, |this| {
                this.border_b_1().border_color(theme.border)
            })
            .child(
                h_flex()
                    .gap_3()
                    .child(IconTile::new(self.icon).tone(self.tone))
                    .child(div().text_sm().font_semibold().child(self.title))
                    .when_some(self.summary, |this, summary| {
                        this.child(div().text_sm().child(summary))
                    }),
            )
            .when(!self.rows.is_empty(), |this| {
                this.child(v_flex().gap_1p5().children(self.rows))
            })
    }
}
