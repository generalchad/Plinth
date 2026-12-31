//! Pure geometry and hit-testing for the settings space preview field
//! (`preview.rs`), separated so painting and keyboard navigation share one
//! testable layout model.

use plinth_core::geometry::{Point, Rect, Size};

use super::build::scaled;

/// Height of the preview field, at 96 DPI.
pub(super) const PREVIEW_HEIGHT: i32 = 330;
/// The preview's metrics, at 96 DPI.
pub(super) const TITLE_HEIGHT: i32 = 30;
pub(super) const PADDING: i32 = 10;
pub(super) const TILE_WIDTH: i32 = 88;
pub(super) const TILE_HEIGHT: i32 = 92;
pub(super) const ICON_SIZE: i32 = 40;
pub(super) const ICON_TOP: i32 = 10;
pub(super) const LABEL_GAP: i32 = 4;
pub(super) const REMOVE_SIZE: i32 = 18;
pub(super) const REMOVE_INSET: i32 = 3;

/// What a point in the preview is over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PreviewHit {
    Item(usize),
    /// The X on an item.
    Remove(usize),
    /// The trailing + tile.
    Add,
}

/// Where the preview's parts are, for a client size, DPI, and item count.
/// Pure, so painting and hit-testing share it and it can be tested.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct PreviewLayout {
    pub(super) dpi: u32,
    pub(super) title: Rect,
    pub(super) content: Rect,
    pub(super) columns: usize,
    /// The items plus the + tile.
    pub(super) tiles: usize,
}

impl PreviewLayout {
    pub(super) fn new(client: Size, dpi: u32, items: usize) -> Self {
        let s = |value| scaled(value, dpi);
        let title = Rect::new(0, 0, client.width, s(TITLE_HEIGHT));
        let content = Rect::new(
            0,
            title.height,
            client.width,
            (client.height - title.height).max(0),
        );
        let usable = (content.width - 2 * s(PADDING)).max(0);
        Self {
            dpi,
            title,
            content,
            columns: (usable / s(TILE_WIDTH)).max(1) as usize,
            tiles: items + 1,
        }
    }

    fn s(&self, value: i32) -> i32 {
        scaled(value, self.dpi)
    }

    /// Tile `index` (the last one is the + tile) in client coordinates,
    /// scrolled up by `scroll`.
    pub(super) fn tile(&self, index: usize, scroll: i32) -> Rect {
        let column = (index % self.columns) as i32;
        let row = (index / self.columns) as i32;
        Rect::new(
            self.content.x + self.s(PADDING) + column * self.s(TILE_WIDTH),
            self.content.y + self.s(PADDING) + row * self.s(TILE_HEIGHT) - scroll,
            self.s(TILE_WIDTH),
            self.s(TILE_HEIGHT),
        )
    }

    /// The X in a tile's upper-right corner.
    pub(super) fn remove_button(&self, tile: Rect) -> Rect {
        let size = self.s(REMOVE_SIZE);
        let inset = self.s(REMOVE_INSET);
        Rect::new(
            tile.x + tile.width - size - inset,
            tile.y + inset,
            size,
            size,
        )
    }

    /// The icon's square in a tile.
    pub(super) fn icon(&self, tile: Rect) -> Rect {
        let size = self.s(ICON_SIZE);
        Rect::new(
            tile.x + (tile.width - size) / 2,
            tile.y + self.s(ICON_TOP),
            size,
            size,
        )
    }

    /// The label's box under the icon.
    pub(super) fn label(&self, tile: Rect) -> Rect {
        let top = self.icon(tile).y + self.s(ICON_SIZE + LABEL_GAP);
        Rect::new(
            tile.x + self.s(4),
            top,
            tile.width - self.s(8),
            tile.y + tile.height - top - self.s(2),
        )
    }

    /// The height of every tile row plus the padding around them.
    fn content_height(&self) -> i32 {
        let rows = self.tiles.div_ceil(self.columns) as i32;
        rows * self.s(TILE_HEIGHT) + 2 * self.s(PADDING)
    }

    /// How far the tiles can scroll.
    pub(super) fn max_scroll(&self) -> i32 {
        (self.content_height() - self.content.height).max(0)
    }

    /// What `point` (client coordinates) is over. The title and the padding
    /// are over nothing.
    pub(super) fn hit(&self, point: Point, scroll: i32) -> Option<PreviewHit> {
        if !self.content.contains(point) {
            return None;
        }
        let last = self.tiles - 1;
        (0..self.tiles).find_map(|index| {
            let tile = self.tile(index, scroll);
            if !tile.contains(point) {
                return None;
            }
            Some(if index == last {
                PreviewHit::Add
            } else if self.remove_button(tile).contains(point) {
                PreviewHit::Remove(index)
            } else {
                PreviewHit::Item(index)
            })
        })
    }

    /// The tile a hit belongs to.
    pub(super) fn tile_of(&self, hit: PreviewHit) -> usize {
        match hit {
            PreviewHit::Item(index) | PreviewHit::Remove(index) => index,
            PreviewHit::Add => self.tiles - 1,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout(items: usize) -> PreviewLayout {
        PreviewLayout::new(Size::new(508, PREVIEW_HEIGHT), 96, items)
    }

    #[test]
    fn tiles_fill_rows_and_end_with_the_add_tile() {
        let layout = layout(6);
        assert_eq!(layout.columns, 5, "(508 - 20) / 88");
        let first = layout.tile(0, 0);
        assert_eq!(
            (first.x, first.y),
            (PADDING, TITLE_HEIGHT + PADDING),
            "below the title, inside the padding"
        );
        let wrapped = layout.tile(5, 0);
        assert_eq!((wrapped.x, wrapped.y), (PADDING, first.y + TILE_HEIGHT));
        // Scrolling moves every tile up.
        assert_eq!(layout.tile(0, 30).y, first.y - 30);
    }

    #[test]
    fn hits_tell_items_their_x_and_the_add_tile_apart() {
        let layout = layout(2);
        let item = layout.tile(1, 0);
        assert_eq!(
            layout.hit(item.center(), 0),
            Some(PreviewHit::Item(1)),
            "the middle of a tile"
        );
        let remove = layout.remove_button(item);
        assert_eq!(layout.hit(remove.center(), 0), Some(PreviewHit::Remove(1)));
        let add = layout.tile(2, 0);
        assert_eq!(layout.hit(add.center(), 0), Some(PreviewHit::Add));
        // The title bar and empty space are over nothing.
        assert_eq!(layout.hit(Point::new(200, 5), 0), None);
        assert_eq!(layout.hit(Point::new(500, 300), 0), None);
    }

    #[test]
    fn only_overflowing_previews_scroll() {
        assert_eq!(layout(3).max_scroll(), 0);
        // 30 items + the add tile make 7 rows of 5: 7 * 92 + 20 = 664 tall,
        // in a 300-pixel content area.
        assert_eq!(
            layout(30).max_scroll(),
            664 - (PREVIEW_HEIGHT - TITLE_HEIGHT)
        );
    }
}
