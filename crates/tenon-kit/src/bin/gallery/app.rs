//! The gallery window: the stories listed by section on the left, the selected one on the
//! right, and a top bar with the theme (Light/Dark) and the zoom.
//!
//! For gpui-kit's driver: list rows have the id `story-<story id>`, the role `tab` and the
//! story's title as label (`--on 'id:"story-foundations.icons"'`); the top bar's buttons
//! are `theme-light`, `theme-dark`, `zoom-out`, `zoom-reset`, `zoom-in` and `focus` (hides
//! the list, for screenshots of the story alone); the filter field is `story-filter`; the
//! story's whole content, whatever the window shows of it, is `story-content` (role group),
//! whose bounds tell `scripts/dev/kit-shots.sh` how tall to make the window. Up and down
//! select the previous and next story.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{ActiveTheme as _, Selectable as _, Sizable as _, StyledExt as _};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::{
    AnyElement, AnyView, AppContext as _, Context, ElementId, Entity, FocusHandle,
    InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, Render, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, TestSupportExt as _,
    Window, div, prelude::FluentBuilder as _, rems,
};
use tenon_kit::icons::Ph;
use tenon_kit::theme::{self as kit_theme, ThemePreference};

use crate::stories::{Story, coming_soon, stateless};

/// The gallery's root view.
pub(crate) struct Gallery {
    stories: Vec<Story>,
    selected: usize,
    /// The selected story's view, built when it was selected.
    view: AnyView,
    /// The filter field above the list.
    filter: Entity<InputState>,
    /// The filter's text, lower case.
    query: String,
    /// The list is hidden (`focus` button), so a screenshot shows the story alone.
    focus_mode: bool,
    focus: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

impl Gallery {
    pub(crate) fn new(
        stories: Vec<Story>,
        selected: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let view = build(stories.get(selected), window, cx);
        // Follows the system's appearance while the preference is System (no `--theme`).
        let appearance = cx.observe_window_appearance(window, |_, window, cx| {
            kit_theme::appearance_changed(window, cx);
        });
        let filter = cx.new(|cx| InputState::new(window, cx).placeholder("Filter stories"));
        let typed = cx.subscribe(&filter, |this: &mut Self, filter, event, cx| {
            if matches!(event, InputEvent::Change) {
                this.query = filter.read(cx).value().trim().to_lowercase();
                cx.notify();
            }
        });
        let focus = cx.focus_handle();
        // Up and down work from the start, without a click first.
        focus.focus(window, cx);
        Self {
            stories,
            selected,
            view,
            filter,
            query: String::new(),
            focus_mode: false,
            focus,
            _subscriptions: vec![appearance, typed],
        }
    }

    /// The indexes of the stories the filter lets through (all of them without a filter).
    fn visible(&self) -> Vec<usize> {
        self.stories
            .iter()
            .enumerate()
            .filter(|(_, story)| {
                self.query.is_empty()
                    || [story.title, story.id, story.section]
                        .iter()
                        .any(|text| text.to_lowercase().contains(&self.query))
            })
            .map(|(index, _)| index)
            .collect()
    }

    /// Selects the story `delta` places away in the filtered list.
    fn step(&mut self, delta: isize, window: &mut Window, cx: &mut Context<Self>) {
        let visible = self.visible();
        let target = match visible.iter().position(|index| *index == self.selected) {
            Some(at) => visible.get(at.saturating_add_signed(delta).min(visible.len() - 1)),
            None => visible.first(),
        };
        if let Some(index) = target.copied() {
            self.select(index, window, cx);
        }
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let keystroke = &event.keystroke;
        if keystroke.modifiers.modified() {
            return;
        }
        match keystroke.key.as_str() {
            "up" => self.step(-1, window, cx),
            "down" => self.step(1, window, cx),
            _ => return,
        }
        cx.stop_propagation();
    }

    fn select(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if index != self.selected {
            self.selected = index;
            // A story may have moved focus into something it drops now (an open popover), and
            // up and down only reach the gallery while focus is inside it. The new story can
            // still take focus while it is built.
            self.focus.focus(window, cx);
            self.view = build(self.stories.get(index), window, cx);
            cx.notify();
        }
    }

    fn render_top_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let dark = theme.is_dark();
        let title = self
            .stories
            .get(self.selected)
            .map_or(SharedString::default(), |story| {
                format!("{} / {}", story.section, story.title).into()
            });
        let zoom = kit_theme::zoom(cx);
        let set_theme = |preference: ThemePreference| {
            move |_: &gpui_kit::ClickEvent, window: &mut Window, cx: &mut gpui_kit::App| {
                kit_theme::set_preference(preference, Some(window), cx);
            }
        };
        let set_zoom = |zoom: f32| {
            move |_: &gpui_kit::ClickEvent, _: &mut Window, cx: &mut gpui_kit::App| {
                kit_theme::set_zoom(zoom, cx);
            }
        };
        h_flex()
            .flex_none()
            .h(rems(2.75))
            .px_3()
            .gap_3()
            .border_b_1()
            .border_color(theme.border)
            .bg(theme.title_bar)
            .child(div().text_sm().font_semibold().child("Tenon Kit"))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child(title),
            )
            .child(
                h_flex()
                    .gap_1()
                    .child(
                        Button::new("theme-light")
                            .ghost()
                            .small()
                            .icon(Ph::Sun)
                            .label("Light")
                            .selected(!dark)
                            .on_click(set_theme(ThemePreference::Light)),
                    )
                    .child(
                        Button::new("theme-dark")
                            .ghost()
                            .small()
                            .icon(Ph::Moon)
                            .label("Dark")
                            .selected(dark)
                            .on_click(set_theme(ThemePreference::Dark)),
                    ),
            )
            .child(
                Button::new("focus")
                    .ghost()
                    .small()
                    .icon(Ph::ArrowsIn)
                    .label("Focus")
                    .selected(self.focus_mode)
                    .tooltip("Hide the list to look at the story alone")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.focus_mode = !this.focus_mode;
                        cx.notify();
                    })),
            )
            .child(
                h_flex()
                    .gap_1()
                    .child(
                        Button::new("zoom-out")
                            .ghost()
                            .small()
                            .icon(Ph::Minus)
                            .accessibility_label("Zoom out")
                            .tooltip("Zoom out")
                            .on_click(set_zoom(kit_theme::zoom_step(zoom, -1))),
                    )
                    .child(
                        Button::new("zoom-reset")
                            .ghost()
                            .small()
                            .label(format!("{:.0}%", zoom * 100.))
                            .accessibility_label("Reset zoom")
                            .tooltip("Reset zoom")
                            .on_click(set_zoom(1.)),
                    )
                    .child(
                        Button::new("zoom-in")
                            .ghost()
                            .small()
                            .icon(Ph::Plus)
                            .accessibility_label("Zoom in")
                            .tooltip("Zoom in")
                            .on_click(set_zoom(kit_theme::zoom_step(zoom, 1))),
                    ),
            )
    }

    fn render_nav(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let visible = self.visible();
        let mut nav = v_flex().w_full().p_2().gap_0p5();
        if visible.is_empty() {
            nav = nav.child(
                div()
                    .px_2()
                    .py_3()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child("No story matches"),
            );
        }
        let mut section = "";
        for &index in &visible {
            let Some(story) = self.stories.get(index) else {
                continue;
            };
            if story.section != section {
                section = story.section;
                let count = self
                    .stories
                    .iter()
                    .enumerate()
                    .filter(|(at, other)| other.section == section && visible.contains(at))
                    .count();
                nav = nav.child(
                    h_flex()
                        .px_2()
                        .pt_3()
                        .pb_1()
                        .gap_1()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(div().font_semibold().child(section))
                        .child(format!("({count})")),
                );
            }
            let selected = index == self.selected;
            let hover = theme.list_hover;
            nav = nav.child(
                div()
                    .id(ElementId::Name(format!("story-{}", story.id).into()))
                    .test_support()
                    .role(Role::Tab)
                    .aria_label(story.title)
                    .aria_selected(selected)
                    .h(rems(1.75))
                    .px_2()
                    .flex()
                    .items_center()
                    .rounded(theme.radius)
                    .text_sm()
                    .cursor_pointer()
                    .truncate()
                    .when(selected, |this| this.bg(theme.list_active).font_medium())
                    .when(!selected, |this| this.hover(move |style| style.bg(hover)))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.select(index, window, cx);
                    }))
                    .child(story.title),
            );
        }
        nav
    }
}

/// Builds `story`'s view; a placeholder if there is none.
fn build(story: Option<&Story>, window: &mut Window, cx: &mut gpui_kit::App) -> AnyView {
    match story {
        Some(story) => (story.build)(window, cx),
        None => stateless(coming_soon, cx),
    }
}

impl Render for Gallery {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let story = self.stories.get(self.selected).copied();
        let pane_id: SharedString =
            format!("story-pane-{}", story.map_or("none", |story| story.id)).into();
        let heading: AnyElement = match story {
            Some(story) => v_flex()
                .pb_6()
                .gap_0p5()
                .child(div().text_xl().font_semibold().child(story.title))
                .child(
                    div()
                        .text_xs()
                        .font_family(theme.mono_font_family.clone())
                        .text_color(theme.muted_foreground)
                        .child(story.id),
                )
                .into_any_element(),
            None => div().into_any_element(),
        };
        let nav = (!self.focus_mode).then(|| {
            v_flex()
                .flex_none()
                .w(rems(15.))
                .h_full()
                .border_r_1()
                .border_color(theme.border)
                .bg(theme.sidebar)
                .child(
                    div()
                        .flex_none()
                        .p_2()
                        .pb_0()
                        .child(Input::new(&self.filter).id("story-filter").small()),
                )
                .child(
                    div()
                        .id("story-nav")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scrollbar()
                        .child(self.render_nav(cx)),
                )
        });
        v_flex()
            .id("gallery")
            .key_context("Gallery")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, event, window, cx| this.on_key_down(event, window, cx)))
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground)
            .font_family(theme.font_family.clone())
            .child(self.render_top_bar(cx))
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .items_start()
                    .children(nav)
                    .child(
                        div()
                            .id(ElementId::Name(pane_id))
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .overflow_y_scrollbar()
                            .child(
                                v_flex()
                                    .id("story-content")
                                    .test_support()
                                    .role(Role::Group)
                                    .aria_label("Story")
                                    .w_full()
                                    .px_8()
                                    .py_6()
                                    .child(heading)
                                    .child(self.view.clone()),
                            ),
                    ),
            )
    }
}
