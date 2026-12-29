//! The Find anything global search pop-up (ROADMAP F-87): its data, layout,
//! placement, and row hit test. Pure so layout and hit testing are unit-tested
//! without Win32 or Direct2D.

use plinth_core::geometry::{Point, Rect};
use plinth_core::theme::Color;
use plinth_core::typography::Typography;

use super::SpaceStyle;

/// One row shown inside the Find anything results list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FindPopupRow {
    pub label: String,
    pub space_title: String,
    pub selected: bool,
}

/// Everything needed to paint and place the Find anything pop-up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FindPopup {
    pub query: String,
    /// Byte offset of the caret in `query`.
    pub caret: usize,
    /// Byte offset of the selection anchor in `query`.
    pub anchor: usize,
    pub caret_visible: bool,
    pub rows: Vec<FindPopupRow>,
    pub style: SpaceStyle,
    pub tint: Color,
    pub text: Color,
    pub muted: Color,
    pub hover: Color,
    pub selected_fill: Color,
    pub border: Color,
    pub typography: Option<Typography>,
}

// Layout constants in 96-DPI pixels; scaled per monitor by `win32/find_popup.rs`.
pub(crate) const FIND_POPUP_WIDTH: i32 = 480;
pub(crate) const FIND_POPUP_PADDING: i32 = 12;
pub(crate) const FIND_POPUP_INPUT_HEIGHT: i32 = 36;
pub(crate) const FIND_POPUP_ROW_HEIGHT: i32 = 34;
pub(crate) const FIND_POPUP_GAP: i32 = 6;
pub(crate) const FIND_POPUP_MAX_ROWS: usize = 8;

/// Computed layout of the Find anything pop-up in 96-DPI local coordinates.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FindPopupLayout {
    pub(crate) width: i32,
    pub(crate) height: i32,
    pub(crate) input: Rect,
    pub(crate) rows: Vec<Rect>,
    pub(crate) empty_state: Option<Rect>,
}

impl FindPopupLayout {
    pub(crate) fn for_popup(row_count: usize, show_empty: bool) -> Self {
        let count = row_count.min(FIND_POPUP_MAX_ROWS);
        let input = Rect::new(
            FIND_POPUP_PADDING,
            FIND_POPUP_PADDING,
            FIND_POPUP_WIDTH - 2 * FIND_POPUP_PADDING,
            FIND_POPUP_INPUT_HEIGHT,
        );
        let mut y = input.bottom();
        let mut rows = Vec::with_capacity(count);
        let mut empty_state = None;
        if count > 0 {
            y += FIND_POPUP_GAP;
            for _ in 0..count {
                rows.push(Rect::new(
                    FIND_POPUP_PADDING,
                    y,
                    input.width,
                    FIND_POPUP_ROW_HEIGHT,
                ));
                y += FIND_POPUP_ROW_HEIGHT;
            }
        } else if show_empty {
            y += FIND_POPUP_GAP;
            empty_state = Some(Rect::new(
                FIND_POPUP_PADDING,
                y,
                input.width,
                FIND_POPUP_ROW_HEIGHT,
            ));
            y += FIND_POPUP_ROW_HEIGHT;
        }
        Self {
            width: FIND_POPUP_WIDTH,
            height: y + FIND_POPUP_PADDING,
            input,
            rows,
            empty_state,
        }
    }

    /// Returns the row index under 96-DPI local `point`, if any.
    pub(crate) fn row_at(&self, point: Point) -> Option<usize> {
        self.rows.iter().position(|rect| rect.contains(point))
    }
}

/// Places the pop-up horizontally centered in the upper third of `work_area`,
/// clamped inside the work area bounds.
pub(crate) fn find_popup_origin_for(work_area: Rect, width: i32, height: i32) -> Point {
    let x = work_area.x + (work_area.width - width) / 2;
    let y = work_area.y + (work_area.height * 22) / 100;
    let max_x = (work_area.right() - width).max(work_area.x);
    let max_y = (work_area.bottom() - height).max(work_area.y);
    Point::new(x.clamp(work_area.x, max_x), y.clamp(work_area.y, max_y))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_sizes_rows_and_hits_exact_row() {
        let layout = FindPopupLayout::for_popup(3, false);
        assert_eq!(layout.width, FIND_POPUP_WIDTH);
        assert_eq!(layout.rows.len(), 3);
        assert!(layout.empty_state.is_none());
        let first_center = layout.rows[0].center();
        let last_center = layout.rows[2].center();
        assert_eq!(layout.row_at(first_center), Some(0));
        assert_eq!(layout.row_at(last_center), Some(2));
        assert_eq!(layout.row_at(layout.input.center()), None);
    }

    #[test]
    fn layout_caps_visible_rows_and_supports_empty_state() {
        let capped = FindPopupLayout::for_popup(20, false);
        assert_eq!(capped.rows.len(), FIND_POPUP_MAX_ROWS);

        let empty = FindPopupLayout::for_popup(0, true);
        assert!(empty.rows.is_empty());
        assert!(empty.empty_state.is_some());
    }

    #[test]
    fn origin_centers_horizontally_and_clamps_inside_work_area() {
        let area = Rect::new(100, 50, 1920, 1040);
        let origin = find_popup_origin_for(area, 480, 300);
        assert_eq!(origin.x, 100 + (1920 - 480) / 2);
        assert_eq!(origin.y, 50 + (1040 * 22) / 100);

        let tiny = Rect::new(0, 0, 300, 200);
        assert_eq!(find_popup_origin_for(tiny, 480, 300), Point::new(0, 0));
    }
}
