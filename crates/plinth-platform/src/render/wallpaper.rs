//! Pure wallpaper placement, scale, and monitor crop math for Mica backdrops.

use plinth_core::geometry::Rect;
use plinth_core::theme::Color;

/// Downscale factor for baked monitor wallpaper bitmaps (1/4 resolution cuts
/// VRAM and CPU readback to ~1/16th while preserving smooth heavy blur).
pub(crate) const WALLPAPER_SCALE: i32 = 4;

/// How Windows sizes and positions a desktop wallpaper on each monitor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WallpaperPosition {
    Center,
    Tile,
    Stretch,
    Fit,
    Fill,
    Span,
}

/// Destination placement computed for one monitor's wallpaper image.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum WallpaperDraw {
    /// `[left, top, right, bottom]` in monitor-local DIPs.
    Single([f32; 4]),
    Tiled {
        offset_x: f32,
        offset_y: f32,
    },
}

/// Computes the 1/4-resolution pixel size of a baked monitor bitmap.
pub(crate) fn baked_size(monitor: Rect) -> (u32, u32) {
    let w = ((monitor.width + WALLPAPER_SCALE - 1) / WALLPAPER_SCALE).max(1) as u32;
    let h = ((monitor.height + WALLPAPER_SCALE - 1) / WALLPAPER_SCALE).max(1) as u32;
    (w, h)
}

/// Computes the union bounding box of non-empty monitor rectangles.
pub(crate) fn virtual_screen_rect(monitors: &[Rect]) -> Rect {
    let mut iter = monitors.iter().copied().filter(|r| !r.is_empty());
    let Some(mut acc) = iter.next() else {
        return Rect::default();
    };
    for r in iter {
        let left = acc.x.min(r.x);
        let top = acc.y.min(r.y);
        let right = acc.right().max(r.right());
        let bottom = acc.bottom().max(r.bottom());
        acc = Rect::new(left, top, right - left, bottom - top);
    }
    acc
}

/// Computes the destination draw rectangle (or tile offset) for `image_size`
/// placed onto `monitor` inside `virtual_screen` at `position`.
pub(crate) fn compute_placement(
    position: WallpaperPosition,
    image_size: (u32, u32),
    monitor: Rect,
    virtual_screen: Rect,
) -> WallpaperDraw {
    let mw = monitor.width.max(1) as f32;
    let mh = monitor.height.max(1) as f32;
    if image_size.0 == 0 || image_size.1 == 0 {
        return WallpaperDraw::Single([0.0, 0.0, mw, mh]);
    }
    let (iw, ih) = (image_size.0 as f32, image_size.1 as f32);
    let centered = |w: f32, h: f32, aw: f32, ah: f32, ox: f32, oy: f32| {
        let l = ox + (aw - w) * 0.5;
        let t = oy + (ah - h) * 0.5;
        [l, t, l + w, t + h]
    };
    match position {
        WallpaperPosition::Center => WallpaperDraw::Single(centered(iw, ih, mw, mh, 0.0, 0.0)),
        WallpaperPosition::Stretch => WallpaperDraw::Single([0.0, 0.0, mw, mh]),
        WallpaperPosition::Fit => {
            let s = (mw / iw).min(mh / ih);
            WallpaperDraw::Single(centered(iw * s, ih * s, mw, mh, 0.0, 0.0))
        }
        WallpaperPosition::Fill => {
            let s = (mw / iw).max(mh / ih);
            WallpaperDraw::Single(centered(iw * s, ih * s, mw, mh, 0.0, 0.0))
        }
        WallpaperPosition::Span => {
            let vw = virtual_screen.width.max(1) as f32;
            let vh = virtual_screen.height.max(1) as f32;
            let s = (vw / iw).max(vh / ih);
            let ox = (virtual_screen.x - monitor.x) as f32;
            let oy = (virtual_screen.y - monitor.y) as f32;
            WallpaperDraw::Single(centered(iw * s, ih * s, vw, vh, ox, oy))
        }
        WallpaperPosition::Tile => WallpaperDraw::Tiled {
            offset_x: -(monitor.x.rem_euclid(image_size.0 as i32) as f32),
            offset_y: -(monitor.y.rem_euclid(image_size.1 as i32) as f32),
        },
    }
}

/// The average color of a baked monitor's opaque BGRA `pixels`, or `None`
/// without any.
pub(crate) fn average_color(pixels: &[u8]) -> Option<Color> {
    mean(pixels.as_chunks::<4>().0)
}

/// The average color of the part of a baked monitor under `rect`, or `None`
/// when `rect` is not on the monitor. `pixels` is `width` wide.
pub(crate) fn average_color_under(
    pixels: &[u8],
    width: u32,
    monitor: Rect,
    rect: Rect,
) -> Option<Color> {
    let under = rect.intersection(monitor).offset(-monitor.x, -monitor.y);
    if under.is_empty() {
        return None;
    }
    let baked = |start: i32, end: i32| {
        let end = (end + WALLPAPER_SCALE - 1) / WALLPAPER_SCALE;
        (start / WALLPAPER_SCALE) as usize..end as usize
    };
    let (columns, rows) = (
        baked(under.x, under.right()),
        baked(under.y, under.bottom()),
    );
    let pixels = pixels.as_chunks::<4>().0;
    mean(
        pixels
            .chunks_exact(width.max(1) as usize)
            .skip(rows.start)
            .take(rows.len())
            .filter_map(|row| row.get(columns.clone()))
            .flatten(),
    )
}

fn mean<'a>(pixels: impl IntoIterator<Item = &'a [u8; 4]>) -> Option<Color> {
    let (sums, count) = pixels
        .into_iter()
        .fold(([0u64; 3], 0u64), |(sums, count), pixel| {
            let sums = std::array::from_fn(|channel| sums[channel] + u64::from(pixel[channel]));
            (sums, count + 1)
        });
    if count == 0 {
        return None;
    }
    let [b, g, r] = sums.map(|sum| (sum / count) as u8);
    Some(Color::rgb(r, g, b))
}

/// Converts a Win32 `COLORREF` (`0x00BBGGRR`) to an opaque `Color`.
pub(crate) const fn colorref_to_color(colorref: u32) -> Color {
    Color::rgb(
        (colorref & 0xFF) as u8,
        ((colorref >> 8) & 0xFF) as u8,
        ((colorref >> 16) & 0xFF) as u8,
    )
}

/// Computes `(dst_rect, src_rect)` in `[left, top, right, bottom]` coordinates
/// for drawing the portion of a baked monitor bitmap (`monitor_rect`, pixel
/// size `baked`) visible inside `window_rect`, in window-local pixels.
pub(crate) fn slice_rects(
    window_rect: Rect,
    monitor_rect: Rect,
    baked: (u32, u32),
) -> Option<([f32; 4], [f32; 4])> {
    if window_rect.is_empty() || monitor_rect.is_empty() || baked.0 == 0 || baked.1 == 0 {
        return None;
    }
    let left = window_rect.x.max(monitor_rect.x);
    let top = window_rect.y.max(monitor_rect.y);
    let right = window_rect.right().min(monitor_rect.right());
    let bottom = window_rect.bottom().min(monitor_rect.bottom());
    if right <= left || bottom <= top {
        return None;
    }

    let dst = [
        (left - window_rect.x) as f32,
        (top - window_rect.y) as f32,
        (right - window_rect.x) as f32,
        (bottom - window_rect.y) as f32,
    ];
    let sx = baked.0 as f32 / monitor_rect.width as f32;
    let sy = baked.1 as f32 / monitor_rect.height as f32;
    let src = [
        (left - monitor_rect.x) as f32 * sx,
        (top - monitor_rect.y) as f32 * sy,
        (right - monitor_rect.x) as f32 * sx,
        (bottom - monitor_rect.y) as f32 * sy,
    ];
    Some((dst, src))
}

#[cfg(test)]
mod tests {
    use super::*;

    const MON: Rect = Rect::new(0, 0, 1920, 1080);

    fn assert_close(actual: [f32; 4], expected: [f32; 4]) {
        for i in 0..4 {
            assert!(
                (actual[i] - expected[i]).abs() < 1e-3,
                "idx {i}: {actual:?} vs {expected:?}"
            );
        }
    }

    #[test]
    fn the_average_color_is_the_mean_of_the_pixels() {
        assert_eq!(average_color(&[]), None);
        let pixels = [[0, 100, 200, 255], [100, 200, 0, 255]].concat();
        assert_eq!(average_color(&pixels), Some(Color::rgb(100, 150, 50)));
    }

    /// A monitor half red and half blue, as an 8 x 4 bake.
    #[test]
    fn the_color_under_a_space_is_of_the_part_it_covers() {
        let monitor = Rect::new(-32, 100, 32, 16);
        let row = [[[0, 0, 200, 255]; 4], [[200, 0, 0, 255]; 4]].concat();
        let pixels: Vec<u8> = row.repeat(4).concat();
        let under = |rect| average_color_under(&pixels, 8, monitor, rect);
        let (red, blue) = (Color::rgb(200, 0, 0), Color::rgb(0, 0, 200));
        assert_eq!(under(Rect::new(-32, 100, 16, 16)), Some(red));
        assert_eq!(under(Rect::new(-16, 104, 16, 4)), Some(blue));
        assert_eq!(under(monitor), Some(Color::rgb(100, 0, 100)));
        assert_eq!(
            under(Rect::new(-100, 0, 80, 500)),
            Some(red),
            "only the part on the monitor counts"
        );
        assert_eq!(under(Rect::new(-1, 115, 1, 1)), Some(blue), "one pixel");
        assert_eq!(under(Rect::new(0, 100, 50, 16)), None);
    }

    #[test]
    fn placement_modes_match_desktop_wallpaper_geometry() {
        assert_eq!(
            compute_placement(WallpaperPosition::Center, (1000, 500), MON, MON),
            WallpaperDraw::Single([460.0, 290.0, 1460.0, 790.0])
        );
        assert_eq!(
            compute_placement(WallpaperPosition::Stretch, (800, 600), MON, MON),
            WallpaperDraw::Single([0.0, 0.0, 1920.0, 1080.0])
        );
        let WallpaperDraw::Single(fit) =
            compute_placement(WallpaperPosition::Fit, (2000, 1000), MON, MON)
        else {
            panic!("expected Single");
        };
        assert_close(fit, [0.0, 60.0, 1920.0, 1020.0]);
        let WallpaperDraw::Single(fill) =
            compute_placement(WallpaperPosition::Fill, (1000, 1000), MON, MON)
        else {
            panic!("expected Single");
        };
        assert_close(fill, [0.0, -420.0, 1920.0, 1500.0]);
    }

    #[test]
    fn span_and_tile_handle_negative_monitor_coordinates() {
        let left = Rect::new(-1920, 0, 1920, 1080);
        let vscreen = virtual_screen_rect(&[left, MON]);
        assert_eq!(vscreen, Rect::new(-1920, 0, 3840, 1080));
        let WallpaperDraw::Single(on_left) =
            compute_placement(WallpaperPosition::Span, (3840, 1080), left, vscreen)
        else {
            panic!("expected Single");
        };
        assert_close(on_left, [0.0, 0.0, 3840.0, 1080.0]);
        let WallpaperDraw::Single(on_right) =
            compute_placement(WallpaperPosition::Span, (3840, 1080), MON, vscreen)
        else {
            panic!("expected Single");
        };
        assert_close(on_right, [-1920.0, 0.0, 1920.0, 1080.0]);
        let tiled = Rect::new(-100, 50, 1920, 1080);
        assert_eq!(
            compute_placement(WallpaperPosition::Tile, (256, 256), tiled, tiled),
            WallpaperDraw::Tiled {
                offset_x: -156.0,
                offset_y: -50.0,
            }
        );
    }

    #[test]
    fn baked_size_and_slice_rects_map_window_across_monitors() {
        let baked = baked_size(MON);
        assert_eq!(baked, (480, 270));
        let left = Rect::new(-1920, 0, 1920, 1080);
        let spanning_win = Rect::new(-100, 200, 300, 400);

        let (dst_l, src_l) = slice_rects(spanning_win, left, baked).expect("left slice");
        assert_close(dst_l, [0.0, 0.0, 100.0, 400.0]);
        assert_close(src_l, [455.0, 50.0, 480.0, 150.0]);

        let (dst_r, src_r) = slice_rects(spanning_win, MON, baked).expect("right slice");
        assert_close(dst_r, [100.0, 0.0, 300.0, 400.0]);
        assert_close(src_r, [0.0, 50.0, 50.0, 150.0]);
    }

    #[test]
    fn colorref_unpacks_rgb_bytes() {
        assert_eq!(colorref_to_color(0x0010_80FF), Color::rgb(255, 128, 16));
    }
}
