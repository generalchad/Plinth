//! Pure math for Burn's GPU flames overlay on Windows 11 (ROADMAP D12):
//! tileable seeded 256×256 turbulence noise, `CLSID_D2D1TableTransfer` heat
//! ramp tables matching CPU `flames::fire`, tongue tip sway, and DPI-scaled
//! bloom parameters.

use super::flames::{
    HEAT_CUTOFF, RISE_PX_PER_S, SPARK_STREAK_SECONDS, SWAY_RATE, SWAY_SHARE, SWAY_WAVES, Tongue,
    fire_color, spark_count, spark_state,
};
use super::math::{hash, smoothstep, unit};

/// Side length in pixels of the seamless scrolling turbulence noise bitmap.
pub(crate) const NOISE_SIZE: u32 = 256;
/// Standard deviation of the bloom blur at 96 DPI (6 px × display scale).
const BLOOM_STD_DEV_96: f32 = 6.0;
/// Opacity of the additive bloom pass (60 %).
pub(crate) const BLOOM_OPACITY: f32 = 0.6;
/// Table size for `CLSID_D2D1TableTransfer`.
pub(crate) const TABLE_LEN: usize = 256;

/// Bloom Gaussian blur standard deviation in physical pixels for display `scale`.
pub(crate) fn bloom_std_dev(scale: f32) -> f32 {
    BLOOM_STD_DEV_96 * scale.max(0.5)
}

/// Vertical scroll offset (in physical pixels, wrapped within one scaled noise
/// tile) so turbulence rises at `RISE_PX_PER_S` without losing float precision.
pub(crate) fn noise_scroll_y(time: f32, scale: f32) -> f32 {
    let tile = NOISE_SIZE as f32 * scale.max(0.5);
    -((time * RISE_PX_PER_S * scale).rem_euclid(tile))
}

/// Horizontal tip sway in pixels for `tongue` at `time`, matching CPU flames.
pub(crate) fn tongue_sway(tongue: &Tongue, time: f32) -> f32 {
    let wave = (0.75 * SWAY_WAVES - time * SWAY_RATE + tongue.phase).sin();
    wave * tongue.width * SWAY_SHARE
}

/// One spark streak segment in overlay pixel coordinates, sharing CPU
/// `flames` spark trajectories and flare timing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct SparkStreak {
    pub tail: (f32, f32),
    pub head: (f32, f32),
    /// Premultiplied BGRA (`0xAARRGGBB`).
    pub color: u32,
    pub thickness: f32,
}

/// Fills `out` with every spark streak thrown by `tongues` at `time`.
pub(crate) fn spark_streaks(tongues: &[Tongue], time: f32, out: &mut Vec<SparkStreak>) {
    out.clear();
    for tongue in tongues {
        let count = spark_count(tongue);
        let dt = SPARK_STREAK_SECONDS * tongue.scale.max(0.5);
        let thickness = tongue.scale.round().max(1.0);
        for slot in 0..count {
            let spark = spark_state(tongue, slot, time);
            out.push(SparkStreak {
                tail: (spark.x - spark.vx * dt, spark.y - spark.vy * dt),
                head: (spark.x, spark.y),
                color: spark.color,
                thickness,
            });
        }
    }
}

/// Premultiplied BGRA pixels of a seamless `NOISE_SIZE × NOISE_SIZE` periodic
/// 2-octave value-noise texture seeded by `seed`. RGB carry `n` in `[0, 255]`
/// and alpha is opaque (`255`) so `CLSID_D2D1ArithmeticComposite` modulates
/// flame heat cleanly as `heat * (0.45 + 1.1 * n)`.
pub(crate) fn noise_tile(seed: u32) -> Vec<u32> {
    let size = NOISE_SIZE;
    let mut pixels = vec![0u32; (size * size) as usize];
    // Two periodic octaves: 16 cells (16 px) and 32 cells (8 px) across 256 px,
    // tiling cleanly at both x = 0/256 and y = 0/256.
    const OCTAVES: [(u32, f32, u32); 2] = [(16, 0.65, 0), (32, 0.35, 1)];
    for y in 0..size {
        for x in 0..size {
            let mut sum = 0.0f32;
            for &(period, weight, octave) in &OCTAVES {
                let fx = x as f32 * period as f32 / size as f32;
                let fy = y as f32 * period as f32 / size as f32;
                let x0 = fx.floor() as u32 % period;
                let y0 = fy.floor() as u32 % period;
                let x1 = (x0 + 1) % period;
                let y1 = (y0 + 1) % period;
                let tx = smoothstep(fx - fx.floor());
                let ty = smoothstep(fy - fy.floor());
                let at =
                    |cx: u32, cy: u32| unit(hash(cx, cy, seed ^ octave.wrapping_mul(0x9E37_79B1)));
                let top = at(x0, y0) + (at(x1, y0) - at(x0, y0)) * tx;
                let bottom = at(x0, y1) + (at(x1, y1) - at(x0, y1)) * tx;
                sum += weight * (top + (bottom - top) * ty);
            }
            let v = (sum.clamp(0.0, 1.0) * 255.0).round() as u32;
            pixels[(y * size + x) as usize] = 0xFF00_0000 | (v << 16) | (v << 8) | v;
        }
    }
    pixels
}

/// Straight-color RGB lookup tables for `CLSID_D2D1TableTransfer`, mapping
/// heat in `[0, 1]` to Burn's fire ramp (deep red → orange → yellow-white).
pub(crate) struct FireTransferTables {
    pub red: [f32; TABLE_LEN],
    pub green: [f32; TABLE_LEN],
    pub blue: [f32; TABLE_LEN],
}

/// Builds the 256-entry fire ramp tables matching CPU `flames::fire_color`.
pub(crate) fn fire_transfer_tables() -> FireTransferTables {
    let mut red = [0.0; TABLE_LEN];
    let mut green = [0.0; TABLE_LEN];
    let mut blue = [0.0; TABLE_LEN];
    for i in 0..TABLE_LEN {
        let heat = i as f32 / (TABLE_LEN - 1) as f32;
        if heat <= HEAT_CUTOFF {
            continue;
        }
        let (r, g, b) = fire_color(heat);
        red[i] = (r / 255.0).clamp(0.0, 1.0);
        green[i] = (g / 255.0).clamp(0.0, 1.0);
        blue[i] = (b / 255.0).clamp(0.0, 1.0);
    }
    FireTransferTables { red, green, blue }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::flames;

    #[test]
    fn noise_tile_is_seeded_deterministic_opaque_and_seamless() {
        let first = noise_tile(42);
        let again = noise_tile(42);
        let other = noise_tile(43);
        assert_eq!(first.len(), (NOISE_SIZE * NOISE_SIZE) as usize);
        assert_eq!(first, again);
        assert_ne!(first, other);
        assert!(first.iter().all(|&px| (px >> 24) == 0xFF));
        let mut min_v = 255u32;
        let mut max_v = 0u32;
        for &px in &first {
            let v = px & 0xFF;
            assert_eq!((px >> 16) & 0xFF, v);
            assert_eq!((px >> 8) & 0xFF, v);
            min_v = min_v.min(v);
            max_v = max_v.max(v);
        }
        assert!(max_v - min_v > 100, "noise covers wide dynamic range");

        // Seam check: row 0 and row 255 differ by no more than adjacent rows.
        let s = NOISE_SIZE as usize;
        let avg_diff = |a: usize, b: usize| -> f32 {
            (0..s)
                .map(|x| {
                    let va = (first[a * s + x] & 0xFF) as i32;
                    let vb = (first[b * s + x] & 0xFF) as i32;
                    (va - vb).abs() as f32
                })
                .sum::<f32>()
                / s as f32
        };
        assert!(
            avg_diff(0, s - 1) <= avg_diff(0, 1) * 2.0 + 4.0,
            "top and bottom edges tile seamlessly"
        );
    }

    #[test]
    fn fire_transfer_tables_match_cpu_fire_ramp() {
        let tables = fire_transfer_tables();
        assert_eq!(tables.red[0], 0.0, "zero heat is black below cutoff");
        for &i in &[20usize, 80, 140, 200, 255] {
            let heat = i as f32 / 255.0;
            let (er, eg, eb) = flames::fire_color(heat);
            assert!((tables.red[i] * 255.0 - er).abs() <= 0.5, "i={i} red");
            assert!((tables.green[i] * 255.0 - eg).abs() <= 0.5, "i={i} green");
            assert!((tables.blue[i] * 255.0 - eb).abs() <= 0.5, "i={i} blue");
        }
    }

    #[test]
    fn bloom_std_dev_and_noise_scroll_scale_with_dpi() {
        assert_eq!(bloom_std_dev(1.0), 6.0);
        assert_eq!(bloom_std_dev(1.5), 9.0);
        assert_eq!(bloom_std_dev(2.0), 12.0);
        for &time in &[0.0f32, 0.5, 12.3, 10_000.0] {
            let scroll = noise_scroll_y(time, 1.5);
            let tile = NOISE_SIZE as f32 * 1.5;
            assert!(scroll <= 0.0 && scroll > -tile, "scroll={scroll}");
        }
    }
}
