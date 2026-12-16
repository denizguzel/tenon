//! What the diff header's toolbar shows: which controls apply to a file, how much room the
//! pane gives the labels, and which stage button names apply. GPUI-free.

#![cfg_attr(not(gui), allow(dead_code))]

/// The pane width (in logical pixels; the demo's 700 with room for the real font) from which buttons keep their text labels.
pub(crate) const LABELS_FROM: f32 = 900.;

/// The pane width from which the layout switch stays in the toolbar; below it the switch is a
/// row of the Options popover.
pub(crate) const LAYOUT_FROM: f32 = 440.;

/// How the toolbar draws the layout switch (Unified or Side by side) at a pane width.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LayoutControl {
    /// A segmented control with the words.
    Labelled,
    /// A segmented control with only the icons.
    Icons,
    /// Not in the toolbar: a row of the Options popover.
    InOptions,
}

/// How much of the toolbar fits in a pane `width` pixels wide. A width of zero is a pane
/// that has not been measured yet, which gets the full toolbar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Density {
    /// Buttons with text (Stage file, Options) instead of icons only.
    pub(crate) labels: bool,
    pub(crate) layout: LayoutControl,
}

impl Density {
    pub(crate) fn of(width: f32) -> Self {
        if width <= 0. {
            return Self {
                labels: true,
                layout: LayoutControl::Labelled,
            };
        }
        Self {
            labels: width >= LABELS_FROM,
            layout: if width >= LABELS_FROM {
                LayoutControl::Labelled
            } else if width >= LAYOUT_FROM {
                LayoutControl::Icons
            } else {
                LayoutControl::InOptions
            },
        }
    }
}

/// What is in the pane under the header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PaneKind {
    /// A text diff.
    Text,
    /// Something that is not a text diff (an image, a binary file): no changes to move
    /// between, no layout, nothing to set.
    Opaque,
}

/// The controls that apply to a pane. What cannot apply is left out, not dimmed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Controls {
    pub(crate) navigation: bool,
    pub(crate) layout: bool,
    pub(crate) options: bool,
}

impl Controls {
    pub(crate) fn of(kind: PaneKind) -> Self {
        let text = kind == PaneKind::Text;
        Self {
            navigation: text,
            layout: text,
            options: text,
        }
    }
}

/// What the main stage button does and is called.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StageLabel {
    /// The whole file.
    File,
    /// This many selected lines.
    Lines(usize),
}

/// The stage button's target: the selected lines when there are any (and the pane has lines
/// to select), the whole file otherwise.
pub(crate) fn stage_label(text: bool, selected: usize) -> StageLabel {
    if text && selected > 0 {
        StageLabel::Lines(selected)
    } else {
        StageLabel::File
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn density_follows_the_pane_width() {
        let wide = Density::of(900.);
        assert!(wide.labels);
        assert_eq!(wide.layout, LayoutControl::Labelled);
        let medium = Density::of(520.);
        assert!(!medium.labels);
        assert_eq!(medium.layout, LayoutControl::Icons);
        let narrow = Density::of(380.);
        assert!(!narrow.labels);
        assert_eq!(narrow.layout, LayoutControl::InOptions);
    }

    #[test]
    fn density_breakpoints_are_inclusive_at_the_wide_side() {
        assert!(Density::of(900.).labels);
        assert!(!Density::of(899.).labels);
        assert_eq!(Density::of(440.).layout, LayoutControl::Icons);
        assert_eq!(Density::of(439.).layout, LayoutControl::InOptions);
    }

    #[test]
    fn an_unmeasured_pane_gets_everything() {
        assert_eq!(
            Density::of(0.),
            Density {
                labels: true,
                layout: LayoutControl::Labelled
            }
        );
    }

    #[test]
    fn only_a_text_diff_has_navigation_layout_and_options() {
        let text = Controls::of(PaneKind::Text);
        assert!(text.navigation && text.layout && text.options);
        let opaque = Controls::of(PaneKind::Opaque);
        assert!(!opaque.navigation && !opaque.layout && !opaque.options);
    }

    #[test]
    fn the_stage_button_names_lines_only_when_some_are_selected() {
        assert_eq!(stage_label(true, 0), StageLabel::File);
        assert_eq!(stage_label(true, 1), StageLabel::Lines(1));
        assert_eq!(stage_label(true, 7), StageLabel::Lines(7));
        // A binary file has no lines to select.
        assert_eq!(stage_label(false, 3), StageLabel::File);
    }
}
