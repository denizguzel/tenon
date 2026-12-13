//! Whether repositories on the Windows disk have a git to run: looking for it at start and
//! after Preferences change it, a notice on the Start page when there is none (or it is too
//! old), and installing Git for Windows with winget. WSL repositories use the git inside
//! WSL and never need this.

use std::path::PathBuf;

use gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _, WindowExt as _,
    button::{Button, ButtonVariants as _},
    h_flex, v_flex,
};
use gpui_kit::{
    AnyElement, ClickEvent, Context, IntoElement, ParentElement as _, Styled as _, Task, Window,
    div,
};
use tenon_backend::git_program::{self, Detection, MIN_VERSION};

use super::icons::Ph;
use super::workspace::Workspace;
use crate::i18n::fl;

const DOWNLOAD_URL: &str = if cfg!(target_os = "macos") {
    "https://git-scm.com/downloads/mac"
} else if cfg!(target_os = "linux") {
    "https://git-scm.com/downloads/linux"
} else {
    "https://git-scm.com/downloads/win"
};
/// The Preferences section with the git program.
const GIT_TAB: usize = 2;

/// What looking for git found, and whether the notice was put away.
#[derive(Default)]
pub(super) struct GitSetup {
    /// `None` while looking.
    detection: Option<Detection>,
    /// "Not now": no notice until the next start.
    dismissed: bool,
    /// Report the result when the search ends ("Check again", or winget finishing).
    announce: bool,
    _task: Option<Task<()>>,
}

/// How a git that was found is described: from `PATH` or at its own place.
fn found_text(program: Option<&PathBuf>, version: &str) -> String {
    match program {
        None => fl!("git-status-path", version = version),
        Some(program) => fl!(
            "git-status-at",
            version = version,
            program = program.display().to_string()
        ),
    }
}

fn min_version() -> String {
    format!("{}.{}", MIN_VERSION.0, MIN_VERSION.1)
}

impl GitSetup {
    /// One line on the git in use, for Preferences.
    pub(super) fn status_text(&self) -> String {
        match &self.detection {
            None => fl!("git-status-checking"),
            Some(Detection::Found { program, version }) if version.is_supported() => {
                found_text(program.as_ref(), &version.text)
            }
            Some(Detection::Found { version, .. }) => fl!(
                "git-status-old",
                version = version.text.clone(),
                min = min_version()
            ),
            Some(Detection::NotRunnable { program }) => {
                fl!("git-status-broken", program = program.display().to_string())
            }
            Some(Detection::Missing) => fl!("git-status-missing"),
        }
    }
}

impl Workspace {
    /// Uses the git program from the settings and looks for git in the background.
    /// `announce` reports what was found (a button asked for it).
    pub(super) fn detect_git(
        &mut self,
        announce: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let configured = self.configured_git();
        git_program::set_program(configured.clone());
        self.git.detection = None;
        self.git.announce |= announce;
        let task = cx.spawn_in(window, async move |this, cx| {
            let detection = cx
                .background_executor()
                .spawn(async move { git_program::detect(configured.as_deref()) })
                .await;
            match &detection {
                Detection::Found { program, version } => {
                    tracing::info!("git {} ({:?})", version.text, program);
                    // Git for Windows installed after Tenon started is not on its PATH.
                    if program.is_some() {
                        git_program::set_program(program.clone());
                    }
                }
                other => tracing::warn!("git not usable: {other:?}"),
            }
            let _ = this.update_in(cx, |this, window, cx| {
                this.git.detection = Some(detection);
                this.announce_git(window, cx);
                cx.notify();
            });
        });
        self.git._task = Some(task);
        cx.notify();
    }

    /// Shows what the last search found, if a button asked for it.
    fn announce_git(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.git.announce {
            return;
        }
        let toast = match &self.git.detection {
            None => return,
            Some(Detection::Found { program, version }) if version.is_supported() => {
                super::toast::success(found_text(program.as_ref(), &version.text))
            }
            Some(_) => super::toast::warning(self.git.status_text()),
        };
        self.git.announce = false;
        window.push_notification(toast, cx);
    }

    /// Runs winget in a console window of its own to install (or update) Git for Windows,
    /// then looks for git again once it is done.
    fn run_winget(&mut self, update: bool, window: &mut Window, cx: &mut Context<Self>) {
        let verb = if update { "upgrade" } else { "install" };
        let script = format!(
            "/c winget {verb} --id Git.Git --exact --source winget \
             --accept-source-agreements --accept-package-agreements & pause"
        );
        match winget_console(&script) {
            Ok(mut child) => {
                window.push_notification(
                    super::toast::success(fl!("git-winget-started")).autohide(true),
                    cx,
                );
                let wait = cx.background_executor().spawn(async move {
                    let _ = child.wait();
                });
                cx.spawn_in(window, async move |this, cx| {
                    wait.await;
                    let _ =
                        this.update_in(cx, |this, window, cx| this.detect_git(true, window, cx));
                })
                .detach();
            }
            Err(err) => {
                tracing::warn!("cannot start winget: {err}");
                window.push_notification(super::toast::error(fl!("git-winget-failed")), cx);
            }
        }
    }

    /// The notice above the Start page when repositories on the Windows disk have no
    /// usable git.
    pub(super) fn render_git_notice(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.git.dismissed {
            return None;
        }
        let (title, body, winget) = match self.git.detection.as_ref()? {
            Detection::Found { version, .. } if version.is_supported() => return None,
            Detection::Found { version, .. } => (
                fl!("git-old-title", version = version.text.clone()),
                crate::i18n::fl_os!(
                    "git-old-body",
                    "git-old-body-macos",
                    "git-old-body-linux",
                    min = min_version()
                ),
                Some(true),
            ),
            Detection::Missing => (
                fl!("git-missing-title"),
                crate::i18n::fl_os!(
                    "git-missing-body",
                    "git-missing-body-macos",
                    "git-missing-body-linux"
                ),
                Some(false),
            ),
            Detection::NotRunnable { program } => (
                fl!("git-broken-title"),
                fl!("git-broken-body", program = program.display().to_string()),
                None,
            ),
        };
        let theme = cx.theme().clone();
        let mut buttons = h_flex().gap_2().flex_wrap();
        if let Some(update) = winget {
            // winget is only on Windows; elsewhere the download page explains the options.
            if cfg!(windows) {
                buttons = buttons.child(
                    Button::new("git-winget")
                        .small()
                        .primary()
                        .icon(Ph::DownloadSimple)
                        .label(if update {
                            fl!("git-update-winget")
                        } else {
                            fl!("git-install-winget")
                        })
                        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                            this.run_winget(update, window, cx)
                        })),
                );
            }
            buttons = buttons.child(
                Button::new("git-download")
                    .small()
                    .outline()
                    .icon(Ph::ArrowSquareOut)
                    .label(fl!("git-download"))
                    .on_click(|_, _, cx| cx.open_url(DOWNLOAD_URL)),
            );
        }
        buttons = buttons
            .child(
                Button::new("git-set-path")
                    .small()
                    .outline()
                    .label(fl!("git-set-path"))
                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.open_preferences_at(GIT_TAB, window, cx)
                    })),
            )
            .child(
                Button::new("git-check")
                    .small()
                    .ghost()
                    .icon(Ph::ArrowClockwise)
                    .label(fl!("git-check-again"))
                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.detect_git(true, window, cx)
                    })),
            )
            .child(
                Button::new("git-not-now")
                    .small()
                    .ghost()
                    .label(fl!("git-not-now"))
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.git.dismissed = true;
                        cx.notify();
                    })),
            );
        Some(
            h_flex()
                .flex_none()
                .items_start()
                .m_3()
                .mb_0()
                .p_3()
                .gap_3()
                .rounded(theme.radius)
                .border_1()
                .border_color(theme.warning.opacity(0.5))
                .bg(theme.warning.opacity(0.08))
                .child(
                    Icon::new(Ph::Warning)
                        .size_5()
                        .flex_none()
                        .text_color(theme.warning),
                )
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .gap_1()
                        .child(
                            div()
                                .text_sm()
                                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                .child(title),
                        )
                        .child(
                            div()
                                .text_sm()
                                .text_color(theme.muted_foreground)
                                .child(body),
                        )
                        .child(buttons.pt_1()),
                )
                .into_any_element(),
        )
    }
}

/// Starts `cmd.exe` with `script` (its raw command line) in a console window of its own.
#[cfg(not(windows))]
fn winget_console(_script: &str) -> std::io::Result<std::process::Child> {
    Err(std::io::ErrorKind::Unsupported.into())
}

/// Starts `cmd.exe` with `script` (its raw command line) in a console window of its own.
#[cfg(windows)]
fn winget_console(script: &str) -> std::io::Result<std::process::Child> {
    use std::os::windows::process::CommandExt as _;
    const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;
    std::process::Command::new("cmd.exe")
        .raw_arg(script)
        .creation_flags(CREATE_NEW_CONSOLE)
        .spawn()
}
