//! Icons: `Ph`, `LOCAL_LOGO` and the asset source live in `tenon_kit::icons`; this module
//! re-exports them and adds the app's own assets (the app icon) in front.

use std::borrow::Cow;

use gpui_kit::{AssetSource, Result, SharedString};

pub(crate) use tenon_kit::icons::{LOCAL_LOGO, Ph};

/// The app icon, as dialogs show it.
pub(super) const APP_ICON: &str = "tenon.png";

/// The window's asset source: the app icon, then the kit's (Phosphor icons and gpui-kit's
/// component icons).
pub(crate) struct TenonAssets;

impl AssetSource for TenonAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if path == APP_ICON {
            return Ok(Some(Cow::Borrowed(include_bytes!(
                "../../assets/tenon.png"
            ))));
        }
        tenon_kit::icons::TenonAssets.load(path)
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        tenon_kit::icons::TenonAssets.list(path)
    }
}
