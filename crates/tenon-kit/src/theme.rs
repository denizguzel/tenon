//! Tenon's themes: the embedded `themes/tenon.json` (Tenon Light and Tenon Dark), the
//! user's Light/Dark/System preference, the window's zoom and font sizes, and the colors
//! gpui-kit has no token for (file status, diff, ref badges, graph lanes). See
//! `docs/DESIGN.md`.
//!
//! Call [`init`] once after `gpui_kit::init`, then [`set_zoom`] and
//! [`set_code_font_size`] with the saved values, and [`appearance_changed`] whenever the
//! window's appearance changes.

use gpui_kit::component::input::CursorBlink;
use gpui_kit::component::scroll::ScrollbarMode;
use gpui_kit::component::{ActiveTheme as _, Theme, ThemeMode, ThemeRegistry};
use gpui_kit::{App, Global, Hsla, Pixels, Window, WindowAppearance, px, rgba};
use serde::{Deserialize, Serialize};

const THEME_FILE: &str = include_str!("../themes/tenon.json");
const LIGHT: &str = "Tenon Light";
const DARK: &str = "Tenon Dark";

/// Light, dark, or whatever the operating system uses. Saved in Tenon's settings as
/// `"light"`, `"dark"` or `"system"`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemePreference {
    Light,
    Dark,
    #[default]
    System,
}

/// The user's preference, kept so a change of the system appearance can be followed.
struct Preference(ThemePreference);

impl Global for Preference {}

/// Registers the Tenon themes and applies `preference`. Call once, after `gpui_kit::init`.
pub fn init(preference: ThemePreference, cx: &mut App) {
    let registry = ThemeRegistry::global_mut(cx);
    if let Err(err) = registry.load_themes_from_str(THEME_FILE) {
        tracing::error!("the embedded theme file is invalid: {err:#}");
    }
    let themes = ThemeRegistry::global(cx).themes();
    let light = themes.get(LIGHT).cloned();
    let dark = themes.get(DARK).cloned();
    Theme::update(cx, |theme| {
        if let Some(light) = light {
            theme.light_theme = light;
        }
        if let Some(dark) = dark {
            theme.dark_theme = dark;
        }
    });
    set_preference(preference, None, cx);
}

/// The preference last set, [`ThemePreference::System`] before [`init`].
pub fn preference(cx: &App) -> ThemePreference {
    cx.try_global::<Preference>()
        .map_or(ThemePreference::System, |preference| preference.0)
}

/// Switches to `preference` now. `window` resolves "System" more reliably than the app.
pub fn set_preference(preference: ThemePreference, window: Option<&mut Window>, cx: &mut App) {
    cx.set_global(Preference(preference));
    let mode = match preference {
        ThemePreference::Light => ThemeMode::Light,
        ThemePreference::Dark => ThemeMode::Dark,
        ThemePreference::System => {
            let appearance = window
                .as_ref()
                .map_or_else(|| cx.window_appearance(), |window| window.appearance());
            mode_for(appearance)
        }
    };
    Theme::change(mode, None, cx);
    apply_font_sizes(cx);
}

/// Call when the window's appearance changes; follows it if the preference is "System".
pub fn appearance_changed(window: &mut Window, cx: &mut App) {
    if preference(cx) == ThemePreference::System {
        let mode = mode_for(window.appearance());
        if cx.theme().mode != mode {
            Theme::change(mode, None, cx);
            apply_font_sizes(cx);
        }
    }
}

fn mode_for(appearance: WindowAppearance) -> ThemeMode {
    match appearance {
        WindowAppearance::Dark | WindowAppearance::VibrantDark => ThemeMode::Dark,
        WindowAppearance::Light | WindowAppearance::VibrantLight => ThemeMode::Light,
    }
}

/// The UI font size of both Tenon themes (`font.size` in `themes/tenon.json`): one rem at
/// 100% zoom.
pub const UI_FONT_SIZE: f32 = 15.;

/// The code font size in pixels at 100% zoom until [`set_code_font_size`] is called.
pub const DEFAULT_CODE_FONT_SIZE: u32 = 13;

/// The smallest and largest code font size [`set_code_font_size`] accepts.
pub const CODE_FONT_SIZE_RANGE: (u32, u32) = (9, 24);

/// How long the caret blinks after the last keystroke, focus change or caret move.
const CARET_BLINK_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);

/// The window's zoom, 1 = 100%.
struct Zoom(f32);

impl Global for Zoom {}

/// The code font size at 100% zoom, in pixels.
struct CodeFontSize(u32);

impl Global for CodeFontSize {}

/// The zoom levels Zoom In and Zoom Out step through, as in a browser.
pub const ZOOM_LEVELS: [f32; 11] = [0.67, 0.75, 0.8, 0.9, 1., 1.1, 1.25, 1.5, 1.75, 2., 2.5];

/// The next zoom level in `direction` (+1 in, -1 out) from `current`, which need not be
/// one of the levels; stays put at either end.
pub fn zoom_step(current: f32, direction: i32) -> f32 {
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

/// A zoom read from a settings file, kept within the levels' range.
pub fn clamp_zoom(zoom: f32) -> f32 {
    if zoom.is_finite() {
        zoom.clamp(ZOOM_LEVELS[0], ZOOM_LEVELS[ZOOM_LEVELS.len() - 1])
    } else {
        1.
    }
}

/// The current zoom, 1 = 100%.
pub fn zoom(cx: &App) -> f32 {
    cx.try_global::<Zoom>().map_or(1., |zoom| zoom.0)
}

/// Zooms the whole window: the rem size (which nearly every size is given in) and the code
/// font follow it.
pub fn set_zoom(zoom: f32, cx: &mut App) {
    cx.set_global(Zoom(zoom));
    apply_font_sizes(cx);
    cx.refresh_windows();
}

/// `size` pixels at 100%, zoomed; for the few APIs that take pixels instead of rems.
pub fn zoomed(size: f32, cx: &App) -> Pixels {
    px(size * zoom(cx))
}

/// The code font size at 100% zoom, in pixels.
pub fn code_font_size(cx: &App) -> u32 {
    cx.try_global::<CodeFontSize>()
        .map_or(DEFAULT_CODE_FONT_SIZE, |size| size.0)
}

/// Sets the code font size at 100% zoom (kept within [`CODE_FONT_SIZE_RANGE`]) and applies
/// it.
pub fn set_code_font_size(size: u32, cx: &mut App) {
    let size = size.clamp(CODE_FONT_SIZE_RANGE.0, CODE_FONT_SIZE_RANGE.1);
    cx.set_global(CodeFontSize(size));
    apply_font_sizes(cx);
}

/// Sets the UI font size (the rem) from the zoom, the monospaced font size from
/// [`code_font_size`] and the zoom, always-visible scrollbars, the caret's blink and where
/// notifications go; switching the theme resets them, so [`set_preference`] and
/// [`appearance_changed`] call it again.
pub fn apply_font_sizes(cx: &mut App) {
    let zoom = zoom(cx);
    let ui = px(UI_FONT_SIZE * zoom);
    // gpui-kit's diff draws its text at `rem * mono_font_size / 16`, so it follows the zoom
    // through the rem already; this makes it exactly the preferred size times the zoom.
    let code = px(code_font_size(cx) as f32 * 16. / UI_FONT_SIZE);
    if cx.theme().font_size != ui || cx.theme().mono_font_size != code {
        Theme::update(cx, |theme| {
            theme.font_size = ui;
            theme.mono_font_size = code;
        });
    }
    // Scrollbars stay visible; the kit fades them out after scrolling.
    if cx.theme().scrollbar_mode != ScrollbarMode::Always {
        Theme::update(cx, |theme| theme.scrollbar_mode = ScrollbarMode::Always);
    }
    // The caret stops blinking, and stays visible, after a few seconds without typing, as
    // Windows does by default. Every blink redraws the window, and the kit keeps the blink
    // timer running while the window is in the background, so a focused field redrew an
    // idle window twice a second.
    let blink = CursorBlink::default().with_idle_timeout(CARET_BLINK_TIMEOUT);
    if cx.theme().cursor_blink != blink {
        Theme::update(cx, |theme| theme.cursor_blink = blink);
    }
    // Notifications at the bottom right, just above the status bar, out of the way of
    // the toolbar and the tabs.
    let bottom = px(36. * zoom);
    let notifications = &cx.theme().notification;
    let width = px(420. * zoom);
    if notifications.placement != gpui_kit::Anchor::BottomRight
        || notifications.margins.bottom != bottom
        || notifications.width != width
    {
        Theme::update(cx, |theme| {
            theme.notification.placement = gpui_kit::Anchor::BottomRight;
            theme.notification.margins.bottom = bottom;
            theme.notification.width = width;
        });
    }
}

/// Colors Tenon needs beyond gpui-kit's tokens, for the active mode.
#[derive(Debug, Clone, Copy)]
pub struct TenonColors {
    pub added: Hsla,
    pub modified: Hsla,
    pub deleted: Hsla,
    pub renamed: Hsla,
    pub conflict: Hsla,
    pub untracked: Hsla,
    /// The filled HEAD ref badge, under `primary_foreground` (white): darker than `primary` so
    /// its `text_xs` label stays above 6.5:1.
    pub head_badge: Hsla,
    /// The other ref badges' colors by kind (branches and remote branches, tags, stashes):
    /// the label in this color on a tint of it, see [`Self::badge`].
    pub branch_badge: Hsla,
    pub tag_badge: Hsla,
    pub stash_badge: Hsla,
    /// A neutral fill that shows on every surface, popovers and cards included: tracks,
    /// code blocks, quiet badges and chips. The foreground at a low alpha, because the
    /// dark theme's `muted` is the same color as `popover` and `secondary`, so a `muted`
    /// fill vanishes inside a dialog, a menu or a toast.
    pub well: Hsla,
    /// A fainter neutral band at a dialog's or the palette's foot, visible on `popover` in
    /// both modes (`docs/DESIGN.md` section 7).
    pub band: Hsla,
    /// Diff backgrounds (`docs/DESIGN.md` section 5, Diff): alpha tints of the status
    /// colors, so they sit on the background and under the selection.
    pub diff_added_line: Hsla,
    pub diff_added_word: Hsla,
    pub diff_removed_line: Hsla,
    pub diff_removed_word: Hsla,
    pub diff_modified_line: Hsla,
    pub diff_modified_word: Hsla,
    pub diff_conflict_line: Hsla,
    dark: bool,
    /// Commit graph lane colors, indexed by lane color mod 8.
    pub lanes: [Hsla; 8],
}

impl TenonColors {
    pub fn get(cx: &App) -> Self {
        Self::of(cx.theme())
    }

    /// The colors for `theme`'s mode, where only the theme is at hand.
    pub fn of(theme: &Theme) -> Self {
        if theme.is_dark() {
            Self::dark()
        } else {
            Self::light()
        }
    }

    /// A ref badge's label, fill and border for its kind's color: a translucent tint, so the
    /// pill reads the same on a plain, hovered or selected row.
    pub fn badge(&self, base: Hsla) -> (Hsla, Hsla, Hsla) {
        let fill = if self.dark { 0.16 } else { 0.1 };
        (base, base.opacity(fill), base.opacity(0.38))
    }

    pub fn lane(&self, index: usize) -> Hsla {
        self.lanes[index % self.lanes.len()]
    }

    // The token tables of `docs/DESIGN.md`, section 5.
    fn light() -> Self {
        Self {
            added: color(0x2d8a50ff),
            modified: color(0x986c08ff),
            deleted: color(0xc9463fff),
            renamed: color(0x19808fff),
            conflict: color(0xc2621bff),
            untracked: color(0x5a5c65ff),
            head_badge: color(0x0d665cff),
            branch_badge: color(0x1f55c2ff),
            tag_badge: color(0x7f5a05ff),
            stash_badge: color(0x6943b0ff),
            well: color(0x1d1e2212),
            band: color(0x1d1e2208),
            diff_added_line: color(0x2d8a501a),
            diff_added_word: color(0x2d8a5040),
            diff_removed_line: color(0xc9463f17),
            diff_removed_word: color(0xc9463f3d),
            diff_modified_line: color(0x986c081a),
            diff_modified_word: color(0x986c0840),
            diff_conflict_line: color(0xc2621b1a),
            dark: false,
            lanes: [
                color(0x0f7a6fff),
                color(0x2f6bdeff),
                color(0x986c08ff),
                color(0x7b56c2ff),
                color(0x2d8a50ff),
                color(0xc9463fff),
                color(0xc2621bff),
                color(0xb8508aff),
            ],
        }
    }

    fn dark() -> Self {
        Self {
            added: color(0x6fbf8bff),
            modified: color(0xd9b15cff),
            deleted: color(0xe07a75ff),
            renamed: color(0x5fb8c2ff),
            conflict: color(0xe0915aff),
            untracked: color(0xaeb0b8ff),
            head_badge: color(0x0d665cff),
            branch_badge: color(0x8db1f7ff),
            tag_badge: color(0xdcb565ff),
            stash_badge: color(0xb39ae2ff),
            well: color(0xdfe0e40f),
            band: color(0xdfe0e40d),
            diff_added_line: color(0x6fbf8b1f),
            diff_added_word: color(0x6fbf8b47),
            diff_removed_line: color(0xe07a751f),
            diff_removed_word: color(0xe07a754d),
            diff_modified_line: color(0xd9b15c1f),
            diff_modified_word: color(0xd9b15c47),
            diff_conflict_line: color(0xe0915a1f),
            dark: true,
            lanes: [
                color(0x3cc2b0ff),
                color(0x6ea0f5ff),
                color(0xd9b15cff),
                color(0xa78bdbff),
                color(0x6fbf8bff),
                color(0xe07a75ff),
                color(0xe0915aff),
                color(0xd488b0ff),
            ],
        }
    }
}

fn color(hex: u32) -> Hsla {
    rgba(hex).into()
}

#[cfg(test)]
mod tests {
    use super::{ThemePreference, clamp_zoom, zoom_step};

    #[test]
    fn zoom_steps() {
        assert_eq!(zoom_step(1., 1), 1.1);
        assert_eq!(zoom_step(1., -1), 0.9);
        assert_eq!(zoom_step(1.2, 1), 1.25);
        assert_eq!(zoom_step(1.2, -1), 1.1);
        assert_eq!(zoom_step(2.5, 1), 2.5);
        assert_eq!(zoom_step(0.67, -1), 0.67);
        assert_eq!(clamp_zoom(f32::NAN), 1.);
        assert_eq!(clamp_zoom(9.), 2.5);
    }

    #[test]
    fn theme_files_parse() {
        let themes: serde_json::Value =
            serde_json::from_str(super::THEME_FILE).expect("valid JSON");
        let names: Vec<&str> = themes["themes"]
            .as_array()
            .expect("a list of themes")
            .iter()
            .filter_map(|theme| theme["name"].as_str())
            .collect();
        assert_eq!(names, [super::LIGHT, super::DARK]);
        assert_eq!(
            serde_json::to_string(&ThemePreference::System).expect("serializes"),
            "\"system\""
        );
    }
}
