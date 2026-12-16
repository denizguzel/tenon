//! `TimingTable`: measured steps with a bar and a verdict.

use gpui_kit::component::{ActiveTheme as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::{
    App, ElementId, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce,
    SharedString, Styled as _, Window, div, prelude::FluentBuilder as _, rems,
};

use crate::foundations::tokens::space;
use crate::foundations::{Badge, Meter, Tone};

/// What became of one step.
#[derive(Debug, Clone)]
pub enum TimingState {
    /// Measured: the texts of the median and the slowest run, and `share` (0..=1) of the
    /// table's scale for the bar. The verdict is an optional badge.
    Done {
        median: SharedString,
        slowest: SharedString,
        share: f32,
        warn: bool,
        verdict: Option<(Tone, SharedString)>,
    },
    /// Not measured, with the reason ("Skipped").
    Skipped(SharedString),
    /// Failed, with the reason (shown in the danger color).
    Failed(SharedString),
}

/// One line of a [`TimingTable`].
#[derive(Debug, Clone)]
pub struct TimingRow {
    label: SharedString,
    state: TimingState,
}

impl TimingRow {
    pub fn new(label: impl Into<SharedString>, state: TimingState) -> Self {
        Self {
            label: label.into(),
            state,
        }
    }

    /// A measured step; use [`TimingRow::verdict`] and [`TimingRow::warn`] to color it.
    pub fn done(
        label: impl Into<SharedString>,
        median: impl Into<SharedString>,
        slowest: impl Into<SharedString>,
        share: f32,
    ) -> Self {
        Self::new(
            label,
            TimingState::Done {
                median: median.into(),
                slowest: slowest.into(),
                share,
                warn: false,
                verdict: None,
            },
        )
    }

    pub fn skipped(label: impl Into<SharedString>, reason: impl Into<SharedString>) -> Self {
        Self::new(label, TimingState::Skipped(reason.into()))
    }

    pub fn failed(label: impl Into<SharedString>, reason: impl Into<SharedString>) -> Self {
        Self::new(label, TimingState::Failed(reason.into()))
    }

    /// A badge at the end of a measured step (Fast, Fine, Slow).
    pub fn verdict(mut self, tone: Tone, text: impl Into<SharedString>) -> Self {
        if let TimingState::Done { verdict, .. } = &mut self.state {
            *verdict = Some((tone, text.into()));
        }
        self
    }

    /// Draws the bar in the warning color.
    pub fn warn(mut self, warn: bool) -> Self {
        if let TimingState::Done { warn: slot, .. } = &mut self.state {
            *slot = warn;
        }
        self
    }
}

/// The share of `value` in `max` for a timing bar, kept within 0..=1; the longest step fills
/// the bar. Zero or negative `max` gives 0.
pub fn timing_share(value: f64, max: f64) -> f32 {
    if max <= 0. || value.is_nan() {
        0.
    } else {
        (value / max).clamp(0., 1.) as f32
    }
}

/// Measured steps in a bordered box: the step, a bar, the median and the slowest run in
/// tabular columns, and a verdict badge. Skipped and failed steps say why instead.
#[derive(IntoElement)]
pub struct TimingTable {
    id: ElementId,
    median_header: SharedString,
    slowest_header: SharedString,
    rows: Vec<TimingRow>,
}

impl TimingTable {
    /// `median_header` and `slowest_header` title the two figure columns.
    pub fn new(
        id: impl Into<ElementId>,
        median_header: impl Into<SharedString>,
        slowest_header: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            median_header: median_header.into(),
            slowest_header: slowest_header.into(),
            rows: Vec::new(),
        }
    }

    pub fn rows(mut self, rows: impl IntoIterator<Item = TimingRow>) -> Self {
        self.rows.extend(rows);
        self
    }
}

impl RenderOnce for TimingTable {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let (border, muted, danger) = (theme.border, theme.muted_foreground, theme.danger);
        let figure = || div().w(rems(5.)).flex_none();
        v_flex()
            .id(self.id)
            .w_full()
            .rounded(theme.radius_lg)
            .border_1()
            .border_color(border)
            .child(
                super::header_text(h_flex(), cx)
                    .px_3()
                    .py_1p5()
                    .gap_3()
                    .border_b_1()
                    .border_color(border)
                    .child(div().flex_1())
                    .child(div().w(rems(6.)).flex_none())
                    .child(figure().text_right().child(self.median_header))
                    .child(figure().text_right().child(self.slowest_header))
                    .child(div().w(rems(4.)).flex_none()),
            )
            .children(self.rows.into_iter().enumerate().map(|(ix, row)| {
                let line = h_flex()
                    .px_3()
                    .py_2()
                    .gap_3()
                    .text_sm()
                    .when(ix > 0, |this| this.border_t_1().border_color(border));
                let label = div().flex_1().min_w_0().truncate().child(row.label);
                match row.state {
                    TimingState::Done {
                        median,
                        slowest,
                        share,
                        warn,
                        verdict,
                    } => line
                        .child(label)
                        .child(
                            div()
                                .w(rems(6.))
                                .flex_none()
                                .child(Meter::new(share).when(warn, |meter| meter.warn_at(0.))),
                        )
                        .child(figure().text_right().font_medium().child(median))
                        .child(figure().text_right().text_color(muted).child(slowest))
                        .child(h_flex().w(rems(4.)).flex_none().justify_end().children(
                            verdict.map(|(tone, text)| Badge::new(text).tone(tone).small()),
                        )),
                    TimingState::Skipped(reason) => line
                        .child(label)
                        .child(div().text_color(muted).child(reason)),
                    TimingState::Failed(reason) => line.items_start().child(label).child(
                        div()
                            .flex_1()
                            .pl(rems(space::S))
                            .text_xs()
                            .text_color(danger)
                            .child(reason),
                    ),
                }
            }))
    }
}
