//! Icon tint (ROADMAP F-80, D37): item icons drawn in shades of one color.

use serde::{Deserialize, Serialize};

use super::{Color, Hsv, Theme};

/// How strongly the shades cover the icons' own colors, in percent. None at
/// all is `IconTint::Off`.
pub const ICON_TINT_STRENGTH_RANGE: (u8, u8) = (10, 100);
pub const ICON_TINT_STRENGTH_DEFAULT: u8 = 100;

/// The color a space's item icons are drawn in shades of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IconTint {
    /// None: icons keep their own colors.
    #[default]
    Off,
    /// `Theme::icon_tint_color`.
    Color,
    /// The wallpaper's color on the monitor the space is on.
    FromWallpaper,
}

/// What an icon is shaded with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct IconShade {
    pub color: Color,
    /// How much of the shades shows over the icon's own colors, in percent.
    pub strength: u8,
}

impl IconShade {
    /// The red, green, and blue at each lightness an icon's pixel can have:
    /// black, up to the color itself halfway, up to white. An icon keeps its
    /// dark and light parts that way, and only its hues go.
    pub fn ramp(self) -> [[u8; 3]; 256] {
        std::array::from_fn(|lightness| {
            [self.color.r, self.color.g, self.color.b].map(|channel| {
                let (lightness, channel) = (lightness as u32, u32::from(channel));
                let shade = if lightness < 128 {
                    channel * lightness / 128
                } else {
                    channel + (255 - channel) * (lightness - 128) / 127
                };
                shade as u8
            })
        })
    }
}

impl Theme {
    /// What to shade this look's item icons with, if anything. `wallpaper`
    /// gives the average color of the wallpaper there; it is asked only when
    /// the tint follows it, and without an answer icons keep their own colors.
    pub fn icon_shade(&self, wallpaper: impl FnOnce() -> Option<Color>) -> Option<IconShade> {
        let color = match self.icon_tint {
            IconTint::Off => return None,
            IconTint::Color => self.icon_tint_color,
            IconTint::FromWallpaper => vivid(wallpaper()?),
        };
        Some(IconShade {
            color: color.with_alpha(255),
            strength: self.icon_tint_strength,
        })
    }
}

/// `average` made fit to shade icons with. Averaging a picture dulls its
/// colors, and a night sky's average is nearly black, which would leave every
/// icon a dark blot. Gray stays gray.
fn vivid(average: Color) -> Color {
    let Hsv { h, s, v } = average.to_hsv();
    Hsv {
        h,
        s: (s * 1.5).min(1.0),
        v: v.clamp(0.55, 0.9),
    }
    .to_color(255)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shades_run_from_black_through_the_color_to_white() {
        let ramp = IconShade {
            color: Color::rgb(200, 100, 0),
            strength: 100,
        }
        .ramp();
        assert_eq!(ramp[0], [0, 0, 0]);
        assert_eq!(ramp[128], [200, 100, 0]);
        assert_eq!(ramp[255], [255, 255, 255]);
        for channel in 0..3 {
            assert!(
                ramp.windows(2)
                    .all(|pair| pair[0][channel] <= pair[1][channel]),
                "a lighter pixel never gets a darker shade"
            );
        }
    }

    #[test]
    fn only_a_wallpaper_tint_asks_for_the_wallpaper() {
        let theme = |icon_tint| Theme {
            icon_tint,
            icon_tint_color: Color::rgb(1, 2, 3),
            icon_tint_strength: 40,
            ..Theme::default()
        };
        let unasked = || panic!("no wallpaper is needed");
        assert_eq!(Theme::default().icon_shade(unasked), None);
        assert_eq!(
            theme(IconTint::Color).icon_shade(unasked),
            Some(IconShade {
                color: Color::rgb(1, 2, 3),
                strength: 40,
            })
        );
        let wallpaper = theme(IconTint::FromWallpaper);
        assert_eq!(wallpaper.icon_shade(|| None), None);
        assert!(
            wallpaper
                .icon_shade(|| Some(Color::rgb(90, 120, 90)))
                .is_some()
        );
    }

    #[test]
    fn a_wallpapers_color_is_livened_but_keeps_its_hue() {
        let night = Color::rgb(10, 12, 24);
        let (before, after) = (night.to_hsv(), vivid(night).to_hsv());
        assert!((before.h - after.h).abs() < 2.0, "{before:?} {after:?}");
        assert!(after.s > before.s && after.v > 0.5, "{after:?}");
        let gray = vivid(Color::rgb(20, 20, 20));
        assert!(gray.r == gray.g && gray.g == gray.b, "{gray:?}");
        let snow = vivid(Color::rgb(250, 250, 255)).to_hsv();
        assert!(snow.v <= 0.91, "white would wash the icons out: {snow:?}");
    }
}
