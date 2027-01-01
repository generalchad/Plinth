//! Pure cross-space keyboard navigation geometry (ROADMAP F-23, D66).
//!
//! Orders visible active-page spaces in reading order for `F6` / `Shift+F6`
//! cycling and picks spatial neighbors for `Ctrl+Shift+Arrows` without any
//! Win32 or app dependency.

use crate::{Rect, SpaceId};

/// A keyboard-focusable desktop surface: one visible space, or the taken-over
/// desktop layer behind the spaces (ROADMAP F-23, D66).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SurfaceTarget {
    Space(SpaceId),
    Desktop,
}

/// Cardinal direction for spatial navigation across spaces (ROADMAP F-23, D66).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CardinalDir {
    Left,
    Right,
    Up,
    Down,
}

/// Sorts spaces in deterministic reading order: top-to-bottom (`y`),
/// left-to-right (`x`), tie-breaking by `SpaceId`.
pub fn reading_order_spaces(spaces: &[(SpaceId, Rect)]) -> Vec<SpaceId> {
    let mut ordered: Vec<(SpaceId, Rect)> = spaces.to_vec();
    ordered.sort_by_key(|(id, rect)| (rect.y, rect.x, id.0));
    ordered.into_iter().map(|(id, _)| id).collect()
}

/// Returns the next or previous surface in the reading-order ring of `spaces`,
/// optionally followed by `SurfaceTarget::Desktop` when takeover is active.
///
/// Wraps at both ends. When `current` is `None` or not present in the ring,
/// forward cycling enters the first surface and backward cycling enters the
/// last.
pub fn next_surface_cycle(
    spaces: &[(SpaceId, Rect)],
    current: Option<SurfaceTarget>,
    forward: bool,
    include_desktop: bool,
) -> Option<SurfaceTarget> {
    let mut ring: Vec<SurfaceTarget> = reading_order_spaces(spaces)
        .into_iter()
        .map(SurfaceTarget::Space)
        .collect();
    if include_desktop {
        ring.push(SurfaceTarget::Desktop);
    }
    if ring.is_empty() {
        return None;
    }
    if let Some(target) = current
        && let Some(pos) = ring.iter().position(|entry| *entry == target)
    {
        let next = if forward {
            (pos + 1) % ring.len()
        } else {
            (pos + ring.len() - 1) % ring.len()
        };
        return Some(ring[next]);
    }
    Some(if forward {
        ring[0]
    } else {
        ring[ring.len() - 1]
    })
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct CandidateScore {
    tier: u8,
    weighted_dist_sq: i128,
    primary: i64,
    cross: i64,
    id: u64,
}

/// Picks the spatially nearest space in `dir` from `current`.
///
/// Prefers spaces whose perpendicular span overlaps the current space (same row
/// for left/right, same column for up/down), then spaces within a 45-degree
/// cone in `dir`, then any space strictly in `dir`, minimizing weighted center
/// distance (`primary^2 + (2 * cross)^2`). Returns `None` when already at the
/// edge in `dir` or when `spaces` is empty.
///
/// When `current` is `None` (for example from the desktop layer) or not in
/// `spaces`, picks the edge space matching entry in `dir` (leftmost for
/// `Right`, rightmost for `Left`, topmost for `Down`, bottommost for `Up`).
pub fn next_surface_in_dir(
    spaces: &[(SpaceId, Rect)],
    current: Option<SpaceId>,
    dir: CardinalDir,
) -> Option<SpaceId> {
    if spaces.is_empty() {
        return None;
    }
    let Some((cur_id, cur_rect)) =
        current.and_then(|id| spaces.iter().copied().find(|(space_id, _)| *space_id == id))
    else {
        return entry_space_for_dir(spaces, dir);
    };

    let (cur_cx, cur_cy) = doubled_center(cur_rect);
    let mut best: Option<(CandidateScore, SpaceId)> = None;

    for &(id, rect) in spaces {
        if id == cur_id {
            continue;
        }
        let (cx, cy) = doubled_center(rect);
        let dx = cx - cur_cx;
        let dy = cy - cur_cy;
        let (primary, cross, aligned) = match dir {
            CardinalDir::Left => (
                -dx,
                dy.abs(),
                ranges_overlap(cur_rect.y, cur_rect.bottom(), rect.y, rect.bottom()),
            ),
            CardinalDir::Right => (
                dx,
                dy.abs(),
                ranges_overlap(cur_rect.y, cur_rect.bottom(), rect.y, rect.bottom()),
            ),
            CardinalDir::Up => (
                -dy,
                dx.abs(),
                ranges_overlap(cur_rect.x, cur_rect.right(), rect.x, rect.right()),
            ),
            CardinalDir::Down => (
                dy,
                dx.abs(),
                ranges_overlap(cur_rect.x, cur_rect.right(), rect.x, rect.right()),
            ),
        };
        if primary <= 0 {
            continue;
        }
        let tier = if aligned {
            0
        } else if cross <= primary {
            1
        } else {
            2
        };
        let p = i128::from(primary);
        let c = i128::from(cross) * 2;
        let score = CandidateScore {
            tier,
            weighted_dist_sq: p * p + c * c,
            primary,
            cross,
            id: id.0,
        };
        if best.is_none_or(|(best_score, _)| score < best_score) {
            best = Some((score, id));
        }
    }

    best.map(|(_, id)| id)
}

fn entry_space_for_dir(spaces: &[(SpaceId, Rect)], dir: CardinalDir) -> Option<SpaceId> {
    match dir {
        CardinalDir::Right => spaces
            .iter()
            .copied()
            .min_by_key(|(id, rect)| (rect.x, rect.y, id.0))
            .map(|(id, _)| id),
        CardinalDir::Left => spaces
            .iter()
            .copied()
            .min_by_key(|(id, rect)| (-i64::from(rect.right()), rect.y, id.0))
            .map(|(id, _)| id),
        CardinalDir::Down => spaces
            .iter()
            .copied()
            .min_by_key(|(id, rect)| (rect.y, rect.x, id.0))
            .map(|(id, _)| id),
        CardinalDir::Up => spaces
            .iter()
            .copied()
            .min_by_key(|(id, rect)| (-i64::from(rect.bottom()), rect.x, id.0))
            .map(|(id, _)| id),
    }
}

/// Exact doubled center `(2 * cx, 2 * cy)` in `i64` so odd dimensions and
/// large multi-monitor coordinates never truncate or overflow.
fn doubled_center(rect: Rect) -> (i64, i64) {
    (
        i64::from(rect.x) * 2 + i64::from(rect.width),
        i64::from(rect.y) * 2 + i64::from(rect.height),
    )
}

fn ranges_overlap(a_start: i32, a_end: i32, b_start: i32, b_end: i32) -> bool {
    a_start < b_end && b_start < a_end
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sp(id: u64, x: i32, y: i32, w: i32, h: i32) -> (SpaceId, Rect) {
        (SpaceId(id), Rect::new(x, y, w, h))
    }

    #[test]
    fn reading_order_sorts_top_to_bottom_then_left_to_right_including_negative_monitors() {
        let spaces = [
            sp(4, 400, 300, 200, 200),
            sp(2, 400, 40, 200, 200),
            sp(1, -1800, 40, 200, 200),
            sp(3, 40, 300, 200, 200),
            sp(5, 40, 40, 200, 200),
        ];
        assert_eq!(
            reading_order_spaces(&spaces),
            vec![SpaceId(1), SpaceId(5), SpaceId(2), SpaceId(3), SpaceId(4)]
        );
    }

    #[test]
    fn reading_order_breaks_identical_position_ties_by_id() {
        let spaces = [sp(9, 100, 100, 200, 200), sp(3, 100, 100, 200, 200)];
        assert_eq!(reading_order_spaces(&spaces), vec![SpaceId(3), SpaceId(9)]);
    }

    #[test]
    fn cycle_wraps_forward_and_backward_with_and_without_desktop() {
        let spaces = [sp(2, 300, 40, 200, 200), sp(1, 40, 40, 200, 200)];
        let s1 = SurfaceTarget::Space(SpaceId(1));
        let s2 = SurfaceTarget::Space(SpaceId(2));
        let desk = SurfaceTarget::Desktop;

        // Forward with desktop layer.
        assert_eq!(next_surface_cycle(&spaces, None, true, true), Some(s1));
        assert_eq!(next_surface_cycle(&spaces, Some(s1), true, true), Some(s2));
        assert_eq!(
            next_surface_cycle(&spaces, Some(s2), true, true),
            Some(desk)
        );
        assert_eq!(
            next_surface_cycle(&spaces, Some(desk), true, true),
            Some(s1)
        );

        // Backward with desktop layer.
        assert_eq!(next_surface_cycle(&spaces, None, false, true), Some(desk));
        assert_eq!(
            next_surface_cycle(&spaces, Some(s1), false, true),
            Some(desk)
        );
        assert_eq!(
            next_surface_cycle(&spaces, Some(desk), false, true),
            Some(s2)
        );
        assert_eq!(next_surface_cycle(&spaces, Some(s2), false, true), Some(s1));

        // Without desktop layer (takeover off).
        assert_eq!(next_surface_cycle(&spaces, Some(s2), true, false), Some(s1));
        assert_eq!(
            next_surface_cycle(&spaces, Some(s1), false, false),
            Some(s2)
        );
        assert_eq!(next_surface_cycle(&spaces, None, false, false), Some(s2));
    }

    #[test]
    fn cycle_handles_empty_spaces_and_missing_current() {
        assert_eq!(next_surface_cycle(&[], None, true, false), None);
        assert_eq!(
            next_surface_cycle(&[], None, true, true),
            Some(SurfaceTarget::Desktop)
        );
        let spaces = [sp(1, 40, 40, 200, 200)];
        let missing = Some(SurfaceTarget::Space(SpaceId(99)));
        assert_eq!(
            next_surface_cycle(&spaces, missing, true, true),
            Some(SurfaceTarget::Space(SpaceId(1)))
        );
        assert_eq!(
            next_surface_cycle(&spaces, missing, false, true),
            Some(SurfaceTarget::Desktop)
        );
    }

    #[test]
    fn spatial_jump_moves_across_grid_and_stops_at_edges() {
        let spaces = [
            sp(1, 40, 40, 200, 200),
            sp(2, 280, 40, 200, 200),
            sp(3, 40, 280, 200, 200),
            sp(4, 280, 280, 200, 200),
        ];
        assert_eq!(
            next_surface_in_dir(&spaces, Some(SpaceId(1)), CardinalDir::Right),
            Some(SpaceId(2))
        );
        assert_eq!(
            next_surface_in_dir(&spaces, Some(SpaceId(1)), CardinalDir::Down),
            Some(SpaceId(3))
        );
        assert_eq!(
            next_surface_in_dir(&spaces, Some(SpaceId(1)), CardinalDir::Left),
            None
        );
        assert_eq!(
            next_surface_in_dir(&spaces, Some(SpaceId(1)), CardinalDir::Up),
            None
        );
        assert_eq!(
            next_surface_in_dir(&spaces, Some(SpaceId(4)), CardinalDir::Left),
            Some(SpaceId(3))
        );
        assert_eq!(
            next_surface_in_dir(&spaces, Some(SpaceId(4)), CardinalDir::Up),
            Some(SpaceId(2))
        );
    }

    #[test]
    fn spatial_jump_prefers_aligned_space_on_second_monitor_over_off_axis_neighbor() {
        let spaces = [
            sp(1, 40, 40, 200, 200),
            // Slightly right and far below on the same monitor.
            sp(2, 120, 360, 200, 200),
            // Directly aligned horizontally on a right-hand monitor.
            sp(3, 2000, 50, 200, 200),
        ];
        assert_eq!(
            next_surface_in_dir(&spaces, Some(SpaceId(1)), CardinalDir::Right),
            Some(SpaceId(3))
        );
        assert_eq!(
            next_surface_in_dir(&spaces, Some(SpaceId(1)), CardinalDir::Down),
            Some(SpaceId(2))
        );
    }

    #[test]
    fn spatial_jump_from_desktop_enters_matching_edge_space() {
        let spaces = [
            sp(1, 40, 40, 200, 200),
            sp(2, 600, 40, 200, 200),
            sp(3, 40, 500, 200, 200),
            sp(4, 600, 500, 200, 200),
        ];
        assert_eq!(
            next_surface_in_dir(&spaces, None, CardinalDir::Right),
            Some(SpaceId(1))
        );
        assert_eq!(
            next_surface_in_dir(&spaces, None, CardinalDir::Left),
            Some(SpaceId(2))
        );
        assert_eq!(
            next_surface_in_dir(&spaces, None, CardinalDir::Down),
            Some(SpaceId(1))
        );
        assert_eq!(
            next_surface_in_dir(&spaces, None, CardinalDir::Up),
            Some(SpaceId(3))
        );
        assert_eq!(next_surface_in_dir(&[], None, CardinalDir::Right), None);
    }
}
