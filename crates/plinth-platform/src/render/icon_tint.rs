//! Shades an icon's pixels in one color (ROADMAP D37).

use plinth_core::IconShade;
use plinth_core::theme::percent_to_alpha;

use super::Icon;

/// `icon` in the shades of `shade`, its transparency unchanged.
pub(crate) fn shaded(icon: &Icon, shade: IconShade) -> Icon {
    let ramp = shade.ramp();
    let weight = u32::from(percent_to_alpha(shade.strength));
    let mut pixels: Box<[u8]> = icon.pixels().into();
    for pixel in pixels.as_chunks_mut::<4>().0 {
        let [b, g, r, a] = pixel.map(u32::from);
        if a == 0 {
            continue;
        }
        // The eye's weights for red, green, and blue (Rec. 709), in 256ths.
        let lightness = (r * 54 + g * 183 + b * 19) / 256;
        // The pixels are premultiplied and the shades are not.
        let shade = ramp[(lightness * 255 / a).min(255) as usize];
        for (channel, shade) in pixel.iter_mut().zip([shade[2], shade[1], shade[0]]) {
            let shade = u32::from(shade) * a / 255;
            *channel = ((u32::from(*channel) * (255 - weight) + shade * weight + 127) / 255) as u8;
        }
    }
    Icon::new(icon.width(), icon.height(), pixels)
}

#[cfg(test)]
mod tests {
    use plinth_core::Color;

    use super::*;

    const RED: Color = Color::rgb(200, 0, 0);

    fn shade_of(pixel: [u8; 4], strength: u8) -> [u8; 4] {
        let shade = IconShade {
            color: RED,
            strength,
        };
        shaded(&Icon::new(1, 1, pixel.into()), shade)
            .pixels()
            .try_into()
            .unwrap()
    }

    #[test]
    fn black_and_white_stay_and_the_middle_takes_the_color() {
        assert_eq!(shade_of([0, 0, 0, 255], 100), [0, 0, 0, 255]);
        assert_eq!(shade_of([255, 255, 255, 255], 100), [255, 255, 255, 255]);
        assert_eq!(shade_of([128, 128, 128, 255], 100), [0, 0, 200, 255]);
    }

    #[test]
    fn a_weaker_tint_lets_the_icons_color_through() {
        let green = [0, 180, 0, 255];
        let [_, full, ..] = shade_of(green, 100);
        let [_, half, red, _] = shade_of(green, 50);
        assert!(full < half && half < 180 && red > 0, "{full} {half} {red}");
    }

    /// A color above its alpha is not a premultiplied pixel, and draws as a
    /// bright fringe around the icon.
    #[test]
    fn transparency_stays_and_no_channel_passes_it() {
        assert_eq!(shade_of([0, 0, 0, 0], 100), [0, 0, 0, 0]);
        for alpha in [1u8, 40, 128, 254] {
            for channel in [0, alpha / 2, alpha] {
                for strength in [10, 55, 100] {
                    let [b, g, r, a] = shade_of([channel, channel, channel, alpha], strength);
                    assert_eq!(a, alpha);
                    assert!(b <= a && g <= a && r <= a, "{b} {g} {r} {a}");
                }
            }
        }
    }
}
