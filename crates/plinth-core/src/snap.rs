//! Magnetic space-to-space alignment, auto-gap inference, and live guide
//! geometry.
//!
//! When dragging or resizing a space, this module snaps edges and centers to
//! sibling spaces, workspace margins, and an inferred gutter distance derived
//! from existing spaces on the same monitor, falling back to the DPI-scaled
//! desktop grid when no neighbor target is within threshold.

use crate::geometry::{Point, Rect, Size};
use crate::layout::{GridSpec, clamp_to_bounds, resize_rect, snap_to_grid};
use crate::placement::{DEFAULT_SPACE_GAP, horizontal_gaps, median, spans_overlap, vertical_gaps};
use crate::space::{ResizeEdges, Space};
use crate::view::ViewMode;
use crate::view_layout::{ViewLayout, ViewMetrics};

/// Default magnetic snap distance at 96 DPI.
const SNAP_THRESHOLD_PX: i32 = 10;
/// Fallback gutter at 96 DPI when fewer than two spaces establish one.
const DEFAULT_AUTO_GAP_PX: i32 = DEFAULT_SPACE_GAP;
/// Smallest positive gutter treated as an intentional space gap at 96 DPI.
const MIN_AUTO_GAP_PX: i32 = 8;
/// Largest positive gutter treated as an intentional space gap at 96 DPI.
const MAX_AUTO_GAP_PX: i32 = 64;
/// Longest neighbor distance at 96 DPI that emits a gap measurement guide.
const MAX_MEASURE_GAP_PX: i32 = 240;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GuideAxis {
    Horizontal,
    Vertical,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AlignmentGuide {
    pub axis: GuideAxis,
    /// X coordinate for `Vertical`, Y coordinate for `Horizontal`.
    pub position: i32,
    pub span_start: i32,
    pub span_end: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GapGuide {
    pub axis: GuideAxis,
    pub start: i32,
    pub end: i32,
    /// Midpoint on the perpendicular axis where the dimension line sits.
    pub cross_position: i32,
    pub pixels: i32,
    /// True when another gutter on this monitor shares this pixel distance.
    pub equal_to_others: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SnapGuides {
    pub alignments: Vec<AlignmentGuide>,
    pub gaps: Vec<GapGuide>,
}

impl SnapGuides {
    pub fn is_empty(&self) -> bool {
        self.alignments.is_empty() && self.gaps.is_empty()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SnapOptions {
    /// The step an axis falls back to, 0 for none.
    pub grid_step: (i32, i32),
    pub space_snap: bool,
    pub threshold: i32,
    pub default_gap: i32,
    pub min_gap: i32,
    pub max_gap: i32,
    pub max_measure_gap: i32,
}

impl SnapOptions {
    /// Builds physical-pixel options scaled for a monitor display factor (`1.0`
    /// = 96 DPI).
    pub fn for_scale(grid_step: i32, space_snap: bool, scale: f32) -> Self {
        let scale = if scale.is_finite() {
            scale.max(0.5)
        } else {
            1.0
        };
        let min_gap = scale_px(MIN_AUTO_GAP_PX, scale).max(1);
        let max_gap = scale_px(MAX_AUTO_GAP_PX, scale).max(min_gap);
        Self {
            grid_step: (grid_step.max(0), grid_step.max(0)),
            space_snap,
            threshold: scale_px(SNAP_THRESHOLD_PX, scale).max(1),
            default_gap: scale_px(DEFAULT_AUTO_GAP_PX, scale).clamp(min_gap, max_gap),
            min_gap,
            max_gap,
            max_measure_gap: scale_px(MAX_MEASURE_GAP_PX, scale).max(max_gap),
        }
    }

    /// These options without a grid step on the axes that `fit_resized_rect`
    /// then rounds to whole cells of `space`, so the size it rounds is the one
    /// the pointer asks for.
    pub fn before_fit(self, space: &Space) -> Self {
        let step_x = if space.view().mode.rows_fill_width() {
            self.grid_step.0
        } else {
            0
        };
        Self {
            grid_step: (step_x, 0),
            ..self
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SnapResult {
    pub rect: Rect,
    pub auto_gap: (i32, i32),
    pub guides: SnapGuides,
}

/// A resize's snapped placement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResizeSnap {
    pub snap: SnapResult,
    /// The dragged edges that line up with another space, by its edge, the
    /// gutter beside it, or its size. Fitting whole cells must leave these
    /// alone, or the space could never meet a neighbor whose rows end
    /// elsewhere.
    pub held_edges: ResizeEdges,
}

fn scale_px(px: i32, scale: f32) -> i32 {
    ((px as f32) * scale).round() as i32
}

fn monitor_spaces(others: &[Rect], bounds: Rect) -> Vec<Rect> {
    others
        .iter()
        .copied()
        .filter(|rect| !rect.is_empty() && rect.intersects(bounds))
        .collect()
}

/// Infers `(gap_x, gap_y)` for `bounds` from the median existing neighbor
/// gutters on that monitor, falling back across axes and then to `default_gap`.
pub fn auto_gap_axes(others: &[Rect], bounds: Rect, opts: SnapOptions) -> (i32, i32) {
    let local = monitor_spaces(others, bounds);
    let min = opts.min_gap.max(1);
    let max = opts.max_gap.max(min);
    let limit = max.saturating_add(1);
    let h_gaps: Vec<i32> = horizontal_gaps(&local, limit)
        .into_iter()
        .filter(|&gap| gap >= min)
        .collect();
    let v_gaps: Vec<i32> = vertical_gaps(&local, limit)
        .into_iter()
        .filter(|&gap| gap >= min)
        .collect();
    let h = median(h_gaps);
    let v = median(v_gaps);
    let default = opts.default_gap.clamp(min, max);
    (
        h.or(v).unwrap_or(default).clamp(min, max),
        v.or(h).unwrap_or(default).clamp(min, max),
    )
}

#[derive(Clone, Copy)]
struct AxisSpan {
    start: i32,
    end: i32,
    cross_start: i32,
    cross_end: i32,
}

impl AxisSpan {
    fn from_rect(rect: Rect, axis: GuideAxis) -> Self {
        match axis {
            // Vertical guides align X positions across Y spans; Horizontal guides align Y positions across X spans.
            GuideAxis::Vertical => Self {
                start: rect.x,
                end: rect.right(),
                cross_start: rect.y,
                cross_end: rect.bottom(),
            },
            GuideAxis::Horizontal => Self {
                start: rect.y,
                end: rect.bottom(),
                cross_start: rect.x,
                cross_end: rect.right(),
            },
        }
    }

    fn center(self) -> i32 {
        // From the start, so it rounds alike on both sides of the origin.
        self.start + self.len() / 2
    }

    fn len(self) -> i32 {
        self.end - self.start
    }
}

#[derive(Clone, Copy)]
struct SnapCandidate {
    coord: i32,
    dist: i32,
    /// Lower breaks ties in favor of edge/center alignments or inferred auto-gap.
    rank: u8,
}

fn consider(best: &mut Option<SnapCandidate>, target: i32, raw: i32, threshold: i32, rank: u8) {
    let dist = (target - raw).abs();
    if dist > threshold {
        return;
    }
    let replace = match *best {
        None => true,
        Some(prev) => dist < prev.dist || (dist == prev.dist && rank < prev.rank),
    };
    if replace {
        *best = Some(SnapCandidate {
            coord: target,
            dist,
            rank,
        });
    }
}

#[derive(Clone, Copy)]
struct AxisContext<'a> {
    axis: GuideAxis,
    local: &'a [Rect],
    bounds: Rect,
    auto_gap: i32,
    opts: SnapOptions,
}

impl AxisContext<'_> {
    fn grid_step(&self) -> i32 {
        match self.axis {
            GuideAxis::Vertical => self.opts.grid_step.0,
            GuideAxis::Horizontal => self.opts.grid_step.1,
        }
    }
}

fn snap_move_axis(span: AxisSpan, ctx: AxisContext<'_>) -> i32 {
    if !ctx.opts.space_snap {
        return snap_to_grid(span.start, ctx.grid_step());
    }
    let b = AxisSpan::from_rect(ctx.bounds, ctx.axis);
    let len = span.len();
    let half = len / 2;
    let threshold = ctx.opts.threshold;
    let gap = ctx.auto_gap;
    let mut best: Option<SnapCandidate> = None;

    for &other in ctx.local {
        let o = AxisSpan::from_rect(other, ctx.axis);
        consider(&mut best, o.start, span.start, threshold, 0);
        consider(&mut best, o.end - len, span.start, threshold, 0);
        consider(&mut best, o.center() - half, span.start, threshold, 1);

        if spans_overlap(span.cross_start, span.cross_end, o.cross_start, o.cross_end) {
            consider(&mut best, o.end + gap, span.start, threshold, 1);
            consider(&mut best, o.start - gap - len, span.start, threshold, 1);
            consider(&mut best, o.end, span.start, threshold, 2);
            consider(&mut best, o.start - len, span.start, threshold, 2);
        }
    }

    // Balanced workspace outer margins matching the auto-gap and monitor center.
    consider(&mut best, b.start + gap, span.start, threshold, 3);
    consider(&mut best, b.end - gap - len, span.start, threshold, 3);
    consider(&mut best, b.center() - half, span.start, threshold, 3);
    consider(&mut best, b.start, span.start, threshold, 4);
    consider(&mut best, b.end - len, span.start, threshold, 4);

    match best {
        Some(hit) => hit.coord,
        None => snap_to_grid(span.start, ctx.grid_step()),
    }
}

/// Snaps a dragged `raw` rect to sibling spaces, inferred auto-gaps, and
/// workspace margins within `opts.threshold`, falling back per axis to
/// `opts.grid_step`.
pub fn snap_move(raw: Rect, others: &[Rect], bounds: Rect, opts: SnapOptions) -> SnapResult {
    let local = monitor_spaces(others, bounds);
    let auto_gap = auto_gap_axes(&local, bounds, opts);

    let x = snap_move_axis(
        AxisSpan::from_rect(raw, GuideAxis::Vertical),
        AxisContext {
            axis: GuideAxis::Vertical,
            local: &local,
            bounds,
            auto_gap: auto_gap.0,
            opts,
        },
    );
    let y = snap_move_axis(
        AxisSpan::from_rect(
            Rect::new(x, raw.y, raw.width, raw.height),
            GuideAxis::Horizontal,
        ),
        AxisContext {
            axis: GuideAxis::Horizontal,
            local: &local,
            bounds,
            auto_gap: auto_gap.1,
            opts,
        },
    );

    let rect = clamp_to_bounds(Rect::new(x, y, raw.width, raw.height), bounds);
    let guides = measure_guides(rect, &local, bounds, auto_gap, opts.max_measure_gap);
    SnapResult {
        rect,
        auto_gap,
        guides,
    }
}

/// What a resized axis's dragged edge snapped to, and where.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EdgeSnap {
    /// Another space's edge, gutter, or size.
    Space(i32),
    /// The work area's edge or outer margin.
    Bounds(i32),
    /// Nothing within reach, so the grid applies.
    Free,
}

impl EdgeSnap {
    /// The coordinate to resize to from `raw`, and the grid step left to
    /// apply there.
    fn target(self, raw: i32, grid_step: i32) -> (i32, i32) {
        match self {
            Self::Space(at) | Self::Bounds(at) => (at, 0),
            Self::Free => (raw, grid_step),
        }
    }
}

fn snap_resize_edge_axis(
    span: AxisSpan,
    raw_coord: i32,
    moving_start: bool,
    moving_end: bool,
    ctx: AxisContext<'_>,
) -> EdgeSnap {
    if !ctx.opts.space_snap || (!moving_start && !moving_end) {
        return EdgeSnap::Free;
    }
    let b = AxisSpan::from_rect(ctx.bounds, ctx.axis);
    let threshold = ctx.opts.threshold;
    let gap = ctx.auto_gap;
    let mut best: Option<SnapCandidate> = None;

    for &other in ctx.local {
        let o = AxisSpan::from_rect(other, ctx.axis);
        // Align dragged edge to sibling start/end edges.
        consider(&mut best, o.start, raw_coord, threshold, 0);
        consider(&mut best, o.end, raw_coord, threshold, 0);

        if spans_overlap(span.cross_start, span.cross_end, o.cross_start, o.cross_end) {
            if moving_start {
                consider(&mut best, o.end + gap, raw_coord, threshold, 1);
            }
            if moving_end {
                consider(&mut best, o.start - gap, raw_coord, threshold, 1);
            }
        }

        // Equalize span length (width/height) with another space.
        let other_len = o.len();
        if other_len > 0 {
            if moving_end {
                consider(&mut best, span.start + other_len, raw_coord, threshold, 2);
            } else if moving_start {
                consider(&mut best, span.end - other_len, raw_coord, threshold, 2);
            }
        }
    }

    let space = best.map(|hit| hit.coord);
    if moving_start {
        consider(&mut best, b.start + gap, raw_coord, threshold, 3);
        consider(&mut best, b.start, raw_coord, threshold, 4);
    }
    if moving_end {
        consider(&mut best, b.end - gap, raw_coord, threshold, 3);
        consider(&mut best, b.end, raw_coord, threshold, 4);
    }

    match best {
        Some(hit) if space == Some(hit.coord) => EdgeSnap::Space(hit.coord),
        Some(hit) => EdgeSnap::Bounds(hit.coord),
        None => EdgeSnap::Free,
    }
}

/// Snaps a resize target point `to` for `current` and `edges` to sibling edges,
/// auto-gaps, equal dimensions, and workspace margins, falling back to
/// `opts.grid_step` per unsnapped axis inside `resize_rect`.
pub fn snap_resize(
    current: Rect,
    edges: ResizeEdges,
    to: Point,
    min: Size,
    others: &[Rect],
    bounds: Rect,
    opts: SnapOptions,
) -> ResizeSnap {
    let local = monitor_spaces(others, bounds);
    let auto_gap = auto_gap_axes(&local, bounds, opts);

    let edge_x = snap_resize_edge_axis(
        AxisSpan::from_rect(current, GuideAxis::Vertical),
        to.x,
        edges.left,
        edges.right,
        AxisContext {
            axis: GuideAxis::Vertical,
            local: &local,
            bounds,
            auto_gap: auto_gap.0,
            opts,
        },
    );
    let edge_y = snap_resize_edge_axis(
        AxisSpan::from_rect(current, GuideAxis::Horizontal),
        to.y,
        edges.top,
        edges.bottom,
        AxisContext {
            axis: GuideAxis::Horizontal,
            local: &local,
            bounds,
            auto_gap: auto_gap.1,
            opts,
        },
    );

    let (sx, snap_x) = edge_x.target(to.x, opts.grid_step.0);
    let (sy, snap_y) = edge_y.target(to.y, opts.grid_step.1);
    let rx = resize_rect(
        current,
        ResizeEdges {
            left: edges.left,
            right: edges.right,
            top: false,
            bottom: false,
        },
        Point::new(sx, to.y),
        min,
        snap_x,
        bounds,
    );
    let ry = resize_rect(
        current,
        ResizeEdges {
            left: false,
            right: false,
            top: edges.top,
            bottom: edges.bottom,
        },
        Point::new(to.x, sy),
        min,
        snap_y,
        bounds,
    );
    let rect = clamp_to_bounds(Rect::new(rx.x, ry.y, rx.width, ry.height), bounds);
    let guides = measure_guides(rect, &local, bounds, auto_gap, opts.max_measure_gap);
    // The smallest size or the work area can stop an edge short of its target.
    let held_edges = ResizeEdges {
        left: edges.left && edge_x == EdgeSnap::Space(rect.left()),
        right: edges.right && edge_x == EdgeSnap::Space(rect.right()),
        top: edges.top && edge_y == EdgeSnap::Space(rect.top()),
        bottom: edges.bottom && edge_y == EdgeSnap::Space(rect.bottom()),
    };
    ResizeSnap {
        snap: SnapResult {
            rect,
            auto_gap,
            guides,
        },
        held_edges,
    }
}

/// Minimum outer size for interactive resizing of `space`, accounting for tab
/// strip chrome and item cells.
pub fn resize_min_size(space: &Space, metrics: ViewMetrics, layout: GridSpec) -> Size {
    let unfolded = space.unfolded_chrome();
    let chrome = unfolded.height + metrics.header;
    let fit_columns = !space.view().mode.rows_fill_width();
    let mut min = metrics.min_size(chrome, fit_columns, layout.min_space_size().width);
    min.width += unfolded.width;
    min
}

/// Fits `resized` to the nearest whole columns and rows of `space`'s item
/// cells that `bounds` has room for, keeping side-tab chrome and the edges
/// that are not dragged. When `horizontal_scroll_reserve` is non-zero and an
/// ungrouped, untabbed `List` overflows horizontally, the bottom bar band is
/// reserved so the last row keeps its padding above the horizontal scroll bar.
pub fn fit_resized_rect(
    space: &Space,
    resized: Rect,
    edges: ResizeEdges,
    metrics: ViewMetrics,
    bounds: Rect,
    horizontal_scroll_reserve: i32,
) -> Rect {
    let unfolded = space.unfolded_chrome();
    let chrome = unfolded.height + metrics.header;
    let fit_columns = !space.view().mode.rows_fill_width();
    let tab_w = unfolded.width;
    let content_resized = Rect::new(
        resized.x,
        resized.y,
        (resized.width - tab_w).max(1),
        resized.height,
    );
    let room = Size::new(
        if edges.left {
            resized.right() - bounds.x
        } else {
            bounds.right() - resized.x
        } - tab_w,
        if edges.top {
            resized.bottom() - bounds.y
        } else {
            bounds.bottom() - resized.y
        },
    );
    let mut fitted = metrics.fit_rect(content_resized, edges, chrome, fit_columns, room);
    fitted.width += tab_w;
    if edges.left {
        fitted.x = resized.right() - fitted.width;
    }
    if horizontal_scroll_reserve > 0
        && (edges.top || edges.bottom)
        && space.view().mode == ViewMode::List
        && space.view().group.is_none()
        && !space.tabs().enabled
    {
        let content_size = Size::new(
            (fitted.width - tab_w).max(1),
            (fitted.height - chrome).max(1),
        );
        let list_layout =
            ViewLayout::new(ViewMode::List, content_size, space.items().len(), metrics);
        if list_layout.max_scroll(content_size) > 0 {
            let content_fitted = Rect::new(
                fitted.x,
                fitted.y,
                (fitted.width - tab_w).max(1),
                fitted.height,
            );
            let mut refitted = metrics.fit_rect(
                content_fitted,
                edges,
                chrome + horizontal_scroll_reserve,
                false,
                room,
            );
            refitted.width += tab_w;
            if edges.left {
                refitted.x = resized.right() - refitted.width;
            }
            fitted = refitted;
        }
    }
    clamp_to_bounds(fitted, bounds)
}

fn collect_axis_alignments(
    active: Rect,
    local: &[Rect],
    bounds: Rect,
    axis: GuideAxis,
    out: &mut Vec<AlignmentGuide>,
) {
    let a = AxisSpan::from_rect(active, axis);
    let positions = [a.start, a.center(), a.end];
    let mut emitted_positions = [None; 3];

    for (slot, pos) in positions.into_iter().enumerate() {
        if emitted_positions.contains(&Some(pos)) {
            continue;
        }
        let mut span_start = a.cross_start;
        let mut span_end = a.cross_end;
        let mut matched = false;

        for &other in local {
            let o = AxisSpan::from_rect(other, axis);
            if o.start == pos || o.center() == pos || o.end == pos {
                matched = true;
                span_start = span_start.min(o.cross_start);
                span_end = span_end.max(o.cross_end);
            }
        }

        // Show monitor center line when centered cleanly on the workspace.
        let b = AxisSpan::from_rect(bounds, axis);
        if slot == 1 && pos == b.center() {
            matched = true;
            span_start = span_start.min(b.cross_start);
            span_end = span_end.max(b.cross_end);
        }

        if matched {
            emitted_positions[slot] = Some(pos);
            out.push(AlignmentGuide {
                axis,
                position: pos,
                span_start,
                span_end,
            });
        }
    }
}

fn overlap_midpoint(a_start: i32, a_end: i32, b_start: i32, b_end: i32) -> i32 {
    let lo = a_start.max(b_start);
    let hi = a_end.min(b_end);
    (lo + hi) / 2
}

fn collect_axis_gaps(
    active: Rect,
    ctx: AxisContext<'_>,
    existing_gaps: &[i32],
    out: &mut Vec<GapGuide>,
) {
    let a = AxisSpan::from_rect(active, ctx.axis);
    let b = AxisSpan::from_rect(ctx.bounds, ctx.axis);
    let gap_axis = match ctx.axis {
        GuideAxis::Vertical => GuideAxis::Horizontal,
        GuideAxis::Horizontal => GuideAxis::Vertical,
    };

    // Nearest overlapping neighbor before `active.start`.
    let before = ctx
        .local
        .iter()
        .copied()
        .map(|r| AxisSpan::from_rect(r, ctx.axis))
        .filter(|o| {
            o.end <= a.start
                && spans_overlap(a.cross_start, a.cross_end, o.cross_start, o.cross_end)
        })
        .max_by_key(|o| o.end);
    if let Some(o) = before {
        let pixels = a.start - o.end;
        if pixels > 0 && pixels <= ctx.opts.max_measure_gap {
            let cross_position =
                overlap_midpoint(a.cross_start, a.cross_end, o.cross_start, o.cross_end);
            let equal = existing_gaps.iter().any(|&g| (g - pixels).abs() <= 1);
            out.push(GapGuide {
                axis: gap_axis,
                start: o.end,
                end: a.start,
                cross_position,
                pixels,
                equal_to_others: equal,
            });
        }
    } else if a.start - b.start == ctx.auto_gap && ctx.auto_gap > 0 {
        out.push(GapGuide {
            axis: gap_axis,
            start: b.start,
            end: a.start,
            cross_position: (a.cross_start + a.cross_end) / 2,
            pixels: ctx.auto_gap,
            equal_to_others: true,
        });
    }

    // Nearest overlapping neighbor after `active.end`.
    let after = ctx
        .local
        .iter()
        .copied()
        .map(|r| AxisSpan::from_rect(r, ctx.axis))
        .filter(|o| {
            o.start >= a.end
                && spans_overlap(a.cross_start, a.cross_end, o.cross_start, o.cross_end)
        })
        .min_by_key(|o| o.start);
    if let Some(o) = after {
        let pixels = o.start - a.end;
        if pixels > 0 && pixels <= ctx.opts.max_measure_gap {
            let cross_position =
                overlap_midpoint(a.cross_start, a.cross_end, o.cross_start, o.cross_end);
            let equal = existing_gaps.iter().any(|&g| (g - pixels).abs() <= 1);
            out.push(GapGuide {
                axis: gap_axis,
                start: a.end,
                end: o.start,
                cross_position,
                pixels,
                equal_to_others: equal,
            });
        }
    } else if b.end - a.end == ctx.auto_gap && ctx.auto_gap > 0 {
        out.push(GapGuide {
            axis: gap_axis,
            start: a.end,
            end: b.end,
            cross_position: (a.cross_start + a.cross_end) / 2,
            pixels: ctx.auto_gap,
            equal_to_others: true,
        });
    }
}

/// Computes live alignment lines and neighbor gap bars for `active` among
/// `others` inside `bounds`.
pub fn measure_guides(
    active: Rect,
    others: &[Rect],
    bounds: Rect,
    auto_gap: (i32, i32),
    max_measure_gap: i32,
) -> SnapGuides {
    let local = monitor_spaces(others, bounds);
    let mut alignments = Vec::new();
    collect_axis_alignments(active, &local, bounds, GuideAxis::Vertical, &mut alignments);
    collect_axis_alignments(
        active,
        &local,
        bounds,
        GuideAxis::Horizontal,
        &mut alignments,
    );

    let limit = max_measure_gap
        .max(auto_gap.0)
        .max(auto_gap.1)
        .saturating_add(1);
    let h_existing = horizontal_gaps(&local, limit);
    let v_existing = vertical_gaps(&local, limit);

    let mut measure_opts = SnapOptions::for_scale(0, true, 1.0);
    measure_opts.max_measure_gap = max_measure_gap;
    let mut gaps = Vec::new();
    collect_axis_gaps(
        active,
        AxisContext {
            axis: GuideAxis::Vertical,
            local: &local,
            bounds,
            auto_gap: auto_gap.0,
            opts: measure_opts,
        },
        &h_existing,
        &mut gaps,
    );
    collect_axis_gaps(
        active,
        AxisContext {
            axis: GuideAxis::Horizontal,
            local: &local,
            bounds,
            auto_gap: auto_gap.1,
            opts: measure_opts,
        },
        &v_existing,
        &mut gaps,
    );

    // Two live gap bars on the same axis with equal distance (e.g. centered between neighbors) mark equality too.
    for i in 0..gaps.len() {
        for j in (i + 1)..gaps.len() {
            if gaps[i].axis == gaps[j].axis && (gaps[i].pixels - gaps[j].pixels).abs() <= 1 {
                gaps[i].equal_to_others = true;
                gaps[j].equal_to_others = true;
            }
        }
    }

    SnapGuides { alignments, gaps }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOUNDS: Rect = Rect::new(0, 0, 1920, 1040);

    fn default_opts() -> SnapOptions {
        SnapOptions::for_scale(16, true, 1.0)
    }

    #[test]
    fn auto_gap_falls_back_to_default_and_infers_existing_median_gutters() {
        let opts = default_opts();
        assert_eq!(auto_gap_axes(&[], BOUNDS, opts), (32, 32));
        assert_eq!(
            auto_gap_axes(&[Rect::new(50, 50, 200, 150)], BOUNDS, opts),
            (32, 32)
        );

        // Two horizontal gutters of 20 px and 28 px (median 24), plus a 16 px vertical gutter.
        let spaces = [
            Rect::new(50, 50, 200, 150),
            Rect::new(270, 50, 200, 150),
            Rect::new(498, 50, 200, 150),
            Rect::new(50, 216, 200, 150),
        ];
        assert_eq!(auto_gap_axes(&spaces, BOUNDS, opts), (24, 16));
    }

    #[test]
    fn auto_gap_ignores_spaces_on_other_monitors_and_tiny_accidental_gaps() {
        let opts = default_opts();
        let spaces = [
            // Another monitor at x = 1920..3840 with 40 px gap.
            Rect::new(2000, 50, 200, 150),
            Rect::new(2240, 50, 200, 150),
            // On primary monitor: 2 px sliver is below min_gap (8 px), 22 px counts.
            Rect::new(50, 50, 200, 150),
            Rect::new(252, 50, 200, 150),
            Rect::new(474, 50, 200, 150),
        ];
        assert_eq!(auto_gap_axes(&spaces, BOUNDS, opts), (22, 22));
    }

    #[test]
    fn move_snaps_to_sibling_edges_centers_and_auto_gap() {
        let opts = default_opts();
        let spaces = [Rect::new(100, 100, 200, 150), Rect::new(324, 100, 200, 150)];
        // Moving third space near right of second (expected x = 524 + 24 = 548, y = 100).
        let raw = Rect::new(543, 104, 220, 150);
        let result = snap_move(raw, &spaces, BOUNDS, opts);
        assert_eq!(result.rect, Rect::new(548, 100, 220, 150));
        assert!(
            result
                .guides
                .gaps
                .iter()
                .any(|g| g.axis == GuideAxis::Horizontal && g.pixels == 24 && g.equal_to_others)
        );
        assert!(
            result
                .guides
                .alignments
                .iter()
                .any(|a| a.axis == GuideAxis::Horizontal && a.position == 100)
        );

        // Moving below the first space near its horizontal center.
        let center_raw = Rect::new(146, 270, 100, 120);
        let center_result = snap_move(center_raw, &spaces, BOUNDS, opts);
        // First space center x = 200; 100 px wide centered at 200 -> x = 150; y = 250 + 24 = 274.
        assert_eq!(center_result.rect, Rect::new(150, 274, 100, 120));
        assert!(
            center_result
                .guides
                .alignments
                .iter()
                .any(|a| a.axis == GuideAxis::Vertical && a.position == 200)
        );
    }

    #[test]
    fn move_falls_back_to_grid_when_far_from_neighbors_and_respects_disabled_space_snap() {
        let spaces = [Rect::new(100, 100, 200, 150)];
        let raw = Rect::new(703, 507, 200, 150);
        let grid_only = snap_move(raw, &spaces, BOUNDS, SnapOptions::for_scale(16, true, 1.0));
        assert_eq!(grid_only.rect.origin(), Point::new(704, 512));

        let disabled = snap_move(
            Rect::new(103, 104, 200, 150),
            &spaces,
            BOUNDS,
            SnapOptions::for_scale(16, false, 1.0),
        );
        // Should snap to 16 px grid (96, 112) rather than space (100, 100).
        assert_eq!(disabled.rect.origin(), Point::new(96, 112));
    }

    #[test]
    fn resize_snaps_edges_auto_gap_and_matching_dimensions() {
        let opts = default_opts();
        let spaces = [Rect::new(100, 100, 200, 160), Rect::new(320, 100, 240, 160)];
        // Dragging right edge of a space below to match x=560 (right of space 2) or width=240.
        let current = Rect::new(320, 300, 180, 150);
        let result = snap_resize(
            current,
            ResizeEdges {
                left: false,
                right: true,
                top: false,
                bottom: false,
            },
            Point::new(556, 400),
            Size::new(120, 90),
            &spaces,
            BOUNDS,
            opts,
        );
        assert_eq!(result.snap.rect.right(), 560);
        assert_eq!(result.snap.rect.width, 240);
        assert!(result.held_edges.right);

        // Dragging bottom edge up near bottom of 200x160? Try top resize matching auto-gap 20 from bottom of space 2 (260 + 20 = 280).
        let top_result = snap_resize(
            Rect::new(320, 300, 240, 150),
            ResizeEdges {
                left: false,
                right: false,
                top: true,
                bottom: false,
            },
            Point::new(400, 284),
            Size::new(120, 90),
            &spaces,
            BOUNDS,
            opts,
        );
        assert_eq!(top_result.snap.rect.top(), 280);
        assert_eq!(top_result.snap.rect.bottom(), 450);
        assert!(top_result.held_edges.top);
    }

    #[test]
    fn only_an_edge_lined_up_with_a_space_is_held() {
        let spaces = [Rect::new(100, 100, 200, 160)];
        let bottom = ResizeEdges {
            bottom: true,
            ..ResizeEdges::NONE
        };
        let resize = |to_y, min_height, space_snap| {
            snap_resize(
                Rect::new(320, 100, 180, 156),
                bottom,
                Point::new(400, to_y),
                Size::new(120, min_height),
                &spaces,
                BOUNDS,
                SnapOptions::for_scale(16, space_snap, 1.0),
            )
        };

        let aligned = resize(265, 90, true);
        assert_eq!(aligned.snap.rect.bottom(), 260);
        assert_eq!(aligned.held_edges, bottom);

        assert_eq!(resize(400, 90, true).held_edges, ResizeEdges::NONE, "grid");
        let floor = resize(1036, 90, true);
        assert_eq!(floor.snap.rect.bottom(), BOUNDS.bottom());
        assert_eq!(floor.held_edges, ResizeEdges::NONE, "the work area");
        let smallest = resize(265, 200, true);
        assert_eq!(smallest.snap.rect.bottom(), 300);
        assert_eq!(smallest.held_edges, ResizeEdges::NONE, "never got there");
        assert_eq!(resize(265, 90, false).held_edges, ResizeEdges::NONE, "off");
    }

    #[test]
    fn equal_gap_flag_activates_when_centered_between_two_neighbors() {
        let left = Rect::new(100, 100, 200, 150);
        let right = Rect::new(600, 100, 200, 150);
        // Active is 200 px wide centered cleanly at x = 350..550 -> 50 px gap on both sides.
        let active = Rect::new(350, 100, 200, 150);
        let guides = measure_guides(active, &[left, right], BOUNDS, (32, 32), 240);
        assert_eq!(guides.gaps.len(), 2);
        assert!(
            guides
                .gaps
                .iter()
                .all(|g| g.pixels == 50 && g.equal_to_others)
        );
    }

    #[test]
    fn centers_line_up_on_a_monitor_left_of_the_primary() {
        let bounds = Rect::new(-1920, 0, 1920, 1040);
        for x in -1501..-1497 {
            let other = Rect::new(x, 100, 201, 150);
            let raw = Rect::new(x + 48, 600, 101, 150);
            let result = snap_move(raw, &[other], bounds, default_opts());
            let guides = &result.guides.alignments;
            assert!(
                guides.iter().any(|guide| guide.axis == GuideAxis::Vertical),
                "no guide for {:?} under {other:?}",
                result.rect
            );
        }
    }

    #[test]
    fn fit_resized_rect_reserves_list_horizontal_scroll_band_only_when_overflowing() {
        let mut space = Space::new(crate::SpaceId(1), "Games", Rect::new(100, 100, 620, 200));
        space.view = crate::SpaceView::default().with_mode(ViewMode::List);
        for i in 0..18 {
            space.push_item(crate::Item::new(
                crate::ItemId(i + 1),
                format!("C:/games/{i}.lnk"),
                crate::ItemFacts::default(),
            ));
        }
        let metrics = ViewMetrics::for_view(space.view(), GridSpec::default());
        let edges = ResizeEdges {
            right: true,
            bottom: true,
            ..ResizeEdges::NONE
        };
        let reserve = crate::Theme::default().horizontal_scroll_bar_inset();

        // Resized narrow so columns overflow: height reserves `reserve` for the bar.
        let narrow = fit_resized_rect(
            &space,
            Rect::new(100, 100, 412, 200),
            edges,
            metrics,
            BOUNDS,
            reserve,
        );
        let narrow_content_h = narrow.height - space.title_height;
        let narrow_rows = (narrow_content_h - reserve - metrics.padding * 2 + metrics.gap)
            / (metrics.cell.height + metrics.gap);
        let expected_narrow_h = space.title_height
            + reserve
            + metrics.padding * 2
            + narrow_rows * (metrics.cell.height + metrics.gap)
            - metrics.gap;
        assert_eq!(narrow.height, expected_narrow_h);

        // Resized wide enough that all items fit: no extra bar reserve added.
        let wide = fit_resized_rect(
            &space,
            Rect::new(100, 100, 620, 200),
            edges,
            metrics,
            BOUNDS,
            reserve,
        );
        let wide_content_h = wide.height - space.title_height;
        let wide_rows = (wide_content_h - metrics.padding * 2 + metrics.gap)
            / (metrics.cell.height + metrics.gap);
        let expected_wide_h = space.title_height
            + metrics.padding * 2
            + wide_rows * (metrics.cell.height + metrics.gap)
            - metrics.gap;
        assert_eq!(wide.height, expected_wide_h);
    }
}
