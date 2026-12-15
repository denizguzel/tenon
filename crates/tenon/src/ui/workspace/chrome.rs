//! The window's chrome: the title bar with its theme menu, and the status bar.

use crate::ui::icons::Ph;
use gpui_kit::component::WindowExt as _;
use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _, TitleBar,
    button::{Button, ButtonVariants as _},
    h_flex,
    menu::{DropdownMenu as _, PopupMenuItem},
    spinner::Spinner,
    tooltip::Tooltip,
};
use gpui_kit::{
    ClickEvent, Context, DispatchPhase, ElementId, InteractiveElement as _, IntoElement,
    MouseButton, MouseDownEvent, ParentElement as _, StatefulInteractiveElement as _, Styled as _,
    canvas, div, prelude::FluentBuilder as _, rems,
};

use crate::i18n::fl;
use crate::settings::ThemePreference;

use super::Workspace;

/// The title bar's height (`render_title_bar`).
const TITLE_BAR_HEIGHT: f32 = 2.25;

/// While a dialog is open, a press on the title bar closes it, as one anywhere else
/// around it does. The kit leaves presses there to the system so the window can still be
/// moved, which also made a double click there maximize or restore the window behind the
/// dialog. Listens to every press before the elements do (in the capture phase), since the
/// dialog's backdrop covers the title bar.
pub(super) fn title_bar_guard() -> impl IntoElement {
    canvas(
        |_, _, _| {},
        |_, _, window, _| {
            window.on_mouse_event(|event: &MouseDownEvent, phase, window, cx| {
                if phase != DispatchPhase::Capture
                    || event.position.y >= rems(TITLE_BAR_HEIGHT).to_pixels(window.rem_size())
                    || !window.has_active_dialog(cx)
                {
                    return;
                }
                // Handled here, the press never reaches the system's title bar.
                cx.stop_propagation();
                if event.button == MouseButton::Left && event.click_count == 1 {
                    // What Escape does: the dialog may refuse to close (a running
                    // operation) or ask first.
                    window.dispatch_action(Box::new(gpui_kit::base::actions::Cancel), cx);
                }
            });
        },
    )
    .absolute()
    .size_full()
}

impl Workspace {
    /// The first row: the menu bar, the app's name in the middle, then the
    /// badges, theme and preferences next to the window buttons.
    pub(super) fn render_title_bar(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let title = if crate::update::RELEASE_BUILD {
            fl!("app-name")
        } else {
            fl!("app-name-dev")
        };
        TitleBar::new().h(rems(TITLE_BAR_HEIGHT)).child(
            h_flex()
                .relative()
                .size_full()
                .justify_between()
                .child(
                    h_flex()
                        .absolute()
                        .inset_0()
                        .justify_center()
                        .text_sm()
                        .text_color(theme.muted_foreground)
                        .child(title),
                )
                // macOS has the menus in its own menu bar at the top of the screen; an
                // empty start keeps the badges on the right.
                .child(if cfg!(target_os = "macos") {
                    div()
                } else {
                    div().flex_none().h_full().child(self.menu_bar.clone())
                })
                .child(
                    h_flex()
                        .px_1()
                        .gap_1()
                        .children(self.render_task_pill(cx))
                        .when(!crate::update::RELEASE_BUILD, |this| {
                            this.child(self.render_dev_badge(cx))
                        })
                        .children(self.render_update_badge(cx))
                        .child(self.render_theme_menu(cx))
                        .child(
                            div()
                                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                .child(
                                    Button::new("preferences")
                                        .ghost()
                                        .small()
                                        .icon(Ph::Gear)
                                        .accessibility_label(crate::i18n::fl_os!(
                                            "preferences-tooltip",
                                            "preferences-tooltip-macos"
                                        ))
                                        .tooltip(crate::i18n::fl_os!(
                                            "preferences-tooltip",
                                            "preferences-tooltip-macos"
                                        ))
                                        .on_click(cx.listener(
                                            |this, _: &ClickEvent, window, cx| {
                                                this.open_preferences(window, cx)
                                            },
                                        )),
                                ),
                        ),
                ),
        )
    }

    pub(super) fn render_theme_menu(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let current = self.settings.theme;
        let this = cx.entity();
        let icon = match current {
            ThemePreference::Light => Ph::Sun,
            ThemePreference::Dark => Ph::Moon,
            ThemePreference::System => Ph::Monitor,
        };
        div()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                Button::new("theme")
                    .ghost()
                    .small()
                    .icon(icon)
                    .accessibility_label(fl!("theme-menu"))
                    .tooltip(fl!("theme-menu"))
                    .dropdown_menu(move |menu, _, _| {
                        let item = |label: String, preference: ThemePreference| {
                            let this = this.clone();
                            PopupMenuItem::new(label)
                                .checked(current == preference)
                                .on_click(move |_, window, cx| {
                                    this.update(cx, |this, cx| {
                                        this.set_theme(preference, window, cx)
                                    });
                                })
                        };
                        menu.item(item(fl!("theme-light"), ThemePreference::Light))
                            .item(item(fl!("theme-dark"), ThemePreference::Dark))
                            .item(item(fl!("theme-system"), ThemePreference::System))
                    }),
            )
    }

    pub(super) fn render_status_bar(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let repo = self.active_repo().cloned();
        let line = repo.as_ref().map(|view| view.read(cx).status_line());
        // Without a repository (the Start page), how many there are to open.
        let known = line.is_none().then(|| {
            let mut paths: Vec<&String> = self.settings.recent.iter().collect();
            for (_, repos) in &self.found {
                paths.extend(repos.iter());
            }
            paths.sort();
            paths.dedup();
            let count = paths.len() as i64;
            fl!("status-repositories", count = count)
        });
        h_flex()
            .flex_none()
            .h_6()
            .px_2()
            .gap_3()
            .text_xs()
            .text_color(theme.muted_foreground)
            .bg(theme.status_bar)
            .border_t_1()
            .border_color(theme.border)
            .children(known)
            .when_some(line, |this, line| {
                this.child(
                    h_flex()
                        .gap_1()
                        .child(Icon::new(line.place).size_3())
                        .child(line.location),
                )
                .when_some(line.live, |this, pulse| this.child(live_badge(pulse, cx)))
                .when_some(line.watch_problem, |this, text| {
                    let error = line.problem.clone();
                    this.child(
                        h_flex()
                            .id("status-problem")
                            .min_w_0()
                            .gap_1()
                            .text_color(theme.warning)
                            .cursor_pointer()
                            .hover(|this| this.underline())
                            .tooltip(|window, cx| {
                                Tooltip::new(fl!("status-problem-details")).build(window, cx)
                            })
                            .child(Icon::new(Ph::Warning).size_3())
                            .child(div().truncate().child(text.clone()))
                            .on_click(move |_, window, cx| {
                                // What went wrong, then git's or the system's own words.
                                let detail = error
                                    .as_ref()
                                    .map(|error| error.detail.clone())
                                    .unwrap_or_default();
                                crate::ui::dialogs::output(
                                    window,
                                    cx,
                                    fl!("status-problem-title"),
                                    text.to_string(),
                                    detail,
                                );
                            }),
                    )
                })
                .children(
                    repo.as_ref()
                        .map(|view| sync_parts(&line.summary, view, cx)),
                )
                .child(div().flex_1())
                .when_some(line.progress, |this, progress| {
                    this.child(
                        h_flex()
                            .gap_1()
                            .child(Spinner::new().xsmall())
                            .child(progress),
                    )
                })
                .child(match line.summary.last_fetch {
                    Some(time) => fl!("status-fetched", age = crate::ui::start::age_text(time)),
                    None => fl!("status-never-fetched"),
                })
            })
    }
}

/// The branch, what is waiting to be pushed and pulled, and the uncommitted changes; each
/// only when it applies. The arrows push and pull when clicked.
fn sync_parts(
    summary: &crate::sync::SyncSummary,
    view: &gpui_kit::Entity<crate::ui::repo_view::RepoView>,
    cx: &gpui_kit::App,
) -> impl IntoElement {
    let theme = cx.theme();
    let (success, warning) = (theme.success, theme.warning);
    let part = |id: &'static str, icon: Ph, text: String, color| {
        h_flex()
            .id(id)
            .gap_1()
            .text_color(color)
            .child(Icon::new(icon).size_3())
            .child(text)
    };
    let push_view = view.clone();
    let pull_view = view.clone();
    h_flex()
        .gap_3()
        .children(
            summary
                .branch
                .clone()
                .map(|branch| part("status-branch", Ph::GitBranch, branch, theme.foreground)),
        )
        .when(summary.ahead > 0, |this| {
            this.child(
                part(
                    "status-ahead",
                    Ph::ArrowUp,
                    fl!("status-to-push", count = i64::from(summary.ahead)),
                    success,
                )
                .cursor_pointer()
                .tooltip(|window, cx| Tooltip::new(fl!("header-push")).build(window, cx))
                .on_click(move |_, window, cx| {
                    push_view.update(cx, |this, cx| this.push(window, cx));
                }),
            )
        })
        .when(summary.behind > 0, |this| {
            this.child(
                part(
                    "status-behind",
                    Ph::ArrowDown,
                    fl!("status-to-pull", count = i64::from(summary.behind)),
                    warning,
                )
                .cursor_pointer()
                .tooltip(|window, cx| Tooltip::new(fl!("header-pull")).build(window, cx))
                .on_click(move |_, window, cx| {
                    pull_view.update(cx, |this, cx| this.pull(window, cx));
                }),
            )
        })
        .when(summary.changes > 0, |this| {
            this.child(h_flex().gap_1().child(fl!(
                "status-changes",
                count = i64::try_from(summary.changes).unwrap_or(i64::MAX)
            )))
        })
}

/// "Live" with a green dot that lights up once for every change the watcher reports.
fn live_badge(pulse: u64, cx: &gpui_kit::App) -> impl IntoElement {
    use gpui_kit::{Animation, AnimationExt as _};
    let green = cx.theme().success;
    let dot = div().size_2().rounded_full().bg(green).with_animation(
        ElementId::NamedInteger("live-dot".into(), pulse),
        Animation::new(std::time::Duration::from_millis(700))
            .with_easing(gpui_kit::ease_out_quint()),
        // Bright and large when a change arrives, settling back to a quiet dot.
        move |dot, delta| {
            let grow = 1. - delta;
            dot.opacity(0.55 + 0.45 * grow)
                .shadow(vec![gpui_kit::BoxShadow {
                    color: green.opacity(0.6 * grow),
                    offset: gpui_kit::point(gpui_kit::px(0.), gpui_kit::px(0.)),
                    blur_radius: gpui_kit::px(6. * grow),
                    spread_radius: gpui_kit::px(3. * grow),
                    inset: false,
                }])
        },
    );
    h_flex()
        .id("live")
        .gap_1p5()
        .child(dot)
        .child(fl!("status-live"))
        .tooltip(|window, cx| Tooltip::new(fl!("status-live-tooltip")).build(window, cx))
}
