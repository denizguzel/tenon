//! The window, built with gpui-kit.
//!
//! Only presentation lives here: what to show comes from GPUI-free modules such as
//! `crate::changes`, `crate::graph` and `crate::text`, and every repository is reached
//! through a `tenon_backend::Backend`. Colors come from the theme (`theme.rs`, and
//! `docs/DESIGN.md` for the rules).

mod ai;
mod app_menu;
mod avatars;
mod branch_dialog;
mod branch_picker;
mod clone;
mod code_view;
mod compare;
mod dev_badge;
mod dialogs;
mod diff_settings;
mod diff_syntax;
mod diff_toolbar;
mod diff_view;
mod file_view;
mod flow;
mod git_setup;
mod history;
mod icons;
mod licenses;
mod local_changes;
mod merge_dialog;
mod merge_view;
mod palette;
mod pane_sizes;
mod patch;
mod performance;
mod preferences;
mod preview;
mod rebase;
mod references;
mod repo;
mod repo_view;
mod shortcuts;
mod ssh_keys;
mod start;
mod submodules;
mod sync_dialogs;
mod tag_dialog;
mod tasks;
mod theme;
mod toast;
mod updates;
mod welcome;
mod workspace;

use std::path::PathBuf;
use std::sync::Arc;

use gpui_kit::component::TitleBar;
use gpui_kit::{
    AppContext as _, Bounds, TaskExt as _, WindowBounds, WindowOptions, point, px, size,
};
use tenon_backend::Router;

/// The servers the user mapped to a hosting service kind (Preferences > Integrations).
pub(super) struct HostServices(pub(super) Vec<crate::hosting::HostService>);

impl gpui_kit::Global for HostServices {}

/// The Start page's names, colors and groups of repositories, by path; saved when they
/// change.
#[derive(Clone, Default)]
pub(super) struct RepoLabels(
    pub(super) std::collections::BTreeMap<String, crate::settings::RepoLabel>,
);

impl gpui_kit::Global for RepoLabels {}

pub(super) fn repo_label(path: &str, cx: &gpui_kit::App) -> crate::settings::RepoLabel {
    cx.try_global::<RepoLabels>()
        .and_then(|labels| labels.0.get(path).cloned())
        .unwrap_or_default()
}

pub(super) fn update_repo_label(
    path: &str,
    cx: &mut gpui_kit::App,
    change: impl FnOnce(&mut crate::settings::RepoLabel),
) {
    let mut labels = cx.try_global::<RepoLabels>().cloned().unwrap_or_default();
    let label = labels.0.entry(path.to_owned()).or_default();
    change(label);
    if label.is_empty() {
        labels.0.remove(path);
    }
    cx.set_global(labels);
}

/// Every group a repository is in, sorted.
pub(super) fn repo_groups(cx: &gpui_kit::App) -> Vec<String> {
    let groups: std::collections::BTreeSet<String> = cx
        .try_global::<RepoLabels>()
        .map(|labels| {
            labels
                .0
                .values()
                .filter_map(|label| label.group.clone())
                .collect()
        })
        .unwrap_or_default();
    groups.into_iter().collect()
}

/// Moves every repository in the group `from` to `to`; `None` ungroups them.
pub(super) fn regroup_repos(from: &str, to: Option<String>, cx: &mut gpui_kit::App) {
    let mut labels = cx.try_global::<RepoLabels>().cloned().unwrap_or_default();
    labels.0.retain(|_, label| {
        if label.group.as_deref() == Some(from) {
            label.group = to.clone();
        }
        !label.is_empty()
    });
    cx.set_global(labels);
}

/// The View menu's toggles ([`crate::settings::ViewOptions`]), saved when they change.
pub(super) struct ViewState(pub(super) crate::settings::ViewOptions);

impl gpui_kit::Global for ViewState {}

pub(super) fn view_options(cx: &gpui_kit::App) -> crate::settings::ViewOptions {
    cx.try_global::<ViewState>()
        .map(|state| state.0)
        .unwrap_or_default()
}

/// Changes the View menu's toggles; the workspace saves them and updates the menu's checks.
pub(super) fn update_view_options(
    cx: &mut gpui_kit::App,
    change: impl FnOnce(&mut crate::settings::ViewOptions),
) {
    let mut options = view_options(cx);
    change(&mut options);
    cx.set_global(ViewState(options));
}

pub(super) fn host_services(cx: &gpui_kit::App) -> &[crate::hosting::HostService] {
    cx.try_global::<HostServices>()
        .map_or(&[], |services| services.0.as_slice())
}

/// Copies `text` and says so, with what was copied (shortened to one line).
pub(super) fn copy_to_clipboard(
    text: String,
    window: &mut gpui_kit::Window,
    cx: &mut gpui_kit::App,
) {
    use toast::ToastExt as _;
    let shown = crate::text::shorten_middle(text.lines().next().unwrap_or_default(), 52);
    cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(text));
    window.push_toast(
        toast::success(shown)
            .title(crate::i18n::fl!("copied-to-clipboard"))
            .key("copied"),
        cx,
    );
}

/// Starts `command` without waiting for it (Explorer, a terminal, a file's application);
/// if it cannot start, says so instead of doing nothing.
pub(super) fn launch(
    command: &mut std::process::Command,
    window: &mut gpui_kit::Window,
    cx: &mut gpui_kit::App,
) {
    use toast::ToastExt as _;
    if let Err(error) = command.spawn() {
        let program = command.get_program().to_string_lossy().into_owned();
        tracing::warn!("cannot start {program}: {error}");
        window.push_toast(
            toast::error(error.to_string())
                .title(crate::i18n::fl!("launch-failed", program = program)),
            cx,
        );
    }
}

/// A shortcut with the platform's main modifier: `primary!("shift-t")` is `cmd-shift-t`
/// on macOS and `ctrl-shift-t` elsewhere. GPUI's `secondary-` prefix only works with
/// `KeyBinding::load`, not with the `KeyBinding::new` used here.
#[cfg(target_os = "macos")]
macro_rules! primary {
    ($keys:literal) => {
        concat!("cmd-", $keys)
    };
}
#[cfg(not(target_os = "macos"))]
macro_rules! primary {
    ($keys:literal) => {
        concat!("ctrl-", $keys)
    };
}
pub(crate) use primary;

use crate::settings::Settings;
use workspace::Workspace;

/// Sets up what the window's views need: the kit, the theme, the settings they share and
/// the shortcuts. Runs once, before the window opens.
fn init(settings: &Settings, cx: &mut gpui_kit::App) {
    gpui_kit::init(cx);
    theme::init(settings.theme, cx);
    diff_settings::init(settings.diff, cx);
    theme::set_zoom(crate::settings::clamp_zoom(settings.zoom), cx);
    sync_dialogs::init(settings.pull, cx);
    cx.set_global(repo_view::SidebarWidth(settings.sidebar_width));
    cx.set_global(pane_sizes::Sizes(settings.pane_sizes));
    cx.set_global(repo_view::BranchViews(settings.branch_views.clone()));
    cx.set_global(avatars::AvatarSeeds(settings.avatar_seeds.clone()));
    cx.set_global(HostServices(settings.hosting.clone()));
    cx.set_global(ViewState(settings.view));
    cx.set_global(RepoLabels(settings.repo_labels.clone()));
    cx.set_global(ai::AiState(settings.ai.clone()));
    cx.bind_keys(workspace::key_bindings());
    cx.bind_keys(app_menu::key_bindings());
    cx.bind_keys(history::key_bindings());
    cx.bind_keys(start::key_bindings());
    // After `gpui_kit::init`: these win over the kit's keys in the diff.
    cx.bind_keys(diff_view::key_bindings());
    cx.bind_keys(local_changes::key_bindings());
    cx.bind_keys(repo_view::key_bindings());
}

/// Runs the application until its window closes. Shows what `initial` asks for right
/// away, and then whatever other Tenon processes hand over through `requests`.
pub(crate) fn run(
    router: Arc<Router>,
    settings: Settings,
    settings_path: Option<PathBuf>,
    initial: crate::handoff::Request,
    requests: Option<flume::Receiver<crate::handoff::Incoming>>,
) {
    gpui_kit::application()
        .with_assets(icons::TenonAssets)
        .run(move |cx| {
            init(&settings, cx);

            let bounds = match settings.window {
                Some(geometry) if geometry.width >= 400. && geometry.height >= 300. => {
                    let bounds = Bounds::new(
                        point(px(geometry.x), px(geometry.y)),
                        size(px(geometry.width), px(geometry.height)),
                    );
                    if geometry.maximized {
                        WindowBounds::Maximized(bounds)
                    } else {
                        WindowBounds::Windowed(bounds)
                    }
                }
                _ => WindowBounds::centered(None, size(px(1280.), px(800.)), cx),
            };
            let options = WindowOptions {
                window_bounds: Some(bounds),
                window_min_size: Some(size(px(960.), px(600.))),
                app_id: Some("tenon".into()),
                #[cfg(target_os = "linux")]
                icon: window_icon(),
                ..TitleBar::window_options()
            };
            gpui_kit::open_window(options, cx, move |window, cx| {
                let workspace =
                    cx.new(|cx| Workspace::new(router, settings, settings_path, window, cx));
                workspace.update(cx, |workspace, cx| workspace.handoff(initial, window, cx));
                if let Some(requests) = requests {
                    let (handle, workspace) = (window.window_handle(), workspace.downgrade());
                    cx.spawn(async move |cx| {
                        while let Ok(request) = requests.recv_async().await {
                            let shown = cx.update_window(handle, |_, window, cx| {
                                use crate::handoff::Incoming;
                                workspace
                                    .update(cx, |workspace, cx| match request {
                                        Incoming::Show(request) => {
                                            window.activate_window();
                                            workspace.handoff(request, window, cx);
                                        }
                                        // Whoever sent it may have given up waiting.
                                        Incoming::Command(command, outcome) => {
                                            let _ = outcome.send(workspace.carry_out(&command, cx));
                                        }
                                    })
                                    .is_ok()
                            });
                            if !matches!(shown, Ok(true)) {
                                break;
                            }
                        }
                    })
                    .detach();
                }
                workspace
            })
            .detach_and_log_err(cx);
            // macOS apps stay running without windows; Tenon has one, so closing it quits.
            #[cfg(target_os = "macos")]
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();
            cx.activate(true);
        });
}

/// The window's own icon, which X11 task bars and window switchers show. Wayland has
/// none: there the compositor finds `tenon.desktop` (written by `tenon --install`) by the
/// window's app id and takes the icon from it.
#[cfg(target_os = "linux")]
fn window_icon() -> Option<std::sync::Arc<image::RgbaImage>> {
    match image::load_from_memory_with_format(
        include_bytes!("../../assets/tenon.png"),
        image::ImageFormat::Png,
    ) {
        // 128 pixels: a 256-pixel icon is 65,538 words, just over what one X11 request
        // carries without the BIG-REQUESTS extension, and the property stays empty.
        Ok(icon) => Some(std::sync::Arc::new(
            icon.resize(128, 128, image::imageops::FilterType::Lanczos3)
                .into_rgba8(),
        )),
        Err(error) => {
            tracing::warn!("the window icon could not be decoded: {error}");
            None
        }
    }
}
