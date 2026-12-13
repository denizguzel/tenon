//! Icons: Phosphor (regular weight) from `assets/icons`, written by
//! `scripts/fetch-icons.sh`. `Ph` names them (`Icon::new(Ph::GitBranch)`,
//! `Button::icon(Ph::Plus)`); `TenonAssets` serves them, and also answers the Lucide paths
//! gpui-kit's own components ask for with their Phosphor counterparts, so the whole window
//! uses one icon set. Only the window buttons keep the kit's icons, to look like Windows.

use std::borrow::Cow;

use gpui_kit::assets::IconNamed;
use gpui_kit::{AssetSource, Result, SharedString};

include!(concat!(env!("OUT_DIR"), "/icons.rs"));

/// The logo of the platform Tenon runs on, for repositories on its own disk.
pub(crate) const LOCAL_LOGO: Ph = if cfg!(target_os = "macos") {
    Ph::AppleLogo
} else if cfg!(target_os = "linux") {
    Ph::FaLinux
} else {
    Ph::WindowsLogo
};

impl IconNamed for Ph {
    fn path(self) -> SharedString {
        Ph::path(self).into()
    }
}

/// gpui-kit's component icons (Lucide paths) and the Phosphor icon drawn instead.
const KIT_ICONS: &[(&str, Ph)] = &[
    ("icons/arrow-down.svg", Ph::ArrowDown),
    ("icons/arrow-up.svg", Ph::ArrowUp),
    ("icons/asterisk.svg", Ph::Asterisk),
    ("icons/ban.svg", Ph::Prohibit),
    ("icons/book-open.svg", Ph::BookOpen),
    ("icons/calendar.svg", Ph::CalendarBlank),
    ("icons/case-sensitive.svg", Ph::TextAa),
    ("icons/check.svg", Ph::Check),
    ("icons/chevron-down.svg", Ph::CaretDown),
    ("icons/chevron-left.svg", Ph::CaretLeft),
    ("icons/chevron-right.svg", Ph::CaretRight),
    ("icons/chevron-up.svg", Ph::CaretUp),
    ("icons/chevrons-up-down.svg", Ph::CaretUpDown),
    ("icons/circle-check.svg", Ph::CheckCircle),
    ("icons/circle-x.svg", Ph::XCircle),
    ("icons/close.svg", Ph::X),
    ("icons/copy.svg", Ph::Copy),
    ("icons/delete.svg", Ph::Backspace),
    ("icons/ellipsis.svg", Ph::DotsThree),
    ("icons/external-link.svg", Ph::ArrowSquareOut),
    ("icons/eye.svg", Ph::Eye),
    ("icons/eye-off.svg", Ph::EyeSlash),
    ("icons/file.svg", Ph::File),
    ("icons/github.svg", Ph::GithubLogo),
    ("icons/inbox.svg", Ph::Tray),
    ("icons/info.svg", Ph::Info),
    ("icons/inspector.svg", Ph::CursorClick),
    ("icons/loader.svg", Ph::SpinnerGap),
    ("icons/maximize.svg", Ph::ArrowsOut),
    ("icons/mic.svg", Ph::Microphone),
    ("icons/minimize.svg", Ph::ArrowsIn),
    ("icons/minus.svg", Ph::Minus),
    ("icons/panel-bottom.svg", Ph::SquareSplitVertical),
    ("icons/panel-bottom-open.svg", Ph::SquareSplitVertical),
    ("icons/panel-left.svg", Ph::SidebarSimple),
    ("icons/panel-left-close.svg", Ph::SidebarSimple),
    ("icons/panel-left-open.svg", Ph::SidebarSimple),
    ("icons/panel-right.svg", Ph::SquareSplitHorizontal),
    ("icons/panel-right-close.svg", Ph::SquareSplitHorizontal),
    ("icons/panel-right-open.svg", Ph::SquareSplitHorizontal),
    ("icons/plus.svg", Ph::Plus),
    ("icons/refresh-cw.svg", Ph::ArrowClockwise),
    ("icons/replace.svg", Ph::Swap),
    ("icons/search.svg", Ph::MagnifyingGlass),
    ("icons/sort-ascending.svg", Ph::SortAscending),
    ("icons/sort-descending.svg", Ph::SortDescending),
    ("icons/square.svg", Ph::Square),
    ("icons/star.svg", Ph::Star),
    ("icons/star-fill.svg", Ph::StarFill),
    ("icons/triangle-alert.svg", Ph::Warning),
    ("icons/undo-2.svg", Ph::ArrowUUpLeft),
    ("icons/user.svg", Ph::User),
];

fn svg(icon: Ph) -> Option<&'static [u8]> {
    Ph::ALL
        .iter()
        .find(|(ph, _, _)| *ph == icon)
        .map(|(_, _, bytes)| *bytes)
}

/// The window's asset source: Phosphor icons, then gpui-kit's default component icons
/// (only the window buttons are still drawn from those).
pub(crate) struct TenonAssets;

/// The app icon, as dialogs show it.
pub(super) const APP_ICON: &str = "tenon.png";

impl AssetSource for TenonAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if path == APP_ICON {
            return Ok(Some(Cow::Borrowed(include_bytes!(
                "../../assets/tenon.png"
            ))));
        }
        if let Some((_, _, bytes)) = Ph::ALL.iter().find(|(_, ph_path, _)| *ph_path == path) {
            return Ok(Some(Cow::Borrowed(bytes)));
        }
        if let Some(bytes) = KIT_ICONS
            .iter()
            .find(|(kit_path, _)| *kit_path == path)
            .and_then(|(_, icon)| svg(*icon))
        {
            return Ok(Some(Cow::Borrowed(bytes)));
        }
        gpui_kit::assets::Assets.load(path)
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut paths: Vec<SharedString> = Ph::ALL
            .iter()
            .filter(|(_, ph_path, _)| ph_path.starts_with(path))
            .map(|(_, ph_path, _)| SharedString::from(*ph_path))
            .collect();
        paths.extend(gpui_kit::assets::Assets.list(path)?);
        Ok(paths)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kit_icon_resolves() {
        for (path, _) in KIT_ICONS {
            let bytes = TenonAssets.load(path).ok().flatten();
            assert!(bytes.is_some_and(|b| b.starts_with(b"<svg")), "{path}");
        }
        for (icon, path, _) in Ph::ALL {
            assert_eq!(icon.path(), *path);
        }
    }
}
