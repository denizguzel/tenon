//! The title bar badge of a development build: which code the window was built from
//! (`TENON_DEV_BRANCH` and `TENON_DEV_COMMIT`, set by `scripts/dev/run-tenon.sh` at build
//! time; the commit ends in `*` when the checkout had uncommitted changes), details on
//! hover and a menu of developer shortcuts.

use std::path::PathBuf;

use gpui_kit::component::{
    ActiveTheme as _, Sizable as _, WindowExt as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    menu::{DropdownMenu as _, PopupMenuItem},
};
use gpui_kit::{
    Context, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _, Styled as _,
    div, prelude::FluentBuilder as _, px,
};

use super::workspace::Workspace;
use crate::i18n::fl;

const BRANCH: Option<&str> = option_env!("TENON_DEV_BRANCH");
const COMMIT: Option<&str> = option_env!("TENON_DEV_COMMIT");

/// How gpui-kit's driver is reached (`GPUI_KIT_DRIVER`: `stdin` or `socket:<path>`), when
/// this build has it and was asked to start it.
fn driver_transport() -> Option<String> {
    if !cfg!(feature = "driver") {
        return None;
    }
    std::env::var("GPUI_KIT_DRIVER")
        .ok()
        .map(|mode| mode.trim().to_owned())
        .filter(|mode| !mode.is_empty())
}

/// The details shown on hover and copied by "Copy build info", one per line.
fn info_lines(settings_dir: Option<&PathBuf>) -> Vec<String> {
    let mut lines = vec![fl!("dev-info-title")];
    if let (Some(branch), Some(commit)) = (BRANCH, COMMIT) {
        lines.push(fl!("dev-info-revision", branch = branch, commit = commit));
        if commit.ends_with('*') {
            lines.push(fl!("dev-info-dirty"));
        }
    }
    let built = std::env::current_exe()
        .and_then(std::fs::metadata)
        .and_then(|metadata| metadata.modified())
        .ok()
        .and_then(|modified| modified.duration_since(std::time::UNIX_EPOCH).ok())
        .and_then(|since| i64::try_from(since.as_secs()).ok());
    if let Some(built) = built {
        lines.push(fl!("dev-info-built", age = super::start::age_text(built)));
    }
    if let Some(dir) = settings_dir {
        lines.push(fl!("dev-info-settings", path = dir.display().to_string()));
    }
    lines.push(
        match std::env::var("TENON_WSL_AGENT")
            .ok()
            .filter(|path| !path.is_empty())
        {
            Some(path) => fl!("dev-info-agent", path = path),
            None => fl!("dev-info-agent-embedded"),
        },
    );
    lines.push(match driver_transport() {
        Some(transport) => fl!("dev-info-driver", transport = transport),
        None => fl!("dev-info-driver-off"),
    });
    lines
}

impl Workspace {
    /// Where this build keeps its settings: `TENON_CONFIG_DIR`, else the settings file's
    /// folder.
    fn dev_settings_dir(&self) -> Option<PathBuf> {
        std::env::var_os("TENON_CONFIG_DIR")
            .filter(|dir| !dir.is_empty())
            .map(PathBuf::from)
            .or_else(|| {
                self.settings_path
                    .as_ref()
                    .and_then(|path| path.parent().map(Into::into))
            })
    }

    /// "dev · branch · commit" with a dot in the warning color: outlined rather than
    /// filled, so it does not look like a button that wants attention.
    pub(super) fn render_dev_badge(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let settings_dir = self.dev_settings_dir();
        let label = match (BRANCH, COMMIT) {
            (Some(branch), Some(commit)) => {
                fl!("dev-badge-revision", branch = branch, commit = commit)
            }
            _ => fl!("dev-badge"),
        };
        let this = cx.entity();
        div()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                Button::new("dev-badge")
                    .ghost()
                    .xsmall()
                    .border_1()
                    .border_color(theme.warning.opacity(0.5))
                    .text_color(theme.warning)
                    .child(
                        h_flex()
                            .gap_1p5()
                            .child(div().size(px(6.)).rounded_full().bg(theme.warning))
                            .child(label.clone()),
                    )
                    .accessibility_label(label)
                    .tooltip(info_lines(settings_dir.as_ref()).join("\n"))
                    .dropdown_menu(move |menu, _, _| {
                        let settings = settings_dir.clone();
                        let info = info_lines(settings_dir.as_ref()).join("\n");
                        let restart = this.clone();
                        menu.when_some(settings, |menu, dir| {
                            menu.item(
                                PopupMenuItem::new(fl!("dev-menu-open-settings"))
                                    .on_click(move |_, _, cx| cx.open_with_system(&dir)),
                            )
                        })
                        .item(PopupMenuItem::new(fl!("dev-menu-open-logs")).on_click(
                            |_, window, cx| {
                                window
                                    .dispatch_action(Box::new(super::app_menu::OpenLogFolder), cx);
                            },
                        ))
                        .separator()
                        .item(PopupMenuItem::new(fl!("dev-menu-copy-info")).on_click(
                            move |_, window, cx| {
                                super::copy_to_clipboard(info.clone(), window, cx);
                            },
                        ))
                        // Not while the driver reads standard input (the Windows dev
                        // loop): the new process would inherit that pipe from this one
                        // (Windows passes inheritable handles on), keeping the relay of
                        // scripts/dev/driver.py waiting on a window it cannot drive.
                        // scripts/dev/run-tenon.sh starts it again there.
                        .when(
                            driver_transport().as_deref() != Some("stdin"),
                            |menu| {
                                menu.separator().item(
                                    PopupMenuItem::new(fl!("dev-menu-restart")).on_click(
                                        move |_, window, cx| {
                                            let restart = restart.clone();
                                            // A moment later, so the click finishes first (and a
                                            // driver client gets its answer).
                                            window
                                                .spawn(cx, async move |cx| {
                                                    cx.background_executor()
                                                        .timer(std::time::Duration::from_millis(
                                                            200,
                                                        ))
                                                        .await;
                                                    let _ = cx.update(|window, cx| {
                                                        restart.update(cx, |this, cx| {
                                                            this.restart_dev(window, cx)
                                                        })
                                                    });
                                                })
                                                .detach();
                                        },
                                    ),
                                )
                            },
                        )
                    }),
            )
    }

    /// Starts this executable again with the same arguments and environment, then quits.
    fn restart_dev(&mut self, window: &mut gpui_kit::Window, cx: &mut Context<Self>) {
        // Saved before the new process reads them.
        self.remember_window(window, cx);
        let started = std::env::current_exe().and_then(|exe| {
            std::process::Command::new(exe)
                .args(std::env::args_os().skip(1))
                .spawn()
        });
        match started {
            Ok(_) => cx.quit(),
            Err(error) => {
                tracing::warn!("restarting failed: {error}");
                window.push_notification(super::toast::error(error.to_string()), cx);
            }
        }
    }
}
