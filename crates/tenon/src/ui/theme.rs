//! Tenon's themes: the embedded `themes/tenon.json` (Tenon Light and Tenon Dark), the
//! user's Light/Dark/System preference, and the colors gpui-kit has no token for
//! (file status, diff, ref badges, graph lanes). See `docs/DESIGN.md`.

use gpui_kit::component::input::CursorBlink;
use gpui_kit::component::scroll::ScrollbarMode;
use gpui_kit::component::{ActiveTheme as _, Theme, ThemeMode, ThemeRegistry};
use gpui_kit::{App, Global, Hsla, Pixels, Window, WindowAppearance, px, rgba};

use crate::settings::ThemePreference;

const THEME_FILE: &str = include_str!("../../themes/tenon.json");
const LIGHT: &str = "Tenon Light";
const DARK: &str = "Tenon Dark";

/// The user's preference, kept so a change of the system appearance can be followed.
struct Preference(ThemePreference);

impl Global for Preference {}

/// Registers the Tenon themes and applies `preference`. Call once, after `gpui_kit::init`.
pub(crate) fn init(preference: ThemePreference, cx: &mut App) {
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

pub(crate) fn preference(cx: &App) -> ThemePreference {
    cx.try_global::<Preference>()
        .map_or(ThemePreference::System, |preference| preference.0)
}

/// Switches to `preference` now. `window` resolves "System" more reliably than the app.
pub(crate) fn set_preference(
    preference: ThemePreference,
    window: Option<&mut Window>,
    cx: &mut App,
) {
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

/// The UI font size of both Tenon themes (`font.size` in `themes/tenon.json`): one rem at
/// 100% zoom.
const UI_FONT_SIZE: f32 = 15.;

/// How long the caret blinks after the last keystroke, focus change or caret move.
const CARET_BLINK_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);

/// The window's zoom, 1 = 100%.
struct Zoom(f32);

impl Global for Zoom {}

/// The current zoom, 1 = 100%.
pub(crate) fn zoom(cx: &App) -> f32 {
    cx.try_global::<Zoom>().map_or(1., |zoom| zoom.0)
}

/// Zooms the whole window: the rem size (which nearly every size is given in) and the code
/// font follow it.
pub(crate) fn set_zoom(zoom: f32, cx: &mut App) {
    cx.set_global(Zoom(zoom));
    apply_font_sizes(cx);
    cx.refresh_windows();
}

/// `size` pixels at 100%, zoomed; for the few APIs that take pixels instead of rems.
pub(crate) fn zoomed(size: f32, cx: &App) -> Pixels {
    px(size * zoom(cx))
}

/// Sets the UI font size (the rem) from the zoom, the monospaced font size from the
/// preferences and the zoom, always-visible scrollbars, the caret's blink and where
/// notifications go; switching the theme resets them.
pub(crate) fn apply_font_sizes(cx: &mut App) {
    let zoom = zoom(cx);
    let ui = px(UI_FONT_SIZE * zoom);
    // gpui-kit's diff draws its text at `rem * mono_font_size / 16`, so it follows the zoom
    // through the rem already; this makes it exactly the preferred size times the zoom.
    let code_size = super::diff_settings::get(cx).code_font_size.clamp(9, 24) as f32;
    let code = px(code_size * 16. / UI_FONT_SIZE);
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

/// Call when the window's appearance changes; follows it if the preference is "System".
pub(crate) fn appearance_changed(window: &mut Window, cx: &mut App) {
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

/// Colors Tenon needs beyond gpui-kit's tokens, for the active mode.
#[derive(Debug, Clone, Copy)]
pub(crate) struct TenonColors {
    pub(crate) added: Hsla,
    pub(crate) modified: Hsla,
    pub(crate) deleted: Hsla,
    pub(crate) renamed: Hsla,
    pub(crate) conflict: Hsla,
    pub(crate) untracked: Hsla,
    /// The filled HEAD ref badge, under `primary_foreground` (white): darker than `primary` so
    /// its `text_xs` label stays above 6.5:1.
    pub(crate) head_badge: Hsla,
    /// The other ref badges' colors by kind (branches and remote branches, tags, stashes):
    /// the label in this color on a tint of it, see [`Self::badge`].
    pub(crate) branch_badge: Hsla,
    pub(crate) tag_badge: Hsla,
    pub(crate) stash_badge: Hsla,
    dark: bool,
    /// Commit graph lane colors, indexed by lane color mod 8.
    pub(crate) lanes: [Hsla; 8],
}

impl TenonColors {
    pub(crate) fn get(cx: &App) -> Self {
        if cx.theme().is_dark() {
            Self::dark()
        } else {
            Self::light()
        }
    }

    /// A ref badge's label, fill and border for its kind's color: a translucent tint, so the
    /// pill reads the same on a plain, hovered or selected row.
    pub(crate) fn badge(&self, base: Hsla) -> (Hsla, Hsla, Hsla) {
        let fill = if self.dark { 0.16 } else { 0.1 };
        (base, base.opacity(fill), base.opacity(0.38))
    }

    pub(crate) fn lane(&self, index: usize) -> Hsla {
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
