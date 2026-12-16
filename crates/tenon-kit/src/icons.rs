//! Icons: Phosphor (regular weight) from `assets/icons`, written by
//! `scripts/fetch-icons.sh`. `Ph` names them (`Icon::new(Ph::GitBranch)`,
//! `Button::icon(Ph::Plus)`); `TenonAssets` serves them, and also answers the Lucide paths
//! gpui-kit's own components ask for with their Phosphor counterparts, so the whole window
//! uses one icon set. Only the window buttons keep gpui-kit's icons, to look like Windows.

use std::borrow::Cow;

use gpui_kit::assets::IconNamed;
use gpui_kit::{AssetSource, Result, SharedString};

include!(concat!(env!("OUT_DIR"), "/icons.rs"));

/// The logo of the platform Tenon runs on, for repositories on its own disk.
pub const LOCAL_LOGO: Ph = if cfg!(target_os = "macos") {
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

impl Ph {
    /// The icon's SVG bytes.
    pub fn svg(self) -> &'static [u8] {
        Ph::ALL
            .iter()
            .find(|(ph, _, _)| *ph == self)
            .map_or(&[], |(_, _, bytes)| *bytes)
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

/// The Phosphor icon drawn for one of gpui-kit's component icons (a Lucide path such as
/// `icons/check.svg`), if Tenon replaces it.
pub fn kit_icon(path: &str) -> Option<Ph> {
    KIT_ICONS
        .iter()
        .find(|(kit_path, _)| *kit_path == path)
        .map(|(_, icon)| *icon)
}

/// The asset source of a Tenon window: Phosphor icons, then gpui-kit's default component
/// icons (only the window buttons are still drawn from those). Apps with assets of their
/// own put this behind them (see `crates/tenon/src/ui/icons.rs`).
#[derive(Debug, Clone, Copy, Default)]
pub struct TenonAssets;

impl AssetSource for TenonAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if let Some((_, _, bytes)) = Ph::ALL.iter().find(|(_, ph_path, _)| *ph_path == path) {
            return Ok(Some(Cow::Borrowed(bytes)));
        }
        if let Some(icon) = kit_icon(path) {
            return Ok(Some(Cow::Borrowed(icon.svg())));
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
        for (icon, path, bytes) in Ph::ALL {
            assert_eq!(icon.path(), *path);
            assert_eq!(icon.svg(), *bytes);
            assert_eq!(format!("ph/{}.svg", icon.name()), *path);
        }
    }
}
