//! Picking a readable text color over a fill.

use gpui_kit::Hsla;

/// The WCAG relative luminance of `color`.
fn luminance(color: Hsla) -> f32 {
    let rgb = color.to_rgb();
    let linear = |c: f32| {
        if c <= 0.040_45 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(rgb.r) + 0.7152 * linear(rgb.g) + 0.0722 * linear(rgb.b)
}

/// The WCAG contrast ratio of two colors (1 to 21).
pub fn contrast_ratio(a: Hsla, b: Hsla) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    let (light, dark) = if a > b { (a, b) } else { (b, a) };
    (light + 0.05) / (dark + 0.05)
}

/// Whichever of `light` and `dark` reads better on `fill`: a group chip's name on its color.
pub fn readable_on(fill: Hsla, light: Hsla, dark: Hsla) -> Hsla {
    if contrast_ratio(fill, dark) >= contrast_ratio(fill, light) {
        dark
    } else {
        light
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::{black, white};

    #[test]
    fn black_and_white_are_the_extremes() {
        assert!((contrast_ratio(black(), white()) - 21.).abs() < 0.01);
        assert!((contrast_ratio(white(), white()) - 1.).abs() < 0.01);
    }

    #[test]
    fn dark_text_on_light_fills_and_the_other_way() {
        let (light, dark) = (white(), black());
        assert_eq!(
            readable_on(gpui_kit::hsla(0.15, 0.9, 0.7, 1.), light, dark),
            dark
        );
        assert_eq!(
            readable_on(gpui_kit::hsla(0.6, 0.8, 0.25, 1.), light, dark),
            light
        );
    }
}
