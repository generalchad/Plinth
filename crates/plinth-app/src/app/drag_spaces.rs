//! Multi-space drag snapping, movement, and batch space-menu target helpers
//! (ROADMAP F-74, D42).

use std::collections::HashSet;

use plinth_core::geometry::{Point, Rect};
use plinth_core::layout::clamp_to_bounds;
use plinth_core::{Command, ResizeEdges, SnapGuides, Space, SpaceId, measure_guides, snap_move};
use plinth_platform::alt_key_down;

use super::App;
use super::snap::{MonitorFrame, SnappedPlacement};

/// Bounding rectangle enclosing all `rects`, or `None` when empty.
pub(super) fn union_rect(rects: impl IntoIterator<Item = Rect>) -> Option<Rect> {
    let mut iter = rects.into_iter();
    let first = iter.next()?;
    let mut left = first.x;
    let mut top = first.y;
    let mut right = first.x + first.width;
    let mut bottom = first.y + first.height;
    for rect in iter {
        left = left.min(rect.x);
        top = top.min(rect.y);
        right = right.max(rect.x + rect.width);
        bottom = bottom.max(rect.y + rect.height);
    }
    Some(Rect::new(left, top, right - left, bottom - top))
}

impl App {
    /// Spaces that a space-menu action on `id` applies to: the whole space
    /// selection when `id` is part of a multi-selection, otherwise just `id`.
    pub(in crate::app) fn selected_space_targets(&self, id: SpaceId) -> Vec<SpaceId> {
        if self.selection.spaces.len() > 1 && self.selection.is_space_selected(id) {
            self.selection
                .spaces
                .iter()
                .copied()
                .filter(|&sid| self.config.desktop.space(sid).is_some())
                .collect()
        } else {
            vec![id]
        }
    }

    /// Deduplicates `ids` so at most one space per tab group is included,
    /// keeping the first selected representative.
    pub(super) fn unique_group_spaces(&self, ids: &[SpaceId]) -> Vec<SpaceId> {
        let mut seen_groups = HashSet::new();
        let mut unique = Vec::with_capacity(ids.len());
        for &id in ids {
            let Some(space) = self.config.desktop.space(id) else {
                continue;
            };
            if let Some(tab) = space.tab()
                && !seen_groups.insert(tab.group)
            {
                continue;
            }
            unique.push(id);
        }
        unique
    }

    /// Returns the first locked space in `ids`, if any.
    pub(super) fn first_locked_space(&self, ids: &[SpaceId]) -> Option<SpaceId> {
        ids.iter()
            .copied()
            .find(|&id| self.config.desktop.space(id).is_some_and(Space::locked))
    }

    /// Computes the snapped union placement and guides for dragging `ids` from
    /// their `starts` rects by `point - origin`.
    pub(super) fn snap_drag_spaces_in(
        &self,
        ids: &[SpaceId],
        starts: &[(SpaceId, Rect)],
        origin: Point,
        point: Point,
        bypass: bool,
        monitor: MonitorFrame,
    ) -> Option<SnappedPlacement> {
        let primary = ids.first().copied()?;
        let start_union = union_rect(starts.iter().map(|(_, rect)| *rect))?;
        let raw_union = start_union.offset(point.x - origin.x, point.y - origin.y);
        if bypass {
            let rect = clamp_to_bounds(raw_union, monitor.bounds);
            return Some(SnappedPlacement {
                rect,
                guides: SnapGuides::default(),
                held_edges: ResizeEdges::NONE,
                bounds: monitor.bounds,
                dpi: monitor.dpi,
            });
        }

        let others = self.other_space_rects_excluding(ids);
        let opts = self.snap_options_for(primary, monitor.dpi, false);
        let result = snap_move(raw_union, &others, monitor.bounds, opts);
        let rect = clamp_to_bounds(result.rect, monitor.bounds);
        let guides = if rect.origin() == result.rect.origin() {
            result.guides
        } else {
            measure_guides(
                rect,
                &others,
                monitor.bounds,
                result.auto_gap,
                opts.max_measure_gap,
            )
        };
        Some(SnappedPlacement {
            rect,
            guides,
            held_edges: ResizeEdges::NONE,
            bounds: monitor.bounds,
            dpi: monitor.dpi,
        })
    }

    /// Advances a multi-space drag to `point`, dispatching `Command::MoveSpaces`
    /// under a single `"Move spaces"` undo entry. Returns the moved spaces and
    /// snapped placement (for measuring guides).
    pub(super) fn drag_spaces_to(
        &mut self,
        ids: &[SpaceId],
        starts: &[(SpaceId, Rect)],
        origin: Point,
        point: Point,
    ) -> (Vec<SpaceId>, Option<SnappedPlacement>) {
        let monitor = MonitorFrame::at(point);
        self.drag_spaces_to_in(ids, starts, origin, point, alt_key_down(), monitor)
    }

    pub(super) fn drag_spaces_to_in(
        &mut self,
        ids: &[SpaceId],
        starts: &[(SpaceId, Rect)],
        origin: Point,
        point: Point,
        bypass: bool,
        monitor: MonitorFrame,
    ) -> (Vec<SpaceId>, Option<SnappedPlacement>) {
        if self.first_locked_space(ids).is_some() {
            return (Vec::new(), None);
        }
        let Some(snapped) = self.snap_drag_spaces_in(ids, starts, origin, point, bypass, monitor)
        else {
            return (Vec::new(), None);
        };
        let Some(current_union) = union_rect(
            ids.iter()
                .filter_map(|&id| self.config.desktop.space(id).map(Space::rect)),
        ) else {
            return (Vec::new(), None);
        };
        let delta = Point::new(
            snapped.rect.x - current_union.x,
            snapped.rect.y - current_union.y,
        );
        if delta == Point::new(0, 0) {
            return (Vec::new(), Some(snapped));
        }
        self.undo.begin_if_none("Move spaces");
        // Not `commit`: runs on every pointer move; `end_drag` saves once.
        let applied = self
            .dispatch(
                Command::MoveSpaces {
                    ids: ids.to_vec(),
                    delta,
                },
                point,
            )
            .is_applied();
        if !applied {
            return (Vec::new(), None);
        }
        (ids.to_vec(), Some(snapped))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures;
    use plinth_config::{Config, ConfigStore};

    const BOUNDS: Rect = Rect::new(0, 0, 1920, 1040);

    fn app_with_spaces(rects: &[Rect]) -> (App, Vec<SpaceId>) {
        let mut config = Config::new();
        let mut ids = Vec::new();
        for (i, &rect) in rects.iter().enumerate() {
            ids.push(fixtures::create_space(
                &mut config.desktop,
                &format!("S{}", i + 1),
                rect,
            ));
        }
        let store = ConfigStore::with_path("C:/nowhere/plinth.toml");
        (App::new(config, store, false), ids)
    }

    #[test]
    fn multi_space_drag_preserves_spacing_snaps_and_undoes_in_one_step() {
        let (mut app, ids) = app_with_spaces(&[
            Rect::new(100, 100, 200, 160),
            Rect::new(320, 120, 200, 160),
            // Target space to snap the group's left edge against.
            Rect::new(500, 400, 200, 160),
        ]);
        let selected = vec![ids[0], ids[1]];
        let starts: Vec<(SpaceId, Rect)> = selected
            .iter()
            .map(|&id| (id, app.config.desktop.space(id).unwrap().rect()))
            .collect();
        let monitor = MonitorFrame::new(BOUNDS, 96);

        // Move right by ~396 px: union left moves from 100 to 496, snapping to 500.
        let (moved, snapped) = app.drag_spaces_to_in(
            &selected,
            &starts,
            Point::new(150, 110),
            Point::new(546, 130),
            false,
            monitor,
        );
        assert_eq!(moved, selected);
        assert!(snapped.is_some());

        // Move further while keeping the same drag gesture open.
        let (moved2, _) = app.drag_spaces_to_in(
            &selected,
            &starts,
            Point::new(150, 110),
            Point::new(546, 150),
            false,
            monitor,
        );
        assert_eq!(moved2, selected);
        app.finish_undo();

        let r0 = app.config.desktop.space(ids[0]).unwrap().rect();
        let r1 = app.config.desktop.space(ids[1]).unwrap().rect();
        assert_eq!(r0.x, 500);
        assert_eq!(r1.x - r0.x, 220);
        assert_eq!(r1.y - r0.y, 20);
        assert_eq!(app.undo.undo_label(), Some("Move spaces"));

        app.apply_undo();
        assert_eq!(
            app.config.desktop.space(ids[0]).unwrap().rect(),
            Rect::new(100, 100, 200, 160)
        );
        assert_eq!(
            app.config.desktop.space(ids[1]).unwrap().rect(),
            Rect::new(320, 120, 200, 160)
        );
    }

    #[test]
    fn multi_space_drag_refuses_when_any_selected_space_is_locked() {
        let (mut app, ids) =
            app_with_spaces(&[Rect::new(100, 100, 200, 160), Rect::new(320, 100, 200, 160)]);
        fixtures::apply(&mut app.config.desktop, Command::ToggleLock { id: ids[1] });
        assert_eq!(app.first_locked_space(&ids), Some(ids[1]));

        let starts: Vec<(SpaceId, Rect)> = ids
            .iter()
            .map(|&id| (id, app.config.desktop.space(id).unwrap().rect()))
            .collect();
        let monitor = MonitorFrame::new(BOUNDS, 96);
        let (moved, snapped) = app.drag_spaces_to_in(
            &ids,
            &starts,
            Point::new(150, 110),
            Point::new(250, 160),
            true,
            monitor,
        );
        assert!(moved.is_empty());
        assert!(snapped.is_none());
        assert_eq!(
            app.config.desktop.space(ids[0]).unwrap().rect(),
            Rect::new(100, 100, 200, 160)
        );
    }
}
