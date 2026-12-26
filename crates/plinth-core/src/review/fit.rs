//! How large a new space is for what it opens with (ROADMAP D58).

use crate::geometry::{Point, Rect, Size};
use crate::layout::{GridSpec, fit_size_of, grid_size_of, rows_width, whole_rows_in};
use crate::space::Space;
use crate::view_layout::ViewMetrics;

/// More room than a space ever needs.
const ANY_ROOM: Size = Size::new(i32::MAX / 2, i32::MAX / 2);

/// What a new space is measured with before it opens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpaceFit {
    /// A space like it, whose items do not count.
    pub like: Space,
    /// The grid and the cells it draws with, for its monitor.
    pub grid: GridSpec,
    pub metrics: ViewMetrics,
}

/// The size a space takes for its items.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Fitted {
    pub size: Size,
    /// Whether every item shows, in at least the columns such a space takes
    /// by itself.
    pub whole: bool,
    /// Whether it is the size the space takes by itself, so it can go on
    /// sizing itself as items come and go.
    pub own: bool,
}

impl SpaceFit {
    /// The size `count` items need in `room`: what the space takes by itself.
    /// An icon grid takes more columns than that when it would be taller than
    /// `room`.
    pub(super) fn size(&self, count: usize, room: Size) -> Fitted {
        if self.like.view().places_by_order() {
            return self.ordered(count, room);
        }
        let chrome = self.like.unfolded_chrome();
        let items = count.max(1) as i32;
        let most = self.grid.columns_for(room.width - chrome.width).min(items);
        let own = self.grid.columns.clamp(1, items);
        let in_columns = |columns: i32| {
            let grid = GridSpec {
                columns,
                ..self.grid
            };
            grid_size_of(&self.like, count, grid)
        };
        let fits = |&columns: &i32| in_columns(columns).height <= room.height;
        let columns = (own.min(most)..=most).find(fits).unwrap_or(most);
        let size = in_columns(columns);
        // Whole rows, so the last one shown is not cut through.
        let beside_rows = chrome.height - self.like.title_height;
        let height = if fits(&columns) {
            size.height
        } else {
            (beside_rows + self.grid.fit_height(room.height - beside_rows)).min(room.height)
        };
        let whole = columns >= own && fits(&columns);
        Fitted {
            size: Size::new(size.width.min(room.width), height),
            whole,
            own: whole && columns == own,
        }
    }

    /// `size` in a view that places items by order.
    fn ordered(&self, count: usize, room: Size) -> Fitted {
        let mut like = self.like.clone();
        like.rect.width = rows_width(self.grid);
        let size = |room: Size| {
            let room = Rect::from_point_size(Point::ZERO, room);
            fit_size_of(&like, count, self.metrics, None, self.grid, room)
        };
        let needed = size(room);
        let whole = needed.width <= room.width && needed.height <= room.height;
        Fitted {
            size: whole_rows_in(room, needed, &like, self.metrics),
            whole,
            own: whole && needed == size(ANY_ROOM),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view::{SpaceView, ViewMode};
    use crate::{Command, Desktop, Point, SpaceIcon};

    const ROOM: Size = Size::new(1900, 1000);
    const USUAL: Size = Size::new(420, 300);

    /// Measures a space in `mode` on the default grid: four columns.
    fn fit(mode: ViewMode) -> SpaceFit {
        let mut desktop = Desktop::default();
        let id = desktop.next_space_id();
        let (grid, view) = (desktop.layout, SpaceView::default().with_mode(mode));
        let metrics = ViewMetrics::for_view(&view, grid);
        let create = Command::CreateSpace {
            title: String::new(),
            at: Point::ZERO,
            size: USUAL,
            locked: false,
            icon: SpaceIcon::None,
            view,
        };
        desktop.apply(create, Rect::from_point_size(Point::ZERO, ROOM));
        SpaceFit {
            like: desktop.space(id).unwrap().clone(),
            grid,
            metrics,
        }
    }

    #[test]
    fn a_few_icons_make_a_small_space_and_more_make_rows() {
        let fit = fit(ViewMode::Icons);
        let size = |columns, rows| {
            let grid = fit.grid;
            Size::new(grid.width_for_columns(columns), grid.height_for_rows(rows))
        };
        for (count, expected) in [
            (0, size(1, 1)),
            (1, size(1, 1)),
            (3, size(3, 1)),
            (4, size(4, 1)),
            (5, size(4, 2)),
            (32, size(4, 8)),
        ] {
            let fitted = fit.size(count, ROOM);
            assert_eq!(fitted.size, expected, "{count} items");
            assert!(fitted.whole && fitted.own, "{count} items");
        }
    }

    #[test]
    fn more_icons_than_the_room_is_tall_widen_the_space_before_it_scrolls() {
        let fit = fit(ViewMode::Icons);
        let wide = fit.size(60, ROOM);
        assert!(wide.whole && !wide.own);
        assert!(wide.size.height <= ROOM.height);
        assert_eq!(wide.size.width, fit.grid.width_for_columns(8), "8 rows fit");

        let full = fit.size(500, ROOM);
        assert!(!full.whole);
        assert!(full.size.width <= ROOM.width && full.size.height <= ROOM.height);
        let height = full.size.height;
        assert_eq!(height, fit.grid.fit_height(height), "whole rows");

        // Too narrow for the columns the space would take by itself.
        assert!(!fit.size(4, Size::new(250, 1000)).whole);
        assert!(fit.size(2, Size::new(250, 1000)).whole);
    }

    #[test]
    fn rows_take_a_readable_width_and_are_as_tall_as_their_items() {
        let fit = fit(ViewMode::Details);
        let heights = [1, 5, 20].map(|count| {
            let fitted = fit.size(count, ROOM);
            assert_eq!(fitted.size.width, rows_width(fit.grid));
            assert!(fitted.whole && fitted.own);
            fitted.size.height
        });
        assert!(heights[0] < heights[1] && heights[1] < heights[2]);
        let long = fit.size(500, ROOM);
        assert!(!long.whole && !long.own);
        assert!(long.size.height <= ROOM.height && long.size.height > ROOM.height - 40);
        let narrow = fit.size(5, Size::new(300, 1000));
        assert_eq!((narrow.size.width, narrow.own), (300, false));
    }

    #[test]
    fn a_new_space_opens_at_the_size_it_goes_on_taking() {
        for mode in [
            ViewMode::SmallIcons,
            ViewMode::List,
            ViewMode::Details,
            ViewMode::Tiles,
            ViewMode::Content,
        ] {
            for count in [1, 7, 30] {
                let fitted = fit(mode).size(count, ROOM);
                assert!(fitted.own, "{mode:?} {count}");
                let mut desktop = Desktop::default();
                let id = desktop.next_space_id();
                let bounds = Rect::from_point_size(Point::ZERO, ROOM);
                let create = Command::CreateSpace {
                    title: String::new(),
                    at: Point::ZERO,
                    size: fitted.size,
                    locked: false,
                    icon: SpaceIcon::None,
                    view: SpaceView::default().with_mode(mode),
                };
                desktop.apply(create, bounds);
                for index in 0..count {
                    let add = Command::AddItem {
                        space: id,
                        path: format!("app{index}.lnk").into(),
                        facts: crate::ItemFacts::default(),
                    };
                    desktop.apply(add, bounds);
                }
                let space = desktop.space(id).unwrap();
                assert_eq!(space.rect().size(), fitted.size, "{mode:?} {count}");
            }
        }
    }
}
