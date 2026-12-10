//! Preferences and window state that survive restarts, stored as JSON in the user's
//! configuration directory (`%APPDATA%\tenon` on Windows, `$XDG_CONFIG_HOME/tenon`
//! elsewhere). `TENON_CONFIG_DIR` points a development build at a directory of its own,
//! so it never touches the installed app's settings. GPUI-free.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Light, dark, or whatever the operating system uses.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ThemePreference {
    Light,
    Dark,
    #[default]
    System,
}

/// Everything Tenon remembers. Unknown or missing fields fall back to defaults, so older
/// and newer files both load.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Settings {
    pub(crate) theme: ThemePreference,
    /// A locale such as `tr-TR`; `None` follows the operating system.
    pub(crate) language: Option<String>,
    /// Repositories open in tabs, in tab order.
    pub(crate) open_tabs: Vec<String>,
    pub(crate) active_tab: usize,
    /// Most recently opened first.
    pub(crate) recent: Vec<String>,
    /// Folders scanned for repositories by Quick Launch.
    pub(crate) source_folders: Vec<String>,
    /// Minutes between automatic fetches; 0 turns it off.
    pub(crate) auto_fetch_minutes: u32,
    /// The folder the last clone went into, offered for the next one.
    pub(crate) clone_folder: Option<String>,
    pub(crate) diff: DiffPreferences,
    pub(crate) pull: PullPreferences,
    /// Run from Quick Launch in the active repository.
    pub(crate) custom_commands: Vec<crate::custom::CustomCommand>,
    pub(crate) window: Option<WindowGeometry>,
    /// The window's zoom (View > Zoom In/Out, Ctrl+= / Ctrl+-), 1 = 100%.
    pub(crate) zoom: f32,
    /// The repository sidebar's width in rem, dragged at its right edge.
    pub(crate) sidebar_width: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: ThemePreference::System,
            language: None,
            open_tabs: Vec::new(),
            active_tab: 0,
            recent: Vec::new(),
            source_folders: Vec::new(),
            auto_fetch_minutes: 10,
            clone_folder: None,
            diff: DiffPreferences::default(),
            pull: PullPreferences::default(),
            custom_commands: Vec::new(),
            window: None,
            zoom: 1.,
            sidebar_width: 16.,
        }
    }
}

/// How diffs and commit lists are shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct DiffPreferences {
    pub(crate) ignore_whitespace: bool,
    pub(crate) context_lines: u32,
    pub(crate) side_by_side: bool,
    pub(crate) wrap_lines: bool,
    /// Local Changes lists files in a folder tree instead of a flat list.
    pub(crate) changes_tree: bool,
    pub(crate) syntax_highlight: bool,
    /// History keeps the commits of a branch together instead of sorting by date.
    pub(crate) topological: bool,
    /// Size of monospaced text (diffs, SHAs), in pixels.
    pub(crate) code_font_size: u32,
    /// Diffs mark added and removed lines with `+` and `−`.
    pub(crate) change_signs: bool,
    /// Diffs show the whole file instead of `context_lines` around each change.
    pub(crate) entire_file: bool,
    /// Authors get their Gravatar picture (only the email's hash is sent).
    pub(crate) gravatar: bool,
}

impl Default for DiffPreferences {
    fn default() -> Self {
        Self {
            ignore_whitespace: false,
            context_lines: 3,
            side_by_side: false,
            wrap_lines: false,
            changes_tree: false,
            syntax_highlight: true,
            topological: false,
            code_font_size: 13,
            change_signs: true,
            entire_file: false,
            gravatar: true,
        }
    }
}

/// The Pull dialog's options, remembered between pulls.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct PullPreferences {
    pub(crate) rebase: bool,
    pub(crate) autostash: bool,
}

/// Window position and size in logical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub(crate) struct WindowGeometry {
    pub(crate) x: f32,
    pub(crate) y: f32,
    pub(crate) width: f32,
    pub(crate) height: f32,
    pub(crate) maximized: bool,
}

/// How many entries [`Settings::recent`] keeps.
#[cfg_attr(not(windows), allow(dead_code))]
const RECENT_LIMIT: usize = 30;

impl Settings {
    /// The settings file, or `None` if there is no configuration directory.
    pub(crate) fn default_path() -> Option<PathBuf> {
        if let Some(dir) = std::env::var_os("TENON_CONFIG_DIR").filter(|dir| !dir.is_empty()) {
            return Some(PathBuf::from(dir).join("settings.json"));
        }
        let base = if cfg!(windows) {
            std::env::var_os("APPDATA").map(PathBuf::from)
        } else {
            std::env::var_os("XDG_CONFIG_HOME")
                .map(PathBuf::from)
                .or_else(|| std::env::var_os("HOME").map(|home| Path::new(&home).join(".config")))
        };
        base.map(|base| base.join("tenon").join("settings.json"))
    }

    /// Loads `path`; a missing or unreadable file gives the defaults.
    pub(crate) fn load(path: &Path) -> Self {
        match std::fs::read(path) {
            Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|err| {
                tracing::warn!("ignoring invalid settings in {}: {err}", path.display());
                Self::default()
            }),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Self::default(),
            Err(err) => {
                tracing::warn!("cannot read {}: {err}", path.display());
                Self::default()
            }
        }
    }

    /// Writes atomically: a crash mid-write leaves the previous file intact.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub(crate) fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let json = serde_json::to_vec_pretty(self).map_err(std::io::Error::other)?;
        let temp = path.with_extension("json.tmp");
        std::fs::write(&temp, json)?;
        std::fs::rename(&temp, path)
    }

    /// Moves `path` to the front of the recent list.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub(crate) fn remember(&mut self, path: &str) {
        self.recent.retain(|recent| recent != path);
        self.recent.insert(0, path.to_owned());
        self.recent.truncate(RECENT_LIMIT);
    }
}

/// The zoom levels Zoom In and Zoom Out step through, as in a browser.
#[cfg_attr(not(windows), allow(dead_code))]
const ZOOM_LEVELS: [f32; 11] = [0.67, 0.75, 0.8, 0.9, 1., 1.1, 1.25, 1.5, 1.75, 2., 2.5];

/// The next zoom level in `direction` (+1 in, -1 out) from `current`, which need not be
/// one of the levels; stays put at either end.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn zoom_step(current: f32, direction: i32) -> f32 {
    let current = clamp_zoom(current);
    let next = if direction > 0 {
        ZOOM_LEVELS.iter().find(|level| **level > current + 0.001)
    } else {
        ZOOM_LEVELS
            .iter()
            .rev()
            .find(|level| **level < current - 0.001)
    };
    next.copied().unwrap_or(current)
}

/// A zoom read from the settings file, kept within the levels' range.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn clamp_zoom(zoom: f32) -> f32 {
    if zoom.is_finite() {
        zoom.clamp(ZOOM_LEVELS[0], ZOOM_LEVELS[ZOOM_LEVELS.len() - 1])
    } else {
        1.
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn zoom_steps() {
        use super::{clamp_zoom, zoom_step};
        assert_eq!(zoom_step(1., 1), 1.1);
        assert_eq!(zoom_step(1., -1), 0.9);
        assert_eq!(zoom_step(1.2, 1), 1.25);
        assert_eq!(zoom_step(1.2, -1), 1.1);
        assert_eq!(zoom_step(2.5, 1), 2.5);
        assert_eq!(zoom_step(0.67, -1), 0.67);
        assert_eq!(clamp_zoom(f32::NAN), 1.);
        assert_eq!(clamp_zoom(9.), 2.5);
    }

    use super::*;

    #[test]
    fn round_trips_and_tolerates_missing_fields() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested").join("settings.json");
        assert_eq!(Settings::load(&path), Settings::default());

        let mut settings = Settings {
            theme: ThemePreference::Dark,
            open_tabs: vec!["C:\\repo".into()],
            ..Settings::default()
        };
        settings.remember("a");
        settings.remember("b");
        settings.remember("a");
        assert_eq!(settings.recent, ["a", "b"]);
        settings.save(&path).unwrap();
        assert_eq!(Settings::load(&path), settings);

        std::fs::write(&path, r#"{"theme":"light"}"#).unwrap();
        let partial = Settings::load(&path);
        assert_eq!(partial.theme, ThemePreference::Light);
        assert_eq!(partial.auto_fetch_minutes, 10);

        std::fs::write(&path, "not json").unwrap();
        assert_eq!(Settings::load(&path), Settings::default());
    }
}
