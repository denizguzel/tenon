//! The window, built with gpui-kit.
//!
//! Only presentation lives here: what to show comes from GPUI-free modules such as
//! `crate::changes`, `crate::graph` and `crate::text`, and every repository is reached
//! through a `tenon_backend::Backend`. Colors come from the theme (`theme.rs`, and
//! `docs/DESIGN.md` for the rules).

mod app_menu;
mod avatars;
mod clone;
mod code_view;
mod compare;
mod dialogs;
mod diff_settings;
mod diff_view;
mod file_view;
mod flow;
mod history;
mod icons;
mod local_changes;
mod manager;
mod patch;
mod preferences;
mod quick_launch;
mod rebase;
mod repo;
mod repo_settings;
mod repo_view;
mod scroll;
mod split;
mod submodules;
mod sync_dialogs;
mod tag_dialog;
mod theme;
mod updates;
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

pub(super) fn host_services(cx: &gpui_kit::App) -> &[crate::hosting::HostService] {
    cx.try_global::<HostServices>()
        .map_or(&[], |services| services.0.as_slice())
}

use crate::settings::Settings;
use workspace::Workspace;

/// Runs the application until its window closes. Opens `initial_path` right away if given.
pub(crate) fn run(
    router: Arc<Router>,
    settings: Settings,
    settings_path: Option<PathBuf>,
    initial_path: Option<String>,
) {
    gpui_kit::application()
        .with_assets(icons::TenonAssets)
        .run(move |cx| {
            gpui_kit::init(cx);
            theme::init(settings.theme, cx);
            diff_settings::init(settings.diff, cx);
            theme::set_zoom(crate::settings::clamp_zoom(settings.zoom), cx);
            sync_dialogs::init(settings.pull, cx);
            cx.set_global(repo_view::SidebarWidth(settings.sidebar_width));
            cx.set_global(repo_view::BranchViews(settings.branch_views.clone()));
            cx.set_global(HostServices(settings.hosting.clone()));
            cx.bind_keys(workspace::key_bindings());
            cx.bind_keys(app_menu::key_bindings());
            cx.bind_keys(history::key_bindings());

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
                ..TitleBar::window_options()
            };
            gpui_kit::open_window(options, cx, move |window, cx| {
                cx.new(|cx| {
                    Workspace::new(router, settings, settings_path, initial_path, window, cx)
                })
            })
            .detach_and_log_err(cx);
            cx.activate(true);
        });
}
