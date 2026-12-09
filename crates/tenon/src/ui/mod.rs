//! The window, built with gpui-kit.
//!
//! Only presentation lives here: what to show comes from `crate::changes` and `crate::text`,
//! and every repository is reached through a `tenon_backend::Backend`.

mod repo_view;
mod workspace;

use std::sync::Arc;

use gpui_kit::{AppContext as _, TaskExt as _, WindowBounds, WindowOptions, px, size};
use tenon_backend::Router;

use workspace::Workspace;

/// Runs the application until its window closes. Opens `initial_path` right away if given.
pub(crate) fn run(router: Arc<Router>, initial_path: Option<String>) {
    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(move |cx| {
            gpui_kit::init(cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::centered(None, size(px(1000.), px(720.)), cx)),
                window_min_size: Some(size(px(480.), px(320.))),
                app_id: Some("tenon".into()),
                ..WindowOptions::default()
            };
            gpui_kit::open_window(options, cx, move |window, cx| {
                cx.new(|cx| Workspace::new(router, initial_path, window, cx))
            })
            .detach_and_log_err(cx);
            cx.activate(true);
        });
}
