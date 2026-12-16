//! A list of steps with their state, timing and rating (Measure performance).

use gpui_kit::component::{ActiveTheme as _, Icon, h_flex, v_flex};
use gpui_kit::{
    App, ElementId, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, Window, div,
    prelude::FluentBuilder as _,
};

use super::loading::{LoadingSize, Spinner};
use crate::foundations::tokens::{Tint, height, icon};
use crate::foundations::{Badge, Tone};
use crate::icons::Ph;

/// Where a step is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepState {
    /// Not started.
    Pending,
    /// Running now (a spinner).
    Running,
    Ok,
    /// Done with a remark.
    Warn,
    Fail,
    /// Left out.
    Skipped,
}

impl StepState {
    /// The tone of the mark and of the rating.
    pub fn tone(self) -> Tone {
        match self {
            StepState::Pending | StepState::Skipped => Tone::Muted,
            StepState::Running => Tone::Accent,
            StepState::Ok => Tone::Success,
            StepState::Warn => Tone::Warning,
            StepState::Fail => Tone::Danger,
        }
    }

    /// The mark before the label; `None` for [`Self::Running`], which has a spinner.
    pub fn icon(self) -> Option<Ph> {
        match self {
            StepState::Pending | StepState::Skipped => Some(Ph::Minus),
            StepState::Running => None,
            StepState::Ok => Some(Ph::CheckCircle),
            StepState::Warn => Some(Ph::Warning),
            StepState::Fail => Some(Ph::XCircle),
        }
    }

    /// Whether the step has ended.
    pub fn is_done(self) -> bool {
        !matches!(self, StepState::Pending | StepState::Running)
    }
}

/// One step: label, state, an optional timing text ("12 ms"), a rating badge ("Fast") and
/// a detail line.
#[derive(Debug, Clone)]
pub struct Step {
    label: SharedString,
    state: StepState,
    timing: Option<SharedString>,
    rating: Option<(SharedString, Tone)>,
    detail: Option<SharedString>,
}

impl Step {
    pub fn new(label: impl Into<SharedString>, state: StepState) -> Self {
        Self {
            label: label.into(),
            state,
            timing: None,
            rating: None,
            detail: None,
        }
    }

    /// The measured time, already formatted.
    pub fn timing(mut self, timing: impl Into<SharedString>) -> Self {
        self.timing = Some(timing.into());
        self
    }

    /// A rating badge after the timing.
    pub fn rating(mut self, label: impl Into<SharedString>, tone: Tone) -> Self {
        self.rating = Some((label.into(), tone));
        self
    }

    /// A quiet second line (what was found, why it failed).
    pub fn detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.detail = Some(detail.into());
        self
    }
}

/// Steps one under the other, each with its state mark; the ones to come are quiet.
#[derive(IntoElement)]
pub struct StepList {
    id: ElementId,
    steps: Vec<Step>,
}

impl StepList {
    pub fn new(id: impl Into<ElementId>, steps: impl IntoIterator<Item = Step>) -> Self {
        Self {
            id: id.into(),
            steps: steps.into_iter().collect(),
        }
    }

    /// How many steps have ended, of how many.
    pub fn progress(steps: &[Step]) -> (usize, usize) {
        (
            steps.iter().filter(|step| step.state.is_done()).count(),
            steps.len(),
        )
    }
}

impl RenderOnce for StepList {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let quiet = Tint::Faded.of(theme.foreground);
        v_flex()
            .id(self.id.clone())
            .test_support()
            .role(Role::List)
            .w_full()
            .children(self.steps.into_iter().enumerate().map(|(ix, step)| {
                let color = step.state.tone().color(theme);
                let waiting = matches!(step.state, StepState::Pending | StepState::Skipped);
                v_flex()
                    .id((self.id.clone(), format!("step-{ix}")))
                    .test_support()
                    .role(Role::ListItem)
                    .aria_label(step.label.clone())
                    .w_full()
                    .py_1()
                    .child(
                        h_flex()
                            .w_full()
                            .min_h(height::ROW)
                            .items_center()
                            .gap_2()
                            .text_sm()
                            .child(
                                div()
                                    .flex_none()
                                    .w(icon::DEFAULT)
                                    .child(match step.state.icon() {
                                        Some(ph) => Icon::new(ph)
                                            .size(icon::DEFAULT)
                                            .text_color(if waiting { quiet } else { color })
                                            .into_any_element(),
                                        None => Spinner::new()
                                            .size(LoadingSize::Small)
                                            .tone(Tone::Accent)
                                            .into_any_element(),
                                    }),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .when(waiting, |label| label.text_color(quiet))
                                    .child(step.label),
                            )
                            .when_some(step.timing, |row, timing| {
                                row.child(
                                    div()
                                        .flex_none()
                                        .text_color(theme.muted_foreground)
                                        .child(timing),
                                )
                            })
                            .when_some(step.rating, |row, (label, tone)| {
                                row.child(Badge::new(label).tone(tone).small())
                            }),
                    )
                    .when_some(step.detail, |col, detail| {
                        col.child(
                            h_flex()
                                .gap_2()
                                .child(div().flex_none().w(icon::DEFAULT))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .text_xs()
                                        .text_color(theme.muted_foreground)
                                        .child(detail),
                                ),
                        )
                    })
            }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_counts_ended_steps() {
        let steps = vec![
            Step::new("a", StepState::Ok),
            Step::new("b", StepState::Warn),
            Step::new("c", StepState::Running),
            Step::new("d", StepState::Pending),
        ];
        assert_eq!(StepList::progress(&steps), (2, 4));
    }

    #[test]
    fn only_running_has_no_icon() {
        assert!(StepState::Running.icon().is_none());
        assert!(StepState::Ok.icon().is_some());
        assert_eq!(StepState::Fail.tone(), Tone::Danger);
    }
}
