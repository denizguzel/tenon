//! Updates in the window: release builds look for a newer release at start and every 12
//! hours. A newer one opens a dialog once; declined, it stays offered by a badge in the
//! title bar that opens the dialog again. Accepted, it downloads and installs in the
//! background, and the badge then offers to restart into it; Tenon restarts only on that
//! click (or runs the new version the next time it starts).

use std::time::Duration;

use crate::ui::icons::Ph;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Sizable as _, StyledExt as _, WindowExt as _,
    button::{Button, ButtonVariants as _},
    dialog::{DialogAction, DialogClose, DialogFooter},
    scroll::ScrollableElement as _,
    text::TextView,
    v_flex,
};
use gpui_kit::{
    AppContext as _, Context, InteractiveElement as _, IntoElement, MouseButton,
    ParentElement as _, SharedString, Styled as _, Task, Window, div, prelude::FluentBuilder as _,
};

use super::dialogs::slot;
use super::workspace::Workspace;
use crate::i18n::fl;
use crate::update::{self, Available};

/// How often to look again after a check worked, and after one failed (offline, proxy,
/// rate limit).
const EVERY: Duration = Duration::from_secs(12 * 60 * 60);
const RETRY: Duration = Duration::from_secs(60 * 60);

#[derive(Debug, Default)]
pub(super) struct Updates {
    /// The newer release found; the badge offers it until it is installed.
    found: Option<Available>,
    /// Downloading and swapping in.
    installing: bool,
    /// Installed: the executable to restart into, once the badge is clicked.
    ready: Option<std::path::PathBuf>,
    /// The version whose dialog already opened by itself (once per version and run).
    offered: Option<String>,
}

type CheckResult = Result<Option<Available>, String>;

impl Workspace {
    /// The periodic check of release builds; development builds only check by hand.
    pub(super) fn start_update_checks(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<()> {
        // A package-installed Tenon is updated with the system.
        if !update::checks_automatically() || update::package_managed() {
            return Task::ready(());
        }
        cx.spawn_in(window, async move |this, cx| {
            loop {
                let result = cx.background_spawn(async { update::check() }).await;
                let wait = if result.is_ok() { EVERY } else { RETRY };
                let alive = this.update_in(cx, |this, window, cx| {
                    this.update_checked(result, false, window, cx)
                });
                if alive.is_err() {
                    return;
                }
                cx.background_executor().timer(wait).await;
            }
        })
    }

    /// "Check for updates" from the command palette: also says when there is nothing new.
    pub(super) fn check_for_update(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if update::package_managed() {
            window.push_notification(fl!("update-package-managed"), cx);
            return;
        }
        cx.spawn_in(window, async move |this, cx| {
            let result = cx.background_spawn(async { update::check() }).await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.update_checked(result, true, window, cx)
            });
        })
        .detach();
    }

    fn update_checked(
        &mut self,
        result: CheckResult,
        manual: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match result {
            // Installed already; it runs after a restart.
            Ok(Some(_)) if self.updates.ready.is_some() => {}
            Ok(Some(found)) => {
                let new = self.updates.offered.as_deref() != Some(found.version.as_str());
                self.updates.offered = Some(found.version.clone());
                self.updates.found = Some(found);
                cx.notify();
                if (manual || new) && !self.updates.installing {
                    self.show_update(window, cx);
                }
            }
            Ok(None) => {
                if manual {
                    window.push_notification(fl!("update-none"), cx);
                }
            }
            Err(error) => {
                tracing::warn!("update check failed: {error}");
                if manual {
                    window.push_notification(super::toast::error(fl!("update-failed")), cx);
                }
            }
        }
    }

    /// The dialog offering the release found: its notes, "Later" and "Update"
    /// (or the release page when it has no file for this computer).
    pub(super) fn show_update(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(found) = self.updates.found.clone() else {
            return;
        };
        let workspace = cx.entity();
        let title = SharedString::from(fl!("update-title", version = found.version.as_str()));
        let current = update::current_version();
        let current = SharedString::from(fl!("update-current", current = current.as_str()));
        // Each release's notes under its version, newest first; one release needs no
        // heading, the title names it.
        let notes: Vec<(SharedString, SharedString)> = found
            .notes
            .iter()
            .map(|notes| (notes.version.clone().into(), notes.text.clone().into()))
            .collect();
        let headings = notes.len() > 1;
        let can_install = found.download.is_some();
        let url = found.url.clone();
        window.open_dialog(cx, move |dialog, _, cx| {
            let theme = cx.theme().clone();
            let workspace = workspace.clone();
            let url = url.clone();
            dialog
                .title(title.clone())
                .w(super::theme::zoomed(560., cx))
                .child(
                    v_flex()
                        .gap_3()
                        .child(div().text_sm().child(current.clone()))
                        .when(!notes.is_empty(), |this| {
                            this.child(
                                div()
                                    .id("update-notes")
                                    .max_h(gpui_kit::rems(21.))
                                    .overflow_y_scrollbar()
                                    .p_3()
                                    .rounded(theme.radius)
                                    .border_1()
                                    .border_color(theme.border)
                                    .bg(theme.muted)
                                    .text_sm()
                                    .child(v_flex().gap_4().children(
                                        notes.iter().enumerate().map(|(ix, (version, text))| {
                                            v_flex()
                                                .gap_1()
                                                .when(ix > 0, |this| {
                                                    this.pt_4()
                                                        .border_t_1()
                                                        .border_color(theme.border)
                                                })
                                                .when(headings, |this| {
                                                    this.child(
                                                        div()
                                                            .text_lg()
                                                            .font_bold()
                                                            .text_color(theme.primary)
                                                            .child(version.clone()),
                                                    )
                                                })
                                                .child(TextView::markdown(
                                                    ("update-notes-text", ix),
                                                    text.clone(),
                                                ))
                                        }),
                                    )),
                            )
                        })
                        .when(!can_install, |this| {
                            this.child(
                                div()
                                    .text_sm()
                                    .text_color(theme.muted_foreground)
                                    .child(fl!("update-no-file")),
                            )
                        }),
                )
                .footer(super::dialogs::bar(
                    DialogFooter::new()
                        .child(slot(DialogClose::new().child(
                            Button::new("later").label(fl!("update-later")).ghost(),
                        )))
                        .child(slot(
                            DialogAction::new().child(
                                Button::new("install")
                                    .label(if can_install {
                                        fl!("update-install")
                                    } else {
                                        fl!("update-open-page")
                                    })
                                    .primary(),
                            ),
                        )),
                ))
                .on_ok(move |_, window, cx| {
                    if can_install {
                        workspace.update(cx, |this, cx| this.install_update(window, cx));
                    } else if update::is_release_url(&url) {
                        cx.open_url(&url);
                    }
                    true
                })
        });
    }

    fn install_update(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(download) = self
            .updates
            .found
            .as_ref()
            .and_then(|found| found.download.clone())
        else {
            return;
        };
        if self.updates.installing {
            return;
        }
        self.updates.installing = true;
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let result: Result<std::path::PathBuf, String> = cx
                .background_spawn(async move {
                    let exe = std::env::current_exe().map_err(|err| format!("own path: {err}"))?;
                    update::apply(&download, &exe)?;
                    Ok::<_, String>(exe)
                })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.updates.installing = false;
                match result {
                    Ok(exe) => {
                        this.updates.ready = Some(exe);
                        window.push_notification(fl!("update-ready-toast"), cx);
                    }
                    Err(error) => {
                        tracing::warn!("update failed: {error}");
                        window.push_notification(
                            super::toast::error(fl!("update-install-failed")),
                            cx,
                        );
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Restarts into the installed update (the badge's click once it is ready).
    fn restart_into_update(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(exe) = self.updates.ready.clone() else {
            return;
        };
        // Saved before the new process reads them (it waits for this one).
        self.remember_window(window, cx);
        match update::restart(&exe) {
            Ok(()) => cx.quit(),
            Err(error) => {
                tracing::warn!("restarting into the update failed: {error}");
                window.push_notification(super::toast::error(fl!("update-restart-failed")), cx);
            }
        }
    }

    /// The title bar badge, while a newer release is waiting, installing, or installed and
    /// waiting for a restart.
    pub(super) fn render_update_badge(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let found = self.updates.found.as_ref()?;
        let installing = self.updates.installing;
        let ready = self.updates.ready.is_some();
        let label = if ready {
            fl!("update-ready")
        } else if installing {
            fl!("update-installing")
        } else {
            fl!("update-badge")
        };
        let tooltip = if ready {
            fl!("update-ready-tooltip", version = found.version.as_str())
        } else {
            fl!("update-badge-tooltip", version = found.version.as_str())
        };
        Some(
            div()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(
                    Button::new("update-badge")
                        .primary()
                        .xsmall()
                        .icon(if ready {
                            Ph::ArrowsClockwise
                        } else {
                            Ph::ArrowLineDown
                        })
                        .label(label)
                        .loading(installing)
                        .disabled(installing)
                        .tooltip(tooltip)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            if ready {
                                this.restart_into_update(window, cx)
                            } else {
                                this.show_update(window, cx)
                            }
                        })),
                ),
        )
    }
}
