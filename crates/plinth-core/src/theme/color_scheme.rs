//! Colour schemes (ROADMAP D46): the colour subset of a `Theme`, saved and
//! loaded without touching layout, backdrop, or chrome settings.

use serde::{Deserialize, Serialize};

use crate::lenient::known_or_default;

use super::{BorderSource, Color, MARQUEE_COLOR_DEFAULT, Theme, palette};

/// The colour fields of a [`Theme`] that a `.plinth-colors.toml` pack holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ColorScheme {
    pub tint: Color,
    pub text: Color,
    pub marquee_color: Color,
    pub border_color: Color,
    #[serde(deserialize_with = "known_or_default")]
    pub border_source: BorderSource,
    pub use_accent: bool,
}

impl Default for ColorScheme {
    fn default() -> Self {
        Self {
            tint: palette::DARK_TINT,
            text: palette::DARK_TEXT,
            marquee_color: MARQUEE_COLOR_DEFAULT,
            border_color: Color::rgb(255, 255, 255),
            border_source: BorderSource::Mode,
            use_accent: false,
        }
    }
}

impl Theme {
    /// Extracts this theme's colour fields as a [`ColorScheme`].
    pub fn colors(&self) -> ColorScheme {
        ColorScheme {
            tint: self.tint,
            text: self.text,
            marquee_color: self.marquee_color,
            border_color: self.border_color,
            border_source: self.border_source,
            use_accent: self.use_accent,
        }
    }

    /// Returns a copy of this theme with `scheme`'s colours applied (normalized
    /// to opaque alpha) and `custom_colors` turned on, leaving every other
    /// field unchanged.
    pub fn with_colors(&self, scheme: &ColorScheme) -> Self {
        let mut next = self.clone();
        next.tint = scheme.tint.with_alpha(255);
        next.text = scheme.text.with_alpha(255);
        next.marquee_color = scheme.marquee_color.with_alpha(255);
        next.border_color = scheme.border_color.with_alpha(255);
        next.border_source = scheme.border_source;
        next.use_accent = scheme.use_accent;
        next.custom_colors = true;
        next
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{Backdrop, Preset, ThemeMode};

    #[test]
    fn default_matches_theme_default_colors() {
        assert_eq!(ColorScheme::default(), Theme::default().colors());
    }

    #[test]
    fn with_colors_round_trips_and_leaves_other_fields_unchanged() {
        let base = Theme {
            mode: ThemeMode::Light,
            ui_mode: ThemeMode::Dark,
            backdrop: Backdrop::Solid,
            corner_radius: 16,
            tint_opacity: 75,
            title_shading: 55,
            icon_size: 125,
            preset: Preset::Spacious,
            custom_colors: false,
            ..Theme::default()
        };
        let scheme = ColorScheme {
            tint: Color::rgb(0x12, 0x34, 0x56),
            text: Color::rgb(0xFE, 0xDC, 0xBA),
            marquee_color: Color::rgb(0x22, 0x88, 0x44),
            border_color: Color::rgb(0x99, 0x66, 0x33),
            border_source: BorderSource::Custom,
            use_accent: true,
        };

        let applied = base.with_colors(&scheme);
        assert!(applied.custom_colors);
        assert_eq!(applied.colors(), scheme);

        let mut expected = base.clone();
        expected.tint = scheme.tint;
        expected.text = scheme.text;
        expected.marquee_color = scheme.marquee_color;
        expected.border_color = scheme.border_color;
        expected.border_source = scheme.border_source;
        expected.use_accent = scheme.use_accent;
        expected.custom_colors = true;
        assert_eq!(applied, expected);
    }

    #[test]
    fn serde_round_trips_defaults_missing_and_falls_back_on_unknown_border_source() {
        let empty: ColorScheme = toml::from_str("").unwrap();
        assert_eq!(empty, ColorScheme::default());

        let scheme = ColorScheme {
            tint: Color::rgb(0x10, 0x20, 0x30),
            text: Color::rgb(0xEE, 0xDD, 0xCC),
            marquee_color: Color::rgb(0x40, 0x50, 0x60),
            border_color: Color::rgb(0x70, 0x80, 0x90),
            border_source: BorderSource::Custom,
            use_accent: true,
        };
        let text = toml::to_string(&scheme).unwrap();
        let parsed: ColorScheme = toml::from_str(&text).unwrap();
        assert_eq!(parsed, scheme);

        let unknown: ColorScheme = toml::from_str("border_source = \"rainbow\"\n").unwrap();
        assert_eq!(unknown.border_source, BorderSource::Mode);
    }

    #[test]
    fn with_colors_normalizes_transparent_alphas_to_opaque() {
        let scheme = ColorScheme {
            tint: Color::rgba(0x10, 0x20, 0x30, 0),
            text: Color::rgba(0xEE, 0xDD, 0xCC, 0),
            marquee_color: Color::rgba(0x40, 0x50, 0x60, 0),
            border_color: Color::rgba(0x70, 0x80, 0x90, 0),
            border_source: BorderSource::Custom,
            use_accent: false,
        };
        let applied = Theme::default().with_colors(&scheme);
        assert_eq!(applied.tint.a, 255);
        assert_eq!(applied.text.a, 255);
        assert_eq!(applied.marquee_color.a, 255);
        assert_eq!(applied.border_color.a, 255);
    }
}
