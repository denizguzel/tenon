//! Loading and progress: spinner, progress bar and ring, skeleton rows, inline loading.

use gpui_kit::component::progress::{Progress, ProgressCircle};
use gpui_kit::component::skeleton::Skeleton;
use gpui_kit::component::spinner::Spinner as KitSpinner;
use gpui_kit::component::{ActiveTheme as _, Sizable as _, Size, h_flex, v_flex};
use gpui_kit::{
    App, ElementId, Hsla, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce,
    Role, SharedString, StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, Window,
    div, prelude::FluentBuilder as _,
};

use super::Kind;
use crate::foundations::Tone;
use crate::foundations::tokens::{Tint, icon};

/// A size for loading marks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LoadingSize {
    /// Beside small text, in a list row.
    XSmall,
    /// In a button-sized slot or a title row.
    Small,
    /// Alone in a pane.
    #[default]
    Medium,
}

/// `fraction` clamped to `0..=1`; `None` for NaN (progress that cannot be told).
pub fn clamp_fraction(fraction: f32) -> Option<f32> {
    (!fraction.is_nan()).then(|| fraction.clamp(0., 1.))
}

/// `fraction` as a whole percent (`0..=100`), rounded; `None` when it is unknown.
pub fn percent(fraction: Option<f32>) -> Option<u8> {
    fraction
        .and_then(clamp_fraction)
        .map(|f| (f * 100.).round() as u8)
}

/// A turning mark for work of unknown length.
#[derive(IntoElement)]
pub struct Spinner {
    size: LoadingSize,
    tone: Option<Tone>,
}

impl Spinner {
    pub fn new() -> Self {
        Self {
            size: LoadingSize::default(),
            tone: None,
        }
    }

    pub fn size(mut self, size: LoadingSize) -> Self {
        self.size = size;
        self
    }

    pub fn xsmall(self) -> Self {
        self.size(LoadingSize::XSmall)
    }

    pub fn small(self) -> Self {
        self.size(LoadingSize::Small)
    }

    /// Colors it by meaning; the muted foreground by default.
    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = Some(tone);
        self
    }
}

impl Default for Spinner {
    fn default() -> Self {
        Self::new()
    }
}

impl RenderOnce for Spinner {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let color = self
            .tone
            .map_or(theme.muted_foreground, |tone| tone.color(theme));
        let spinner = KitSpinner::new().color(color);
        match self.size {
            LoadingSize::XSmall => spinner.xsmall(),
            LoadingSize::Small => spinner.small(),
            LoadingSize::Medium => spinner,
        }
    }
}

/// A bar that fills as work advances, or slides while its length is unknown.
#[derive(IntoElement)]
pub struct ProgressBar {
    id: ElementId,
    fraction: Option<f32>,
    size: LoadingSize,
    kind: Option<Kind>,
    label: Option<SharedString>,
}

impl ProgressBar {
    /// Indeterminate until [`Self::fraction`] is set.
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            fraction: None,
            size: LoadingSize::XSmall,
            kind: None,
            label: None,
        }
    }

    /// Determinate: `0.0..=1.0` (clamped; NaN reads as unknown).
    pub fn fraction(mut self, fraction: f32) -> Self {
        self.fraction = clamp_fraction(fraction);
        self
    }

    /// Determinate when `Some`, indeterminate when `None`.
    pub fn maybe_fraction(mut self, fraction: Option<f32>) -> Self {
        self.fraction = fraction.and_then(clamp_fraction);
        self
    }

    pub fn indeterminate(mut self) -> Self {
        self.fraction = None;
        self
    }

    /// [`LoadingSize::XSmall`] by default (a thin bar under a row).
    pub fn size(mut self, size: LoadingSize) -> Self {
        self.size = size;
        self
    }

    /// Draws the bar in a kind's color (a failed transfer: [`Kind::Danger`]).
    pub fn kind(mut self, kind: Kind) -> Self {
        self.kind = Some(kind);
        self
    }

    /// The accessible name.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }
}

impl RenderOnce for ProgressBar {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let color = self.kind.map_or(theme.primary, |kind| kind.color(theme));
        let bar = Progress::new(self.id)
            .color(color)
            .value(self.fraction.unwrap_or(0.) * 100.)
            .loading(self.fraction.is_none())
            .when_some(self.label, |bar, label| bar.accessibility_label(label));
        match self.size {
            LoadingSize::XSmall => bar.xsmall(),
            LoadingSize::Small => bar.small(),
            LoadingSize::Medium => bar.with_size(Size::Medium),
        }
    }
}

/// A round progress mark for a toolbar slot (the task indicator).
#[derive(IntoElement)]
pub struct ProgressRing {
    id: ElementId,
    fraction: Option<f32>,
    label: Option<SharedString>,
}

impl ProgressRing {
    /// Indeterminate until [`Self::fraction`] is set.
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            fraction: None,
            label: None,
        }
    }

    pub fn fraction(mut self, fraction: Option<f32>) -> Self {
        self.fraction = fraction.and_then(clamp_fraction);
        self
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }
}

impl RenderOnce for ProgressRing {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        ProgressCircle::new(self.id)
            .color(cx.theme().primary)
            .value(self.fraction.unwrap_or(0.) * 100.)
            .loading(self.fraction.is_none())
            .when_some(self.label, |ring, label| ring.accessibility_label(label))
            .size(icon::SMALL)
    }
}

/// How wide the line of a skeleton row is, as a share of the row: varied so a block of
/// them reads as text.
const SKELETON_WIDTHS: [f32; 5] = [0.92, 0.74, 0.85, 0.6, 0.78];

/// The share of the row line `index` takes.
pub fn skeleton_width(index: usize) -> f32 {
    SKELETON_WIDTHS[index % SKELETON_WIDTHS.len()]
}

/// Placeholder rows shown while a list loads: a pulsing line each, or a lead mark plus a
/// line with [`Self::lead`].
#[derive(IntoElement)]
pub struct SkeletonRows {
    count: usize,
    lead: bool,
}

impl SkeletonRows {
    pub fn new(count: usize) -> Self {
        Self { count, lead: false }
    }

    /// Adds a round lead mark (an avatar, a graph node) before each line.
    pub fn lead(mut self, lead: bool) -> Self {
        self.lead = lead;
        self
    }
}

impl RenderOnce for SkeletonRows {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        use crate::foundations::tokens::height;
        v_flex().w_full().children((0..self.count).map(|ix| {
            h_flex()
                .w_full()
                .h(height::ROW)
                .px_3()
                .gap_2()
                .items_center()
                .when(self.lead, |row| {
                    row.child(
                        Skeleton::new()
                            .size(icon::DEFAULT)
                            .rounded_full()
                            .flex_none(),
                    )
                })
                .child(
                    div().flex_1().min_w_0().child(
                        Skeleton::new()
                            .h(icon::SMALL)
                            .rounded_sm()
                            .w(gpui_kit::relative(skeleton_width(ix))),
                    ),
                )
        }))
    }
}

/// A spinner and a short text on one line: "Reading history", "Checking for git".
#[derive(IntoElement)]
pub struct InlineLoading {
    id: ElementId,
    label: SharedString,
    size: LoadingSize,
    detail: Option<SharedString>,
}

impl InlineLoading {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            size: LoadingSize::Small,
            detail: None,
        }
    }

    /// [`LoadingSize::Small`] by default.
    pub fn size(mut self, size: LoadingSize) -> Self {
        self.size = size;
        self
    }

    /// A quieter second part after the label (a count, a path).
    pub fn detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.detail = Some(detail.into());
        self
    }
}

impl RenderOnce for InlineLoading {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let tint: Hsla = Tint::Faded.of(theme.foreground);
        h_flex()
            .id(self.id)
            .test_support()
            .role(Role::Status)
            .items_center()
            .gap_2()
            .text_sm()
            .child(Spinner::new().size(self.size))
            .child(div().min_w_0().truncate().child(self.label))
            .when_some(self.detail, |row, detail| {
                row.child(div().min_w_0().truncate().text_color(tint).child(detail))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fractions_clamp() {
        assert_eq!(clamp_fraction(1.5), Some(1.));
        assert_eq!(clamp_fraction(-1.), Some(0.));
        assert_eq!(clamp_fraction(f32::NAN), None);
    }

    #[test]
    fn percents_round() {
        assert_eq!(percent(Some(0.336)), Some(34));
        assert_eq!(percent(Some(2.)), Some(100));
        assert_eq!(percent(None), None);
        assert_eq!(percent(Some(f32::NAN)), None);
    }

    #[test]
    fn skeleton_widths_vary_and_wrap() {
        assert_ne!(skeleton_width(0), skeleton_width(1));
        assert_eq!(skeleton_width(0), skeleton_width(SKELETON_WIDTHS.len()));
        assert!(SKELETON_WIDTHS.iter().all(|w| (0. ..=1.).contains(w)));
    }
}
