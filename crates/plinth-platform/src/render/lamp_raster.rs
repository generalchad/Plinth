//! Fixed-point scanline rasterizer for Magic lamp title bars and bodies.

use plinth_core::geometry::Rect;

use super::lamp::{LampCanvas, LampPyramid, LampSource, RowSpan, TitleSpan, rect_union_opt};
use super::lamp_spans::LampSpans;

/// Maximum source row width pre-blended onto a stack scratch array per scanline.
const MAX_PREBLEND_WIDTH: usize = 2048;
/// 16.16 fixed-point unit (`1.0`).
const FP_ONE: f32 = 65_536.0;

macro_rules! blend_px {
    ($a:expr, $b:expr, $w:expr) => {{
        let a: u32 = $a;
        let b: u32 = $b;
        let w: u32 = $w;
        if a == b {
            a
        } else {
            const MASK: u32 = 0x00ff_00ff;
            let inv = 256u32.wrapping_sub(w);
            let rb = ((a & MASK)
                .wrapping_mul(inv)
                .wrapping_add((b & MASK).wrapping_mul(w))
                .wrapping_add(0x0080_0080)
                >> 8)
                & MASK;
            let ag = (((a >> 8) & MASK)
                .wrapping_mul(inv)
                .wrapping_add(((b >> 8) & MASK).wrapping_mul(w))
                .wrapping_add(0x0080_0080)
                >> 8)
                & MASK;
            rb | (ag << 8)
        }
    }};
}

macro_rules! sample_1d_fp {
    ($line:expr, $u:expr, $max_fp:expr) => {{
        let line: &[u32] = $line;
        let u_val: i32 = $u;
        let max_val: i32 = $max_fp;
        let clamped = if u_val <= 0 {
            0u32
        } else if u_val >= max_val {
            max_val as u32
        } else {
            u_val as u32
        };
        let x0 = (clamped >> 16) as usize;
        let wx = ((clamped >> 8) & 0xff).wrapping_add((clamped >> 7) & 1);
        if wx == 0 {
            // SAFETY: `clamped <= max_val == (line.len() - 1) << 16`, so `x0 < line.len()`.
            unsafe { *line.get_unchecked(x0) }
        } else {
            // SAFETY: `wx != 0` implies `clamped < max_val`, so `x0 + 1 < line.len()`.
            let (p0, p1) = unsafe { (*line.get_unchecked(x0), *line.get_unchecked(x0 + 1)) };
            blend_px!(p0, p1, wx)
        }
    }};
}

pub(super) struct BodyPass<'a> {
    pub(super) src: LampSource<'a>,
    pub(super) pyramid: &'a LampPyramid,
    pub(super) scale_y: f32,
    pub(super) dy_range: std::ops::Range<i32>,
}

/// The vertical neighbours and their blend stay fixed across a scanline.
pub(super) struct SampleRow<'a> {
    top: &'a [u32],
    bottom: &'a [u32],
    weight: u32,
}

impl<'a> SampleRow<'a> {
    pub(super) fn new(src: LampSource<'a>, sy: f32) -> Self {
        let (width, height) = src.size;
        let y = (sy - 0.5).clamp(0.0, (height - 1) as f32);
        let y0 = y as usize;
        let y1 = (y0 + 1).min(height as usize - 1);
        let width = width as usize;
        let row = |i| &src.pixels[i * width..(i + 1) * width];
        Self {
            top: row(y0),
            bottom: row(y1),
            weight: weight(y - y0 as f32),
        }
    }

    fn preblended(&self, scratch: &'a mut [u32; MAX_PREBLEND_WIDTH]) -> Option<&'a [u32]> {
        let len = self.top.len();
        if len == 0 || len > MAX_PREBLEND_WIDTH {
            return None;
        }
        if self.weight == 0 {
            return Some(self.top);
        }
        let wy = self.weight;
        let out = &mut scratch[..len];
        for (dst, (&t, &b)) in out.iter_mut().zip(self.top.iter().zip(self.bottom)) {
            *dst = blend_px!(t, b, wy);
        }
        Some(out)
    }

    pub(super) fn sample(&self, sx: f32) -> u32 {
        let last = self.top.len() - 1;
        let x = (sx - 0.5).clamp(0.0, last as f32);
        let x0 = x as usize;
        let x1 = (x0 + 1).min(last);
        let wx = weight(x - x0 as f32);
        let top = blend_px!(self.top[x0], self.top[x1], wx);
        if self.weight == 0 {
            return top;
        }
        let bottom = blend_px!(self.bottom[x0], self.bottom[x1], wx);
        blend_px!(top, bottom, self.weight)
    }
}

pub(super) fn weight(t: f32) -> u32 {
    (t * 256.0 + 0.5) as u32
}

pub(super) fn mix(a: u32, b: u32, w: u32) -> u32 {
    blend_px!(a, b, w)
}

pub(super) fn covered(pixel: u32, coverage: f32) -> u32 {
    if coverage == 1.0 {
        pixel
    } else {
        blend_px!(0, pixel, weight(coverage))
    }
}

pub(super) fn paint_fold_title(
    canvas: &mut LampCanvas<'_>,
    src: LampSource<'_>,
    title: TitleSpan,
    title_right_keep: i32,
    mut spans: Option<&mut LampSpans>,
) -> Option<Rect> {
    if title.dst_h <= 0 || title.dst_right <= title.dst_left {
        return None;
    }
    let (dst_w, dst_h) = canvas.size;
    let (src_w, _) = src.size;
    let left_px = title.dst_left - canvas.origin.x as f32;
    let right_px = title.dst_right - canvas.origin.x as f32;
    let dx0 = (left_px.floor() as i32).clamp(0, dst_w);
    let dx1 = (right_px.ceil() as i32).clamp(0, dst_w);
    let dy0 = (title.dst_y - canvas.origin.y).clamp(0, dst_h);
    let dy1 = (title.dst_y + title.dst_h - canvas.origin.y).clamp(0, dst_h);
    if dx0 >= dx1 || dy0 >= dy1 {
        return None;
    }

    let cur_w = (right_px - left_px).max(0.001);
    let title_h_f = title.dst_h as f32;
    let r = title
        .bottom_radius
        .max(0.0)
        .min(title_h_f * 0.5)
        .min(cur_w * 0.5);
    let un_squished_split = cur_w < src_w as f32 - 0.5;
    let right_keep = (title_right_keep as f32).clamp(0.0, cur_w * 0.5);
    let left_w = (cur_w - right_keep).max(0.0);
    let exact_1to1 = !un_squished_split
        && (left_px - dx0 as f32).abs() < 1e-4
        && (right_px - dx1 as f32).abs() < 1e-4
        && (dx1 - dx0) <= src_w;
    let max_fp = ((src_w - 1).max(0)) << 16;
    let mut scratch = [0u32; MAX_PREBLEND_WIDTH];

    for dy in dy0..dy1 {
        if let Some(spans) = spans.as_deref_mut() {
            spans.record(dy, dx0, dx1);
        }
        let row_idx = dy - (title.dst_y - canvas.origin.y);
        let local_y = row_idx as f32 + 0.5;
        let dst_row = dy as usize * dst_w as usize;
        let in_bottom_corners = r > 0.0 && local_y > title_h_f - r;

        if exact_1to1 && !in_bottom_corners && (row_idx as usize) < src.size.1 as usize {
            let src_start = row_idx as usize * src_w as usize;
            let len = (dx1 - dx0) as usize;
            canvas.pixels[dst_row + dx0 as usize..dst_row + dx1 as usize]
                .copy_from_slice(&src.pixels[src_start..src_start + len]);
            continue;
        }

        let samples = SampleRow::new(src, local_y);
        if !in_bottom_corners && let Some(line) = samples.preblended(&mut scratch) {
            let ix0 = (left_px.ceil() as i32).clamp(dx0, dx1);
            let ix1 = (right_px.floor() as i32).clamp(ix0, dx1);
            if dx0 < ix0 {
                let h_cov = ((dx0 as f32 + 1.0).min(right_px) - left_px).clamp(0.0, 1.0);
                canvas.pixels[dst_row + dx0 as usize] = if h_cov <= 0.0 {
                    0
                } else {
                    let local_x = (dx0 as f32 + 0.5) - left_px;
                    let sx = if un_squished_split && local_x >= left_w {
                        (src_w as f32 - (cur_w - local_x)).clamp(0.0, src_w as f32)
                    } else {
                        local_x.clamp(0.0, src_w as f32)
                    };
                    let px = samples.sample(sx);
                    blend_px!(0, px, weight(h_cov))
                };
            }
            if ix0 < ix1 {
                if !un_squished_split {
                    let mut u = ((ix0 as f32 - left_px) * FP_ONE).round() as i32;
                    for dst in &mut canvas.pixels[dst_row + ix0 as usize..dst_row + ix1 as usize] {
                        *dst = sample_1d_fp!(line, u, max_fp);
                        u = u.wrapping_add(65_536);
                    }
                } else {
                    let split_dx = ((left_px + left_w - 0.5).ceil() as i32).clamp(ix0, ix1);
                    let mut u_left = ((ix0 as f32 - left_px) * FP_ONE).round() as i32;
                    for dst in
                        &mut canvas.pixels[dst_row + ix0 as usize..dst_row + split_dx as usize]
                    {
                        *dst = sample_1d_fp!(line, u_left, max_fp);
                        u_left = u_left.wrapping_add(65_536);
                    }
                    let right_offset = src_w as f32 - cur_w - left_px;
                    let mut u_right = ((split_dx as f32 + right_offset) * FP_ONE).round() as i32;
                    for dst in
                        &mut canvas.pixels[dst_row + split_dx as usize..dst_row + ix1 as usize]
                    {
                        *dst = sample_1d_fp!(line, u_right, max_fp);
                        u_right = u_right.wrapping_add(65_536);
                    }
                }
            }
            if ix1 < dx1 {
                let d = dx1 - 1;
                let h_cov = (right_px - (d as f32).max(left_px)).clamp(0.0, 1.0);
                canvas.pixels[dst_row + d as usize] = if h_cov <= 0.0 {
                    0
                } else {
                    let local_x = (d as f32 + 0.5) - left_px;
                    let sx = if un_squished_split && local_x >= left_w {
                        (src_w as f32 - (cur_w - local_x)).clamp(0.0, src_w as f32)
                    } else {
                        local_x.clamp(0.0, src_w as f32)
                    };
                    let px = samples.sample(sx);
                    blend_px!(0, px, weight(h_cov))
                };
            }
            continue;
        }

        for dx in dx0..dx1 {
            let h_cov =
                ((dx as f32 + 1.0).min(right_px) - (dx as f32).max(left_px)).clamp(0.0, 1.0);
            if h_cov <= 0.0 {
                canvas.pixels[dst_row + dx as usize] = 0;
                continue;
            }
            let local_x = (dx as f32 + 0.5) - left_px;
            let mut cov = h_cov;
            if in_bottom_corners {
                if local_x < r {
                    let dist = (r - local_x).hypot(local_y - (title_h_f - r));
                    cov = cov.min((r + 0.5 - dist).clamp(0.0, 1.0));
                } else if local_x > cur_w - r {
                    let dist = (local_x - (cur_w - r)).hypot(local_y - (title_h_f - r));
                    cov = cov.min((r + 0.5 - dist).clamp(0.0, 1.0));
                }
            }
            if cov <= 0.0 {
                canvas.pixels[dst_row + dx as usize] = 0;
                continue;
            }

            let sx = if un_squished_split && local_x >= left_w {
                (src_w as f32 - (cur_w - local_x)).clamp(0.0, src_w as f32)
            } else {
                local_x.clamp(0.0, src_w as f32)
            };
            canvas.pixels[dst_row + dx as usize] = covered(samples.sample(sx), cov);
        }
    }
    Some(Rect::new(dx0, dy0, dx1 - dx0, dy1 - dy0))
}

pub(super) fn paint_body_rows(
    canvas: &mut LampCanvas<'_>,
    pass: BodyPass<'_>,
    mut spans: Option<&mut LampSpans>,
    row_fn: impl Fn(i32) -> Option<RowSpan>,
) -> Option<Rect> {
    let BodyPass {
        src,
        pyramid,
        scale_y,
        dy_range,
    } = pass;
    let (dst_w, _) = canvas.size;
    let (src_w, src_h) = src.size;
    let max_level = pyramid.max_level();
    let mut dirty: Option<Rect> = None;
    let mut lo_scratch = [0u32; MAX_PREBLEND_WIDTH];
    let mut hi_scratch = [0u32; MAX_PREBLEND_WIDTH];

    for dy in dy_range {
        let screen_y = canvas.origin.y + dy;
        let Some(row) = row_fn(screen_y) else {
            continue;
        };
        let left_px = row.dst_left - canvas.origin.x as f32;
        let right_px = row.dst_right - canvas.origin.x as f32;
        let dx0 = (left_px.floor() as i32).clamp(0, dst_w);
        let dx1 = (right_px.ceil() as i32).clamp(0, dst_w);
        if dx0 >= dx1 {
            continue;
        }
        let span_w = (right_px - left_px).max(0.001);
        let scale_x = span_w / src_w as f32;
        let effective_scale = scale_x.min(scale_y);
        let lod = (-effective_scale.clamp(1e-4, 1.0).log2())
            .max(0.0)
            .min(max_level as f32);
        let lo_idx = (lod.floor() as usize).min(max_level);
        let hi_idx = (lo_idx + 1).min(max_level);
        let frac = lod - lo_idx as f32;
        // 2-tap linear filtering on `lo` covers up to ~1.25x downscale without
        // aliasing; ramp into `hi` across `0.25..1.0` so wide rows skip `hi`.
        let w_lod = if hi_idx == lo_idx || frac <= 0.25 {
            0
        } else {
            weight((frac - 0.25) / 0.75)
        };
        let use_hi = w_lod > 0;
        let v = row.src_y / src_h as f32;
        let lo_src = pyramid.level(src, lo_idx);
        let lo_samples = SampleRow::new(lo_src, v * lo_src.size.1 as f32);
        let lo_step = lo_src.size.0 as f32 / span_w;
        let hi_data = use_hi.then(|| {
            let hi_src = pyramid.level(src, hi_idx);
            let samples = SampleRow::new(hi_src, v * hi_src.size.1 as f32);
            (samples, hi_src.size.0 as f32 / span_w)
        });
        let dst_row = dy as usize * dst_w as usize;

        if let Some(lo_line) = lo_samples.preblended(&mut lo_scratch) {
            let hi_line = match &hi_data {
                Some((hi_samples, hi_step)) => hi_samples
                    .preblended(&mut hi_scratch)
                    .map(|line| (line, *hi_step)),
                None => None,
            };
            if !use_hi || hi_line.is_some() {
                let ix0 = (left_px.ceil() as i32).clamp(dx0, dx1);
                let ix1 = (right_px.floor() as i32).clamp(ix0, dx1);
                let lo_max = ((lo_line.len() as i32 - 1).max(0)) << 16;
                let lo_du = (lo_step * FP_ONE).round() as i32;

                if dx0 < ix0 {
                    let h_cov = ((dx0 as f32 + 1.0).min(right_px) - left_px).clamp(0.0, 1.0);
                    let cov = h_cov * row.v_cov;
                    canvas.pixels[dst_row + dx0 as usize] = if cov <= 0.0 {
                        0
                    } else {
                        let x_rel = dx0 as f32 + 0.5 - left_px;
                        let u0 = (((x_rel * lo_step) - 0.5) * FP_ONE).round() as i32;
                        let p0 = sample_1d_fp!(lo_line, u0, lo_max);
                        let px = match hi_line {
                            Some((h_line, h_step)) => {
                                let h_max = ((h_line.len() as i32 - 1).max(0)) << 16;
                                let u1 = (((x_rel * h_step) - 0.5) * FP_ONE).round() as i32;
                                blend_px!(p0, sample_1d_fp!(h_line, u1, h_max), w_lod)
                            }
                            None => p0,
                        };
                        blend_px!(0, px, weight(cov))
                    };
                }

                if ix0 < ix1 {
                    let x_rel0 = ix0 as f32 + 0.5 - left_px;
                    let mut u0 = (((x_rel0 * lo_step) - 0.5) * FP_ONE).round() as i32;
                    let v_w = if row.v_cov >= 1.0 {
                        256
                    } else {
                        weight(row.v_cov)
                    };
                    let slice = &mut canvas.pixels[dst_row + ix0 as usize..dst_row + ix1 as usize];
                    match (hi_line, v_w >= 256) {
                        (None, true) => {
                            for dst in slice {
                                *dst = sample_1d_fp!(lo_line, u0, lo_max);
                                u0 = u0.wrapping_add(lo_du);
                            }
                        }
                        (None, false) => {
                            for dst in slice {
                                let px = sample_1d_fp!(lo_line, u0, lo_max);
                                *dst = blend_px!(0, px, v_w);
                                u0 = u0.wrapping_add(lo_du);
                            }
                        }
                        (Some((h_line, h_step)), true) => {
                            let h_max = ((h_line.len() as i32 - 1).max(0)) << 16;
                            let mut u1 = (((x_rel0 * h_step) - 0.5) * FP_ONE).round() as i32;
                            let h_du = (h_step * FP_ONE).round() as i32;
                            for dst in slice {
                                let p0 = sample_1d_fp!(lo_line, u0, lo_max);
                                let p1 = sample_1d_fp!(h_line, u1, h_max);
                                *dst = blend_px!(p0, p1, w_lod);
                                u0 = u0.wrapping_add(lo_du);
                                u1 = u1.wrapping_add(h_du);
                            }
                        }
                        (Some((h_line, h_step)), false) => {
                            let h_max = ((h_line.len() as i32 - 1).max(0)) << 16;
                            let mut u1 = (((x_rel0 * h_step) - 0.5) * FP_ONE).round() as i32;
                            let h_du = (h_step * FP_ONE).round() as i32;
                            for dst in slice {
                                let p0 = sample_1d_fp!(lo_line, u0, lo_max);
                                let p1 = sample_1d_fp!(h_line, u1, h_max);
                                let px = blend_px!(p0, p1, w_lod);
                                *dst = blend_px!(0, px, v_w);
                                u0 = u0.wrapping_add(lo_du);
                                u1 = u1.wrapping_add(h_du);
                            }
                        }
                    }
                }

                if ix1 < dx1 {
                    let d = dx1 - 1;
                    let h_cov = (right_px - (d as f32).max(left_px)).clamp(0.0, 1.0);
                    let cov = h_cov * row.v_cov;
                    canvas.pixels[dst_row + d as usize] = if cov <= 0.0 {
                        0
                    } else {
                        let x_rel = d as f32 + 0.5 - left_px;
                        let u0 = (((x_rel * lo_step) - 0.5) * FP_ONE).round() as i32;
                        let p0 = sample_1d_fp!(lo_line, u0, lo_max);
                        let px = match hi_line {
                            Some((h_line, h_step)) => {
                                let h_max = ((h_line.len() as i32 - 1).max(0)) << 16;
                                let u1 = (((x_rel * h_step) - 0.5) * FP_ONE).round() as i32;
                                blend_px!(p0, sample_1d_fp!(h_line, u1, h_max), w_lod)
                            }
                            None => p0,
                        };
                        blend_px!(0, px, weight(cov))
                    };
                }

                if let Some(spans) = spans.as_deref_mut() {
                    spans.record(dy, dx0, dx1);
                }
                dirty = rect_union_opt(dirty, Some(Rect::new(dx0, dy, dx1 - dx0, 1)));
                continue;
            }
        }

        for dx in dx0..dx1 {
            let h_cov =
                ((dx as f32 + 1.0).min(right_px) - (dx as f32).max(left_px)).clamp(0.0, 1.0);
            let cov = h_cov * row.v_cov;
            if cov <= 0.0 {
                canvas.pixels[dst_row + dx as usize] = 0;
                continue;
            }
            let x_rel = dx as f32 + 0.5 - left_px;
            let lo_px = lo_samples.sample(x_rel * lo_step);
            let pixel = match &hi_data {
                Some((hi_samples, hi_step)) => {
                    let hi_px = hi_samples.sample(x_rel * *hi_step);
                    mix(lo_px, hi_px, w_lod)
                }
                None => lo_px,
            };
            canvas.pixels[dst_row + dx as usize] = covered(pixel, cov);
        }
        if let Some(spans) = spans.as_deref_mut() {
            spans.record(dy, dx0, dx1);
        }
        dirty = rect_union_opt(dirty, Some(Rect::new(dx0, dy, dx1 - dx0, 1)));
    }
    dirty
}
