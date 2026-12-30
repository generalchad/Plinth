//! Where a new space goes: in line with the top row of spaces on its
//! monitor, one typical gutter to the right of them (ROADMAP D10), or, for
//! one opened by a drop on the desktop, as near the drop point as it fits
//! (ROADMAP D7).

use crate::geometry::{Point, Rect, Size};
use crate::layout::snap_rect;
use crate::monitor::{MonitorId, MonitorInfo};
use crate::space::ResizeEdges;
use crate::view_layout::ViewMetrics;

/// The gutter between spaces when there are none to measure one from, in
/// logical pixels: two default snap steps. The caller scales it for DPI.
pub const DEFAULT_SPACE_GAP: i32 = 32;

/// Where a new space of `size` goes on the monitor whose work area is
/// `bounds`, given the rects of every existing space.
///
/// It goes one gutter to the right of the top row of spaces on that monitor,
/// its top in line with the row's. A row with no room left gives way to the
/// next one down, and the last resort is a new row under all of them, at
/// their left edge. An empty monitor starts one gutter in from the work
/// area's top-left corner. The gutter is the median gap between neighbouring
/// spaces there, so it matches an even layout exactly and takes the typical
/// value of an uneven one; with nothing to measure it is `default_gap`.
///
/// `None` when no slot keeps half a gutter clear of every space, so the
/// caller places the space itself.
pub fn new_space_origin(
    spaces: &[Rect],
    size: Size,
    bounds: Rect,
    default_gap: i32,
) -> Option<Point> {
    let local: Vec<Rect> = spaces
        .iter()
        .copied()
        .filter(|rect| bounds.contains(rect.center()))
        .collect();
    let gap = typical_gap(&local, size).unwrap_or(default_gap);
    candidates(&local, bounds, gap)
        .into_iter()
        .map(|origin| Rect::from_point_size(origin, size))
        .find(|rect| fits(*rect, bounds) && is_clear(*rect, spaces, gap))
        .map(Rect::origin)
}

/// Where a space of `size` opened by a drop at `at` goes: its top-left
/// corner as near `at` as it can be while keeping a full `gap` from every
/// space in `spaces` and from the edges of `bounds`, the work area, so the
/// taskbar keeps a gutter too.
///
/// The nearest such spot either keeps `at`'s coordinate on an axis or sits
/// one gutter beside a space on it, so only those positions are tried.
/// `None` when the work area has no such spot.
pub fn drop_space_origin(
    at: Point,
    spaces: &[Rect],
    size: Size,
    bounds: Rect,
    gap: i32,
) -> Option<Point> {
    let inner = bounds.inset(gap);
    let (max_x, max_y) = (inner.right() - size.width, inner.bottom() - size.height);
    if max_x < inner.x || max_y < inner.y {
        return None;
    }
    let xs: Vec<i32> = std::iter::once(at.x)
        .chain(
            spaces
                .iter()
                .flat_map(|space| [space.x - gap - size.width, space.right() + gap]),
        )
        .map(|x| x.clamp(inner.x, max_x))
        .collect();
    let ys: Vec<i32> = std::iter::once(at.y)
        .chain(
            spaces
                .iter()
                .flat_map(|space| [space.y - gap - size.height, space.bottom() + gap]),
        )
        .map(|y| y.clamp(inner.y, max_y))
        .collect();
    let distance = |origin: Point| {
        let (dx, dy) = (i64::from(origin.x - at.x), i64::from(origin.y - at.y));
        dx * dx + dy * dy
    };
    xs.iter()
        .flat_map(|x| ys.iter().map(move |y| Point::new(*x, *y)))
        .filter(|origin| {
            let margin = Rect::from_point_size(*origin, size).inset(-gap);
            !spaces.iter().any(|space| space.intersects(margin))
        })
        .min_by_key(|origin| distance(*origin))
}

/// Constraints for fitting a space drawn with a desktop lasso (ROADMAP D27).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DrawnSpaceRule {
    pub bounds: Rect,
    pub snap: i32,
    pub fit_to_grid: bool,
    pub metrics: ViewMetrics,
    pub chrome: i32,
    pub fit_columns: bool,
    pub min_width: i32,
}

/// The rectangle of a space drawn with a desktop lasso between `from` and
/// `to` (ROADMAP D27). Normalizes the drag direction, snaps the origin to
/// `snap`, enforces the view's minimum size, clamps inside `bounds`, and—when
/// `fit_to_grid` is enabled—fits whole cells as a resize does (D22).
pub fn drawn_space_rect(from: Point, to: Point, rule: DrawnSpaceRule) -> Rect {
    let normalized = Rect::new(
        from.x.min(to.x),
        from.y.min(to.y),
        (from.x - to.x).abs(),
        (from.y - to.y).abs(),
    );
    let min = rule
        .metrics
        .min_size(rule.chrome, rule.fit_columns, rule.min_width);
    let snapped = snap_rect(normalized, rule.snap);
    let rect = clamp_rect_to_work(
        Rect::new(
            snapped.x,
            snapped.y,
            snapped.width.max(min.width),
            snapped.height.max(min.height),
        ),
        rule.bounds,
    );
    if !rule.fit_to_grid {
        return rect;
    }
    let room = Size::new(
        (rule.bounds.right() - rect.x)
            .max(min.width)
            .min(rule.bounds.width.max(1)),
        (rule.bounds.bottom() - rect.y)
            .max(min.height)
            .min(rule.bounds.height.max(1)),
    );
    let edges = ResizeEdges {
        left: false,
        right: true,
        top: false,
        bottom: true,
    };
    let mut fitted = rule
        .metrics
        .fit_rect(rect, edges, rule.chrome, rule.fit_columns, room);
    fitted.width = fitted.width.max(min.width).min(rule.bounds.width.max(1));
    fitted.height = fitted.height.max(min.height).min(rule.bounds.height.max(1));
    clamp_rect_to_work(fitted, rule.bounds)
}

/// The slots to try, best first: the end of each row, top to bottom, then a
/// new row underneath.
fn candidates(local: &[Rect], bounds: Rect, gap: i32) -> Vec<Point> {
    let (Some(left), Some(bottom)) = (
        local.iter().map(|rect| rect.x).min(),
        local.iter().map(|rect| rect.bottom()).max(),
    ) else {
        return vec![Point::new(bounds.x + gap, bounds.y + gap)];
    };
    let mut slots: Vec<Point> = rows(local)
        .iter()
        .filter_map(|row| {
            let right = row.iter().map(|rect| rect.right()).max()?;
            Some(Point::new(right + gap, row[0].y))
        })
        .collect();
    slots.push(Point::new(left, bottom + gap));
    slots
}

/// `spaces` grouped into rows, top to bottom. A space joins the row above
/// when its top is within half that row's first space's height of the row's
/// top, so slightly staggered spaces still read as one row.
fn rows(spaces: &[Rect]) -> Vec<Vec<Rect>> {
    let mut sorted = spaces.to_vec();
    sorted.sort_by_key(|rect| (rect.y, rect.x));
    let mut rows: Vec<Vec<Rect>> = Vec::new();
    for rect in sorted {
        match rows.last_mut() {
            Some(row) if rect.y - row[0].y <= row[0].height / 2 => row.push(rect),
            _ => rows.push(vec![rect]),
        }
    }
    rows
}

/// The median gutter between neighbouring `spaces`: side by side if any
/// are, else stacked. A gap the new space would fit in is open desktop, not
/// a gutter, so it is left out.
fn typical_gap(spaces: &[Rect], size: Size) -> Option<i32> {
    median(horizontal_gaps(spaces, size.width))
        .or_else(|| median(vertical_gaps(spaces, size.height)))
}

/// For each space, the gap to its nearest neighbour on the left that shares
/// some of its height, when that gap is below `limit`.
pub(crate) fn horizontal_gaps(spaces: &[Rect], limit: i32) -> Vec<i32> {
    spaces
        .iter()
        .filter_map(|space| {
            spaces
                .iter()
                .filter(|other| spans_overlap(other.y, other.bottom(), space.y, space.bottom()))
                .map(|other| space.x - other.right())
                .filter(|gap| (0..limit).contains(gap))
                .min()
        })
        .collect()
}

/// For each space, the gap to its nearest neighbour above that shares some of
/// its width, when that gap is below `limit`.
pub(crate) fn vertical_gaps(spaces: &[Rect], limit: i32) -> Vec<i32> {
    spaces
        .iter()
        .filter_map(|space| {
            spaces
                .iter()
                .filter(|other| spans_overlap(other.x, other.right(), space.x, space.right()))
                .map(|other| space.y - other.bottom())
                .filter(|gap| (0..limit).contains(gap))
                .min()
        })
        .collect()
}

pub(crate) fn spans_overlap(start: i32, end: i32, other_start: i32, other_end: i32) -> bool {
    start < other_end && other_start < end
}

pub(crate) fn median(mut values: Vec<i32>) -> Option<i32> {
    if values.is_empty() {
        return None;
    }
    values.sort_unstable();
    let middle = values.len() / 2;
    Some(if values.len().is_multiple_of(2) {
        (values[middle - 1] + values[middle]) / 2
    } else {
        values[middle]
    })
}

fn fits(rect: Rect, bounds: Rect) -> bool {
    rect.x >= bounds.x
        && rect.y >= bounds.y
        && rect.right() <= bounds.right()
        && rect.bottom() <= bounds.bottom()
}

/// Whether `rect` keeps at least half a gutter from every space.
fn is_clear(rect: Rect, spaces: &[Rect], gap: i32) -> bool {
    let margin = rect.inset(-(gap / 2));
    !spaces.iter().any(|space| space.intersects(margin))
}

/// Scales `value` by `num / den` using exact `i64` arithmetic, rounding halves
/// away from zero.
fn scale_round(value: i32, num: u32, den: u32) -> i32 {
    let den = i64::from(den.max(1));
    let scaled = i64::from(value) * i64::from(num);
    let rounded = if scaled >= 0 {
        (scaled + den / 2) / den
    } else {
        (scaled - den / 2) / den
    };
    rounded.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
}

/// Clamps `rect` to stay wholly inside `work`, shrinking dimensions when
/// `rect` is larger than `work`.
fn clamp_rect_to_work(rect: Rect, work: Rect) -> Rect {
    let width = rect.width.max(1).min(work.width.max(1));
    let height = rect.height.max(1).min(work.height.max(1));
    let max_x = work.x + (work.width - width).max(0);
    let max_y = work.y + (work.height - height).max(0);
    Rect::new(
        rect.x.clamp(work.x, max_x),
        rect.y.clamp(work.y, max_y),
        width,
        height,
    )
}

/// `rect` scaled by `num / den`, each edge on its own rather than the size, so
/// spaces whose edges line up still do afterwards.
fn scale_edges(rect: Rect, num: u32, den: u32) -> Rect {
    let scale = |edge| scale_round(edge, num, den);
    let (x, y) = (scale(rect.x), scale(rect.y));
    Rect::new(
        x,
        y,
        (scale(rect.x + rect.width.max(1)) - x).max(1),
        (scale(rect.y + rect.height.max(1)) - y).max(1),
    )
}

/// Converts a physical-pixel `rect` into logical 96-DPI coordinates relative
/// to `monitor.work`'s origin (ROADMAP F-19, D38).
pub fn physical_to_logical_home(rect: Rect, monitor: &MonitorInfo) -> Rect {
    let relative = rect.offset(-monitor.work.x, -monitor.work.y);
    scale_edges(relative, 96, monitor.effective_dpi())
}

/// Converts a logical 96-DPI work-area-relative `home` rect back into physical
/// pixels on `monitor`, clamped inside `monitor.work` (ROADMAP F-19, D38).
pub fn logical_home_to_physical(home: Rect, monitor: &MonitorInfo) -> Rect {
    let physical = scale_edges(home, monitor.effective_dpi(), 96);
    let physical = physical.offset(monitor.work.x, monitor.work.y);
    clamp_rect_to_work(physical, monitor.work)
}

/// Where a space at `rect` goes on `monitor`, its home. A space already there
/// keeps its exact pixels: `home` is in coarser units above 96 DPI, so
/// converting it back would move edges by a pixel or two at every start.
fn at_home(rect: Rect, home: Rect, monitor: &MonitorInfo) -> Rect {
    let now = physical_to_logical_home(rect, monitor);
    // A home saved when sizes were rounded instead of edges can be one off.
    let is_near = |a: i32, b: i32| (a - b).abs() <= 1;
    let is_there = is_near(now.x, home.x)
        && is_near(now.y, home.y)
        && is_near(now.width, home.width)
        && is_near(now.height, home.height);
    if is_there && clamp_rect_to_work(rect, monitor.work) == rect {
        rect
    } else {
        logical_home_to_physical(home, monitor)
    }
}

/// Returns the preferred fallback monitor: primary if present, else the first.
fn fallback_monitor(monitors: &[MonitorInfo]) -> Option<&MonitorInfo> {
    monitors
        .iter()
        .find(|monitor| monitor.primary)
        .or_else(|| monitors.first())
}

fn intersection_area(a: Rect, b: Rect) -> i64 {
    let x0 = a.x.max(b.x);
    let y0 = a.y.max(b.y);
    let x1 = a.right().min(b.right());
    let y1 = a.bottom().min(b.bottom());
    if x1 <= x0 || y1 <= y0 {
        0
    } else {
        i64::from(x1 - x0) * i64::from(y1 - y0)
    }
}

fn center_distance_sq(a: Point, b: Point) -> i64 {
    let dx = i64::from(a.x - b.x);
    let dy = i64::from(a.y - b.y);
    dx * dx + dy * dy
}

/// Picks the monitor that best holds `rect`: work area containing its center,
/// full bounds containing its center, largest overlap area, nearest work-area
/// center, primary, or first monitor.
pub fn find_monitor_for_rect(rect: Rect, monitors: &[MonitorInfo]) -> Option<&MonitorInfo> {
    if monitors.is_empty() {
        return None;
    }
    let center = rect.center();
    if let Some(found) = monitors
        .iter()
        .find(|monitor| monitor.work.contains(center))
    {
        return Some(found);
    }
    if let Some(found) = monitors
        .iter()
        .find(|monitor| monitor.rect.contains(center))
    {
        return Some(found);
    }
    if let Some((found, _)) = monitors
        .iter()
        .map(|monitor| (monitor, intersection_area(rect, monitor.rect)))
        .filter(|(_, area)| *area > 0)
        .max_by_key(|(_, area)| *area)
    {
        return Some(found);
    }
    monitors
        .iter()
        .min_by_key(|monitor| center_distance_sq(center, monitor.work.center()))
        .or_else(|| fallback_monitor(monitors))
}

/// Result of reconciling one space against the currently connected monitors
/// (ROADMAP F-19, D38).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReconciledSpace {
    pub rect: Rect,
    pub monitor: Option<MonitorId>,
    pub home_rect: Option<Rect>,
    pub parked: bool,
}

/// Reconciles a space's placement against `monitors` without overwriting the
/// saved home coordinates of a space whose home monitor is disconnected, and
/// without accumulating mixed-DPI rounding drift on reconnect (ROADMAP F-19,
/// D38).
pub fn reconcile_space_monitor(
    rect: Rect,
    monitor: Option<&MonitorId>,
    home_rect: Option<Rect>,
    monitors: &[MonitorInfo],
) -> ReconciledSpace {
    if monitors.is_empty() {
        return ReconciledSpace {
            rect,
            monitor: monitor.cloned(),
            home_rect,
            parked: false,
        };
    }
    match monitor {
        Some(saved_id) => {
            if let Some(home_mon) = monitors.iter().find(|candidate| candidate.id == *saved_id) {
                let home = home_rect.unwrap_or_else(|| physical_to_logical_home(rect, home_mon));
                let physical = at_home(rect, home, home_mon);
                ReconciledSpace {
                    rect: physical,
                    monitor: Some(saved_id.clone()),
                    home_rect: Some(home),
                    parked: false,
                }
            } else {
                let fallback = fallback_monitor(monitors).expect("non-empty monitors");
                let parked_rect = match home_rect {
                    Some(home) => logical_home_to_physical(home, fallback),
                    None => clamp_rect_to_work(rect, fallback.work),
                };
                ReconciledSpace {
                    rect: parked_rect,
                    monitor: Some(saved_id.clone()),
                    home_rect,
                    parked: true,
                }
            }
        }
        None => {
            let mon = find_monitor_for_rect(rect, monitors).expect("non-empty monitors");
            let clamped = clamp_rect_to_work(rect, mon.work);
            let home = home_rect.unwrap_or_else(|| physical_to_logical_home(clamped, mon));
            let physical = at_home(clamped, home, mon);
            ReconciledSpace {
                rect: physical,
                monitor: Some(mon.id.clone()),
                home_rect: Some(home),
                parked: false,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOUNDS: Rect = Rect::new(0, 0, 1920, 1040);
    const SIZE: Size = Size::new(240, 120);

    fn place(spaces: &[Rect]) -> Option<Point> {
        new_space_origin(spaces, SIZE, BOUNDS, DEFAULT_SPACE_GAP)
    }

    #[test]
    fn an_empty_monitor_starts_one_gutter_in_from_its_corner() {
        assert_eq!(place(&[]), Some(Point::new(32, 32)));
        let second = Rect::new(1920, 0, 1920, 1040);
        assert_eq!(
            new_space_origin(&[], SIZE, second, DEFAULT_SPACE_GAP),
            Some(Point::new(1952, 32))
        );
    }

    #[test]
    fn a_new_space_joins_the_top_row_one_gutter_along() {
        // Two spaces side by side 34 px apart, a wider one below them.
        let spaces = [
            Rect::new(8, 15, 173, 147),
            Rect::new(215, 15, 322, 147),
            Rect::new(8, 192, 333, 253),
        ];
        assert_eq!(place(&spaces), Some(Point::new(537 + 34, 15)));
    }

    #[test]
    fn a_slightly_lower_space_still_belongs_to_the_top_row() {
        let spaces = [Rect::new(0, 0, 200, 100), Rect::new(230, 16, 200, 100)];
        assert_eq!(place(&spaces), Some(Point::new(430 + 30, 0)));
    }

    #[test]
    fn uneven_gutters_take_the_median() {
        let spaces = [
            Rect::new(0, 0, 200, 100),
            Rect::new(220, 0, 200, 100),
            Rect::new(460, 0, 200, 100),
            Rect::new(0, 300, 200, 100),
            Rect::new(230, 300, 200, 100),
        ];
        // Gutters of 20, 40, and 30.
        assert_eq!(place(&spaces), Some(Point::new(660 + 30, 0)));
    }

    #[test]
    fn a_gap_the_new_space_fits_in_is_not_a_gutter() {
        let spaces = [
            Rect::new(0, 0, 200, 100),
            Rect::new(220, 0, 200, 100),
            Rect::new(900, 0, 200, 100),
        ];
        assert_eq!(place(&spaces), Some(Point::new(1100 + 20, 0)));
    }

    #[test]
    fn stacked_spaces_set_the_gutter_when_none_sit_side_by_side() {
        let spaces = [Rect::new(0, 0, 400, 150), Rect::new(0, 200, 400, 150)];
        assert_eq!(place(&spaces), Some(Point::new(400 + 50, 0)));
    }

    #[test]
    fn a_lone_space_gets_the_default_gutter() {
        let spaces = [Rect::new(100, 100, 300, 200)];
        assert_eq!(place(&spaces), Some(Point::new(400 + 32, 100)));
    }

    #[test]
    fn a_full_row_gives_way_to_the_next() {
        let spaces = [Rect::new(0, 0, 1700, 150), Rect::new(0, 200, 400, 150)];
        assert_eq!(place(&spaces), Some(Point::new(400 + 50, 200)));
    }

    #[test]
    fn full_rows_open_a_new_row_underneath() {
        let spaces = [Rect::new(10, 0, 1700, 150), Rect::new(10, 200, 1700, 150)];
        assert_eq!(place(&spaces), Some(Point::new(10, 350 + 50)));
    }

    #[test]
    fn a_slot_too_close_to_another_space_is_skipped() {
        // The top row's slot would run into the tall space below it.
        let spaces = [
            Rect::new(0, 0, 200, 100),
            Rect::new(232, 0, 200, 100),
            Rect::new(500, 110, 200, 300),
        ];
        assert_eq!(place(&spaces), Some(Point::new(700 + 32, 110)));
    }

    #[test]
    fn spaces_on_another_monitor_do_not_set_the_row() {
        let second = Rect::new(1920, 0, 1920, 1040);
        let spaces = [Rect::new(100, 100, 300, 200)];
        assert_eq!(
            new_space_origin(&spaces, SIZE, second, DEFAULT_SPACE_GAP),
            Some(Point::new(1952, 32))
        );
    }

    #[test]
    fn a_full_monitor_has_no_slot() {
        assert_eq!(place(&[BOUNDS]), None);
    }

    fn drop_at(x: i32, y: i32, spaces: &[Rect]) -> Option<Point> {
        drop_space_origin(Point::new(x, y), spaces, SIZE, BOUNDS, DEFAULT_SPACE_GAP)
    }

    #[test]
    fn a_drop_on_open_desktop_opens_the_space_at_the_drop_point() {
        assert_eq!(drop_at(500, 400, &[]), Some(Point::new(500, 400)));
    }

    #[test]
    fn a_drop_near_the_edge_keeps_a_gutter_from_the_work_area() {
        // The work area ends above the taskbar, so the bottom gutter is
        // kept from the taskbar too.
        assert_eq!(drop_at(5, 1030, &[]), Some(Point::new(32, 1040 - 32 - 120)));
        assert_eq!(
            drop_at(1900, 10, &[]),
            Some(Point::new(1920 - 32 - 240, 32))
        );
    }

    #[test]
    fn a_drop_on_a_space_moves_to_the_nearest_clear_side() {
        // Dropped just inside the space's right edge: beside it is nearer
        // than below it.
        let space = Rect::new(400, 300, 300, 400);
        assert_eq!(drop_at(680, 450, &[space]), Some(Point::new(700 + 32, 450)));
        // Just inside its bottom edge: below it is nearer.
        assert_eq!(drop_at(450, 690, &[space]), Some(Point::new(450, 700 + 32)));
    }

    #[test]
    fn a_drop_between_spaces_keeps_a_full_gutter_from_both() {
        // A 300 px gap between two spaces fits the 240 px space but not its
        // two 32 px gutters, so it goes past one of them.
        let left = Rect::new(100, 100, 300, 300);
        let right = Rect::new(700, 100, 300, 300);
        let origin = drop_at(420, 150, &[left, right]).unwrap();
        let placed = Rect::from_point_size(origin, SIZE);
        for space in [left, right] {
            assert!(!space.intersects(placed.inset(-DEFAULT_SPACE_GAP)));
        }
    }

    #[test]
    fn a_full_work_area_has_no_spot_for_a_drop() {
        assert_eq!(drop_at(500, 400, &[BOUNDS]), None);
        let tiny = Rect::new(0, 0, 200, 100);
        assert_eq!(
            drop_space_origin(Point::new(0, 0), &[], SIZE, tiny, DEFAULT_SPACE_GAP),
            None
        );
    }

    fn mon(id: &str, rect: Rect, work: Rect, dpi: u32, primary: bool) -> MonitorInfo {
        MonitorInfo {
            id: MonitorId::new(id),
            name: id.into(),
            device_name: format!(r"\\.\DISPLAY-{id}"),
            rect,
            work,
            dpi,
            primary,
        }
    }

    #[test]
    fn mixed_dpi_round_trips_keep_zero_cumulative_drift() {
        let m100 = mon(
            "a",
            Rect::new(0, 0, 1920, 1080),
            Rect::new(0, 0, 1920, 1040),
            96,
            true,
        );
        let m125 = mon(
            "b",
            Rect::new(1920, 0, 1920, 1080),
            Rect::new(1920, 0, 1920, 1040),
            120,
            false,
        );
        let m150 = mon(
            "c",
            Rect::new(3840, 0, 2560, 1440),
            Rect::new(3840, 0, 2560, 1400),
            144,
            false,
        );

        let initial_home = Rect::new(100, 60, 320, 200);
        let mut rect = logical_home_to_physical(initial_home, &m150);
        let mut home = Some(initial_home);
        let mut monitor = Some(m150.id.clone());

        for _ in 0..10 {
            let parked =
                reconcile_space_monitor(rect, monitor.as_ref(), home, std::slice::from_ref(&m125));
            assert!(parked.parked);
            assert_eq!(parked.home_rect, Some(initial_home));
            assert_eq!(parked.monitor, Some(m150.id.clone()));

            let back = reconcile_space_monitor(
                parked.rect,
                parked.monitor.as_ref(),
                parked.home_rect,
                &[m100.clone(), m125.clone(), m150.clone()],
            );
            assert!(!back.parked);
            assert_eq!(back.home_rect, Some(initial_home));
            assert_eq!(back.rect, logical_home_to_physical(initial_home, &m150));
            rect = back.rect;
            home = back.home_rect;
            monitor = back.monitor;
        }
    }

    #[test]
    fn rearrange_and_primary_swap_follow_home_monitor_work_area() {
        let m1_right = mon(
            "left",
            Rect::new(1920, 0, 1920, 1080),
            Rect::new(1920, 40, 1920, 1040),
            96,
            false,
        );
        let m1_left = mon(
            "left",
            Rect::new(-1920, 0, 1920, 1080),
            Rect::new(-1920, 0, 1920, 1040),
            96,
            true,
        );
        let home = Rect::new(50, 30, 300, 200);
        let before = logical_home_to_physical(home, &m1_right);
        assert_eq!(before, Rect::new(1970, 70, 300, 200));

        let after = reconcile_space_monitor(
            before,
            Some(&m1_right.id),
            Some(home),
            std::slice::from_ref(&m1_left),
        );
        assert!(!after.parked);
        assert_eq!(after.rect, Rect::new(-1870, 30, 300, 200));
        assert_eq!(after.home_rect, Some(home));
    }

    #[test]
    fn find_monitor_prefers_work_then_bounds_then_overlap_then_nearest() {
        let a = mon(
            "a",
            Rect::new(0, 0, 1920, 1080),
            Rect::new(0, 0, 1920, 1040),
            96,
            true,
        );
        let b = mon(
            "b",
            Rect::new(1920, 0, 1920, 1080),
            Rect::new(1920, 0, 1920, 1040),
            96,
            false,
        );
        let list = [a.clone(), b.clone()];
        assert_eq!(
            find_monitor_for_rect(Rect::new(100, 100, 200, 150), &list),
            Some(&a)
        );
        assert_eq!(
            find_monitor_for_rect(Rect::new(2000, 100, 200, 150), &list),
            Some(&b)
        );
        // Far off the right edge: nearest is b.
        assert_eq!(
            find_monitor_for_rect(Rect::new(5000, 200, 200, 150), &list),
            Some(&b)
        );
        assert_eq!(find_monitor_for_rect(Rect::new(0, 0, 100, 100), &[]), None);
    }

    #[test]
    fn a_restart_leaves_every_space_exactly_where_it_was() {
        for dpi in [96, 120, 144, 168, 192, 240] {
            let work = Rect::new(-1920, 37, 1920, 1003);
            let monitor = mon("only", work, work, dpi, true);
            for step in 0..60 {
                let rect = Rect::new(work.x + step * 7, work.y + step * 5, 200 + step, 150 + step);
                let home = physical_to_logical_home(rect, &monitor);
                let monitors = std::slice::from_ref(&monitor);
                let back = reconcile_space_monitor(rect, Some(&monitor.id), Some(home), monitors);
                assert_eq!(back.rect, rect, "at {dpi} DPI");
            }
        }
    }

    #[test]
    fn edges_that_line_up_still_do_at_another_scale() {
        let work = Rect::new(0, 0, 3840, 2100);
        for (from, to) in [(96, 120), (120, 96), (144, 120), (168, 144), (120, 192)] {
            let from = mon("a", work, work, from, true);
            let to = mon("a", work, work, to, true);
            for top in 0..40 {
                // Two spaces with one bottom edge, and one starting where the
                // first ends.
                let bottom = 600 + top;
                let one = Rect::new(100, top, 200 + top, bottom - top);
                let two = Rect::new(500, top * 3, 210, bottom - top * 3);
                let three = Rect::new(one.right(), 700, 100, 100);
                let [one, two, three] = [one, two, three].map(|rect| {
                    logical_home_to_physical(physical_to_logical_home(rect, &from), &to)
                });
                assert_eq!(one.bottom(), two.bottom());
                assert_eq!(one.right(), three.x);
            }
        }
    }

    fn icon_metrics() -> ViewMetrics {
        ViewMetrics {
            cell: Size::new(80, 90),
            gap: 8,
            padding: 10,
            header: 0,
            group_header: 30,
        }
    }

    fn details_metrics() -> ViewMetrics {
        ViewMetrics {
            cell: Size::new(1, 22),
            gap: 0,
            padding: 0,
            header: 25,
            group_header: 30,
        }
    }

    fn rule(
        metrics: ViewMetrics,
        chrome: i32,
        fit_to_grid: bool,
        fit_columns: bool,
    ) -> DrawnSpaceRule {
        DrawnSpaceRule {
            bounds: BOUNDS,
            snap: 16,
            fit_to_grid,
            metrics,
            chrome,
            fit_columns,
            min_width: if fit_columns { 96 } else { 120 },
        }
    }

    #[test]
    fn a_lasso_drawn_up_and_left_matches_down_and_right() {
        let r = rule(icon_metrics(), 28, true, true);
        let a = drawn_space_rect(Point::new(100, 120), Point::new(420, 380), r);
        let b = drawn_space_rect(Point::new(420, 380), Point::new(100, 120), r);
        assert_eq!(a, b);
    }

    #[test]
    fn a_tiny_lasso_grows_to_the_views_minimum_size() {
        let metrics = icon_metrics();
        let chrome = 28;
        let expected_min = metrics.min_size(chrome, true, 96);
        let rect = drawn_space_rect(
            Point::new(100, 100),
            Point::new(110, 110),
            rule(metrics, chrome, true, true),
        );
        assert_eq!(rect.size(), expected_min);
    }

    #[test]
    fn a_lasso_crossing_work_area_edges_clamps_inside() {
        let metrics = icon_metrics();
        let top_left = drawn_space_rect(
            Point::new(-40, -30),
            Point::new(260, 220),
            rule(metrics, 28, false, true),
        );
        assert!(top_left.x >= BOUNDS.x && top_left.y >= BOUNDS.y);
        assert!(top_left.right() <= BOUNDS.right() && top_left.bottom() <= BOUNDS.bottom());

        let bottom_right = drawn_space_rect(
            Point::new(1800, 950),
            Point::new(2100, 1200),
            rule(metrics, 28, true, true),
        );
        assert!(bottom_right.x >= BOUNDS.x && bottom_right.y >= BOUNDS.y);
        assert!(bottom_right.right() <= BOUNDS.right() && bottom_right.bottom() <= BOUNDS.bottom());
    }

    #[test]
    fn fit_to_grid_toggles_whole_cell_fitting_and_respects_row_views() {
        let icons = icon_metrics();
        let chrome = 28;
        let raw = drawn_space_rect(
            Point::new(100, 100),
            Point::new(350, 310),
            rule(icons, chrome, false, true),
        );
        // Origin snapped to 16 px; raw size preserved.
        assert_eq!(raw, Rect::new(96, 96, 250, 210));

        let fitted = drawn_space_rect(
            Point::new(100, 100),
            Point::new(350, 310),
            rule(icons, chrome, true, true),
        );
        assert_eq!(fitted.origin(), raw.origin());
        assert_eq!(fitted.width, icons.fit_width(fitted.width));
        assert_eq!(fitted.height, icons.fit_height(fitted.height, chrome));

        // Details: rows fill the width, so only height fits whole rows.
        let details = details_metrics();
        let details_chrome = 28 + details.header;
        let details_rect = drawn_space_rect(
            Point::new(100, 100),
            Point::new(350, 310),
            rule(details, details_chrome, true, false),
        );
        assert_eq!(details_rect.width, 250);
        assert_eq!(
            details_rect.height,
            details.fit_height(details_rect.height, details_chrome)
        );
    }
}
