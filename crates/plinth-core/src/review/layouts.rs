//! The ready-made layouts a review can open its new spaces in (ROADMAP D54).

use crate::geometry::{Point, Rect, Size};
use crate::placement::{DEFAULT_SPACE_GAP, new_space_origin};

use super::fit::SpaceFit;

/// A way to place the new spaces and lenses. Every one keeps clear of the
/// spaces that are already there; none moves them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ReviewLayout {
    /// A row along the top.
    #[default]
    Shelf,
    /// A column down the right edge.
    Sidebar,
    /// Two columns in the middle.
    Grid,
    /// The first space large, the others stacked beside it.
    Spotlight,
}

/// The smallest space a layout makes, and the size of one placed on its own,
/// at 96 DPI.
const MIN_SPACE: Size = Size::new(180, 120);
const FALLBACK_SPACE: Size = Size::new(280, 180);

/// The place a layout has to work with, in virtual-desktop pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Ground<'a> {
    /// The monitor's work area.
    pub work: Rect,
    /// The monitor's scale, where 1.0 is 96 DPI.
    pub scale: f32,
    pub spaces: &'a [Rect],
    /// The cells of the loose icons that stay.
    pub icons: &'a [Rect],
}

impl Ground<'_> {
    fn px(&self, value: i32) -> i32 {
        (value as f32 * self.scale).round() as i32
    }

    fn size(&self, size: Size) -> Size {
        Size::new(self.px(size.width), self.px(size.height))
    }
}

/// Where a new space opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Placed {
    pub rect: Rect,
    /// Whether the space goes on sizing itself to its items from there.
    pub sizes_itself: bool,
}

impl ReviewLayout {
    /// Every layout, in tab order.
    pub const ALL: [Self; 4] = [Self::Shelf, Self::Sidebar, Self::Grid, Self::Spotlight];

    pub fn name(self) -> &'static str {
        match self {
            Self::Shelf => "Shelf",
            Self::Sidebar => "Sidebar",
            Self::Grid => "Grid",
            Self::Spotlight => "Spotlight",
        }
    }

    /// Where `count` new spaces go: in the largest area clear of spaces and
    /// icons, else in the largest clear of spaces, else one by one where New
    /// space would put them.
    pub(super) fn place(self, count: usize, ground: Ground<'_>) -> Vec<Rect> {
        if count == 0 {
            return Vec::new();
        }
        let gap = ground.px(DEFAULT_SPACE_GAP);
        let everything: Vec<Rect> = ground.spaces.iter().chain(ground.icons).copied().collect();
        let least = ground.size(MIN_SPACE);
        for obstacles in [&everything[..], ground.spaces] {
            let area = largest_clear(ground.work.inset(gap), obstacles, gap);
            let rects = self.arrange(count, area, gap, ground);
            if rects
                .iter()
                .all(|rect| rect.width >= least.width && rect.height >= least.height)
            {
                return rects;
            }
        }
        let size = ground.size(FALLBACK_SPACE);
        let mut taken = ground.spaces.to_vec();
        for _ in 0..count {
            let at = new_space_origin(&taken, size, ground.work, gap)
                .unwrap_or(ground.work.inset(gap).origin());
            taken.push(Rect::from_point_size(at, size));
        }
        taken.split_off(ground.spaces.len())
    }

    /// Whether a space it opens is as large as its items need. A Spotlight is
    /// large whatever it holds.
    fn fits_items(self) -> bool {
        match self {
            Self::Shelf | Self::Sidebar | Self::Grid => true,
            Self::Spotlight => false,
        }
    }

    /// Where one new space with `count` items goes: where `place` looks, in
    /// the first area that takes all of it, and at the size its items need
    /// when the layout says so.
    pub(super) fn place_fitted(self, count: usize, fit: &SpaceFit, ground: Ground<'_>) -> Placed {
        let pinned = |rect: Rect| Placed {
            rect,
            sizes_itself: false,
        };
        if !self.fits_items() {
            return pinned(self.place(1, ground).pop().unwrap_or_default());
        }
        let gap = ground.px(DEFAULT_SPACE_GAP);
        let work = ground.work.inset(gap);
        let everything: Vec<Rect> = ground.spaces.iter().chain(ground.icons).copied().collect();
        let usual = |room: Rect| {
            let usual = self.arrange(1, room, gap, ground).pop();
            usual.unwrap_or_default().size()
        };
        for obstacles in [&everything[..], ground.spaces] {
            let room = largest_clear(work, obstacles, gap);
            let fitted = fit.size(count, usual(room), room.size());
            if fitted.whole {
                let rect = Rect::from_point_size(self.corner(fitted.size, room), fitted.size);
                return Placed {
                    rect,
                    // One that would grow off the screen stays as it is.
                    sizes_itself: fitted.own && rect.x + fit.full_width() <= work.right(),
                };
            }
        }
        // Nothing clear takes it whole. The largest part clear of spaces lets
        // it scroll there; a full desktop has it over the spaces.
        let least = ground.size(MIN_SPACE);
        let clear = largest_clear(work, ground.spaces, gap);
        if clear.width >= least.width && clear.height >= least.height {
            let size = fit.size(count, usual(clear), clear.size()).size;
            return pinned(Rect::from_point_size(self.corner(size, clear), size));
        }
        let size = fit.size(count, usual(work), work.size()).size;
        let at = new_space_origin(ground.spaces, size, ground.work, gap);
        pinned(Rect::from_point_size(at.unwrap_or(work.origin()), size))
    }

    /// The upper left corner of a space of `size` in `area`.
    fn corner(self, size: Size, area: Rect) -> Point {
        let middle = area.x + (area.width - size.width) / 2;
        match self {
            Self::Shelf => Point::new(middle, area.y),
            Self::Sidebar => Point::new(area.right() - size.width, area.y),
            Self::Grid | Self::Spotlight => {
                Point::new(middle, area.y + (area.height - size.height) / 2)
            }
        }
    }

    /// The layout inside `area`, however small that makes a space.
    fn arrange(self, count: usize, area: Rect, gap: i32, ground: Ground<'_>) -> Vec<Rect> {
        let n = count as i32;
        // The length each of `parts` gets when they share `length`.
        let share = |length: i32, parts: i32| (length - (parts - 1) * gap) / parts;
        let centered = |size: Size| Self::Grid.corner(size, area);
        match self {
            Self::Shelf => {
                let width = share(area.width, n).min(ground.px(420));
                let height = area.height.min(ground.px(300));
                let row = n * width + (n - 1) * gap;
                let left = area.x + (area.width - row) / 2;
                (0..n)
                    .map(|i| Rect::new(left + i * (width + gap), area.y, width, height))
                    .collect()
            }
            Self::Sidebar => {
                let width = area.width.min(ground.px(340));
                let height = share(area.height, n).min(ground.px(320));
                let left = area.right() - width;
                (0..n)
                    .map(|i| Rect::new(left, area.y + i * (height + gap), width, height))
                    .collect()
            }
            Self::Grid => {
                let columns = n.min(2);
                let rows = (n + columns - 1) / columns;
                let width = share(area.width, columns).min(ground.px(440));
                let height = share(area.height, rows).min(ground.px(280));
                let block = Size::new(
                    columns * width + (columns - 1) * gap,
                    rows * height + (rows - 1) * gap,
                );
                let origin = centered(block);
                (0..n)
                    .map(|i| {
                        let (column, row) = (i % columns, i / columns);
                        // A last space alone in its row fills the row.
                        let alone = column == 0 && i == n - 1;
                        Rect::new(
                            origin.x + column * (width + gap),
                            origin.y + row * (height + gap),
                            if alone { block.width } else { width },
                            height,
                        )
                    })
                    .collect()
            }
            Self::Spotlight => {
                let block = Size::new(
                    area.width.min(ground.px(960)),
                    area.height.min(ground.px(560)),
                );
                let origin = centered(block);
                if n == 1 {
                    return vec![Rect::from_point_size(origin, block)];
                }
                let main = (block.width - gap) * 3 / 5;
                let side = block.width - gap - main;
                let height = share(block.height, n - 1);
                let left = origin.x + main + gap;
                let beside = (0..n - 1).map(|i| {
                    let top = origin.y + i * (height + gap);
                    // The last one takes the rounding, so the bottoms line up.
                    let bottom = if i == n - 2 {
                        origin.y + block.height
                    } else {
                        top + height
                    };
                    Rect::new(left, top, side, bottom - top)
                });
                std::iter::once(Rect::new(origin.x, origin.y, main, block.height))
                    .chain(beside)
                    .collect()
            }
        }
    }
}

/// The largest part of `area` that stays `gap` clear of every obstacle;
/// empty when there is none. An edge of the largest one always lies on an
/// edge of `area` or of an obstacle, so for each pair of those the tallest
/// free run between them is enough.
fn largest_clear(area: Rect, obstacles: &[Rect], gap: i32) -> Rect {
    let mut blocked: Vec<Rect> = obstacles
        .iter()
        .map(|rect| rect.inset(-gap).intersection(area))
        .filter(|rect| !rect.is_empty())
        .collect();
    blocked.sort_by_key(|rect| rect.y);
    let mut xs: Vec<i32> = blocked
        .iter()
        .flat_map(|rect| [rect.x, rect.right()])
        .chain([area.x, area.right()])
        .collect();
    xs.sort_unstable();
    xs.dedup();
    let size = |rect: Rect| i64::from(rect.width) * i64::from(rect.height);
    let mut best = Rect::default();
    for (index, &left) in xs.iter().enumerate() {
        for &right in &xs[index + 1..] {
            let mut top = area.y;
            let crossing = blocked
                .iter()
                .filter(|rect| rect.x < right && rect.right() > left)
                .map(|rect| (rect.y, rect.bottom()));
            for (start, end) in crossing.chain([(area.bottom(), area.bottom())]) {
                let free = Rect::new(left, top, right - left, start - top);
                if free.height > 0 && size(free) > size(best) {
                    best = free;
                }
                top = top.max(end);
            }
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORK: Rect = Rect::new(0, 0, 1920, 1040);

    fn ground<'a>(spaces: &'a [Rect], icons: &'a [Rect]) -> Ground<'a> {
        Ground {
            work: WORK,
            scale: 1.0,
            spaces,
            icons,
        }
    }

    fn clear_of_each_other(rects: &[Rect]) -> bool {
        rects
            .iter()
            .enumerate()
            .all(|(i, a)| rects[i + 1..].iter().all(|b| !a.intersects(*b)))
    }

    #[test]
    fn every_layout_places_every_space_on_screen_without_overlap() {
        let spaces = [Rect::new(1500, 20, 400, 300)];
        let icons = [Rect::new(0, 0, 80, 100), Rect::new(0, 100, 80, 100)];
        let desktops: [(&[Rect], &[Rect]); 3] = [(&[], &[]), (&spaces, &[]), (&spaces, &icons)];
        for layout in ReviewLayout::ALL {
            for scale in [1.0, 1.5] {
                for (spaces, icons) in desktops {
                    for count in 0..=4 {
                        let ground = Ground {
                            scale,
                            ..ground(spaces, icons)
                        };
                        let rects = layout.place(count, ground);
                        let context = format!("{layout:?} ×{count} at {scale}: {rects:?}");
                        assert_eq!(rects.len(), count, "{context}");
                        assert!(clear_of_each_other(&rects), "{context}");
                        for rect in rects {
                            assert_eq!(rect.intersection(WORK), rect, "{context}");
                            for obstacle in spaces.iter().chain(icons) {
                                assert!(!rect.intersects(*obstacle), "{context}");
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn the_layouts_look_different() {
        let placed: Vec<Vec<Rect>> = ReviewLayout::ALL
            .iter()
            .map(|layout| layout.place(3, ground(&[], &[])))
            .collect();
        for (index, rects) in placed.iter().enumerate() {
            assert!(!placed[index + 1..].contains(rects));
        }
        let [shelf, sidebar, grid, spotlight] = &placed[..] else {
            panic!("four layouts");
        };
        assert!(shelf.iter().all(|rect| rect.y == shelf[0].y));
        assert!(sidebar.iter().all(|rect| rect.x == sidebar[0].x));
        // The third space fills the grid's second row.
        assert_eq!(grid[2].width, grid[1].right() - grid[0].x);
        assert_eq!(spotlight[0].bottom(), spotlight[2].bottom());
        assert!(spotlight[0].width > spotlight[1].width);
    }

    /// Measures an icon space on the default grid: four columns.
    fn fit() -> SpaceFit {
        let mut desktop = crate::Desktop::default();
        let id = desktop.next_space_id();
        let grid = desktop.layout;
        let view = crate::SpaceView::default();
        let metrics = crate::view_layout::ViewMetrics::for_view(&view, grid, 1.0, 100);
        let create = crate::Command::CreateSpace {
            title: String::new(),
            at: Point::ZERO,
            size: MIN_SPACE,
            locked: false,
            icon: crate::SpaceIcon::None,
            view,
        };
        desktop.apply(create, WORK);
        SpaceFit {
            like: desktop.space(id).unwrap().clone(),
            grid,
            metrics,
        }
    }

    #[test]
    fn a_fitted_space_sits_where_its_layout_says_and_keeps_clear() {
        let work = WORK.inset(DEFAULT_SPACE_GAP);
        let fit = fit();
        let place =
            |layout: ReviewLayout, count| layout.place_fitted(count, &fit, ground(&[], &[]));
        for count in [1, 6, 60] {
            let shelf = place(ReviewLayout::Shelf, count).rect;
            assert_eq!(shelf.y, work.y);
            assert!((shelf.center().x - work.center().x).abs() <= 1);
            assert_eq!(
                place(ReviewLayout::Sidebar, count).rect.right(),
                work.right()
            );
            let grid = place(ReviewLayout::Grid, count).rect;
            assert!((grid.center().y - work.center().y).abs() <= 1);
        }
        let spaces = [Rect::new(700, 0, 500, 400)];
        let icons = [Rect::new(0, 0, 80, 100)];
        for layout in ReviewLayout::ALL {
            let rect = layout.place_fitted(6, &fit, ground(&spaces, &icons)).rect;
            assert!(!rect.intersects(spaces[0]) && !rect.intersects(icons[0]));
        }
    }

    #[test]
    fn a_space_sizes_itself_only_where_it_has_room_to_grow() {
        let fit = fit();
        let sizes_itself = |layout: ReviewLayout, count| {
            layout
                .place_fitted(count, &fit, ground(&[], &[]))
                .sizes_itself
        };
        assert!(sizes_itself(ReviewLayout::Shelf, 2));
        assert!(sizes_itself(ReviewLayout::Grid, 6));
        // At the right edge two columns would grow off the screen, and the
        // full four stay where they are.
        assert!(!sizes_itself(ReviewLayout::Sidebar, 2));
        assert!(sizes_itself(ReviewLayout::Sidebar, 6));
        // Wider than a space makes itself.
        assert!(!sizes_itself(ReviewLayout::Shelf, 60));
        assert!(!sizes_itself(ReviewLayout::Spotlight, 6));
    }

    #[test]
    fn a_fitted_space_finds_a_place_on_a_full_desktop() {
        let (fit, spaces) = (fit(), [WORK]);
        let most = Rect::new(0, 0, 1920, 700);
        for layout in ReviewLayout::ALL {
            for count in [1, 500] {
                let rect = layout.place_fitted(count, &fit, ground(&spaces, &[])).rect;
                assert!(!rect.is_empty());
                assert_eq!(rect.intersection(WORK), rect);
                // It scrolls in what is clear before it covers a space.
                let below = layout.place_fitted(count, &fit, ground(&[most], &[])).rect;
                assert!(!below.intersects(most), "{layout:?} {count}: {below:?}");
            }
        }
    }

    #[test]
    fn icons_all_over_the_desktop_give_way_before_spaces_do() {
        let icons: Vec<Rect> = (0..24)
            .flat_map(|column| (0..10).map(move |row| Rect::new(column * 80, row * 104, 76, 100)))
            .collect();
        let spaces = [Rect::new(0, 0, 900, 1040)];
        for layout in ReviewLayout::ALL {
            let rects = layout.place(2, ground(&spaces, &icons));
            assert!(
                rects.iter().all(|rect| !rect.intersects(spaces[0])),
                "{rects:?}"
            );
        }
    }

    #[test]
    fn a_full_desktop_still_gives_every_space_a_place() {
        let spaces = [WORK];
        for layout in ReviewLayout::ALL {
            let rects = layout.place(3, ground(&spaces, &[]));
            assert_eq!(rects.len(), 3);
            assert!(rects.iter().all(|rect| !rect.is_empty()));
        }
    }

    #[test]
    fn the_largest_clear_area_stays_a_gutter_away() {
        let area = Rect::new(0, 0, 1000, 500);
        assert_eq!(largest_clear(area, &[], 10), area);
        let left = Rect::new(0, 0, 200, 500);
        assert_eq!(
            largest_clear(area, &[left], 10),
            Rect::new(210, 0, 790, 500)
        );
        let middle = Rect::new(400, 200, 100, 100);
        assert_eq!(
            largest_clear(area, &[left, middle], 10),
            Rect::new(510, 0, 490, 500)
        );
        assert!(largest_clear(area, &[area], 10).is_empty());
    }
}
