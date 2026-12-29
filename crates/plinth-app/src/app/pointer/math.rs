//! Pure pointer geometry helpers: drag thresholds, resize dead zones, and
//! double-click hit classification.

use plinth_core::geometry::{Point, Rect, Size};
use plinth_core::{ItemId, ResizeEdges, Space, ViewLayout};

use super::super::hit::space_item_at;

/// Whether a right press at `press` has moved far enough to `now` to start a
/// drag, using the same threshold as the left-button drag.
pub(in crate::app) fn right_drag_started(press: Point, now: Point, threshold: Size) -> bool {
    (now.x - press.x).abs() >= threshold.width || (now.y - press.y).abs() >= threshold.height
}

/// The movement that starts a resize on each axis: half an item's shorter
/// side, so a wide inline cell does not make the grab sluggish, and never
/// less than half the fine `snap` step. A row view has no cell width to
/// measure, so its row height sets the zone.
pub(in crate::app) fn resize_dead_zone(cell: Size, snap: i32) -> Size {
    let side = if cell.width > 1 {
        cell.width.min(cell.height)
    } else {
        cell.height
    }
    .max(1);
    let fine = alignment_dead_zone(snap);
    Size::new(fine.width.max(side / 2), fine.height.max(side / 2))
}

/// The movement after which a resize may line up with another space while it
/// still waits out `resize_dead_zone`: half the fine `snap` step. A space a
/// few pixels off its neighbor would otherwise not answer the short drag that
/// corrects it.
pub(in crate::app) fn alignment_dead_zone(snap: i32) -> Size {
    let zone = (snap / 2).max(1);
    Size::new(zone, zone)
}

/// The edges a resize moves right now. An axis joins only once the pointer has
/// left the dead zone around the grab point, so a click or a tiny drag on a
/// border never resizes the space; once joined, the axis stays active so its
/// edge tracks the pointer back. Returns the effective edges and the updated
/// `(active_x, active_y)` flags.
pub(in crate::app) fn resize_edges_now(
    edges: ResizeEdges,
    origin: Point,
    point: Point,
    dead_zone: Size,
    active: (bool, bool),
) -> (ResizeEdges, (bool, bool)) {
    let active_x =
        active.0 || ((edges.left || edges.right) && (point.x - origin.x).abs() > dead_zone.width);
    let active_y =
        active.1 || ((edges.top || edges.bottom) && (point.y - origin.y).abs() > dead_zone.height);
    let edges = ResizeEdges {
        left: edges.left && active_x,
        right: edges.right && active_x,
        top: edges.top && active_y,
        bottom: edges.bottom && active_y,
    };
    (edges, (active_x, active_y))
}

/// What a double-click at `point` (desktop coordinates) acts on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum DoubleClickTarget {
    /// Folds or unfolds the space.
    TitleBar,
    /// Opens the item.
    Item(ItemId),
    Nothing,
}

pub(super) fn double_click_target(
    space: &Space,
    title_bar: Rect,
    content: Rect,
    layout: &ViewLayout,
    scroll: i32,
    point: Point,
) -> DoubleClickTarget {
    if title_bar.contains(point) {
        DoubleClickTarget::TitleBar
    } else {
        space_item_at(space, content, layout, scroll, point)
            .map_or(DoubleClickTarget::Nothing, DoubleClickTarget::Item)
    }
}
