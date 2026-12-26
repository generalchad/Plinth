//! A background tint taken from the wallpaper (ROADMAP F-91, D37).

use std::borrow::Cow;

use super::palette::{DARK_TINT, LIGHT_TINT};
use super::{Color, Theme};

/// The least contrast between small text and what is behind it.
/// https://www.w3.org/TR/WCAG21/#contrast-minimum
const MIN_CONTRAST: f32 = 4.5;

/// How much of the plain tint is in a softened one at least, in 255ths.
const LEAST_PLAIN: u8 = 128;

impl Theme {
    /// This look with its tint taken from the wallpaper, when it asks for one.
    /// `wallpaper` gives the average color of the wallpaper under the space;
    /// it is asked only then, and without an answer the look keeps the tint it
    /// would have otherwise.
    pub fn tinted(
        &self,
        system_dark: bool,
        wallpaper: impl FnOnce() -> Option<Color>,
    ) -> Cow<'_, Theme> {
        if !self.tint_from_wallpaper {
            return Cow::Borrowed(self);
        }
        let Some(average) = wallpaper() else {
            return Cow::Borrowed(self);
        };
        let text = self.palette(system_dark).item_text;
        Cow::Owned(Theme {
            custom_colors: true,
            tint: softened(average, text),
            text,
            ..self.clone()
        })
    }
}

/// `average` mixed with the plain dark or light tint, whichever `text` reads
/// on, half and half or with as much more of it as the text needs.
fn softened(average: Color, text: Color) -> Color {
    let plain = if text.luminance() > 0.5 {
        DARK_TINT
    } else {
        LIGHT_TINT
    };
    (LEAST_PLAIN..=255)
        .map(|weight| average.mix_rgb(plain, weight))
        .find(|tint| contrast(*tint, text) >= MIN_CONTRAST)
        .unwrap_or(plain)
}

/// https://www.w3.org/TR/WCAG21/#dfn-contrast-ratio
fn contrast(a: Color, b: Color) -> f32 {
    let (a, b) = (a.luminance() + 0.05, b.luminance() + 0.05);
    a.max(b) / a.min(b)
}

#[cfg(test)]
mod tests {
    use super::super::ThemeMode;
    use super::*;

    const SEA: Color = Color::rgb(30, 90, 170);

    fn from_wallpaper() -> Theme {
        Theme {
            tint_from_wallpaper: true,
            ..Theme::default()
        }
    }

    #[test]
    fn only_a_look_that_follows_the_wallpaper_asks_for_it() {
        let plain = Theme::default();
        let tinted = plain.tinted(true, || panic!("no wallpaper is needed"));
        assert_eq!(tinted.palette(true), plain.palette(true));
        let look = from_wallpaper();
        assert_eq!(
            look.tinted(true, || None).palette(true),
            plain.palette(true),
            "an unreadable wallpaper leaves the look as it was"
        );
    }

    #[test]
    fn the_tint_is_the_wallpapers_and_the_rest_of_the_look_stays() {
        let look = from_wallpaper();
        for dark in [true, false] {
            let (plain, tinted) = (
                look.palette(dark),
                look.tinted(dark, || Some(SEA)).palette(dark),
            );
            assert!(tinted.tint.b > tinted.tint.r, "blue: {:?}", tinted.tint);
            assert_eq!(tinted.tint.a, plain.tint.a, "as strong as the look says");
            assert_eq!(tinted.item_text, plain.item_text);
            assert_eq!(tinted.border, plain.border);
        }
    }

    #[test]
    fn text_reads_on_any_wallpaper() {
        let cream = Color::rgb(240, 230, 200);
        let looks = [
            from_wallpaper(),
            Theme {
                mode: ThemeMode::Dark,
                custom_colors: true,
                text: cream,
                ..from_wallpaper()
            },
            Theme {
                mode: ThemeMode::Dark,
                custom_colors: true,
                text: Color::rgb(10, 10, 60),
                ..from_wallpaper()
            },
        ];
        for look in looks {
            for average in [
                Color::rgb(0, 0, 0),
                Color::rgb(255, 255, 255),
                Color::rgb(128, 128, 128),
                Color::rgb(255, 230, 0),
                SEA,
            ] {
                for dark in [true, false] {
                    let palette = look.tinted(dark, || Some(average)).palette(dark);
                    let ratio = contrast(palette.tint, palette.item_text);
                    assert!(ratio >= MIN_CONTRAST, "{average:?} {ratio} {palette:?}");
                }
            }
        }
    }
}
