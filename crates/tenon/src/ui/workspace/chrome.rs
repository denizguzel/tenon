//! The window's chrome: the title bar with its theme menu, and the status bar.

use crate::ui::icons::Ph;
use gpui_kit::component::WindowExt as _;
use gpui_kit::{
    ClickEvent, Context, DispatchPhase, IntoElement, MouseButton, MouseDownEvent, Styled as _,
    canvas,
};
use tenon_kit::chrome::{StatusBar, StatusItem, TitleBar};
use tenon_kit::controls::{ButtonKind, IconButton};
use tenon_kit::foundations::Tone;
use tenon_kit::foundations::tokens::height;
use tenon_kit::menu::{DropdownButton, Menu};

use crate::i18n::fl;
use crate::settings::ThemePreference;

use super::Workspace;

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
                    || event.position.y >= height::TITLE_BAR.to_pixels(window.rem_size())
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

/// The theme menu's choices, in order.
const THEMES: [ThemePreference; 3] = [
    ThemePreference::Light,
    ThemePreference::Dark,
    ThemePreference::System,
];

impl Workspace {
    /// The first row: the menu bar, the app's name in the middle, then the
    /// badges, theme and preferences next to the window buttons.
    pub(super) fn render_title_bar(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let title = if crate::update::RELEASE_BUILD {
            fl!("app-name")
        } else {
            fl!("app-name-dev")
        };
        let preferences = crate::i18n::fl_os!("preferences-tooltip", "preferences-tooltip-macos");
        let mut bar = TitleBar::new("title-bar").title(title);
        // macOS has the menus in its own menu bar at the top of the screen; the start
        // stays empty there and the badges stay on the right.
        if !cfg!(target_os = "macos") {
            bar = bar.leading(self.menu_bar.clone());
        }
        if let Some(pill) = self.render_task_pill(cx) {
            bar = bar.trailing(pill);
        }
        if !crate::update::RELEASE_BUILD {
            bar = bar.trailing(self.render_dev_badge(cx));
        }
        if let Some(badge) = self.render_update_badge(cx) {
            bar = bar.trailing(badge);
        }
        bar.trailing(self.render_theme_menu(cx)).trailing(
            IconButton::new("preferences", Ph::Gear, preferences)
                .small()
                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                    this.open_preferences(window, cx)
                })),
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
        let menu = Menu::new().radio_group(
            [fl!("theme-light"), fl!("theme-dark"), fl!("theme-system")],
            THEMES.iter().position(|&theme| theme == current),
            move |ix, window, cx| {
                let preference = THEMES[ix];
                this.update(cx, |this, cx| this.set_theme(preference, window, cx));
            },
        );
        DropdownButton::new("theme", menu)
            .kind(ButtonKind::Ghost)
            .small()
            .icon(icon)
            .tooltip(fl!("theme-menu"))
    }

    pub(super) fn render_status_bar(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut bar = StatusBar::new("status-bar");
        let repo = self.active_repo().cloned();
        let Some((view, line)) = repo.map(|view| {
            let line = view.read(cx).status_line();
            (view, line)
        }) else {
            // Without a repository (the Start page), how many there are to open.
            let mut paths: Vec<&String> = self.settings.recent.iter().collect();
            for (_, repos) in &self.found {
                paths.extend(repos.iter());
            }
            paths.sort();
            paths.dedup();
            let count = paths.len() as i64;
            return bar.start(StatusItem::new(
                "status-repositories",
                fl!("status-repositories", count = count),
            ));
        };
        bar = bar.start(StatusItem::new("status-location", line.location.clone()).icon(line.place));
        if let Some(pulse) = line.live {
            bar = bar.start(
                StatusItem::live("live", fl!("status-live"), pulse)
                    .tooltip(fl!("status-live-tooltip")),
            );
        }
        if let Some(text) = line.watch_problem.clone() {
            let error = line.problem.clone();
            let shown = text.clone();
            bar = bar.start(
                StatusItem::new("status-problem", text)
                    .icon(Ph::Warning)
                    .tone(Tone::Warning)
                    .tooltip(fl!("status-problem-details"))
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
                            shown.to_string(),
                            detail,
                        );
                    }),
            );
        }
        for item in sync_parts(&line.summary, &view) {
            bar = bar.start(item);
        }
        if let Some(progress) = line.progress.clone() {
            bar = bar.end(StatusItem::new("status-progress", progress).busy());
        }
        bar.end(StatusItem::new(
            "status-fetch",
            match line.summary.last_fetch {
                Some(time) => fl!("status-fetched", age = crate::ui::start::age_text(time)),
                None => fl!("status-never-fetched"),
            },
        ))
    }
}

/// The branch, what is waiting to be pushed and pulled, and the uncommitted changes; each
/// only when it applies. The arrows push and pull when clicked.
fn sync_parts(
    summary: &crate::sync::SyncSummary,
    view: &gpui_kit::Entity<crate::ui::repo_view::RepoView>,
) -> Vec<StatusItem> {
    let mut items = Vec::new();
    if let Some(branch) = summary.branch.clone() {
        items.push(
            StatusItem::new("status-branch", branch)
                .icon(Ph::GitBranch)
                .tone(Tone::Neutral),
        );
    }
    if summary.ahead > 0 {
        let view = view.clone();
        items.push(
            StatusItem::new(
                "status-ahead",
                fl!("status-to-push", count = i64::from(summary.ahead)),
            )
            .icon(Ph::ArrowUp)
            .tone(Tone::Success)
            .tooltip(if summary.rewritten {
                fl!("push-force")
            } else {
                fl!("header-push")
            })
            .on_click(move |_, window, cx| {
                view.update(cx, |this, cx| this.push(window, cx));
            }),
        );
    }
    if summary.behind > 0 {
        let view = view.clone();
        items.push(
            StatusItem::new(
                "status-behind",
                fl!("status-to-pull", count = i64::from(summary.behind)),
            )
            .icon(Ph::ArrowDown)
            .tone(Tone::Warning)
            .tooltip(fl!("header-pull"))
            .on_click(move |_, window, cx| {
                view.update(cx, |this, cx| this.pull(window, cx));
            }),
        );
    }
    if summary.changes > 0 {
        items.push(StatusItem::new(
            "status-changes",
            fl!(
                "status-changes",
                count = i64::try_from(summary.changes).unwrap_or(i64::MAX)
            ),
        ));
    }
    items
}
