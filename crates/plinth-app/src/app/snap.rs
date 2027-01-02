//! Interactive space-to-space alignment and auto-gap snapping while moving or
//! resizing a space.

use plinth_core::geometry::{Point, Rect};
use plinth_core::layout::clamp_to_bounds;
use plinth_core::{
    ResizeEdges, ResizeSnap, SnapGuides, SnapOptions, SpaceId, ViewMetrics, fit_resized_rect,
    measure_guides, resize_min_size, snap_move, snap_resize,
};
use plinth_platform::{GuidesVisual, monitor_dpi_at, scale_for, work_area_at};

use super::App;

/// Delay before showing snap measuring guides during a space drag or resize,
/// so rapid double-clicks on a title bar never flash them.
pub(super) const SNAP_GUIDES_DELAY_MS: u32 = 80;

/// What `SnapGuidesState::update` asks the app to do with the overlay and timer.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum GuidesAction {
    None,
    Arm(u32),
    Show(GuidesVisual),
    Hide { clear_timer: bool },
}

/// Pure debounce state machine for measuring guides during one drag or resize.
#[derive(Default)]
pub(super) struct SnapGuidesState {
    shown: bool,
    armed: bool,
    pending: Option<GuidesVisual>,
}

impl SnapGuidesState {
    pub(super) fn update(&mut self, visual: Option<GuidesVisual>) -> GuidesAction {
        match visual {
            None => {
                self.pending = None;
                let clear_timer = std::mem::replace(&mut self.armed, false);
                GuidesAction::Hide { clear_timer }
            }
            Some(visual) if self.shown => GuidesAction::Show(visual),
            Some(visual) => {
                self.pending = Some(visual);
                if self.armed {
                    GuidesAction::None
                } else {
                    self.armed = true;
                    GuidesAction::Arm(SNAP_GUIDES_DELAY_MS)
                }
            }
        }
    }

    pub(super) fn on_timer(&mut self) -> Option<GuidesVisual> {
        self.armed = false;
        let visual = self.pending.take()?;
        self.shown = true;
        Some(visual)
    }

    pub(super) fn reset(&mut self) -> bool {
        self.shown = false;
        self.pending = None;
        std::mem::replace(&mut self.armed, false)
    }
}

pub(super) struct SnappedPlacement {
    pub(super) rect: Rect,
    pub(super) guides: SnapGuides,
    /// The resized edges that line up with another space.
    pub(super) held_edges: ResizeEdges,
    pub(super) bounds: Rect,
    pub(super) dpi: u32,
}

#[derive(Clone, Copy)]
pub(super) struct MonitorFrame {
    pub(super) bounds: Rect,
    pub(super) dpi: u32,
}

impl MonitorFrame {
    #[cfg(test)]
    pub(super) fn new(bounds: Rect, dpi: u32) -> Self {
        Self { bounds, dpi }
    }

    pub(super) fn at(point: Point) -> Self {
        Self {
            bounds: work_area_at(point),
            dpi: monitor_dpi_at(point),
        }
    }
}

impl App {
    /// Visible rectangles of every other shown space on the desktop (skipping
    /// peers in the same tab group).
    pub(super) fn other_space_rects(&self, exclude: SpaceId) -> Vec<Rect> {
        self.other_space_rects_excluding(std::slice::from_ref(&exclude))
    }

    /// Visible rectangles of every shown space on the desktop not in `exclude`
    /// and not sharing a tab group with any space in `exclude`.
    pub(super) fn other_space_rects_excluding(&self, exclude: &[SpaceId]) -> Vec<Rect> {
        let exclude_groups: Vec<_> = exclude
            .iter()
            .filter_map(|&id| self.config.desktop.space(id)?.tab().map(|tab| tab.group))
            .collect();
        self.config
            .desktop
            .spaces()
            .iter()
            .filter(|space| {
                !exclude.contains(&space.id)
                    && self.space_is_shown(space)
                    && space
                        .tab()
                        .is_none_or(|t| !exclude_groups.contains(&t.group))
            })
            .map(|space| self.effective_visible_rect(space))
            .collect()
    }

    /// Computes monitor-DPI-scaled snap options for `id` at `point`.
    pub(super) fn snap_options_for(&self, id: SpaceId, dpi: u32, bypass: bool) -> SnapOptions {
        let scale = scale_for(dpi);
        let grid_step = if bypass {
            0
        } else {
            self.grid_for(id).scaled_with_title(scale, scale).snap
        };
        let space_snap = !bypass && self.committed_window().snap_to_spaces;
        SnapOptions::for_scale(grid_step, space_snap, scale)
    }

    /// Computes the snapped placement and live guides for moving space `id`
    /// held at offset `grab` to pointer `point`.
    pub(super) fn snap_drag_space(
        &self,
        id: SpaceId,
        grab: Point,
        point: Point,
        bypass: bool,
    ) -> Option<SnappedPlacement> {
        let monitor = MonitorFrame {
            bounds: work_area_at(point),
            dpi: monitor_dpi_at(point),
        };
        self.snap_drag_space_in(id, grab, point, bypass, monitor)
    }

    pub(super) fn snap_drag_space_in(
        &self,
        id: SpaceId,
        grab: Point,
        point: Point,
        bypass: bool,
        monitor: MonitorFrame,
    ) -> Option<SnappedPlacement> {
        let space = self.config.desktop.space(id)?;
        let visible = self.effective_visible_rect(space);
        let stored = space.rect();
        let pill_dx = visible.x - stored.x;
        let pill_dy = visible.y - stored.y;
        let raw_visible = Rect::new(
            point.x - grab.x + pill_dx,
            point.y - grab.y + pill_dy,
            visible.width,
            visible.height,
        );
        if bypass {
            let rect = clamp_to_bounds(
                Rect::from_point_size(
                    Point::new(point.x - grab.x, point.y - grab.y),
                    stored.size(),
                ),
                monitor.bounds,
            );
            return Some(SnappedPlacement {
                rect,
                guides: SnapGuides::default(),
                held_edges: ResizeEdges::NONE,
                bounds: monitor.bounds,
                dpi: monitor.dpi,
            });
        }

        let others = self.other_space_rects(id);
        let opts = self.snap_options_for(id, monitor.dpi, false);
        let result = snap_move(raw_visible, &others, monitor.bounds, opts);
        let rect = clamp_to_bounds(
            Rect::from_point_size(
                Point::new(result.rect.x - pill_dx, result.rect.y - pill_dy),
                stored.size(),
            ),
            monitor.bounds,
        );
        // The work area holds the whole space, so a folded one near its bottom
        // can end up short of what it snapped to.
        let placed = rect.offset(pill_dx, pill_dy).origin();
        let guides = if placed == result.rect.origin() {
            result.guides
        } else {
            measure_guides(
                Rect::from_point_size(placed, visible.size()),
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

    /// Computes the snapped placement and live guides for resizing space `id`
    /// along `edges` to `to`.
    pub(super) fn snap_resize_space(
        &self,
        id: SpaceId,
        edges: ResizeEdges,
        to: Point,
        metrics: ViewMetrics,
        bypass: bool,
    ) -> Option<SnappedPlacement> {
        // The space's monitor, not the pointer's: an edge dragged past the end
        // of the screen stops there, and must not take the space along.
        let at = self.space_center(id);
        let monitor = MonitorFrame {
            bounds: work_area_at(at),
            dpi: monitor_dpi_at(at),
        };
        self.snap_resize_space_in(id, edges, to, metrics, bypass, monitor)
    }

    pub(super) fn snap_resize_space_in(
        &self,
        id: SpaceId,
        edges: ResizeEdges,
        to: Point,
        metrics: ViewMetrics,
        bypass: bool,
        monitor: MonitorFrame,
    ) -> Option<SnappedPlacement> {
        let space = self.config.desktop.space(id)?;
        let layout = self.layout_for(id);
        let min = resize_min_size(space, metrics, layout);
        if bypass {
            let rect =
                plinth_core::layout::resize_rect(space.rect(), edges, to, min, 0, monitor.bounds);
            return Some(SnappedPlacement {
                rect,
                guides: SnapGuides::default(),
                held_edges: ResizeEdges::NONE,
                bounds: monitor.bounds,
                dpi: monitor.dpi,
            });
        }

        let others = self.other_space_rects(id);
        let mut opts = self.snap_options_for(id, monitor.dpi, false);
        if layout.fit_to_grid {
            opts = opts.before_fit(space);
        }
        let ResizeSnap {
            snap: result,
            held_edges,
        } = snap_resize(space.rect(), edges, to, min, &others, monitor.bounds, opts);
        let (rect, guides) = if layout.fit_to_grid {
            let horizontal_scroll_reserve = if held_edges.top || held_edges.bottom {
                0
            } else {
                self.theme_for(id).horizontal_scroll_bar_inset()
            };
            let fitted = fit_resized_rect(
                space,
                result.rect,
                edges.without(held_edges),
                metrics,
                monitor.bounds,
                horizontal_scroll_reserve,
            );
            let guides = measure_guides(
                fitted,
                &others,
                monitor.bounds,
                result.auto_gap,
                opts.max_measure_gap,
            );
            (fitted, guides)
        } else {
            (result.rect, result.guides)
        };
        Some(SnappedPlacement {
            rect,
            guides,
            held_edges,
            bounds: monitor.bounds,
            dpi: monitor.dpi,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::App;
    use plinth_config::{Config, ConfigStore};
    use plinth_core::{Command, Desktop, GroupId, GuideAxis, SpaceIcon, SpaceView};

    const BOUNDS: Rect = Rect::new(0, 0, 1920, 1040);

    fn app_with_spaces(rects: &[Rect]) -> (App, Vec<SpaceId>) {
        let mut config = Config::new();
        let mut ids = Vec::new();
        for (i, &rect) in rects.iter().enumerate() {
            let id = config.desktop.next_space_id();
            config.desktop.apply(
                Command::CreateSpace {
                    title: format!("Space {}", i + 1),
                    at: rect.origin(),
                    size: rect.size(),
                    locked: false,
                    icon: SpaceIcon::None,
                    view: SpaceView::default(),
                },
                BOUNDS,
            );
            config.desktop.apply(
                Command::PlaceSpace {
                    id,
                    rect,
                    resized: false,
                },
                BOUNDS,
            );
            ids.push(id);
        }
        let app = App::new(
            config,
            ConfigStore::with_path("C:/nowhere/plinth.toml"),
            false,
        );
        (app, ids)
    }

    #[test]
    fn drag_snap_aligns_edges_and_auto_matches_existing_gutter() {
        // Spaces 1 and 2 establish a 20 px gutter; Space 3 starts elsewhere.
        let (app, ids) = app_with_spaces(&[
            Rect::new(100, 100, 200, 160),
            Rect::new(320, 100, 200, 160),
            Rect::new(600, 400, 220, 160),
        ]);
        let monitor = MonitorFrame {
            bounds: BOUNDS,
            dpi: 96,
        };
        // Grab at origin (0,0) and drag Space 3 near (540, 100) -> 520 + 20 = 540, y = 100.
        let snapped = app
            .snap_drag_space_in(ids[2], Point::ZERO, Point::new(545, 104), false, monitor)
            .unwrap();
        assert_eq!(snapped.rect, Rect::new(540, 100, 220, 160));
        assert!(
            snapped
                .guides
                .gaps
                .iter()
                .any(|g| g.axis == GuideAxis::Horizontal && g.pixels == 20 && g.equal_to_others)
        );

        // Bypass ignores grid and sibling snapping completely.
        let bypassed = app
            .snap_drag_space_in(ids[2], Point::ZERO, Point::new(545, 104), true, monitor)
            .unwrap();
        assert_eq!(bypassed.rect, Rect::new(545, 104, 220, 160));
        assert!(bypassed.guides.is_empty());
    }

    #[test]
    fn other_space_rects_skips_hidden_tabs_and_uses_visible_rect_for_folded_spaces() {
        let (mut app, ids) = app_with_spaces(&[
            Rect::new(100, 100, 200, 200),
            Rect::new(400, 100, 200, 200),
            Rect::new(700, 100, 200, 200),
        ]);
        app.config
            .desktop
            .apply(Command::ToggleFold { id: ids[0] }, BOUNDS);
        app.config.desktop.apply(
            Command::MergeSpaces {
                source: ids[1],
                target: ids[2],
                index: 1,
            },
            BOUNDS,
        );

        let visible_folded = app.config.desktop.space(ids[0]).unwrap().visible_rect();
        assert!(visible_folded.height < 200);
        // Dragging ids[2] sees folded visible_rect of ids[0], skips hidden peer ids[1].
        let others = app.other_space_rects(ids[2]);
        assert_eq!(others, vec![visible_folded]);
        assert_eq!(
            app.config
                .desktop
                .space(ids[2])
                .unwrap()
                .tab()
                .map(|t| t.group),
            Some(GroupId(1))
        );
        let _ = Desktop::default();
    }

    #[test]
    fn a_resize_with_whole_cells_on_still_meets_a_neighbor_between_rows() {
        let grid = Config::new().desktop.layout;
        assert!(grid.fit_to_grid);
        let two_rows = grid.height_for_rows(2);
        let bottom = 100 + two_rows;
        let (app, ids) = app_with_spaces(&[
            Rect::new(100, 100, 200, two_rows + 4),
            Rect::new(400, 100, grid.width_for_columns(3), two_rows),
        ]);
        let resize_to = |y| {
            app.snap_resize_space_in(
                ids[1],
                ResizeEdges {
                    bottom: true,
                    ..ResizeEdges::NONE
                },
                Point::new(500, y),
                app.metrics_of(ids[1]),
                false,
                MonitorFrame {
                    bounds: BOUNDS,
                    dpi: 96,
                },
            )
            .unwrap()
        };

        let beside = resize_to(bottom + 9);
        assert_eq!(beside.rect.bottom(), bottom + 4, "level with the neighbor");
        assert!(beside.held_edges.bottom);
        assert!(
            beside
                .guides
                .alignments
                .iter()
                .any(|a| a.axis == GuideAxis::Horizontal && a.position == bottom + 4)
        );

        let away = resize_to(bottom + 60);
        assert!(!away.held_edges.bottom);
        let metrics = app.metrics_of(ids[1]);
        assert_eq!(
            away.rect.height,
            metrics.fit_height(
                away.rect.height,
                app.config.desktop.space(ids[1]).unwrap().title_height
            ),
            "whole rows away from any neighbor"
        );
    }

    #[test]
    fn resize_snap_matches_sibling_width_when_fit_to_grid_is_off() {
        let (mut app, ids) =
            app_with_spaces(&[Rect::new(100, 100, 240, 180), Rect::new(100, 320, 180, 160)]);
        app.config.desktop.layout.fit_to_grid = false;
        let metrics = app.metrics_of(ids[1]);
        let monitor = MonitorFrame {
            bounds: BOUNDS,
            dpi: 96,
        };
        let snapped = app
            .snap_resize_space_in(
                ids[1],
                ResizeEdges {
                    left: false,
                    right: true,
                    top: false,
                    bottom: false,
                },
                Point::new(344, 400),
                metrics,
                false,
                monitor,
            )
            .unwrap();
        assert_eq!(snapped.rect.width, 240);
        assert!(
            snapped
                .guides
                .alignments
                .iter()
                .any(|a| a.axis == GuideAxis::Vertical && a.position == 340)
        );

        // Bypass allows non-grid arbitrary width cleanly.
        let free = app
            .snap_resize_space_in(
                ids[1],
                ResizeEdges {
                    left: false,
                    right: true,
                    top: false,
                    bottom: false,
                },
                Point::new(345, 400),
                metrics,
                true,
                monitor,
            )
            .unwrap();
        assert_eq!(free.rect.width, 245);
        assert!(free.guides.is_empty());
    }

    #[test]
    fn a_whole_cell_resize_goes_to_the_nearest_row_and_column() {
        // The view's own cells: an icon row is as tall as its items draw.
        let (app, ids) = app_with_spaces(&[Rect::new(100, 100, 300, 300)]);
        let cells = app.metrics_of(ids[0]);
        let title = app.config.desktop.layout.title_height;
        let length = |count, cell| cells.padding * 2 + count * (cell + cells.gap) - cells.gap;
        let size = |columns, rows| {
            let height = title + cells.header + length(rows, cells.cell.height);
            (length(columns, cells.cell.width), height)
        };
        let (width, height) = size(3, 3);
        for (x, y) in [(100, 100), (103, 107), (109, 98)] {
            let (app, ids) = app_with_spaces(&[Rect::new(x, y, width, height)]);
            let monitor = MonitorFrame {
                bounds: BOUNDS,
                dpi: 96,
            };
            let metrics = app.metrics_of(ids[0]);
            let pulled = |edges, dx, dy, corner: Point| {
                let to = Point::new(corner.x + dx, corner.y + dy);
                let id = ids[0];
                app.snap_resize_space_in(id, edges, to, metrics, false, monitor)
                    .unwrap()
                    .rect
            };
            let end = ResizeEdges {
                right: true,
                bottom: true,
                ..ResizeEdges::NONE
            };
            let start = ResizeEdges {
                left: true,
                top: true,
                ..ResizeEdges::NONE
            };
            let far = Point::new(x + width, y + height);
            let near = Point::new(x, y);
            for slip in -20..=20 {
                let back = pulled(end, slip, slip, far);
                assert_eq!((back.width, back.height), (width, height), "{slip}");
            }
            for slip in -20..=20 {
                let back = pulled(start, slip, slip, near);
                assert_eq!((back.width, back.height), (width, height), "{slip}");
                assert_eq!((back.right(), back.bottom()), (far.x, far.y));
            }
            let more = pulled(end, 70, 70, far);
            assert_eq!((more.width, more.height), size(4, 4));
            let less = pulled(end, -70, -70, far);
            assert_eq!((less.width, less.height), size(2, 2));
        }
    }

    #[test]
    fn a_whole_cell_resize_stays_inside_the_work_area() {
        let grid = Config::new().desktop.layout;
        let rect = Rect::new(
            1500,
            700,
            grid.width_for_columns(2),
            grid.height_for_rows(1),
        );
        let (app, ids) = app_with_spaces(&[rect]);
        let monitor = MonitorFrame {
            bounds: BOUNDS,
            dpi: 96,
        };
        let edges = ResizeEdges {
            right: true,
            bottom: true,
            ..ResizeEdges::NONE
        };
        let metrics = app.metrics_of(ids[0]);
        for reach in [1860, 1919, 3000] {
            let to = Point::new(reach, reach);
            let resized = app
                .snap_resize_space_in(ids[0], edges, to, metrics, false, monitor)
                .unwrap()
                .rect;
            assert_eq!(resized.origin(), rect.origin(), "the far edges stay");
            assert!(resized.right() <= BOUNDS.right());
            assert!(resized.bottom() <= BOUNDS.bottom());
        }
    }

    #[test]
    fn a_space_does_not_line_up_with_one_quick_hide_hid() {
        let (mut app, ids) =
            app_with_spaces(&[Rect::new(100, 100, 200, 160), Rect::new(600, 400, 200, 160)]);
        app.config.desktop.apply(
            Command::SetSpaceNeverHide {
                id: ids[1],
                on: true,
            },
            BOUNDS,
        );
        assert_eq!(app.other_space_rects(ids[1]).len(), 1);
        app.hide_mode = crate::app::visibility::HideMode::QuickHide;
        assert!(app.other_space_rects(ids[1]).is_empty());
    }

    #[test]
    fn a_resize_back_to_where_it_began_restores_the_size() {
        // Two and a half rows: a size whole cells alone never give back.
        let grid = Config::new().desktop.layout;
        let start = Rect::new(
            100,
            100,
            grid.width_for_columns(2),
            grid.height_for_rows(2) + 50,
        );
        let (mut app, ids) = app_with_spaces(&[start]);
        let edges = ResizeEdges {
            bottom: true,
            ..ResizeEdges::NONE
        };
        let origin = Point::new(200, start.bottom() - 3);
        let rect = |app: &App| app.config.desktop.space(ids[0]).unwrap().rect();
        app.resize_space_to(
            ids[0],
            edges,
            (origin, start),
            (false, false),
            Point::new(200, 480),
        );
        assert_ne!(rect(&app), start);
        let (changed, _) =
            app.resize_space_to(ids[0], edges, (origin, start), (false, true), origin);
        assert!(changed);
        assert_eq!(rect(&app), start);
    }

    #[test]
    fn a_row_view_keeps_the_snap_step_for_its_width() {
        let (mut app, ids) = app_with_spaces(&[Rect::new(100, 100, 300, 200)]);
        let opts = app.snap_options_for(ids[0], 96, false);
        let step = opts.grid_step;
        assert!(step.0 > 1);
        let fitted = |app: &App| opts.before_fit(app.config.desktop.space(ids[0]).unwrap());
        assert_eq!(fitted(&app).grid_step, (0, 0));
        app.config.desktop.apply(
            Command::SetSpaceView {
                id: ids[0],
                view: plinth_core::SpaceView::default().with_mode(plinth_core::ViewMode::Details),
            },
            BOUNDS,
        );
        assert_eq!(fitted(&app).grid_step, (step.0, 0));
    }

    #[test]
    fn list_resize_ignores_equal_height_snap_and_preserves_held_bottom_edge() {
        let grid = Config::new().desktop.layout;
        let list_view = SpaceView::default().with_mode(plinth_core::ViewMode::List);
        let list_metrics = ViewMetrics::for_view(&list_view, grid);
        let reserve = Config::new().theme.horizontal_scroll_bar_inset();
        let unreserved_8_rows = grid.title_height
            + list_metrics.padding * 2
            + 8 * (list_metrics.cell.height + list_metrics.gap)
            - list_metrics.gap;

        let start_rect = Rect::new(100, 100, 412, unreserved_8_rows - 40);
        let (mut app, ids) = app_with_spaces(&[
            start_rect,
            // Separate Y range with the exact 8-row unreserved height.
            Rect::new(700, 600, 220, unreserved_8_rows),
        ]);
        app.config.desktop.apply(
            Command::SetSpaceView {
                id: ids[0],
                view: list_view,
            },
            BOUNDS,
        );
        for i in 0..18 {
            app.config.desktop.apply(
                Command::AddItem {
                    space: ids[0],
                    path: format!("C:/games/{i}.lnk").into(),
                    facts: plinth_core::ItemFacts::default(),
                },
                BOUNDS,
            );
        }
        app.config.desktop.apply(
            Command::PlaceSpace {
                id: ids[0],
                rect: start_rect,
                resized: true,
            },
            BOUNDS,
        );

        let monitor = MonitorFrame {
            bounds: BOUNDS,
            dpi: 96,
        };
        let metrics = app.metrics_of(ids[0]);
        let dragged = app
            .snap_resize_space_in(
                ids[0],
                ResizeEdges {
                    bottom: true,
                    ..ResizeEdges::NONE
                },
                Point::new(300, 100 + unreserved_8_rows + 4),
                metrics,
                false,
                monitor,
            )
            .unwrap();
        assert!(!dragged.held_edges.bottom);
        assert_ne!(dragged.rect.height, unreserved_8_rows);
        assert_eq!(
            dragged.rect.height,
            metrics.fit_height(dragged.rect.height, grid.title_height + reserve),
            "overflowing List keeps whole rows above the horizontal scroll bar"
        );

        // Corner drag where bottom aligns directly with an adjacent neighbor holds bottom unchanged.
        let neighbor_bottom = 100 + unreserved_8_rows;
        let corner_start = Rect::new(100, 100, 614, unreserved_8_rows - 4);
        let (mut app, ids) =
            app_with_spaces(&[corner_start, Rect::new(800, 100, 220, unreserved_8_rows)]);
        app.config.desktop.apply(
            Command::SetSpaceView {
                id: ids[0],
                view: SpaceView::default().with_mode(plinth_core::ViewMode::List),
            },
            BOUNDS,
        );
        for i in 0..18 {
            app.config.desktop.apply(
                Command::AddItem {
                    space: ids[0],
                    path: format!("C:/games/{i}.lnk").into(),
                    facts: plinth_core::ItemFacts::default(),
                },
                BOUNDS,
            );
        }
        app.config.desktop.apply(
            Command::PlaceSpace {
                id: ids[0],
                rect: corner_start,
                resized: true,
            },
            BOUNDS,
        );
        let metrics = app.metrics_of(ids[0]);
        let held_corner = app
            .snap_resize_space_in(
                ids[0],
                ResizeEdges {
                    right: true,
                    bottom: true,
                    ..ResizeEdges::NONE
                },
                Point::new(512, neighbor_bottom + 4),
                metrics,
                false,
                monitor,
            )
            .unwrap();
        assert!(held_corner.held_edges.bottom);
        assert_eq!(held_corner.rect.bottom(), neighbor_bottom);
    }

    fn sample_guides(dpi: u32) -> GuidesVisual {
        GuidesVisual {
            bounds: BOUNDS,
            guides: SnapGuides::default(),
            dpi,
            accent: plinth_core::Color::rgb(0, 120, 212),
            dark: true,
            exclude_capture: false,
        }
    }

    #[test]
    fn snap_guides_wait_before_first_show_then_update_immediately() {
        let mut state = SnapGuidesState::default();
        let first = sample_guides(96);
        let second = sample_guides(120);
        let third = sample_guides(144);

        assert_eq!(
            state.update(Some(first)),
            GuidesAction::Arm(SNAP_GUIDES_DELAY_MS)
        );
        // Subsequent updates before the timer replace `pending` without re-arming.
        assert_eq!(state.update(Some(second.clone())), GuidesAction::None);
        assert_eq!(state.on_timer(), Some(second));

        // Once shown in a drag, hiding mid-drag keeps `shown` so re-snapping is immediate.
        assert_eq!(
            state.update(None),
            GuidesAction::Hide { clear_timer: false }
        );
        assert_eq!(state.update(Some(third.clone())), GuidesAction::Show(third));

        // Reset at drag end requires a fresh delay on the next drag.
        assert!(!state.reset());
        assert_eq!(
            state.update(Some(sample_guides(96))),
            GuidesAction::Arm(SNAP_GUIDES_DELAY_MS)
        );
    }

    #[test]
    fn snap_guides_reset_before_timer_suppresses_flash() {
        let mut state = SnapGuidesState::default();
        assert_eq!(
            state.update(Some(sample_guides(96))),
            GuidesAction::Arm(SNAP_GUIDES_DELAY_MS)
        );
        assert!(state.reset());
        assert_eq!(state.on_timer(), None);
        assert_eq!(
            state.update(None),
            GuidesAction::Hide { clear_timer: false }
        );
    }

    #[test]
    fn snap_guides_hide_before_timer_clears_pending_timer() {
        let mut state = SnapGuidesState::default();
        assert_eq!(
            state.update(Some(sample_guides(96))),
            GuidesAction::Arm(SNAP_GUIDES_DELAY_MS)
        );
        assert_eq!(state.update(None), GuidesAction::Hide { clear_timer: true });
        assert_eq!(state.on_timer(), None);
    }
}
