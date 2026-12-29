//! Pure per-scanline Genie S-curve geometry and premultiplied-alpha bilinear
//! pixel resampling for the Magic lamp animation (ROADMAP D12).

use std::f32::consts::PI;

use plinth_core::geometry::{Point, Rect};

/// Fraction of `rect.width` at the centered Genie waist on full-width fold.
const FULL_WIDTH_WAIST_FRAC: f32 = 0.24;
/// Minimum waist width in pixels so very narrow spaces still keep a visible spout.
const MIN_WAIST_PX: f32 = 24.0;
/// End of Stage 1 (bend/pinch) as a fraction of linear progress.
const FOLD_BEND_END: f32 = 0.45;
/// Start of body upward slide into the title bar.
const FOLD_SLIDE_START: f32 = 0.15;
/// End of body upward slide so compact bottom corners round only after the body disappears.
const FOLD_SLIDE_END: f32 = 0.92;
/// End of compact title-bar horizontal collapse.
const FOLD_PILL_END: f32 = 0.60;
/// Gentle inward pull of the bottom edge during full-width or compact fold.
const BASE_PULL_MAX: f32 = 0.04;
/// Margin in pixels added around `Fly` overlay bounds for subpixel edge AA.
const FLY_OVERLAY_PAD: i32 = 2;
/// Stop building smaller mip levels once the relevant dimension(s) reach this size.
const MIN_MIP_SIDE: i32 = 8;

/// Where the poured space ends up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LampEnd {
    /// Fold/unfold into `Rect` (full-width title bar or compact pill).
    Fold(Rect),
    /// Delete or Startup/Exit: stream continuously along a Genie S-curve funnel
    /// straight into the tray icon target rect.
    Fly(Rect),
}

/// Visual metrics needed to paint the Magic lamp without squishing buttons or
/// losing rounded corners.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct LampStyle {
    pub(crate) title_height: i32,
    pub(crate) title_right_keep: i32,
    pub(crate) corner_radius: f32,
}

/// Destination pixel buffer for a Magic lamp frame.
pub(crate) struct LampCanvas<'a> {
    pub(crate) pixels: &'a mut [u32],
    pub(crate) origin: Point,
    pub(crate) size: (i32, i32),
}

/// Source snapshot pixels for a Magic lamp frame.
#[derive(Clone, Copy)]
pub(crate) struct LampSource<'a> {
    pub(crate) pixels: &'a [u32],
    pub(crate) size: (i32, i32),
}

struct LampLevel {
    width: i32,
    height: i32,
    pixels: Vec<u32>,
}

/// Prefiltered premultiplied-alpha mip levels (levels `1..N`, with level 0
/// borrowed from `LampSource`). Fold halves width only to keep vertical text
/// and icon strokes sharp; Fly halves both axes.
pub(crate) struct LampPyramid {
    reduced: Vec<LampLevel>,
}

impl LampPyramid {
    pub(crate) fn new(pixels: &[u32], size: (i32, i32), end: LampEnd) -> Self {
        let (mut w, mut h) = size;
        let mut reduced = Vec::new();
        if w <= 0 || h <= 0 || pixels.len() < (w as usize) * (h as usize) {
            return Self { reduced };
        }
        let fold_only = matches!(end, LampEnd::Fold(_));
        let mut prev_pixels: &[u32] = pixels;
        loop {
            if fold_only {
                if w <= MIN_MIP_SIDE {
                    break;
                }
            } else if w <= MIN_MIP_SIDE && h <= MIN_MIP_SIDE {
                break;
            }
            let nw = if fold_only {
                (w + 1) / 2
            } else {
                ((w + 1) / 2).max(1)
            };
            let nh = if fold_only { h } else { ((h + 1) / 2).max(1) };
            let mut next = vec![0u32; (nw as usize) * (nh as usize)];
            if fold_only {
                for y in 0..nh as usize {
                    let src_row = &prev_pixels[y * w as usize..(y + 1) * w as usize];
                    let dst_row = &mut next[y * nw as usize..(y + 1) * nw as usize];
                    for (dx, dst) in dst_row.iter_mut().enumerate() {
                        let x0 = (dx * 2).min(w as usize - 1);
                        let x1 = (x0 + 1).min(w as usize - 1);
                        *dst = avg2(src_row[x0], src_row[x1]);
                    }
                }
            } else {
                for dy in 0..nh as usize {
                    let y0 = (dy * 2).min(h as usize - 1);
                    let y1 = (y0 + 1).min(h as usize - 1);
                    let r0 = &prev_pixels[y0 * w as usize..(y0 + 1) * w as usize];
                    let r1 = &prev_pixels[y1 * w as usize..(y1 + 1) * w as usize];
                    let dst_row = &mut next[dy * nw as usize..(dy + 1) * nw as usize];
                    for (dx, dst) in dst_row.iter_mut().enumerate() {
                        let x0 = (dx * 2).min(w as usize - 1);
                        let x1 = (x0 + 1).min(w as usize - 1);
                        *dst = avg4(r0[x0], r0[x1], r1[x0], r1[x1]);
                    }
                }
            }
            w = nw;
            h = nh;
            reduced.push(LampLevel {
                width: w,
                height: h,
                pixels: next,
            });
            prev_pixels = &reduced.last().unwrap().pixels;
        }
        Self { reduced }
    }

    fn level<'a>(&'a self, src: LampSource<'a>, index: usize) -> LampSource<'a> {
        if index == 0 || self.reduced.is_empty() {
            return src;
        }
        let lvl = &self.reduced[(index - 1).min(self.reduced.len() - 1)];
        LampSource {
            pixels: &lvl.pixels,
            size: (lvl.width, lvl.height),
        }
    }

    fn max_level(&self) -> usize {
        self.reduced.len()
    }
}

/// Zeroes only the clamped `rect` inside a `width * height` pixel buffer.
pub(crate) fn clear_rect(pixels: &mut [u32], width: i32, height: i32, rect: Option<Rect>) {
    let Some(rect) = rect else {
        return;
    };
    if width <= 0 || height <= 0 {
        return;
    }
    let bounds = Rect::new(0, 0, width, height);
    let visible = rect.intersection(bounds);
    if visible.is_empty() {
        return;
    }
    let x0 = visible.x as usize;
    let x1 = visible.right() as usize;
    let stride = width as usize;
    for y in visible.y..visible.bottom() {
        let row = y as usize * stride;
        pixels[row + x0..row + x1].fill(0);
    }
}

impl LampCanvas<'_> {
    fn copy_snapshot(&mut self, src: LampSource<'_>, space: Rect) -> Option<Rect> {
        let (width, height) = self.size;
        let bounds = Rect::new(self.origin.x, self.origin.y, width, height);
        let visible = space.intersection(bounds);
        if visible.is_empty() {
            return None;
        }
        let len = visible.width as usize;
        for y in visible.y..visible.bottom() {
            let from = ((y - space.y) * space.width + (visible.x - space.x)) as usize;
            let to = ((y - bounds.y) * width + (visible.x - bounds.x)) as usize;
            self.pixels[to..to + len].copy_from_slice(&src.pixels[from..from + len]);
        }
        Some(Rect::new(
            visible.x - bounds.x,
            visible.y - bounds.y,
            visible.width,
            visible.height,
        ))
    }
}

/// One horizontal scanline span mapped from source Y onto destination X.
#[derive(Debug, Clone, Copy, PartialEq)]
struct RowSpan {
    dst_left: f32,
    dst_right: f32,
    src_y: f32,
    v_cov: f32,
}

/// Title bar destination box and bottom-corner radius during `Fold`.
#[derive(Debug, Clone, Copy, PartialEq)]
struct TitleSpan {
    dst_y: i32,
    dst_h: i32,
    dst_left: f32,
    dst_right: f32,
    bottom_radius: f32,
}

#[derive(Debug, Clone, Copy)]
struct FoldParams {
    title: TitleSpan,
    body_top: f32,
    body_h: f32,
    cur_bottom: f32,
    slide: f32,
    neck_left: f32,
    neck_right: f32,
    base_left: f32,
    base_right: f32,
}

#[derive(Debug, Clone, Copy)]
struct FlyParams {
    total_h: f32,
    top_y: f32,
    bottom_y: f32,
    downward: bool,
    trail_left: f32,
    trail_right: f32,
    tip_left: f32,
    tip_right: f32,
}

/// Picks the target rectangle for `LampEnd::Fly`:
/// 1. Plinth's tray icon when visible and on the space's monitor;
/// 2. otherwise the primary monitor's notification area;
/// 3. otherwise the middle of the bottom edge of the space's work area.
pub(crate) fn lamp_target(
    tray_icon: Option<Rect>,
    space_monitor: Rect,
    space_work_area: Rect,
    primary_notification: Option<Rect>,
) -> Rect {
    if let Some(icon) = tray_icon.filter(|r| !r.is_empty() && contains_center(space_monitor, *r)) {
        return icon;
    }
    if let Some(notify) = primary_notification.filter(|r| !r.is_empty()) {
        return notify;
    }
    let w = 24.min(space_work_area.width.max(1));
    let h = 4.min(space_work_area.height.max(1));
    let x = space_work_area.x + (space_work_area.width - w) / 2;
    let y = space_work_area.bottom() - h;
    Rect::new(x, y, w, h)
}

/// Tight bounding overlay rectangle in screen coordinates covering the Magic
/// lamp motion for `space_rect` and `end`.
pub(crate) fn lamp_overlay_rect(space_rect: Rect, end: LampEnd) -> Rect {
    match end {
        LampEnd::Fold(folded) => rect_union(space_rect, folded),
        LampEnd::Fly(target) => {
            let bounds = rect_union(space_rect, target);
            Rect::new(
                bounds.x - FLY_OVERLAY_PAD,
                bounds.y - FLY_OVERLAY_PAD,
                bounds.width + FLY_OVERLAY_PAD * 2,
                bounds.height + FLY_OVERLAY_PAD * 2,
            )
        }
    }
}

fn fold_params(p: f32, rect: Rect, style: LampStyle, folded: Rect) -> FoldParams {
    let p = p.clamp(0.0, 1.0);
    let title_h = style.title_height.clamp(0, rect.height.max(0));
    let full_left = rect.x as f32;
    let full_right = rect.right() as f32;

    let bend = smoothstep((p / FOLD_BEND_END).clamp(0.0, 1.0));
    let slide = smootherstep(
        ((p - FOLD_SLIDE_START) / (FOLD_SLIDE_END - FOLD_SLIDE_START)).clamp(0.0, 1.0),
    );
    let pill_t = smootherstep((p / FOLD_PILL_END).clamp(0.0, 1.0));

    let title_left = lerp(full_left, folded.x as f32, pill_t);
    let title_right = lerp(full_right, folded.right() as f32, pill_t).max(title_left);
    let is_compact = folded.width < rect.width;

    let body_top = (rect.y + title_h) as f32;
    let body_h = (rect.height - title_h).max(0) as f32;
    let cur_bottom = body_top + body_h * (1.0 - slide);

    let (neck_left, neck_right) = if is_compact {
        (title_left, title_right)
    } else {
        let min_waist = MIN_WAIST_PX.min(rect.width.max(0) as f32);
        let target_waist = (rect.width as f32 * FULL_WIDTH_WAIST_FRAC).max(min_waist);
        let waist_w = lerp(rect.width as f32, target_waist, bend);
        let cx = full_left + rect.width as f32 * 0.5;
        (cx - waist_w * 0.5, cx + waist_w * 0.5)
    };
    let bottom_radius = if is_compact {
        if p <= FOLD_SLIDE_END {
            0.0
        } else {
            style.corner_radius
                * smoothstep(((p - FOLD_SLIDE_END) / (1.0 - FOLD_SLIDE_END)).clamp(0.0, 1.0))
        }
    } else if slide >= 1.0 {
        style.corner_radius
    } else {
        let clearance = (neck_left - full_left)
            .min(full_right - neck_right)
            .max(0.0);
        (style.corner_radius * bend).min(clearance)
    };
    let base_pull = bend * BASE_PULL_MAX;
    let base_left = lerp(full_left, neck_left, base_pull);
    let base_right = lerp(full_right, neck_right, base_pull);

    FoldParams {
        title: TitleSpan {
            dst_y: rect.y,
            dst_h: title_h,
            dst_left: title_left,
            dst_right: title_right,
            bottom_radius,
        },
        body_top,
        body_h,
        cur_bottom,
        slide,
        neck_left,
        neck_right,
        base_left,
        base_right,
    }
}

fn fold_body_row(params: &FoldParams, screen_y: i32) -> Option<RowSpan> {
    if params.body_h <= 0.0 || params.slide >= 1.0 {
        return None;
    }
    let y0 = screen_y as f32;
    let y1 = y0 + 1.0;
    let v_cov = (y1.min(params.cur_bottom) - y0.max(params.body_top)).clamp(0.0, 1.0);
    if v_cov <= 0.0 {
        return None;
    }
    let y_norm = (((y0 + 0.5) - params.body_top) / params.body_h).clamp(0.0, 1.0);
    let s = 0.5 - 0.5 * (PI * y_norm).cos();
    let dst_left = lerp(params.neck_left, params.base_left, s);
    let dst_right = lerp(params.neck_right, params.base_right, s).max(dst_left);
    let src_y = params.title.dst_h as f32 + (params.slide + y_norm).clamp(0.0, 1.0) * params.body_h;
    Some(RowSpan {
        dst_left,
        dst_right,
        src_y,
        v_cov,
    })
}

fn fly_params(p: f32, rect: Rect, target: Rect) -> Option<FlyParams> {
    let p = p.clamp(0.0, 1.0);
    let total_h = rect.height.max(0) as f32;
    if total_h <= 0.0 || rect.width <= 0 || p >= 1.0 {
        return None;
    }
    let center_y = rect.y as f32 + total_h * 0.5;
    let target_cy = target.y as f32 + target.height as f32 * 0.5;
    let downward = target_cy >= center_y;

    let reach_t = smootherstep((p * 2.4).clamp(0.0, 1.0));
    let trail_t = smoothstep((p * p).clamp(0.0, 1.0));
    let bend_t = smoothstep((p * 2.0).clamp(0.0, 1.0));
    let pull_t = smoothstep(p);

    let full_left = rect.x as f32;
    let full_right = rect.right() as f32;
    let tip_left = lerp(full_left, target.x as f32, bend_t);
    let tip_right = lerp(full_right, target.right() as f32, bend_t);
    let trail_left = lerp(full_left, target.x as f32, pull_t * 0.92);
    let trail_right = lerp(full_right, target.right() as f32, pull_t * 0.92);

    let (top_y, bottom_y) = if downward {
        let trail_y = lerp(rect.y as f32, target_cy, trail_t);
        let tip_y = lerp(rect.bottom() as f32, target_cy, reach_t).max(trail_y);
        (trail_y, tip_y)
    } else {
        let trail_y = lerp(rect.bottom() as f32, target_cy, trail_t);
        let tip_y = lerp(rect.y as f32, target_cy, reach_t).min(trail_y);
        (tip_y, trail_y)
    };
    if bottom_y - top_y <= 0.001 {
        return None;
    }

    Some(FlyParams {
        total_h,
        top_y,
        bottom_y,
        downward,
        trail_left,
        trail_right,
        tip_left,
        tip_right,
    })
}

fn fly_row(params: &FlyParams, screen_y: i32) -> Option<RowSpan> {
    let y0 = screen_y as f32;
    let y1 = y0 + 1.0;
    let v_cov = (y1.min(params.bottom_y) - y0.max(params.top_y)).clamp(0.0, 1.0);
    if v_cov <= 0.0 {
        return None;
    }
    let span_y = params.bottom_y - params.top_y;
    let s = (((y0 + 0.5) - params.top_y) / span_y).clamp(0.0, 1.0);
    let funnel_u = if params.downward { s } else { 1.0 - s };
    let k = 0.5 - 0.5 * (PI * funnel_u).cos();
    let dst_left = lerp(params.trail_left, params.tip_left, k);
    let dst_right = lerp(params.trail_right, params.tip_right, k).max(dst_left);
    let src_y = s * params.total_h;
    Some(RowSpan {
        dst_left,
        dst_right,
        src_y,
        v_cov,
    })
}

/// Paints one frame of Magic lamp at `progress` (`0.0` = open at `space_rect`,
/// `1.0` = collapsed into `end`) onto `canvas`, returning the tight canvas-local
/// bounding rect of every pixel written.
pub(crate) fn paint_lamp(
    canvas: &mut LampCanvas<'_>,
    src: LampSource<'_>,
    pyramid: &LampPyramid,
    progress: f32,
    space_rect: Rect,
    style: LampStyle,
    end: LampEnd,
) -> Option<Rect> {
    let (dst_w, dst_h) = canvas.size;
    let (src_w, src_h) = src.size;
    if dst_w <= 0 || dst_h <= 0 || src_w <= 0 || src_h <= 0 {
        return None;
    }
    // The open frame is the snapshot itself. Resampling it delays the
    // handoff from the live window, especially when hiding many spaces.
    if progress == 0.0 && src.size == (space_rect.width, space_rect.height) {
        return canvas.copy_snapshot(src, space_rect);
    }
    match end {
        LampEnd::Fold(folded) => {
            let params = fold_params(progress, space_rect, style, folded);
            let title_rect = paint_fold_title(canvas, src, params.title, style.title_right_keep);
            let body_rect = paint_fold_body(canvas, src, pyramid, &params);
            rect_union_opt(title_rect, body_rect)
        }
        LampEnd::Fly(target) => {
            let params = fly_params(progress, space_rect, target)?;
            paint_fly_body(canvas, src, pyramid, &params)
        }
    }
}

fn paint_fold_title(
    canvas: &mut LampCanvas<'_>,
    src: LampSource<'_>,
    title: TitleSpan,
    title_right_keep: i32,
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

    for dy in dy0..dy1 {
        let local_y = (dy - (title.dst_y - canvas.origin.y)) as f32 + 0.5;
        let samples = SampleRow::new(src, local_y);
        let dst_row = dy as usize * dst_w as usize;
        let in_bottom_corners = r > 0.0 && local_y > title_h_f - r;

        for dx in dx0..dx1 {
            let h_cov =
                ((dx as f32 + 1.0).min(right_px) - (dx as f32).max(left_px)).clamp(0.0, 1.0);
            if h_cov <= 0.0 {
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

fn paint_fold_body(
    canvas: &mut LampCanvas<'_>,
    src: LampSource<'_>,
    pyramid: &LampPyramid,
    params: &FoldParams,
) -> Option<Rect> {
    let (_, dst_h) = canvas.size;
    let dy0 = ((params.body_top.floor() as i32) - canvas.origin.y).clamp(0, dst_h);
    let dy1 = ((params.cur_bottom.ceil() as i32) - canvas.origin.y).clamp(0, dst_h);
    paint_body_rows(canvas, src, pyramid, 1.0, dy0..dy1, |screen_y| {
        fold_body_row(params, screen_y)
    })
}

fn paint_fly_body(
    canvas: &mut LampCanvas<'_>,
    src: LampSource<'_>,
    pyramid: &LampPyramid,
    params: &FlyParams,
) -> Option<Rect> {
    let (_, dst_h) = canvas.size;
    let dy0 = ((params.top_y.floor() as i32) - canvas.origin.y).clamp(0, dst_h);
    let dy1 = ((params.bottom_y.ceil() as i32) - canvas.origin.y).clamp(0, dst_h);
    let scale_y = (params.bottom_y - params.top_y) / params.total_h.max(1.0);
    paint_body_rows(canvas, src, pyramid, scale_y, dy0..dy1, |screen_y| {
        fly_row(params, screen_y)
    })
}

fn paint_body_rows(
    canvas: &mut LampCanvas<'_>,
    src: LampSource<'_>,
    pyramid: &LampPyramid,
    scale_y: f32,
    dy_range: std::ops::Range<i32>,
    row_fn: impl Fn(i32) -> Option<RowSpan>,
) -> Option<Rect> {
    let (dst_w, _) = canvas.size;
    let (src_w, src_h) = src.size;
    let max_level = pyramid.max_level();
    let mut dirty: Option<Rect> = None;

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
        let w_lod = if hi_idx == lo_idx {
            0
        } else {
            weight(lod - lo_idx as f32)
        };
        let v = row.src_y / src_h as f32;
        let lo_src = pyramid.level(src, lo_idx);
        let lo_samples = SampleRow::new(lo_src, v * lo_src.size.1 as f32);
        let lo_step = lo_src.size.0 as f32 / span_w;
        let hi = (w_lod > 0).then(|| {
            let hi_src = pyramid.level(src, hi_idx);
            let samples = SampleRow::new(hi_src, v * hi_src.size.1 as f32);
            (samples, hi_src.size.0 as f32 / span_w)
        });
        let dst_row = dy as usize * dst_w as usize;

        for dx in dx0..dx1 {
            let h_cov =
                ((dx as f32 + 1.0).min(right_px) - (dx as f32).max(left_px)).clamp(0.0, 1.0);
            let cov = h_cov * row.v_cov;
            if cov <= 0.0 {
                continue;
            }
            let x_rel = dx as f32 + 0.5 - left_px;
            let lo_px = lo_samples.sample(x_rel * lo_step);
            let pixel = match &hi {
                Some((hi_samples, hi_step)) => {
                    let hi_px = hi_samples.sample(x_rel * *hi_step);
                    mix(lo_px, hi_px, w_lod)
                }
                None => lo_px,
            };
            canvas.pixels[dst_row + dx as usize] = covered(pixel, cov);
        }
        dirty = rect_union_opt(dirty, Some(Rect::new(dx0, dy, dx1 - dx0, 1)));
    }
    dirty
}

/// The vertical neighbours and their blend stay fixed across a scanline.
struct SampleRow<'a> {
    top: &'a [u32],
    bottom: &'a [u32],
    weight: u32,
}

impl<'a> SampleRow<'a> {
    fn new(src: LampSource<'a>, sy: f32) -> Self {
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

    fn sample(&self, sx: f32) -> u32 {
        let last = self.top.len() - 1;
        let x = (sx - 0.5).clamp(0.0, last as f32);
        let x0 = x as usize;
        let x1 = (x0 + 1).min(last);
        let wx = weight(x - x0 as f32);
        let top = mix(self.top[x0], self.top[x1], wx);
        if self.weight == 0 {
            return top;
        }
        let bottom = mix(self.bottom[x0], self.bottom[x1], wx);
        mix(top, bottom, self.weight)
    }
}

fn avg2(a: u32, b: u32) -> u32 {
    const MASK: u32 = 0x00ff_00ff;
    let pair = |x: u32, y: u32| (((x & MASK) + (y & MASK) + 0x0001_0001) >> 1) & MASK;
    pair(a, b) | (pair(a >> 8, b >> 8) << 8)
}

fn avg4(a: u32, b: u32, c: u32, d: u32) -> u32 {
    const MASK: u32 = 0x00ff_00ff;
    let pair = |x: u32, y: u32, z: u32, w: u32| {
        (((x & MASK) + (y & MASK) + (z & MASK) + (w & MASK) + 0x0002_0002) >> 2) & MASK
    };
    pair(a, b, c, d) | (pair(a >> 8, b >> 8, c >> 8, d >> 8) << 8)
}

pub(crate) fn rect_union_opt(a: Option<Rect>, b: Option<Rect>) -> Option<Rect> {
    match (a, b) {
        (None, other) | (other, None) => other,
        (Some(a), Some(b)) => Some(rect_union(a, b)),
    }
}

fn weight(t: f32) -> u32 {
    (t * 256.0 + 0.5) as u32
}

/// Blend two channels at a time. Each weighted sum fits in 16 bits,
/// including the half-unit bias for rounding.
fn mix(a: u32, b: u32, w: u32) -> u32 {
    if a == b {
        return a;
    }
    const MASK: u32 = 0x00ff_00ff;
    let pair =
        |a: u32, b: u32| (((a & MASK) * (256 - w) + (b & MASK) * w + 0x0080_0080) >> 8) & MASK;
    pair(a, b) | (pair(a >> 8, b >> 8) << 8)
}

fn covered(pixel: u32, coverage: f32) -> u32 {
    if coverage == 1.0 {
        pixel
    } else {
        mix(0, pixel, weight(coverage))
    }
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn contains_center(outer: Rect, inner: Rect) -> bool {
    let cx = inner.x + inner.width / 2;
    let cy = inner.y + inner.height / 2;
    cx >= outer.x && cx < outer.right() && cy >= outer.y && cy < outer.bottom()
}

fn rect_union(a: Rect, b: Rect) -> Rect {
    if a.is_empty() {
        return b;
    }
    if b.is_empty() {
        return a;
    }
    let left = a.x.min(b.x);
    let top = a.y.min(b.y);
    let right = a.right().max(b.right());
    let bottom = a.bottom().max(b.bottom());
    Rect::new(left, top, right - left, bottom - top)
}

fn smoothstep(x: f32) -> f32 {
    let t = x.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn smootherstep(x: f32) -> f32 {
    let t = x.clamp(0.0, 1.0);
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPACE: Rect = Rect::new(200, 120, 320, 400);
    const TITLE_H: i32 = 36;
    const STYLE: LampStyle = LampStyle {
        title_height: TITLE_H,
        title_right_keep: 40,
        corner_radius: 8.0,
    };
    const FULL_FOLDED: Rect = Rect::new(200, 120, 320, TITLE_H);
    const TARGET: Rect = Rect::new(1500, 1040, 24, 24);

    #[test]
    fn progress_zero_tiles_space_rect_pixel_exactly() {
        let mut src = vec![0u32; (SPACE.width * SPACE.height) as usize];
        for y in 0..SPACE.height {
            for x in 0..SPACE.width {
                let r = (x & 0xff) as u32;
                let g = (y & 0xff) as u32;
                src[(y * SPACE.width + x) as usize] = 0xFF00_0000 | (r << 16) | (g << 8) | 0x42;
            }
        }
        let mut dst = vec![0u32; (SPACE.width * SPACE.height) as usize];
        let mut canvas = LampCanvas {
            pixels: &mut dst,
            origin: SPACE.origin(),
            size: (SPACE.width, SPACE.height),
        };
        let src = LampSource {
            pixels: &src,
            size: (SPACE.width, SPACE.height),
        };
        let pyramid = LampPyramid::new(src.pixels, src.size, LampEnd::Fold(FULL_FOLDED));
        let dirty = paint_lamp(
            &mut canvas,
            src,
            &pyramid,
            0.0,
            SPACE,
            STYLE,
            LampEnd::Fold(FULL_FOLDED),
        );
        assert_eq!(dirty, Some(Rect::new(0, 0, SPACE.width, SPACE.height)));
        assert_eq!(
            dst, src.pixels,
            "p=0.0 must reproduce source pixels exactly"
        );
    }

    #[test]
    fn open_fly_copies_only_the_visible_snapshot_into_a_padded_canvas() {
        let mut dst = [0; 10];
        let mut canvas = LampCanvas {
            pixels: &mut dst,
            origin: Point::new(-2, 1),
            size: (5, 2),
        };
        let src = LampSource {
            pixels: &[1, 2, 3, 4, 5, 6, 7, 8, 9],
            size: (3, 3),
        };
        let pyramid = LampPyramid::new(src.pixels, src.size, LampEnd::Fly(TARGET));
        let dirty = paint_lamp(
            &mut canvas,
            src,
            &pyramid,
            0.0,
            Rect::new(-3, 0, 3, 3),
            STYLE,
            LampEnd::Fly(TARGET),
        );
        assert_eq!(dirty, Some(Rect::new(0, 0, 2, 2)));
        assert_eq!(dst, [5, 6, 0, 0, 0, 8, 9, 0, 0, 0]);
    }

    #[test]
    fn scanlines_interpolate_premultiplied_channels_and_clamp_at_edges() {
        let src = LampSource {
            pixels: &[0xff80_0000, 0x8000_8000, 0x4000_0040, 0],
            size: (2, 2),
        };
        let row = SampleRow::new(src, 1.0);
        assert_eq!(row.sample(1.0), 0x7020_2010);
        assert_eq!(covered(row.sample(1.0), 0.5), 0x3810_1008);
        assert_eq!(SampleRow::new(src, -1.0).sample(-1.0), src.pixels[0]);
        assert_eq!(SampleRow::new(src, 3.0).sample(3.0), 0);
        assert_eq!(mix(0, u32::MAX, 256), u32::MAX);
    }

    #[test]
    fn trilinear_mip_attenuates_smoothly_across_level_boundaries() {
        let w = 64i32;
        let mut pixels = vec![0xff00_0000u32; w as usize];
        for x in (0..w as usize).step_by(2) {
            pixels[x] = 0xffff_ffff;
        }
        let src = LampSource {
            pixels: &pixels,
            size: (w, 1),
        };
        let pyramid = LampPyramid::new(src.pixels, src.size, LampEnd::Fold(FULL_FOLDED));
        let mean_luma = |scale: f32| -> f32 {
            let span_w = (w as f32 * scale).max(1.0);
            let lod = (-scale.clamp(1e-4, 1.0).log2())
                .max(0.0)
                .min(pyramid.max_level() as f32);
            let lo_idx = (lod.floor() as usize).min(pyramid.max_level());
            let hi_idx = (lo_idx + 1).min(pyramid.max_level());
            let w_lod = if hi_idx == lo_idx {
                0
            } else {
                weight(lod - lo_idx as f32)
            };
            let lo_src = pyramid.level(src, lo_idx);
            let hi_src = pyramid.level(src, hi_idx);
            let lo_row = SampleRow::new(lo_src, 0.5);
            let hi_row = SampleRow::new(hi_src, 0.5);
            let mut sum = 0u64;
            let count = span_w.ceil() as usize;
            for dx in 0..count {
                let x_rel = dx as f32 + 0.5;
                let lo_px = lo_row.sample(x_rel * lo_src.size.0 as f32 / span_w);
                let px = if w_lod > 0 {
                    let hi_px = hi_row.sample(x_rel * hi_src.size.0 as f32 / span_w);
                    mix(lo_px, hi_px, w_lod)
                } else {
                    lo_px
                };
                sum += u64::from(px & 0xff);
            }
            sum as f32 / count as f32
        };
        let samples: Vec<f32> = [0.55, 0.50, 0.45, 0.25, 0.125]
            .into_iter()
            .map(mean_luma)
            .collect();
        for pair in samples.windows(2) {
            assert!(
                (pair[0] - pair[1]).abs() < 12.0,
                "abrupt mip jump between {} and {}: {samples:?}",
                pair[0],
                pair[1]
            );
        }
        // A 1-pixel stripe averages to ~127.5 in mip level 1 and stays stable at 0.25 and 0.125.
        assert!((samples[1] - 127.5).abs() < 8.0, "samples={samples:?}");
        assert!((samples[3] - 127.5).abs() < 8.0, "samples={samples:?}");
        assert!((samples[4] - 127.5).abs() < 8.0, "samples={samples:?}");
    }

    #[test]
    fn fold_bottom_corners_do_not_notch_while_body_is_attached() {
        // Early full-width fold: clearance outside the pinched neck limits bottom_radius.
        let early = fold_params(0.05, SPACE, STYLE, FULL_FOLDED);
        let early_clearance =
            (early.neck_left - SPACE.x as f32).min(SPACE.right() as f32 - early.neck_right);
        assert!(
            early.title.bottom_radius <= early_clearance + 1e-4,
            "early full-width radius {} must not exceed neck clearance {}",
            early.title.bottom_radius,
            early_clearance
        );
        let p0 = fold_params(0.0, SPACE, STYLE, FULL_FOLDED);
        assert_eq!(p0.title.bottom_radius, 0.0);

        // Compact fold stays square-bottomed until the body finishes sliding away.
        let pill = Rect::new(300, 120, 120, TITLE_H);
        for p in [0.0, 0.5, 0.85, FOLD_SLIDE_END] {
            let params = fold_params(p, SPACE, STYLE, pill);
            assert_eq!(
                params.title.bottom_radius, 0.0,
                "compact fold at p={p} must not notch while body is attached"
            );
        }
        assert!(fold_params(0.96, SPACE, STYLE, pill).title.bottom_radius > 0.0);
        assert_eq!(
            fold_params(1.0, SPACE, STYLE, pill).title.bottom_radius,
            STYLE.corner_radius
        );
    }

    #[test]
    fn clear_rect_zeroes_only_the_clamped_subrect() {
        let mut pixels = vec![0xFFFF_FFFFu32; 5 * 4];
        clear_rect(&mut pixels, 5, 4, Some(Rect::new(2, 1, 10, 2)));
        for y in 0..4 {
            for x in 0..5 {
                let inside = (2..5).contains(&x) && (1..3).contains(&y);
                assert_eq!(pixels[y * 5 + x] == 0, inside, "({x},{y})");
            }
        }
    }

    #[test]
    fn full_width_fold_pinches_waist_and_tapers_tail_without_pancake() {
        let early = fold_params(0.25, SPACE, STYLE, FULL_FOLDED);
        let early_bottom = fold_body_row(&early, early.cur_bottom.floor() as i32 - 1).unwrap();
        assert!(
            early_bottom.dst_right - early_bottom.dst_left >= SPACE.width as f32 * 0.94,
            "Stage 1 bottom stays wide: {}",
            early_bottom.dst_right - early_bottom.dst_left
        );

        let stage1 = fold_params(0.45, SPACE, STYLE, FULL_FOLDED);
        let top_row = fold_body_row(&stage1, SPACE.y + TITLE_H).unwrap();
        let top_w = top_row.dst_right - top_row.dst_left;
        assert!(
            (top_w - SPACE.width as f32 * FULL_WIDTH_WAIST_FRAC).abs() < 2.0,
            "Stage 1 neck pinches to ~24% waist: {top_w}"
        );

        let late = fold_params(0.85, SPACE, STYLE, FULL_FOLDED);
        let tail_row = fold_body_row(&late, late.cur_bottom.floor() as i32 - 1).unwrap();
        let tail_w = tail_row.dst_right - tail_row.dst_left;
        assert!(
            tail_w < SPACE.width as f32 * 0.35,
            "late fold tail tapers smoothly into waist (no wide pancake): {tail_w}"
        );

        let done = fold_params(1.0, SPACE, STYLE, FULL_FOLDED);
        assert_eq!(done.title.dst_left, FULL_FOLDED.x as f32);
        assert_eq!(done.title.dst_right, FULL_FOLDED.right() as f32);
        assert_eq!(done.title.bottom_radius, STYLE.corner_radius);
        assert!(fold_body_row(&done, SPACE.y + TITLE_H).is_none());
    }

    #[test]
    fn compact_fold_shrinks_title_without_squishing_and_meets_body_neck() {
        for pill in [
            Rect::new(200, 120, 120, TITLE_H), // Left
            Rect::new(300, 120, 120, TITLE_H), // Center
            Rect::new(400, 120, 120, TITLE_H), // Right
        ] {
            let mid = fold_params(0.35, SPACE, STYLE, pill);
            let title_w = mid.title.dst_right - mid.title.dst_left;
            assert!(title_w > 120.0 && title_w < SPACE.width as f32);
            let top_body = fold_body_row(&mid, SPACE.y + TITLE_H).unwrap();
            assert!(
                (top_body.dst_left - mid.title.dst_left).abs() < 1.0
                    && (top_body.dst_right - mid.title.dst_right).abs() < 1.0,
                "body neck meets shrinking pill cleanly: {:?} vs {:?}",
                (top_body.dst_left, top_body.dst_right),
                (mid.title.dst_left, mid.title.dst_right)
            );

            let done = fold_params(1.0, SPACE, STYLE, pill);
            assert_eq!(done.title.dst_left, pill.x as f32);
            assert_eq!(done.title.dst_right, pill.right() as f32);
            assert_eq!(done.title.bottom_radius, STYLE.corner_radius);
            assert!(fold_body_row(&done, SPACE.y + TITLE_H).is_none());
        }

        // Verify left-side icon/text and right-side chevron/lock markers stay at
        // 1:1 un-squished offsets from the left and right edges of the shrinking pill.
        let mut src = vec![0xFF20_2020u32; (SPACE.width * SPACE.height) as usize];
        let left_mark_x = 18;
        let right_mark_from_right = 18;
        let right_mark_x = SPACE.width - right_mark_from_right;
        let mark_y = TITLE_H / 2;
        src[(mark_y * SPACE.width + left_mark_x) as usize] = 0xFF00_FF00;
        src[(mark_y * SPACE.width + right_mark_x) as usize] = 0xFFFF_0000;

        let pill = Rect::new(300, 120, 120, TITLE_H);
        let p = 0.5;
        let params = fold_params(p, SPACE, STYLE, pill);
        let mut dst = vec![0u32; (SPACE.width * SPACE.height) as usize];
        let mut canvas = LampCanvas {
            pixels: &mut dst,
            origin: SPACE.origin(),
            size: (SPACE.width, SPACE.height),
        };
        let src = LampSource {
            pixels: &src,
            size: (SPACE.width, SPACE.height),
        };
        let pyramid = LampPyramid::new(src.pixels, src.size, LampEnd::Fold(pill));
        paint_lamp(
            &mut canvas,
            src,
            &pyramid,
            p,
            SPACE,
            STYLE,
            LampEnd::Fold(pill),
        );
        let dst_left_x =
            (params.title.dst_left - SPACE.x as f32 + left_mark_x as f32).round() as i32;
        let dst_right_x =
            (params.title.dst_right - SPACE.x as f32 - right_mark_from_right as f32).round() as i32;
        let max_green = (-1..=1)
            .map(|dx| (dst[(mark_y * SPACE.width + dst_left_x + dx) as usize] >> 8) & 0xff)
            .max()
            .unwrap();
        let max_red = (-1..=1)
            .map(|dx| (dst[(mark_y * SPACE.width + dst_right_x + dx) as usize] >> 16) & 0xff)
            .max()
            .unwrap();
        assert!(
            max_green > 150,
            "left title marker stays un-squished at offset {left_mark_x}: g={max_green}"
        );
        assert!(
            max_red > 150,
            "right title marker stays un-squished at -{right_mark_from_right}: r={max_red}"
        );
    }

    #[test]
    fn fly_end_streams_smoothly_per_scanline_and_collapses_at_target() {
        for p in [0.0, 0.25, 0.5, 0.75] {
            let params = fly_params(p, SPACE, TARGET).unwrap();
            let y0 = params.top_y.floor() as i32;
            let y1 = params.bottom_y.ceil() as i32;
            let mut prev_src_y = -1.0f32;
            for y in y0..y1 {
                if let Some(row) = fly_row(&params, y) {
                    assert!(row.dst_right >= row.dst_left);
                    assert!(row.src_y >= prev_src_y);
                    prev_src_y = row.src_y;
                }
            }
        }
        assert!(fly_params(1.0, SPACE, TARGET).is_none());
    }

    #[test]
    fn bilinear_subpixel_edge_and_bottom_corner_aa_are_smooth() {
        let src = vec![0xFFFF_FFFF; 20 * 20];
        let mut dst = vec![0u32; 30 * 20];
        let title = TitleSpan {
            dst_y: 0,
            dst_h: 20,
            dst_left: 2.5,
            dst_right: 20.25,
            bottom_radius: 8.0,
        };
        let mut canvas = LampCanvas {
            pixels: &mut dst,
            origin: Point::ZERO,
            size: (30, 20),
        };
        let dirty = paint_fold_title(
            &mut canvas,
            LampSource {
                pixels: &src,
                size: (20, 20),
            },
            title,
            8,
        );
        assert_eq!(dirty, Some(Rect::new(2, 0, 19, 20)));
        // Top scanline: left half-covered pixel x=2 gets ~50% alpha, interior x=3 gets 100%, right x=20 ~25%.
        let a_left = (dst[2] >> 24) & 0xff;
        let a_mid = (dst[3] >> 24) & 0xff;
        let a_right = (dst[20] >> 24) & 0xff;
        assert!((120..=136).contains(&a_left), "left AA alpha={a_left}");
        assert_eq!(a_mid, 255);
        assert!((56..=72).contains(&a_right), "right AA alpha={a_right}");
        // Bottom corner (x=3, y=19) is outside the 8 px rounded corner and stays transparent.
        assert_eq!(dst[19 * 30 + 3], 0, "rounded bottom-left corner clipped");
    }

    #[test]
    fn target_picker_covers_all_three_fallbacks() {
        let mon = Rect::new(0, 0, 1920, 1080);
        let work = Rect::new(0, 0, 1920, 1040);
        let tray_on_mon = Rect::new(1800, 1048, 24, 24);
        let tray_other_mon = Rect::new(3800, 1048, 24, 24);
        let primary_notify = Rect::new(1600, 1032, 320, 48);

        assert_eq!(
            lamp_target(Some(tray_on_mon), mon, work, Some(primary_notify)),
            tray_on_mon
        );
        assert_eq!(
            lamp_target(Some(tray_other_mon), mon, work, Some(primary_notify)),
            primary_notify
        );
        let fallback = lamp_target(None, mon, work, None);
        assert_eq!(fallback.x + fallback.width / 2, work.x + work.width / 2);
        assert_eq!(fallback.bottom(), work.bottom());
    }

    #[test]
    fn overlay_rect_is_tight_for_fold_and_fly() {
        let folded = Rect::new(200, 120, 110, TITLE_H);
        assert_eq!(lamp_overlay_rect(SPACE, LampEnd::Fold(folded)), SPACE);

        let fly = lamp_overlay_rect(SPACE, LampEnd::Fly(TARGET));
        let expected_union = rect_union(SPACE, TARGET);
        assert_eq!(fly.x, expected_union.x - FLY_OVERLAY_PAD);
        assert_eq!(fly.y, expected_union.y - FLY_OVERLAY_PAD);
        assert_eq!(fly.width, expected_union.width + FLY_OVERLAY_PAD * 2);
        assert_eq!(fly.height, expected_union.height + FLY_OVERLAY_PAD * 2);
    }

    fn blend_over(fg: u32, bg: u32) -> u32 {
        let fa = (fg >> 24) & 0xff;
        if fa == 255 {
            return fg;
        }
        if fa == 0 {
            return bg;
        }
        let inv = 255 - fa;
        let ch = |shift: u32| {
            let f = (fg >> shift) & 0xff;
            let b = (bg >> shift) & 0xff;
            (f + (b * inv + 127) / 255).min(255)
        };
        0xFF00_0000 | (ch(16) << 16) | (ch(8) << 8) | ch(0)
    }

    fn sample_space_pixels(w: i32, h: i32, title_h: i32, radius: i32) -> Vec<u32> {
        let mut pixels = vec![0u32; (w * h) as usize];
        let r = radius as f32;
        for y in 0..h {
            for x in 0..w {
                let lx = x as f32 + 0.5;
                let ly = y as f32 + 0.5;
                let mut inside = true;
                if r > 0.0 {
                    let cx = if lx < r {
                        Some(r)
                    } else if lx > w as f32 - r {
                        Some(w as f32 - r)
                    } else {
                        None
                    };
                    let cy = if ly < r {
                        Some(r)
                    } else if ly > h as f32 - r {
                        Some(h as f32 - r)
                    } else {
                        None
                    };
                    if let (Some(cx), Some(cy)) = (cx, cy)
                        && (lx - cx).hypot(ly - cy) > r
                    {
                        inside = false;
                    }
                }
                if !inside {
                    continue;
                }
                let is_border = x == 0 || y == 0 || x == w - 1 || y == h - 1;
                let mut c = if is_border {
                    0xFF60_6060
                } else if y < title_h {
                    0xFF34_3842
                } else {
                    0xFF22_252D
                };
                // Left title icon + title bar text block.
                if (12..26).contains(&x) && (9..23).contains(&y) {
                    c = 0xFF4C_C2FF;
                } else if (32..116).contains(&x) && (12..20).contains(&y) {
                    c = 0xFFE6_E9EF;
                } else if (w - 42..w - 28).contains(&x) && (11..21).contains(&y) {
                    c = 0xFFD0_D5E0;
                } else if (w - 22..w - 10).contains(&x) && (11..21).contains(&y) {
                    c = 0xFFE8_B054;
                }
                // Item grid tiles in body.
                if y >= title_h + 16 && y < h - 16 && x >= 16 && x < w - 16 {
                    let gx = (x - 16) % 72;
                    let gy = (y - title_h - 16) % 72;
                    if gx < 48 && gy < 48 {
                        c = 0xFF56_7AA8;
                    } else if gx < 48 && (52..60).contains(&gy) {
                        c = 0xFFD2_D8E2;
                    }
                }
                pixels[(y * w + x) as usize] = c;
            }
        }
        pixels
    }

    #[test]
    #[ignore = "measure scanline painting in a release build"]
    fn lamp_frame_cost() {
        use std::hint::black_box;
        use std::time::Instant;

        let space = Rect::new(100, 100, 800, 600);
        let pixels = sample_space_pixels(space.width, space.height, TITLE_H, 8);
        let src = LampSource {
            pixels: &pixels,
            size: (space.width, space.height),
        };
        for end in [
            LampEnd::Fold(Rect::new(space.x, space.y, space.width, TITLE_H)),
            LampEnd::Fold(Rect::new(space.x, space.y, 180, TITLE_H)),
            LampEnd::Fly(TARGET),
        ] {
            let pyramid = LampPyramid::new(src.pixels, src.size, end);
            let bounds = lamp_overlay_rect(space, end);
            let mut canvas = LampCanvas {
                pixels: &mut vec![0; (bounds.width * bounds.height) as usize],
                origin: bounds.origin(),
                size: (bounds.width, bounds.height),
            };
            let mut samples = Vec::new();
            let mut dirty: Option<Rect> = None;
            for _ in 0..5 {
                for frame in 0..24 {
                    let start = Instant::now();
                    clear_rect(canvas.pixels, bounds.width, bounds.height, dirty);
                    dirty = paint_lamp(
                        &mut canvas,
                        src,
                        &pyramid,
                        frame as f32 / 24.0,
                        space,
                        STYLE,
                        end,
                    );
                    black_box(&canvas.pixels);
                    samples.push(start.elapsed());
                }
            }
            samples.sort_unstable();
            println!(
                "{end:?} median {:?}, p95 {:?}",
                samples[samples.len() / 2],
                samples[samples.len() * 95 / 100]
            );
        }
    }

    /// Writes Magic lamp contact sheets to `%TEMP%\plinth-lamp-*.png` for
    /// visual review without a screen. Run with:
    /// `cargo test -p plinth-platform lamp_sheet -- --ignored --nocapture`
    #[test]
    #[ignore = "writes contact sheets; run by hand"]
    fn lamp_sheet() {
        use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
        // SAFETY: COM on this test thread, matching the other offscreen tests.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        const BACKDROP: u32 = 0xFF80_8080;
        let w = 260;
        let h = 220;
        let title_h = 32;
        let space = Rect::new(20, 20, w, h);
        let style = LampStyle {
            title_height: title_h,
            title_right_keep: 46,
            corner_radius: 8.0,
        };
        let src = sample_space_pixels(w, h, title_h, 8);
        let steps = [0.0, 0.125, 0.25, 0.375, 0.5, 0.625, 0.75, 0.875, 1.0];

        let cases = [
            (
                "full-fold",
                Rect::new(0, 0, 300, 260),
                LampEnd::Fold(Rect::new(20, 20, w, title_h)),
            ),
            (
                "compact-left",
                Rect::new(0, 0, 300, 260),
                LampEnd::Fold(Rect::new(20, 20, 165, title_h)),
            ),
            (
                "compact-center",
                Rect::new(0, 0, 300, 260),
                LampEnd::Fold(Rect::new(20 + (w - 165) / 2, 20, 165, title_h)),
            ),
            (
                "compact-right",
                Rect::new(0, 0, 300, 260),
                LampEnd::Fold(Rect::new(20 + w - 165, 20, 165, title_h)),
            ),
            (
                "fly",
                Rect::new(0, 0, 340, 320),
                LampEnd::Fly(Rect::new(290, 285, 24, 24)),
            ),
        ];

        for (name, cell, end) in cases {
            let cols = 3;
            let rows = 3;
            let sheet_w = cell.width * cols;
            let sheet_h = cell.height * rows;
            let mut sheet = vec![BACKDROP; (sheet_w * sheet_h) as usize];
            let mut frame_buf = vec![0u32; (cell.width * cell.height) as usize];

            let pyramid = LampPyramid::new(&src, (w, h), end);
            for (idx, p) in steps.iter().enumerate() {
                frame_buf.fill(0);
                let mut canvas = LampCanvas {
                    pixels: &mut frame_buf,
                    origin: cell.origin(),
                    size: (cell.width, cell.height),
                };
                paint_lamp(
                    &mut canvas,
                    LampSource {
                        pixels: &src,
                        size: (w, h),
                    },
                    &pyramid,
                    *p,
                    space,
                    style,
                    end,
                );
                let ox = (idx as i32 % cols) * cell.width;
                let oy = (idx as i32 / cols) * cell.height;
                for y in 0..cell.height {
                    for x in 0..cell.width {
                        let fg = frame_buf[(y * cell.width + x) as usize];
                        let dst_idx = ((oy + y) * sheet_w + ox + x) as usize;
                        sheet[dst_idx] = blend_over(fg, BACKDROP);
                    }
                }
            }
            let path = std::env::temp_dir().join(format!("plinth-lamp-{name}.png"));
            crate::render::d2d::png::write_pixels(&sheet, sheet_w as u32, sheet_h as u32, &path)
                .unwrap_or_else(|error| panic!("could not write {}: {error}", path.display()));
            println!("{}", path.display());
        }
    }
}
