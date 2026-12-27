//! Comparing two versions of a picture: the layouts, the swipe handle and the onion skin's
//! slider. Pictures come in as elements with their size already scaled; the zoom, the mode
//! and the handle's place are the app's state, passed in as a [`CompareState`].

use std::rc::Rc;

use gpui_kit::component::{
    ActiveTheme as _, Icon, StyledExt as _, h_flex,
    scroll::{ScrollableElement as _, ScrollbarAxis},
    v_flex,
};
use gpui_kit::{
    AnyElement, App, Bounds, CursorStyle, ElementId, InteractiveElement as _, IntoElement,
    ParentElement as _, Pixels, RenderOnce, Role, ScrollDelta, ScrollEvent, ScrollHandle,
    SharedString, StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, Window, div,
    point, prelude::FluentBuilder as _, px, relative, rems,
};

use super::drag::{FractionHandler, clamp_scroll_offset, drag_surface, pan_surface};
use super::{Backdrop, CheckerBoard, PixelGrid, metrics};
use crate::foundations::Tint;
use crate::foundations::tokens::{icon, radius, space};
use crate::icons::Ph;

/// How the two versions are shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CompareMode {
    /// Next to each other, each with its label.
    #[default]
    SideBySide,
    /// Split at a draggable handle: the old version on the left, the new one on the right.
    Swipe,
    /// Overlaid, the new one see-through ([`CompareState::opacity`]).
    Onion,
    /// One picture of the changed pixels (the `after` picture), optionally framed.
    Difference,
}

impl CompareMode {
    /// Every mode, in the order of the switch.
    pub const ALL: [CompareMode; 4] = [
        CompareMode::SideBySide,
        CompareMode::Swipe,
        CompareMode::Onion,
        CompareMode::Difference,
    ];

    /// The mode's place in [`Self::ALL`], for a [`crate::controls::Segmented`].
    pub fn index(self) -> usize {
        Self::ALL.iter().position(|mode| *mode == self).unwrap_or(0)
    }

    pub fn from_index(index: usize) -> Self {
        Self::ALL.get(index).copied().unwrap_or_default()
    }
}

/// What the app keeps of a comparison while the file is on screen (and across a reload of
/// it): where the swipe handle is and how opaque the new version is in the onion skin.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CompareState {
    /// The handle's place across the pictures, from 0 (left edge) to 1.
    pub split: f32,
    /// The new version's opacity in the onion skin, from 0 to 1.
    pub opacity: f32,
}

impl Default for CompareState {
    fn default() -> Self {
        Self {
            split: 0.5,
            opacity: 0.5,
        }
    }
}

impl CompareState {
    pub fn split(mut self, split: f32) -> Self {
        self.split = split.clamp(0., 1.);
        self
    }

    pub fn opacity(mut self, opacity: f32) -> Self {
        self.opacity = opacity.clamp(0., 1.);
        self
    }
}

/// The line over a picture: its name ("Before"), then what is known of it (size in pixels,
/// bytes), a detail marked when it differs from the other version's.
#[derive(IntoElement)]
pub struct PictureLabel {
    title: SharedString,
    details: Vec<(SharedString, bool)>,
}

impl PictureLabel {
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            details: Vec::new(),
        }
    }

    pub fn detail(mut self, text: impl Into<SharedString>) -> Self {
        self.details.push((text.into(), false));
        self
    }

    /// A detail that differs from the other version's, drawn as a warning.
    pub fn changed_detail(mut self, text: impl Into<SharedString>) -> Self {
        self.details.push((text.into(), true));
        self
    }
}

impl RenderOnce for PictureLabel {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        h_flex()
            .flex_none()
            .h(metrics::PICTURE_LABEL)
            .gap_2()
            .text_xs()
            .child(div().font_medium().child(self.title))
            .child(
                h_flex()
                    .gap_2()
                    .text_color(theme.muted_foreground)
                    .children(self.details.into_iter().map(|(text, changed)| {
                        div()
                            .when(changed, |this| this.text_color(theme.warning).font_medium())
                            .child(text)
                    })),
            )
    }
}

/// One version of a picture: the element that draws it, its size on screen (picture pixels
/// times the zoom) and its label.
pub struct ComparePicture {
    element: AnyElement,
    width: Pixels,
    height: Pixels,
    label: Option<PictureLabel>,
}

impl ComparePicture {
    /// `element` is made `width` by `height`; give animated pictures an id so they play.
    pub fn new(element: impl IntoElement, width: Pixels, height: Pixels) -> Self {
        Self {
            element: element.into_any_element(),
            width,
            height,
            label: None,
        }
    }

    pub fn label(mut self, label: PictureLabel) -> Self {
        self.label = Some(label);
        self
    }

    /// The picture as a box of its size.
    fn sized(
        self,
        checkered: bool,
        backdrop: Backdrop,
        pixel_grid: Option<f32>,
    ) -> (AnyElement, Option<PictureLabel>, Pixels, Pixels) {
        let element = div()
            .relative()
            .flex_none()
            .w(self.width)
            .h(self.height)
            .when(checkered, |this| {
                this.child(CheckerBoard::new().backdrop(backdrop))
            })
            .child(div().absolute().inset_0().child(self.element))
            .when_some(pixel_grid, |this, scale| this.child(PixelGrid::new(scale)))
            .into_any_element();
        (element, self.label, self.width, self.height)
    }
}

/// The swipe divider: a line with a round knob, placed across its (relatively positioned)
/// parent at `position`. Purely visual; [`ImageCompare`] makes the pictures draggable.
#[derive(IntoElement)]
pub struct CompareHandle {
    id: ElementId,
    label: SharedString,
    position: f32,
}

impl CompareHandle {
    /// `label` is the accessible name ("Swipe position").
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>, position: f32) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            position: position.clamp(0., 1.),
        }
    }
}

impl RenderOnce for CompareHandle {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        div()
            .id(self.id)
            .test_support()
            .role(Role::Slider)
            .aria_label(self.label)
            .absolute()
            .top_0()
            .h_full()
            .w_0()
            .left(relative(self.position))
            .child(
                div()
                    .absolute()
                    .top_0()
                    .h_full()
                    .left(-(metrics::HANDLE_LINE / 2.))
                    .w(metrics::HANDLE_LINE)
                    .bg(theme.foreground)
                    .shadow_sm(),
            )
            .child(
                div()
                    .absolute()
                    .top(relative(0.5))
                    .mt(-metrics::HANDLE_KNOB_HALF)
                    .left(-metrics::HANDLE_KNOB_HALF)
                    .size(metrics::HANDLE_KNOB)
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .border_2()
                    .border_color(theme.foreground)
                    .bg(theme.background)
                    .shadow_md()
                    .text_color(theme.foreground)
                    .child(Icon::new(Ph::ArrowsLeftRight).size(icon::BADGE)),
            )
    }
}

/// The onion skin's slider between the two versions: `value` is the new version's opacity.
/// Dragging anywhere on it moves the thumb; the app keeps the value.
#[derive(IntoElement)]
pub struct OpacitySlider {
    id: ElementId,
    label: SharedString,
    value: f32,
    start: Option<SharedString>,
    end: Option<SharedString>,
    disabled: bool,
    on_change: Option<FractionHandler>,
}

impl OpacitySlider {
    /// `label` is the accessible name ("Opacity of the new version").
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>, value: f32) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            value: value.clamp(0., 1.),
            start: None,
            end: None,
            disabled: false,
            on_change: None,
        }
    }

    /// The texts at the two ends ("Before", "After").
    pub fn ends(mut self, start: impl Into<SharedString>, end: impl Into<SharedString>) -> Self {
        self.start = Some(start.into());
        self.end = Some(end.into());
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Called with the new value, from 0 to 1.
    pub fn on_change(mut self, handler: impl Fn(f32, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for OpacitySlider {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let rail = div()
            .absolute()
            .left_0()
            .right_0()
            .top(relative(0.5))
            .mt(-(metrics::SLIDER_RAIL / 2.))
            .h(metrics::SLIDER_RAIL)
            .rounded_full()
            .bg(theme.muted)
            .child(
                div()
                    .h_full()
                    .w(relative(self.value))
                    .rounded_full()
                    .bg(theme.primary),
            );
        let thumb = div()
            .absolute()
            .top(relative(0.5))
            .mt(-metrics::SLIDER_THUMB_HALF)
            .left(relative(self.value))
            .ml(-metrics::SLIDER_THUMB_HALF)
            .size(metrics::SLIDER_THUMB)
            .rounded_full()
            .border_1()
            .border_color(theme.border)
            .bg(theme.background)
            .shadow_sm();
        let handler = self.on_change.filter(|_| !self.disabled);
        // The rail area stops half a thumb short at each end, so the thumb stays inside.
        let area = div()
            .absolute()
            .top_0()
            .bottom_0()
            .left(metrics::SLIDER_THUMB_HALF)
            .right(metrics::SLIDER_THUMB_HALF)
            .child(rail)
            .child(thumb)
            .when_some(handler, |this, handler| {
                this.child(drag_surface(
                    (self.id.clone(), "drag"),
                    CursorStyle::PointingHand,
                    handler,
                ))
            });
        h_flex()
            .id(self.id)
            .test_support()
            .role(Role::Slider)
            .aria_label(self.label)
            .gap_2()
            .text_xs()
            .text_color(theme.muted_foreground)
            .when(self.disabled, |this| this.opacity(Tint::Disabled.alpha()))
            .children(self.start)
            .child(
                div()
                    .relative()
                    .flex_none()
                    .w(metrics::SLIDER_WIDTH)
                    .h(metrics::SLIDER_THUMB)
                    .child(area),
            )
            .children(self.end)
    }
}

/// Two versions of a picture laid out in a [`CompareMode`], on a backdrop.
#[derive(IntoElement)]
pub struct ImageCompare {
    id: ElementId,
    mode: CompareMode,
    before: Option<ComparePicture>,
    after: Option<ComparePicture>,
    state: CompareState,
    on_split: Option<FractionHandler>,
    checkered: bool,
    backdrop: Backdrop,
    pixel_grid: Option<f32>,
    scroll_handles: Option<(ScrollHandle, ScrollHandle)>,
    handle_label: SharedString,
    mark: Option<Bounds<Pixels>>,
}

impl ImageCompare {
    /// `before` and `after` are the versions; either is missing for an added or deleted
    /// file, which is then shown alone whatever the mode. In [`CompareMode::Difference`]
    /// `after` is the picture of the changed pixels.
    pub fn new(
        id: impl Into<ElementId>,
        mode: CompareMode,
        before: Option<ComparePicture>,
        after: Option<ComparePicture>,
    ) -> Self {
        Self {
            id: id.into(),
            mode,
            before,
            after,
            state: CompareState::default(),
            on_split: None,
            checkered: true,
            backdrop: Backdrop::default(),
            pixel_grid: None,
            scroll_handles: None,
            handle_label: "Swipe position".into(),
            mark: None,
        }
    }

    pub fn state(mut self, state: CompareState) -> Self {
        self.state = state;
        self
    }

    /// Called with the handle's new place (0 to 1) while it is pressed or dragged.
    pub fn on_split(mut self, handler: impl Fn(f32, &mut Window, &mut App) + 'static) -> Self {
        self.on_split = Some(Rc::new(handler));
        self
    }

    /// The handle's accessible name, localized by the app.
    pub fn handle_label(mut self, label: impl Into<SharedString>) -> Self {
        self.handle_label = label.into();
        self
    }

    /// Whether a backdrop lies behind the pictures (on by default).
    pub fn checkered(mut self, checkered: bool) -> Self {
        self.checkered = checkered;
        self
    }

    /// The backdrop painted behind transparent pictures.
    pub fn backdrop(mut self, backdrop: Backdrop) -> Self {
        self.backdrop = backdrop;
        self
    }

    /// Draws a crisp 1px pixel grid over the pictures when `Some(scale)` (`scale >= 4`).
    pub fn pixel_grid(mut self, scale: Option<f32>) -> Self {
        self.pixel_grid = scale;
        self
    }

    /// Scroll handles owned by the view: enables drag-to-pan, synchronized side-by-side
    /// scrolling, and programmatic jump-to-change scrolling.
    pub fn scroll_handles(mut self, primary: ScrollHandle, secondary: ScrollHandle) -> Self {
        self.scroll_handles = Some((primary, secondary));
        self
    }

    /// In [`CompareMode::Difference`]: a frame around the changed area, in screen pixels
    /// from the picture's corner, so small changes are found.
    pub fn mark(mut self, bounds: Bounds<Pixels>) -> Self {
        self.mark = Some(bounds);
        self
    }
}

impl RenderOnce for ImageCompare {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let id = self.id.clone();
        let mode = match (&self.before, &self.after, self.mode) {
            (Some(_), Some(_), mode) => mode,
            (None, Some(_), CompareMode::Difference) => CompareMode::Difference,
            _ => CompareMode::SideBySide,
        };
        let body = match mode {
            CompareMode::SideBySide => self.side_by_side(),
            CompareMode::Swipe | CompareMode::Onion => {
                self.overlay(mode == CompareMode::Swipe, theme)
            }
            CompareMode::Difference => self.difference(theme),
        };
        v_flex().id(id).size_full().min_h_0().min_w_0().child(body)
    }
}

/// A scrolling area that keeps `child` in the middle while it is smaller than the area.
/// When `handle` is supplied, adds drag-to-pan, Shift+wheel horizontal scrolling and
/// optional peer scroll synchronization.
fn centered_scroll(
    id: impl Into<ElementId>,
    child: impl IntoElement,
    handle: Option<(ScrollHandle, Option<ScrollHandle>, bool)>,
) -> AnyElement {
    let id = id.into();
    let centered = div()
        .min_w_full()
        .pt_2()
        .flex()
        .items_start()
        .justify_center()
        .child(child);
    let Some((handle, peer, allow_left_pan)) = handle else {
        return div()
            .id(id)
            .flex_1()
            .min_h_0()
            .overflow_scrollbar()
            .child(centered)
            .into_any_element();
    };
    let scroll_handle = handle.clone();
    let scroll_peer = peer.clone();
    let scroll_area = div()
        .id((id.clone(), "scroll-area"))
        .size_full()
        .flex()
        .items_start()
        .overflow_scroll()
        .track_scroll(&handle)
        .on_scroll(move |event: &ScrollEvent, window, _| {
            // Shift + vertical wheel scrolls horizontally (crucial for long sprite strips).
            if event.modifiers.shift {
                let dy = match event.delta {
                    ScrollDelta::Pixels(delta) => f32::from(delta.y),
                    ScrollDelta::Lines(delta) => delta.y * 40.,
                };
                if dy.abs() > 0.01 {
                    let current = scroll_handle.offset();
                    let next = clamp_scroll_offset(
                        point(current.x + px(dy), current.y),
                        scroll_handle.max_offset(),
                    );
                    scroll_handle.set_offset(next);
                }
            }
            // Keep the paired side-by-side pane scrolled in lockstep.
            if let Some(peer) = &scroll_peer {
                let src = scroll_handle.clone();
                let dst = peer.clone();
                window.on_next_frame(move |_, _| {
                    let next = clamp_scroll_offset(src.offset(), dst.max_offset());
                    dst.set_offset(next);
                });
            }
        })
        .child(centered);
    div()
        .id(id.clone())
        .relative()
        .flex_1()
        .min_h_0()
        .min_w_0()
        .child(scroll_area)
        .child(pan_surface(
            (id, "pan"),
            handle.clone(),
            peer,
            allow_left_pan,
        ))
        .scrollbar(&handle, ScrollbarAxis::Both)
        .into_any_element()
}

impl ImageCompare {
    fn side_by_side(self) -> AnyElement {
        let checkered = self.checkered;
        let backdrop = self.backdrop;
        let pixel_grid = self.pixel_grid;
        let both = self.before.is_some() && self.after.is_some();
        let handles = self.scroll_handles;
        let columns = [("before", self.before, true), ("after", self.after, false)]
            .into_iter()
            .filter_map(|(name, picture, is_before)| {
                picture.map(|picture| (name, picture, is_before))
            })
            .map(|(name, picture, is_before)| {
                let (element, label, _, _) = picture.sized(checkered, backdrop, pixel_grid);
                let scroll = handles.as_ref().map(|(primary, secondary)| {
                    if !both {
                        (primary.clone(), None, true)
                    } else if is_before {
                        (primary.clone(), Some(secondary.clone()), true)
                    } else {
                        (secondary.clone(), Some(primary.clone()), true)
                    }
                });
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .children(label)
                    .child(centered_scroll((self.id.clone(), name), element, scroll))
            });
        h_flex()
            .size_full()
            .p(rems(space::L))
            .gap(metrics::PICTURE_GAP)
            .children(columns)
            .into_any_element()
    }

    fn overlay(self, swipe: bool, theme: &gpui_kit::component::Theme) -> AnyElement {
        let (Some(before), Some(after)) = (self.before, self.after) else {
            return div().into_any_element();
        };
        let width = before.width.max(after.width);
        let height = before.height.max(after.height);
        // Each version is centered on the larger one.
        let place = move |picture: ComparePicture| {
            let (left, top) = ((width - picture.width) / 2., (height - picture.height) / 2.);
            let (element, label, _, _) = picture.sized(false, self.backdrop, None);
            (div().absolute().left(left).top(top).child(element), label)
        };
        let (before, before_label) = place(before);
        let (after, after_label) = place(after);
        let (before_width, after_width) = swipe_split(width, self.state.split);
        let mut layers = div()
            .id((self.id.clone(), "overlay"))
            .relative()
            .flex_none()
            .w(width)
            .h(height)
            // One backdrop under both versions, so the onion skin does not show it twice.
            .when(self.checkered, |this| {
                this.child(CheckerBoard::new().backdrop(self.backdrop))
            });
        if swipe {
            layers = layers
                .child(
                    // The old version, clipped to the left of the handle so its pixels do not
                    // bleed through transparent areas of the new version.
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .w(before_width)
                        .h(height)
                        .overflow_hidden()
                        .child(
                            div()
                                .absolute()
                                .top_0()
                                .left_0()
                                .w(width)
                                .h(height)
                                .child(before),
                        ),
                )
                .child(
                    // The new version, clipped to the right of the handle.
                    div()
                        .absolute()
                        .top_0()
                        .left(before_width)
                        .w(after_width)
                        .h(height)
                        .overflow_hidden()
                        .child(
                            div()
                                .absolute()
                                .top_0()
                                .left(-before_width)
                                .w(width)
                                .h(height)
                                .child(after),
                        ),
                )
                .when_some(self.pixel_grid, |this, scale| {
                    this.child(PixelGrid::new(scale))
                })
                .child(CompareHandle::new(
                    (self.id.clone(), "handle"),
                    self.handle_label,
                    self.state.split,
                ))
                .when_some(self.on_split, |this, handler| {
                    this.child(drag_surface(
                        (self.id.clone(), "drag"),
                        CursorStyle::ResizeLeftRight,
                        handler,
                    ))
                });
        } else {
            layers = layers
                .child(before)
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .opacity(self.state.opacity)
                        .child(after),
                )
                .when_some(self.pixel_grid, |this, scale| {
                    this.child(PixelGrid::new(scale))
                });
        }
        let _ = theme;
        let scroll = self
            .scroll_handles
            .map(|(primary, _)| (primary, None, !swipe));
        v_flex()
            .size_full()
            .p(rems(space::L))
            .child(centered_scroll((self.id.clone(), "scroll"), layers, scroll))
            .when(before_label.is_some() || after_label.is_some(), |this| {
                this.child(
                    h_flex()
                        .flex_none()
                        .justify_center()
                        .gap_4()
                        .children(before_label)
                        .children(after_label),
                )
            })
            .into_any_element()
    }

    fn difference(self, theme: &gpui_kit::component::Theme) -> AnyElement {
        let Some(picture) = self.after else {
            return div().into_any_element();
        };
        let (element, _, _, _) = picture.sized(self.checkered, self.backdrop, self.pixel_grid);
        let frame = self.mark.map(|mark| {
            div()
                .absolute()
                .left(mark.origin.x)
                .top(mark.origin.y)
                .w(mark.size.width)
                .h(mark.size.height)
                .border_1()
                .border_color(theme.danger)
                .rounded(radius::CONTROL / 2.)
        });
        // The frame sits over the picture, in its coordinates.
        let layers = div().relative().flex_none().child(element).children(frame);
        let scroll = self
            .scroll_handles
            .map(|(primary, _)| (primary, None, true));
        div()
            .size_full()
            .p(rems(space::L))
            .flex()
            .flex_col()
            .child(centered_scroll((self.id.clone(), "scroll"), layers, scroll))
            .into_any_element()
    }
}

/// Partition `width` into disjoint left (`before`) and right (`after`) clip spans at `fraction`.
fn swipe_split(width: Pixels, fraction: f32) -> (Pixels, Pixels) {
    let left = width * fraction.clamp(0., 1.);
    (left, width - left)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn swipe_split_partitions_without_overlap() {
        assert_eq!(swipe_split(px(256.), 0.0), (px(0.), px(256.)));
        assert_eq!(swipe_split(px(256.), 0.5), (px(128.), px(128.)));
        assert_eq!(swipe_split(px(256.), 1.0), (px(256.), px(0.)));
    }

    #[test]
    fn swipe_split_clamps_out_of_range_fractions() {
        assert_eq!(swipe_split(px(200.), -0.5), (px(0.), px(200.)));
        assert_eq!(swipe_split(px(200.), 1.5), (px(200.), px(0.)));
    }
}
