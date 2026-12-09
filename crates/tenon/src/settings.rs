//! Preferences and window state that survive restarts, stored as JSON in the user's
//! configuration directory (`%APPDATA%\tenon` on Windows, `$XDG_CONFIG_HOME/tenon`
//! elsewhere). GPUI-free.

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
    /// A release folder (see `crate::update`) checked for a newer Tenon at start.
    pub(crate) update_folder: Option<String>,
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
            update_folder: None,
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

#[cfg(test)]
mod tests {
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
