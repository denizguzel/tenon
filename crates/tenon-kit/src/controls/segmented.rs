//! The segmented control.

use std::rc::Rc;

use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme as _, Icon, StyledExt as _, h_flex};
use gpui_kit::{
    App, ElementId, InteractiveElement as _, IntoElement, ParentElement as _, Rems, RenderOnce,
    Role, SharedString, StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, Window,
    div, prelude::FluentBuilder as _,
};

use crate::foundations::tokens::{height, icon};
use crate::foundations::{CountKind, CountPill, Tint};
use crate::icons::Ph;
use crate::theme::TenonColors;

/// The control's height.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SegmentedSize {
    /// For bars inside a pane ([`height::SEGMENTED_SMALL`]), with smaller text.
    Small,
    /// The standard control ([`height::SEGMENTED`]): settings rows, view switches.
    #[default]
    Medium,
}

impl SegmentedSize {
    fn height(self) -> Rems {
        match self {
            SegmentedSize::Small => height::SEGMENTED_SMALL,
            SegmentedSize::Medium => height::SEGMENTED,
        }
    }
}

/// One choice of a [`Segmented`] control. The label is always required: it is the accessible
/// name, and the tooltip of an icon-only segment.
#[derive(Debug, Clone)]
pub struct Segment {
    label: SharedString,
    icon: Option<Ph>,
    icon_only: bool,
    count: Option<usize>,
    disabled: bool,
}

impl Segment {
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            icon: None,
            icon_only: false,
            count: None,
            disabled: false,
        }
    }

    /// A count after the label, on a [`CountKind::Tab`] pill (the References view's tabs);
    /// zero shows too, so the tabs keep their widths.
    pub fn count(mut self, count: usize) -> Self {
        self.count = Some(count);
        self
    }

    /// An icon before the label.
    pub fn icon(mut self, icon: Ph) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Shows only the icon; the label stays as the tooltip and accessible name. Needs an
    /// [`Self::icon`].
    pub fn icon_only(mut self) -> Self {
        self.icon_only = true;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

type ChangeHandler = Rc<dyn Fn(usize, &mut Window, &mut App)>;

/// A track of mutually exclusive segments; the selected one is raised. The kit's only
/// segmented control (settings rows, a group's title line, view switches).
#[derive(IntoElement)]
pub struct Segmented {
    id: ElementId,
    segments: Vec<Segment>,
    selected: Option<usize>,
    size: SegmentedSize,
    full_width: bool,
    disabled: bool,
    labels: bool,
    on_change: Option<ChangeHandler>,
}

impl Segmented {
    /// `id` must be unique among the siblings; `selected` is an index into the segments.
    pub fn new(id: impl Into<ElementId>, segments: impl IntoIterator<Item = Segment>) -> Self {
        Self {
            id: id.into(),
            segments: segments.into_iter().collect(),
            selected: None,
            size: SegmentedSize::default(),
            full_width: false,
            disabled: false,
            labels: true,
            on_change: None,
        }
    }

    /// Whether segments with an icon keep their words. `false` drops them (they stay as
    /// tooltips and accessible names), for a pane too narrow for the labels.
    pub fn labels(mut self, labels: bool) -> Self {
        self.labels = labels;
        self
    }

    /// The selected segment: an index, or `None` for none.
    pub fn selected(mut self, index: impl Into<Option<usize>>) -> Self {
        self.selected = index.into();
        self
    }

    pub fn size(mut self, size: SegmentedSize) -> Self {
        self.size = size;
        self
    }

    /// Shorthand for [`SegmentedSize::Small`].
    pub fn small(self) -> Self {
        self.size(SegmentedSize::Small)
    }

    /// Fills the width it is given, the segments sharing it equally.
    pub fn full_width(mut self, full_width: bool) -> Self {
        self.full_width = full_width;
        self
    }

    /// Disables every segment.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Called with the index of the segment clicked (also when it is already selected).
    pub fn on_change(mut self, handler: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for Segmented {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let small = self.size == SegmentedSize::Small;
        let track = h_flex()
            .id(self.id.clone())
            .test_support()
            .role(Role::TabList)
            .h(self.size.height())
            .p_0p5()
            .gap_0p5()
            .rounded(theme.radius)
            .bg(TenonColors::of(theme).well)
            .when(self.full_width, |this| this.w_full())
            .when(!self.full_width, |this| this.flex_none());
        track.children(
            self.segments
                .into_iter()
                .enumerate()
                .map(|(index, segment)| {
                    let selected = self.selected == Some(index);
                    let disabled = self.disabled || segment.disabled;
                    let icon_only = segment.icon_only || (!self.labels && segment.icon.is_some());
                    let tooltip = icon_only.then(|| segment.label.clone());
                    let mut item = h_flex()
                        .id((self.id.clone(), format!("segment-{index}")))
                        .test_support()
                        .role(Role::Tab)
                        .aria_label(segment.label.clone())
                        .aria_selected(selected)
                        .h_full()
                        .items_center()
                        .justify_center()
                        .gap_1p5()
                        .rounded(theme.radius)
                        .map(|this| {
                            if small {
                                this.text_xs().px_2()
                            } else {
                                this.text_sm().px_3()
                            }
                        })
                        .when(self.full_width, |this| this.flex_1())
                        .when(icon_only, |this| this.px_1p5());
                    item = if selected {
                        item.bg(theme.background)
                            .shadow_xs()
                            .font_medium()
                            .text_color(theme.foreground)
                    } else {
                        let hover = theme.foreground;
                        item.text_color(theme.muted_foreground)
                            .when(!disabled, |this| {
                                this.hover(move |style| style.text_color(hover))
                            })
                    };
                    item = if disabled {
                        item.opacity(Tint::Disabled.alpha()).cursor_default()
                    } else {
                        item.cursor_pointer()
                    };
                    if let Some(handler) = self.on_change.clone().filter(|_| !disabled) {
                        item = item.on_click(move |_, window, cx| handler(index, window, cx));
                    }
                    if let Some(tooltip) = tooltip {
                        item = item.tooltip(move |window, cx| {
                            Tooltip::new(tooltip.clone()).build(window, cx)
                        });
                    }
                    item.when_some(segment.icon, |this, icon| {
                        this.child(Icon::new(icon).size(icon::SMALL))
                    })
                    .when(!icon_only, |this| this.child(div().child(segment.label)))
                    .when_some(segment.count, |this, count| {
                        this.child(CountPill::new(count).kind(CountKind::Tab).show_zero(true))
                    })
                }),
        )
    }
}
