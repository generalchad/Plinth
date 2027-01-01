//! Pure math for Burn's heat haze on Windows 11 composition spaces
//! (ROADMAP D12): computes a cell-grid displacement map whose shimmer peaks
//! `HAZE_PX` (20 px) above the burning edge, fades out completely past
//! `HAZE_END_PX` (60 px), and scales its displacement amplitude by `4 × scale`.

use std::ops::Range;

use super::burn::{self, BurnField};
use super::math::smoothstep;
use super::noise;

/// Distance in 96-DPI pixels above the burning edge where heat haze peaks.
pub(crate) const HAZE_PX: f32 = 20.0;
/// Distance in 96-DPI pixels above the burning edge past which haze is gone.
pub(crate) const HAZE_END_PX: f32 = 60.0;
/// Maximum `CLSID_D2D1DisplacementMap` scale property at 96 DPI (px).
pub(crate) const HAZE_SCALE_PX: f32 = 4.0;
/// Upward shimmer scroll speed in 96-DPI pixels per second.
const HAZE_RISE_PX_PER_S: f32 = 95.0;
/// Noise lattice size in 96-DPI pixels for horizontal/vertical shimmer waves.
const HAZE_LATTICE_PX: f32 = 18.0;
/// Neutral BGRA pixel (`R = 128, G = 128, B = 128, A = 255`) producing zero
/// displacement in `CLSID_D2D1DisplacementMap`.
pub(crate) const NEUTRAL_PIXEL: u32 = 0xFF80_8080;

const SALT_X: u32 = 0x4A2E_1001;
const SALT_Y: u32 = 0x4A2E_2002;

/// Displacement scale property in physical pixels (`4 × display scale`).
pub(crate) fn displacement_scale(dpi: u32) -> f32 {
    HAZE_SCALE_PX * (dpi.max(1) as f32 / 96.0)
}

/// Overall haze envelope across burn progress `gone` in `[0, 1]`: 0 at rest
/// (`gone <= 0` or `gone >= 1`), smoothly ramping to 1 over the middle of the burn.
pub(crate) fn envelope(gone: f32) -> f32 {
    if gone <= 0.0 || gone >= 1.0 {
        return 0.0;
    }
    let fade_in = smoothstep((gone / 0.08).clamp(0.0, 1.0));
    let fade_out = 1.0 - smoothstep(((gone - 0.92) / 0.08).clamp(0.0, 1.0));
    fade_in * fade_out
}

/// Spatial haze strength for a point `above_px` (at 96 DPI) above the burning
/// edge: 0 at or below the burning edge, peaking at 1.0 at `HAZE_PX` (20 px),
/// and fading cleanly to 0 at and past `HAZE_END_PX` (60 px).
pub(crate) fn weight(above_px: f32) -> f32 {
    if above_px <= 0.0 || above_px >= HAZE_END_PX {
        return 0.0;
    }
    if above_px <= HAZE_PX {
        smoothstep(above_px / HAZE_PX)
    } else {
        1.0 - smoothstep((above_px - HAZE_PX) / (HAZE_END_PX - HAZE_PX))
    }
}

/// Fills `out` (length `grid.cols * grid.rows`) with premultiplied BGRA
/// displacement-map pixels (`R` = X displacement, `G` = Y displacement,
/// `128` = zero) for `field` at `front`, `gone`, and `time` (seconds).
/// Returns the active cell row range where haze weight is non-zero, or `None`
/// when no cell has active distortion.
pub(crate) fn fill_displacement_map(
    field: &BurnField,
    front: f32,
    gone: f32,
    time: f32,
    out: &mut [u32],
) -> Option<Range<u32>> {
    let env = envelope(gone);
    if env <= 0.0 {
        out.fill(NEUTRAL_PIXEL);
        return None;
    }
    let grid = field.grid();
    let dpi = field.dpi();
    let scale = dpi.max(1) as f32 / 96.0;
    let cell = burn::cell_px(dpi).max(1) as f32;
    let units_per_cell = field.units_per_cell().max(1e-6);
    // Inverse of `Bands::from_pixels`: converts field units above `front` into
    // 96-DPI pixels above the burning edge.
    let px_per_unit = cell / (units_per_cell * scale);
    let max_units = HAZE_END_PX / px_per_unit;
    let lattice = (HAZE_LATTICE_PX / burn::CELL as f32).max(1.0);
    let scroll_cells = (time * HAZE_RISE_PX_PER_S * scale) / cell;
    let inv_lattice = 1.0 / lattice;
    let seed_x = field.seed() ^ SALT_X;
    let seed_y = field.seed() ^ SALT_Y;
    let values = field.values();
    let cols = grid.cols as usize;
    let mut min_row = u32::MAX;
    let mut max_row = 0u32;

    for (idx, (&value, dst)) in values.iter().zip(out.iter_mut()).enumerate() {
        let above = value - front;
        if above <= 0.0 || above >= max_units {
            *dst = NEUTRAL_PIXEL;
            continue;
        }
        let w = weight(above * px_per_unit) * env;
        if w <= 1e-3 {
            *dst = NEUTRAL_PIXEL;
            continue;
        }
        let col = (idx % cols) as f32;
        let row_u32 = (idx / cols) as u32;
        let row = row_u32 as f32;
        let nx = noise::value_noise(
            col * inv_lattice,
            (row + scroll_cells) * inv_lattice,
            0,
            seed_x,
        );
        let ny = noise::value_noise(
            (col + 17.3) * inv_lattice,
            (row + scroll_cells * 1.2) * inv_lattice,
            1,
            seed_y,
        );
        let r = (128.0 + (nx - 0.5) * 255.0 * w).round().clamp(0.0, 255.0) as u32;
        let g = (128.0 + (ny - 0.5) * 255.0 * w).round().clamp(0.0, 255.0) as u32;
        *dst = 0xFF00_0000 | (r << 16) | (g << 8) | 0x80;
        min_row = min_row.min(row_u32);
        max_row = max_row.max(row_u32 + 1);
    }
    (min_row < max_row).then_some(min_row..max_row)
}

#[cfg(test)]
mod tests {
    use super::*;
    use plinth_core::animation::DETAIL_DEFAULT;

    #[test]
    fn weight_peaks_at_haze_px_and_vanishes_at_edge_and_past_60_px() {
        assert_eq!(weight(-5.0), 0.0);
        assert_eq!(weight(0.0), 0.0);
        assert_eq!(weight(HAZE_PX), 1.0);
        assert!(weight(10.0) > 0.2 && weight(10.0) < 0.8);
        assert!(weight(40.0) > 0.2 && weight(40.0) < 0.8);
        assert_eq!(weight(HAZE_END_PX), 0.0);
        assert_eq!(weight(80.0), 0.0);
    }

    #[test]
    fn envelope_is_zero_at_both_ends_and_full_mid_burn() {
        assert_eq!(envelope(0.0), 0.0);
        assert_eq!(envelope(1.0), 0.0);
        assert_eq!(envelope(0.5), 1.0);
        assert!(envelope(0.04) > 0.0 && envelope(0.04) < 1.0);
        assert!(envelope(0.96) > 0.0 && envelope(0.96) < 1.0);
    }

    #[test]
    fn displacement_scale_scales_with_dpi() {
        assert_eq!(displacement_scale(96), 4.0);
        assert_eq!(displacement_scale(144), 6.0);
        assert_eq!(displacement_scale(192), 8.0);
    }

    #[test]
    fn displacement_map_distorts_band_above_edge_and_stays_neutral_elsewhere() {
        let field = BurnField::for_space((240.0, 240.0), DETAIL_DEFAULT, 7, 96);
        let mut map = vec![0u32; field.grid().cell_count()];
        assert!(fill_displacement_map(&field, field.front(0.0), 0.0, 0.2, &mut map).is_none());
        assert!(map.iter().all(|&px| px == NEUTRAL_PIXEL));

        let front = field.front(0.5);
        assert!(fill_displacement_map(&field, front, 0.5, 0.2, &mut map).is_some());
        let shifted_count = map.iter().filter(|&&px| px != NEUTRAL_PIXEL).count();
        assert!(shifted_count > 20, "mid-burn haze band must distort cells");
        assert!(
            map.iter().all(|&px| (px >> 24) == 0xFF),
            "displacement map pixels stay opaque"
        );

        // Top row is well past 60 px above mid-burn front and must stay neutral.
        let cols = field.grid().cols as usize;
        assert!(
            map[..cols].iter().all(|&px| px == NEUTRAL_PIXEL),
            "far above burn front must stay neutral"
        );

        // Advancing time scrolls the shimmer pattern.
        let mut later = vec![0u32; field.grid().cell_count()];
        assert!(fill_displacement_map(&field, front, 0.5, 0.5, &mut later).is_some());
        assert_ne!(map, later, "haze noise scrolls over time");
    }
}
