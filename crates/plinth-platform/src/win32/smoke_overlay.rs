//! Smoke's plumes and flying content sprites on screen (ROADMAP D12). The
//! tinted smoke rises past the space's frame while the title text and items
//! ride the same flow as separate sprites on a click-through `LayeredOverlay`,
//! living as long as one Smoke play runs (`space_animation`).

use plinth_core::geometry::Rect;
use plinth_core::theme::Color;
use windows::Win32::Foundation::HWND;

use crate::render::contents::{self, Contents};
use crate::render::flames::Rows;
use crate::render::smoke::{self, Canvas, Plume, Scratch, SmokeField};
use crate::win32::layered_overlay::LayeredOverlay;
use crate::win32::space_window;

pub(crate) struct SmokeOverlay {
    surface: LayeredOverlay,
    field: SmokeField,
    contents: Option<Contents>,
    tint: Color,
    scratch: Scratch,
    margins: (u32, u32),
    space_size: (i32, i32),
}

impl SmokeOverlay {
    /// Creates Smoke's overlay for `owner` at `rect` (screen coordinates) with
    /// `detail` and `seed`. Returns `None` for a desktop-hosted space, an empty
    /// rect, or when Windows refuses the layered window.
    pub(crate) fn create(owner: HWND, rect: Rect, detail: u8, seed: u32) -> Option<Self> {
        if rect.is_empty() {
            return None;
        }
        let margins = smoke::margins(rect.width as u32, rect.height as u32);
        let surface = LayeredOverlay::create(owner, overlay_rect(rect))?;
        let (tint, contents) = space_window::capture_smoke_contents(owner, rect);
        let field = SmokeField::new(rect.width as u32, rect.height as u32, detail, seed);
        Some(Self {
            surface,
            field,
            contents,
            tint,
            scratch: Scratch::default(),
            margins,
            space_size: (rect.width, rect.height),
        })
    }

    /// Whether the overlay captured the space's title and items so the window
    /// itself can leave them out while the sprites fly.
    pub(crate) fn has_contents(&self) -> bool {
        self.contents.is_some()
    }

    /// Re-captures the space's tint and content sprites after a live scene
    /// update while the animation runs.
    pub(crate) fn refresh_snapshot(&mut self, owner: HWND) {
        let rect = Rect::new(0, 0, self.space_size.0, self.space_size.1);
        let (tint, contents) = space_window::capture_smoke_contents(owner, rect);
        self.tint = tint;
        self.contents = contents;
    }

    /// Follows the space to `rect`, returning `false` when its size changed
    /// and the overlay must be recreated with a new field and capture.
    pub(crate) fn follow(&mut self, rect: Rect) -> bool {
        self.surface.follow(overlay_rect(rect))
    }

    /// Draws the smoke plume and content sprites at `shown` (0 gone, 1 whole).
    pub(crate) fn draw(&mut self, shown: f32) {
        let (width, height) = self.surface.pixel_size();
        let origin = (self.margins.0 as i32, self.margins.1 as i32);
        smoke::paint(
            Canvas {
                pixels: self.surface.pixels(),
                width,
                height,
                origin,
            },
            Plume {
                field: &self.field,
                tint: self.tint,
                gone: 1.0 - shown,
            },
            &mut self.scratch,
        );
        if let Some(contents) = &self.contents {
            contents::paint(
                Canvas {
                    pixels: self.surface.pixels(),
                    width,
                    height,
                    origin,
                },
                contents,
                &self.field,
                shown,
            );
        }
        self.surface.present(Rows::ALL);
    }
}

/// Where the overlay goes for a space at `rect` (screen coordinates): with
/// room beside and above the space for the smoke and flying sprites to rise.
fn overlay_rect(rect: Rect) -> Rect {
    let (side, top) = smoke::margins(rect.width.max(0) as u32, rect.height.max(0) as u32);
    Rect::new(
        rect.x - side as i32,
        rect.y - top as i32,
        rect.width + 2 * side as i32,
        rect.height + top as i32,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_overlay_leaves_room_beside_and_above_its_space() {
        let rect = Rect::new(300, 200, 240, 160);
        let (side, top) = smoke::margins(240, 160);
        let expanded = overlay_rect(rect);
        assert_eq!(
            (expanded.x, expanded.y),
            (300 - side as i32, 200 - top as i32)
        );
        assert_eq!(
            (expanded.width, expanded.height),
            (240 + 2 * side as i32, 160 + top as i32)
        );
        let moved = overlay_rect(rect.offset(50, -20));
        assert_eq!((moved.x, moved.y), (expanded.x + 50, expanded.y - 20));
        assert_eq!(
            (moved.width, moved.height),
            (expanded.width, expanded.height),
            "a moved space keeps its overlay's size"
        );
        let resized = overlay_rect(Rect::new(300, 200, 360, 160));
        assert_ne!(
            (resized.width, resized.height),
            (expanded.width, expanded.height)
        );
    }
}
