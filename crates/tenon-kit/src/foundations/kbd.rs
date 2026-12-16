//! `Kbd`: a shortcut hint drawn as key caps, one per part of "Ctrl+Shift+M".

use gpui_kit::component::{ActiveTheme as _, h_flex};
use gpui_kit::{
    App, IntoElement, ParentElement as _, RenderOnce, SharedString, Styled as _, Window, div,
};

use super::tokens::{height, stroke};

/// Splits a shortcut at its `+` signs: `"Ctrl+Shift+M"` gives `["Ctrl", "Shift", "M"]`. A
/// trailing `+` is the key itself (`"Ctrl++"`, `"+"`); empty parts are dropped.
pub fn parse_shortcut(shortcut: &str) -> Vec<String> {
    let shortcut = shortcut.trim();
    let (head, plus) = match shortcut.strip_suffix('+') {
        Some(head) => (head.strip_suffix('+').unwrap_or(head), true),
        None => (shortcut, false),
    };
    let mut keys: Vec<String> = head
        .split('+')
        .map(str::trim)
        .filter(|key| !key.is_empty())
        .map(str::to_owned)
        .collect();
    if plus {
        keys.push("+".to_owned());
    }
    keys
}

/// A shortcut as key caps: each part of the string on a small bordered cap.
#[derive(Debug, IntoElement)]
pub struct Kbd {
    keys: Vec<String>,
}

impl Kbd {
    /// From a shortcut string such as `"Ctrl+Shift+M"` or `"Esc"` (see [`parse_shortcut`]).
    /// The caller writes it for the platform (`Cmd` on macOS).
    pub fn new(shortcut: &str) -> Self {
        Self {
            keys: parse_shortcut(shortcut),
        }
    }
}

impl RenderOnce for Kbd {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let (border, muted, radius) = (theme.border, theme.muted_foreground, theme.radius);
        h_flex()
            .flex_none()
            .gap_0p5()
            .items_center()
            .children(self.keys.into_iter().map(move |key| {
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .h(height::BADGE)
                    .min_w(height::BADGE)
                    .px_1()
                    .rounded(radius)
                    .border_1()
                    .border_b(stroke::MARKER)
                    .border_color(border)
                    .text_xs()
                    .text_color(muted)
                    .child(SharedString::from(key))
            }))
    }
}

#[cfg(test)]
mod tests {
    use super::parse_shortcut;

    #[test]
    fn parts() {
        assert_eq!(parse_shortcut("Ctrl+Shift+M"), ["Ctrl", "Shift", "M"]);
        assert_eq!(parse_shortcut("Esc"), ["Esc"]);
        assert_eq!(parse_shortcut(" Ctrl + K "), ["Ctrl", "K"]);
        assert_eq!(parse_shortcut("Ctrl++"), ["Ctrl", "+"]);
        assert_eq!(parse_shortcut("+"), ["+"]);
        assert!(parse_shortcut("").is_empty());
    }
}
