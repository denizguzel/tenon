//! Preferences and window state that survive restarts, stored as JSON in the user's
//! configuration directory (`%APPDATA%\tenon` on Windows, `$XDG_CONFIG_HOME/tenon`
//! elsewhere). `TENON_CONFIG_DIR` points a development build at a directory of its own,
//! so it never touches the installed app's settings. GPUI-free.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Light, dark, or whatever the operating system uses; saved as `"light"`, `"dark"` or
/// `"system"`.
pub(crate) use tenon_kit::theme::ThemePreference;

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
    /// The active tab among `open_tabs`; with `start_page_active`, where the Start page
    /// was among them.
    pub(crate) active_tab: usize,
    /// The Start page was the active tab (Start pages are not in `open_tabs`).
    pub(crate) start_page_active: bool,
    /// Most recently opened first.
    pub(crate) recent: Vec<String>,
    /// Folders scanned for repositories by the command palette.
    pub(crate) source_folders: Vec<String>,
    /// Minutes between automatic fetches; 0 turns it off.
    pub(crate) auto_fetch_minutes: u32,
    /// The git program for repositories on the Windows disk; `None` finds one (`PATH`,
    /// then where Git for Windows installs itself).
    pub(crate) git_program: Option<String>,
    /// The folder the last clone went into, offered for the next one.
    pub(crate) clone_folder: Option<String>,
    pub(crate) diff: DiffPreferences,
    pub(crate) pull: PullPreferences,
    /// Run from the command palette in the active repository.
    pub(crate) custom_commands: Vec<crate::custom::CustomCommand>,
    /// Servers mapped to the kind of hosting service they run, for web page links.
    pub(crate) hosting: Vec<crate::hosting::HostService>,
    pub(crate) window: Option<WindowGeometry>,
    /// The window's zoom (View > Zoom In/Out, Ctrl+= / Ctrl+-), 1 = 100%.
    pub(crate) zoom: f32,
    /// The repository sidebar's width in rem, dragged at its right edge.
    pub(crate) sidebar_width: f32,
    /// The splits between panes the user dragged, shared by every repository.
    pub(crate) pane_sizes: PaneSizes,
    /// Pinned, filtered and hidden branches, by repository path as opened.
    pub(crate) branch_views: std::collections::BTreeMap<String, BranchView>,
    /// How many times another generated avatar was asked for, by email hash.
    pub(crate) avatar_seeds: std::collections::BTreeMap<String, u32>,
    /// The View menu's toggles.
    pub(crate) view: ViewOptions,
    /// Names, colors and groups given to repositories on the Start page, by path.
    pub(crate) repo_labels: std::collections::BTreeMap<String, RepoLabel>,
    /// The color and collapsed state of each repository group's chip in the tab strip, by
    /// group name (the groups themselves are in `repo_labels`).
    pub(crate) tab_groups: std::collections::BTreeMap<String, TabGroup>,
    /// The first start's welcome was shown (or there was no need for it).
    pub(crate) welcomed: bool,
    /// AI commit messages: off until the user sets them up.
    pub(crate) ai: crate::ai::AiSettings,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: ThemePreference::System,
            language: None,
            open_tabs: Vec::new(),
            active_tab: 0,
            start_page_active: false,
            recent: Vec::new(),
            source_folders: Vec::new(),
            auto_fetch_minutes: 10,
            git_program: None,
            clone_folder: None,
            diff: DiffPreferences::default(),
            pull: PullPreferences::default(),
            custom_commands: Vec::new(),
            hosting: Vec::new(),
            window: None,
            zoom: 1.,
            sidebar_width: 16.,
            pane_sizes: PaneSizes::default(),
            branch_views: std::collections::BTreeMap::new(),
            avatar_seeds: std::collections::BTreeMap::new(),
            view: ViewOptions::default(),
            repo_labels: std::collections::BTreeMap::new(),
            tab_groups: std::collections::BTreeMap::new(),
            welcomed: false,
            ai: crate::ai::AiSettings::default(),
        }
    }
}

/// Where the user left the splits worth keeping, in pixels at 100% zoom; `None` until
/// one is dragged, so the view's own default applies.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct PaneSizes {
    /// History: the commit list's height above the commit details.
    pub(crate) history_list: Option<f32>,
    /// History: the commit's files beside the diff.
    pub(crate) history_commit: Option<f32>,
    /// Local Changes: the file lists beside the diff.
    pub(crate) changes_files: Option<f32>,
}

/// How the Start page shows a repository: a name of its own instead of the folder's, a
/// color, and the group it is listed in; and whether its tab is pinned or compact.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct RepoLabel {
    pub(crate) name: Option<String>,
    pub(crate) color: Option<LabelColor>,
    pub(crate) group: Option<String>,
    /// Its tab is pinned: drawn small at the start of the tab strip, outside any group.
    pub(crate) pinned: bool,
    /// Its tab is compact: drawn small like a pinned one, but where it is and in its group.
    pub(crate) compact: bool,
}

#[cfg_attr(not(gui), allow(dead_code))]
impl RepoLabel {
    pub(crate) fn is_empty(&self) -> bool {
        self.name.is_none()
            && self.color.is_none()
            && self.group.is_none()
            && !self.pinned
            && !self.compact
    }
}

/// How a group of repository tabs is shown.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct TabGroup {
    pub(crate) color: Option<LabelColor>,
    /// Only the group's chip shows; its tabs are hidden.
    pub(crate) collapsed: bool,
}

/// The colors a repository can be marked with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum LabelColor {
    Red,
    Orange,
    Yellow,
    Green,
    Blue,
    Purple,
}

#[cfg_attr(not(gui), allow(dead_code))]
impl LabelColor {
    pub(crate) const ALL: [LabelColor; 6] = [
        LabelColor::Red,
        LabelColor::Orange,
        LabelColor::Yellow,
        LabelColor::Green,
        LabelColor::Blue,
        LabelColor::Purple,
    ];
}

/// What the View menu toggles: panes and what the commit list shows. The same in every
/// repository.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct ViewOptions {
    /// The repository sidebar is collapsed.
    pub(crate) sidebar_hidden: bool,
    /// All Commits shows only the commit list, without the selected commit's details.
    pub(crate) details_hidden: bool,
    /// The selected commit's whole message shows, not only its subject.
    pub(crate) message_shown: bool,
    /// The commit list leaves out tag labels.
    pub(crate) hide_tags: bool,
    /// The commit list leaves out stashes.
    pub(crate) hide_stashes: bool,
    /// The commit list also shows commits only the reflog still reaches.
    pub(crate) lost_commits: bool,
    /// The commit list follows only the first parent of merges.
    pub(crate) first_parent: bool,
    /// The commit list shows only the current branch.
    pub(crate) active_branch_only: bool,
    /// All Commits shows the strip of top authors over the commit list (off until asked
    /// for).
    pub(crate) author_strip_shown: bool,
    /// All Commits shows the filter chips under the search box (hidden until the funnel
    /// button shows them).
    pub(crate) filters_shown: bool,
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
    /// The picture for authors without a Gravatar.
    pub(crate) avatar_style: crate::avatar::AvatarStyle,
    /// The sidebar shows how many branches, remotes, tags… each section holds.
    pub(crate) sidebar_counts: bool,
    pub(crate) date_style: crate::commits::DateStyle,
    pub(crate) clock_style: crate::commits::ClockStyle,
    /// How two versions of a changed picture are compared.
    pub(crate) image_mode: ImageMode,
    /// Backdrop behind transparent pictures (checkerboard or solid surface).
    pub(crate) image_backdrop: ImageBackdrop,
    /// Pixel rendering mode: automatic crisp pixels for sprites, always crisp, or smooth.
    pub(crate) image_pixel_mode: ImagePixelMode,
    /// Draw a 1px pixel grid over magnified pictures (when zoomed to 400% or higher).
    pub(crate) image_pixel_grid: bool,
    /// How files with a preview of their own (Markdown, data files…) show their changes.
    pub(crate) preview_mode: PreviewMode,
    /// Where a repository's views (Local Changes, History, References) are switched.
    pub(crate) view_switcher: ViewSwitcher,
}

/// Where a repository's views are switched.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum ViewSwitcher {
    /// A segmented switch in the toolbar, next to the branch.
    Toolbar,
    /// Rows at the top of the sidebar, above the branches.
    #[default]
    Sidebar,
    /// A narrow column of icons at the left edge.
    Rail,
}

impl ViewSwitcher {
    pub(crate) const ALL: [ViewSwitcher; 3] = [Self::Toolbar, Self::Sidebar, Self::Rail];
}

/// How a changed file that has a preview of its own (rendered Markdown, a data file's
/// tree…) is shown.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum PreviewMode {
    /// The text diff.
    #[default]
    Changes,
    /// The preview of the new version (or the old one when the file was deleted).
    Preview,
    /// The previews of both versions next to each other.
    BeforeAfter,
}

/// How the image preview compares the two versions of a picture.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum ImageMode {
    /// Before and after next to each other.
    #[default]
    SideBySide,
    /// One picture over the other, split by a handle dragged across them.
    Swipe,
    /// The new picture over the old one, see-through by a chosen amount.
    Onion,
    /// The changed pixels highlighted.
    Difference,
}

/// Backdrop behind transparent pictures.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum ImageBackdrop {
    /// Theme-aware checkerboard.
    #[default]
    Checker,
    /// Light checkerboard (high contrast for dark pixel art in dark mode).
    CheckerLight,
    /// Solid dark surface (high contrast for bright/glow sprites).
    SolidDark,
    /// Solid light surface (high contrast for dark outlines).
    SolidLight,
    /// Neutral mid-gray surface.
    SolidNeutral,
}

#[cfg_attr(not(gui), allow(dead_code))]
impl ImageBackdrop {
    pub(crate) fn next(self) -> Self {
        match self {
            Self::Checker => Self::CheckerLight,
            Self::CheckerLight => Self::SolidDark,
            Self::SolidDark => Self::SolidLight,
            Self::SolidLight => Self::SolidNeutral,
            Self::SolidNeutral => Self::Checker,
        }
    }
}

/// Whether magnified raster pictures use crisp nearest-neighbor pixels or smooth scaling.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum ImagePixelMode {
    /// Crisp nearest-neighbor for small sprites, strips and Aseprite files; smooth for photos.
    #[default]
    Auto,
    /// Always crisp nearest-neighbor when magnified.
    Crisp,
    /// Always smooth scaling.
    Smooth,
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
            avatar_style: crate::avatar::AvatarStyle::Glass,
            sidebar_counts: false,
            date_style: crate::commits::DateStyle::DayMonthYearSlash,
            clock_style: crate::commits::ClockStyle::TwentyFourHour,
            image_mode: ImageMode::SideBySide,
            image_backdrop: ImageBackdrop::Checker,
            image_pixel_mode: ImagePixelMode::Auto,
            image_pixel_grid: false,
            preview_mode: PreviewMode::Changes,
            view_switcher: ViewSwitcher::Sidebar,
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

/// How one repository shows. Its branches by full ref name (`refs/heads/main`): pinned
/// ones first in the sidebar; with any filtered, History starts only from those; hidden
/// ones are left out of History's starting points. And whether it opens on All Commits
/// rather than Local Changes, as it was left.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct BranchView {
    pub(crate) pinned: Vec<String>,
    pub(crate) filtered: Vec<String>,
    pub(crate) hidden: Vec<String>,
    pub(crate) all_commits: bool,
    /// Remotes the automatic fetch leaves alone (the remote menu's "Fetch automatically").
    pub(crate) manual_fetch: Vec<String>,
}

/// One of [`BranchView`]'s marks.
#[cfg_attr(not(gui), allow(dead_code))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BranchMark {
    Pinned,
    Filtered,
    Hidden,
}

#[cfg_attr(not(gui), allow(dead_code))]
impl BranchView {
    fn list(&self, mark: BranchMark) -> &Vec<String> {
        match mark {
            BranchMark::Pinned => &self.pinned,
            BranchMark::Filtered => &self.filtered,
            BranchMark::Hidden => &self.hidden,
        }
    }

    fn list_mut(&mut self, mark: BranchMark) -> &mut Vec<String> {
        match mark {
            BranchMark::Pinned => &mut self.pinned,
            BranchMark::Filtered => &mut self.filtered,
            BranchMark::Hidden => &mut self.hidden,
        }
    }

    pub(crate) fn has(&self, mark: BranchMark, reference: &str) -> bool {
        self.list(mark).iter().any(|r| r == reference)
    }

    /// Turns a mark on or off. Filtering and hiding exclude each other.
    pub(crate) fn toggle(&mut self, mark: BranchMark, reference: &str) {
        let on = !self.has(mark, reference);
        self.list_mut(mark).retain(|r| r != reference);
        if on {
            self.list_mut(mark).push(reference.to_owned());
            let other = match mark {
                BranchMark::Filtered => Some(BranchMark::Hidden),
                BranchMark::Hidden => Some(BranchMark::Filtered),
                BranchMark::Pinned => None,
            };
            if let Some(other) = other {
                self.list_mut(other).retain(|r| r != reference);
            }
        }
    }

    /// Turns a mark on or off for several refs at once, as [`Self::toggle`] does for one.
    pub(crate) fn set_marks(&mut self, mark: BranchMark, references: &[String], on: bool) {
        for reference in references {
            if self.has(mark, reference) != on {
                self.toggle(mark, reference);
            }
        }
    }

    /// History starts from these refs only: they become the filtered ones, replacing any
    /// filtered before, and none of them stays hidden.
    pub(crate) fn show_only(&mut self, references: &[String]) {
        self.filtered = references.to_vec();
        self.hidden.retain(|r| !references.contains(r));
    }

    /// Moves the marks of a renamed ref along with it.
    pub(crate) fn rename(&mut self, from: &str, to: &str) {
        for list in [&mut self.pinned, &mut self.filtered, &mut self.hidden] {
            for reference in list.iter_mut().filter(|r| *r == from) {
                *reference = to.to_owned();
            }
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.pinned.is_empty()
            && self.filtered.is_empty()
            && self.hidden.is_empty()
            && !self.all_commits
            && self.manual_fetch.is_empty()
    }

    /// History's starting points as `(only, hidden)` for the log query, keeping only refs
    /// that still exist, so a deleted filtered branch does not empty the log.
    pub(crate) fn log_tips(&self, exists: impl Fn(&str) -> bool) -> (Vec<String>, Vec<String>) {
        let keep = |list: &[String]| list.iter().filter(|r| exists(r)).cloned().collect();
        (keep(&self.filtered), keep(&self.hidden))
    }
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
#[cfg_attr(not(gui), allow(dead_code))]
const RECENT_LIMIT: usize = 30;

impl Settings {
    /// The settings file, or `None` if there is no configuration directory.
    pub(crate) fn default_path() -> Option<PathBuf> {
        if let Some(dir) = std::env::var_os("TENON_CONFIG_DIR").filter(|dir| !dir.is_empty()) {
            return Some(PathBuf::from(dir).join("settings.json"));
        }
        crate::os::config_base().map(|base| base.join("tenon").join("settings.json"))
    }

    /// Loads `path`; a missing or unreadable file gives the defaults.
    pub(crate) fn load(path: &Path) -> Self {
        Self::read(path).unwrap_or_else(|err| {
            tracing::warn!("ignoring the settings in {}: {err}", path.display());
            Self::default()
        })
    }

    /// Reads `path`; a missing file gives the defaults, an unreadable one an error.
    pub(crate) fn read(path: &Path) -> std::io::Result<Self> {
        match std::fs::read(path) {
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(std::io::Error::other),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(err) => Err(err),
        }
    }

    /// Writes atomically: a crash mid-write leaves the previous file intact.
    #[cfg_attr(not(gui), allow(dead_code))]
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
    #[cfg_attr(not(gui), allow(dead_code))]
    pub(crate) fn remember(&mut self, path: &str) {
        self.recent.retain(|recent| recent != path);
        self.recent.insert(0, path.to_owned());
        self.recent.truncate(RECENT_LIMIT);
    }
}

/// The zoom levels and their steps (View > Zoom In/Out), kept with the theme.
#[cfg_attr(not(gui), allow(unused_imports))]
pub(crate) use tenon_kit::theme::{clamp_zoom, zoom_step};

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

    #[test]
    fn marks_for_several_refs() {
        let (a, b, c) = (
            "refs/heads/a".to_owned(),
            "refs/remotes/origin/b".to_owned(),
            "refs/heads/c".to_owned(),
        );
        let mut view = BranchView::default();
        view.toggle(BranchMark::Filtered, &c);
        view.toggle(BranchMark::Hidden, &a);
        view.show_only(&[a.clone(), b.clone()]);
        assert_eq!(view.filtered, [a.clone(), b.clone()]);
        assert!(view.hidden.is_empty());
        view.set_marks(BranchMark::Hidden, &[a.clone(), c.clone()], true);
        assert_eq!(view.hidden, [a.clone(), c.clone()]);
        assert_eq!(view.filtered, [b]);
        view.set_marks(BranchMark::Hidden, &[a.clone(), c.clone()], false);
        assert!(view.hidden.is_empty());
    }

    #[test]
    fn branch_marks_toggle_and_exclude_each_other() {
        let mut view = BranchView::default();
        view.toggle(BranchMark::Filtered, "refs/heads/a");
        view.toggle(BranchMark::Pinned, "refs/heads/a");
        assert!(view.has(BranchMark::Filtered, "refs/heads/a"));
        view.toggle(BranchMark::Hidden, "refs/heads/a");
        assert!(view.has(BranchMark::Hidden, "refs/heads/a"));
        assert!(!view.has(BranchMark::Filtered, "refs/heads/a"));
        assert!(view.has(BranchMark::Pinned, "refs/heads/a"));

        view.rename("refs/heads/a", "refs/heads/b");
        assert_eq!(view.pinned, ["refs/heads/b"]);
        view.toggle(BranchMark::Filtered, "refs/heads/gone");
        let (only, hidden) = view.log_tips(|r| r != "refs/heads/gone");
        assert!(only.is_empty());
        assert_eq!(hidden, ["refs/heads/b"]);

        view.toggle(BranchMark::Pinned, "refs/heads/b");
        view.toggle(BranchMark::Hidden, "refs/heads/b");
        view.toggle(BranchMark::Filtered, "refs/heads/gone");
        assert!(view.is_empty());
    }
}
