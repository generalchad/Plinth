//! How large a new space is for what it opens with (ROADMAP D58).

use crate::geometry::{Rect, Size};
use crate::layout::{GridSpec, fit_size_of, grid_size_of};
use crate::space::Space;
use crate::view_layout::ViewMetrics;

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
    /// The size `count` items need in `room`. An icon grid takes the columns
    /// a space takes by itself, or as many more as it needs to be no taller
    /// than `room`. A view of rows keeps the width of `usual`, and one of
    /// columns its height.
    pub(super) fn size(&self, count: usize, usual: Size, room: Size) -> Fitted {
        if self.like.view().places_by_order() {
            let mut like = self.like.clone();
            like.rect = Rect::from_point_size(like.rect.origin(), usual);
            let size = fit_size_of(&like, count, self.metrics, None, self.grid, room_rect(room));
            let whole = size.width <= room.width && size.height <= room.height;
            return Fitted {
                size: Size::new(size.width.min(room.width), size.height.min(room.height)),
                whole,
                own: whole,
            };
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

    /// The width it reaches by itself once it holds enough items.
    pub(super) fn full_width(&self) -> i32 {
        if self.like.view().places_by_order() {
            return 0;
        }
        self.like.unfolded_chrome().width + self.grid.width_for_columns(self.grid.columns)
    }
}

fn room_rect(room: Size) -> Rect {
    Rect::new(0, 0, room.width, room.height)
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
        let metrics = ViewMetrics::for_view(&view, grid, 1.0, 100);
        let create = Command::CreateSpace {
            title: String::new(),
            at: Point::ZERO,
            size: USUAL,
            locked: false,
            icon: SpaceIcon::None,
            view,
        };
        desktop.apply(create, room_rect(ROOM));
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
            let fitted = fit.size(count, USUAL, ROOM);
            assert_eq!(fitted.size, expected, "{count} items");
            assert!(fitted.whole && fitted.own, "{count} items");
        }
    }

    #[test]
    fn more_icons_than_the_room_is_tall_widen_the_space_before_it_scrolls() {
        let fit = fit(ViewMode::Icons);
        let wide = fit.size(60, USUAL, ROOM);
        assert!(wide.whole && !wide.own);
        assert!(wide.size.height <= ROOM.height);
        assert_eq!(wide.size.width, fit.grid.width_for_columns(8), "8 rows fit");

        let full = fit.size(500, USUAL, ROOM);
        assert!(!full.whole);
        assert!(full.size.width <= ROOM.width && full.size.height <= ROOM.height);
        let height = full.size.height;
        assert_eq!(height, fit.grid.fit_height(height), "whole rows");

        // Too narrow for the columns the space would take by itself.
        assert!(!fit.size(4, USUAL, Size::new(250, 1000)).whole);
        assert!(fit.size(2, USUAL, Size::new(250, 1000)).whole);
    }

    #[test]
    fn rows_keep_their_width_and_are_as_tall_as_their_items() {
        let fit = fit(ViewMode::Details);
        let heights = [1, 5, 20].map(|count| {
            let fitted = fit.size(count, USUAL, ROOM);
            assert_eq!(fitted.size.width, USUAL.width);
            assert!(fitted.whole);
            fitted.size.height
        });
        assert!(heights[0] < heights[1] && heights[1] < heights[2]);
        let long = fit.size(500, USUAL, ROOM);
        assert_eq!((long.size.height, long.whole), (ROOM.height, false));
    }
}
