//! The floating desktop page switcher bar (ROADMAP F-12, D40): what it shows
//! and where its buttons sit. Pure, so layout, windowing, and hit-testing are
//! unit-tested; `win32/page_bar.rs` positions and paints it.

use plinth_core::PageId;
use plinth_core::geometry::{Point, Rect};
use plinth_core::theme::Color;

use super::SpaceStyle;
use crate::input::PageBarAction;

/// One page pill displayed on the floating page switcher bar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageBarItem {
    pub id: PageId,
    pub name: String,
    pub active: bool,
}

/// Data needed to draw the floating page switcher bar on one monitor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageBar {
    /// Physical work-area rectangle of the monitor this bar belongs to.
    pub work_area: Rect,
    /// Ordered pages on that monitor.
    pub pages: Vec<PageBarItem>,
    /// Material, corners, border, and dark mode.
    pub style: SpaceStyle,
    pub tint: Color,
    pub text: Color,
    /// Fill behind the currently active page pill.
    pub active_fill: Color,
    /// Fill behind a hovered button or inactive pill.
    pub hover: Color,
    pub border: Color,
}

// Layout in 96-DPI logical pixels; `win32/page_bar.rs` scales by monitor DPI.
const PADDING: i32 = 4;
const HEIGHT: i32 = 40;
const ARROW_WIDTH: i32 = 32;
const PILL_GAP: i32 = 4;
const PILL_MIN_WIDTH: i32 = 56;
const PILL_MAX_WIDTH: i32 = 132;
const PILL_CHAR_WIDTH: i32 = 7;
const PILL_H_PAD: i32 = 18;
/// Clearance above the bottom edge of the monitor's work area.
pub(crate) const PAGE_BAR_MARGIN: i32 = 16;

/// Where each control on the page switcher bar sits, in 96-DPI pixels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PageBarLayout {
    pub prev: Rect,
    /// `(page_id, index_in_bar_pages, pill_rect)` for the visible window.
    pub pills: Vec<(PageId, usize, Rect)>,
    pub next: Rect,
    pub width: i32,
    pub height: i32,
}

fn pill_width(name: &str) -> i32 {
    let chars = name.chars().count() as i32;
    (chars * PILL_CHAR_WIDTH + PILL_H_PAD).clamp(PILL_MIN_WIDTH, PILL_MAX_WIDTH)
}

impl PageBarLayout {
    /// Lays out `Prev`, a contiguous window of page pills centered around the
    /// active page that fits within `max_width`, and `Next`.
    pub(crate) fn for_pages(pages: &[PageBarItem], max_width: i32) -> Self {
        let control_height = HEIGHT - 2 * PADDING;
        let widths: Vec<i32> = pages.iter().map(|page| pill_width(&page.name)).collect();
        let chrome_width = 2 * PADDING + 2 * ARROW_WIDTH + 2 * PILL_GAP;
        let budget = (max_width - chrome_width).max(PILL_MIN_WIDTH);

        let (start, end) = if pages.is_empty() {
            (0, 0)
        } else {
            let active = pages.iter().position(|page| page.active).unwrap_or(0);
            let mut left = active;
            let mut right = active + 1;
            let mut used = widths[active].min(budget);
            loop {
                let mut grew = false;
                if right < pages.len() {
                    let need = PILL_GAP + widths[right];
                    if used + need <= budget {
                        used += need;
                        right += 1;
                        grew = true;
                    }
                }
                if left > 0 {
                    let need = PILL_GAP + widths[left - 1];
                    if used + need <= budget {
                        used += need;
                        left -= 1;
                        grew = true;
                    }
                }
                if !grew {
                    break;
                }
            }
            (left, right)
        };

        let prev = Rect::new(PADDING, PADDING, ARROW_WIDTH, control_height);
        let mut x = prev.right() + PILL_GAP;
        let mut pills = Vec::with_capacity(end - start);
        for (index, page) in pages.iter().enumerate().take(end).skip(start) {
            let w = widths[index].min(budget);
            let rect = Rect::new(x, PADDING, w, control_height);
            pills.push((page.id, index, rect));
            x = rect.right() + PILL_GAP;
        }
        let next = Rect::new(x, PADDING, ARROW_WIDTH, control_height);
        Self {
            prev,
            pills,
            next,
            width: next.right() + PADDING,
            height: HEIGHT,
        }
    }

    pub(crate) fn hit(&self, point: Point) -> Option<PageBarAction> {
        if self.prev.contains(point) {
            return Some(PageBarAction::Prev);
        }
        if self.next.contains(point) {
            return Some(PageBarAction::Next);
        }
        self.pills
            .iter()
            .find(|(_, _, rect)| rect.contains(point))
            .map(|(id, _, _)| PageBarAction::Select(*id))
    }
}

/// Bottom-center origin inside `work_area`, clamped so it never leaves that
/// monitor (and stays clear of `ZoomBar` at the top center).
pub(crate) fn page_bar_origin(work_area: Rect, width: i32, height: i32, margin: i32) -> Point {
    let max_x = work_area.x + (work_area.width - width).max(0);
    let max_y = work_area.y + (work_area.height - height).max(0);
    let x = (work_area.x + (work_area.width - width) / 2).clamp(work_area.x, max_x);
    let y = (work_area.bottom() - height - margin).clamp(work_area.y, max_y);
    Point::new(x, y)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_pages(names: &[&str], active_index: usize) -> Vec<PageBarItem> {
        names
            .iter()
            .enumerate()
            .map(|(i, &name)| PageBarItem {
                id: PageId(i as u64 + 1),
                name: name.to_owned(),
                active: i == active_index,
            })
            .collect()
    }

    #[test]
    fn layout_places_arrows_and_pills_in_one_non_overlapping_row() {
        let pages = sample_pages(&["Work", "Gaming", "Media"], 1);
        let layout = PageBarLayout::for_pages(&pages, 800);
        assert_eq!(layout.pills.len(), 3);
        assert_eq!(layout.prev.y, PADDING);
        assert_eq!(layout.next.y, PADDING);
        assert_eq!(layout.width, layout.next.right() + PADDING);
        let mut cursor = layout.prev.right();
        for (_, _, rect) in &layout.pills {
            assert!(rect.x >= cursor);
            assert_eq!(rect.y, PADDING);
            assert_eq!(rect.bottom(), layout.height - PADDING);
            cursor = rect.right();
        }
        assert!(layout.next.x >= cursor);
    }

    #[test]
    fn hit_test_matches_prev_next_pills_and_ignores_gaps() {
        let pages = sample_pages(&["Work", "Gaming"], 0);
        let layout = PageBarLayout::for_pages(&pages, 800);
        assert_eq!(layout.hit(layout.prev.center()), Some(PageBarAction::Prev));
        assert_eq!(layout.hit(layout.next.center()), Some(PageBarAction::Next));
        assert_eq!(
            layout.hit(layout.pills[0].2.center()),
            Some(PageBarAction::Select(PageId(1)))
        );
        assert_eq!(
            layout.hit(layout.pills[1].2.center()),
            Some(PageBarAction::Select(PageId(2)))
        );
        assert_eq!(layout.hit(Point::new(layout.prev.right() + 1, 20)), None);
        assert_eq!(layout.hit(Point::new(0, 0)), None);
    }

    #[test]
    fn narrow_work_area_windows_around_active_page_without_overflow() {
        let names: Vec<String> = (1..=12).map(|i| format!("Workspace {i}")).collect();
        let refs: Vec<&str> = names.iter().map(String::as_str).collect();
        let pages = sample_pages(&refs, 7);
        let max_width = 360;
        let layout = PageBarLayout::for_pages(&pages, max_width);
        assert!(layout.width <= max_width);
        assert!(layout.pills.len() < pages.len());
        assert!(layout.pills.iter().any(|(id, _, _)| *id == PageId(8)));
    }

    #[test]
    fn origin_centers_at_bottom_and_clamps_to_negative_monitor() {
        let work = Rect::new(-1920, 0, 1920, 1040);
        assert_eq!(
            page_bar_origin(work, 300, 40, 16),
            Point::new(-1920 + 810, 1040 - 40 - 16)
        );
        let tiny = Rect::new(10, 20, 100, 30);
        assert_eq!(page_bar_origin(tiny, 300, 40, 16), Point::new(10, 20));
    }
}
