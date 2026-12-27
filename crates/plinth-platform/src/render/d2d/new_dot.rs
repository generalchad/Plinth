//! Draws the fading indicator dot on newly arrived lens items (ROADMAP F-88).

use plinth_core::theme::Color;
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::Direct2D::D2D1_ELLIPSE;
use windows_numerics::Vector2;

use super::geometry::color_f;
use super::{DrawContext, SpaceScene};
use crate::render::{BASE_DPI, ItemLayout, ItemMetrics};

/// Dot radius in 96-DPI pixels for icon-dominant views (`Grid`, `Tiles`).
const LARGE_DOT_RADIUS: f32 = 3.5;
/// Dot radius in 96-DPI pixels for compact row views (`Inline`, `Details`, `Content`).
const SMALL_DOT_RADIUS: f32 = 2.5;
/// Pull the dot slightly inside the icon's upper-right corner so it reads as a badge.
const CORNER_INSET_RATIO: f32 = 0.35;
/// Luminance threshold separating dark rings (for light accents) from light rings.
const LIGHT_ACCENT_LUMINANCE: f32 = 0.45;
const DARK_RING: Color = Color::rgba(0, 0, 0, 140);
const LIGHT_RING: Color = Color::rgba(255, 255, 255, 200);

/// Computes the ellipse geometry for the new-item dot in the upper-right corner
/// of `icon_rect`, clamped inside `frame` so it never clips or crowds adjacent
/// controls. Pure, so layout is tested without a render target.
pub(super) fn new_dot_ellipse(
    icon_rect: D2D_RECT_F,
    frame: D2D_RECT_F,
    metrics: ItemMetrics,
    layout: ItemLayout,
) -> D2D1_ELLIPSE {
    let display = metrics.text_dpi as f32 / BASE_DPI as f32;
    let radius = match layout {
        ItemLayout::Grid | ItemLayout::Tiles => (LARGE_DOT_RADIUS * display).round().max(3.0),
        ItemLayout::Inline | ItemLayout::Details | ItemLayout::Content => {
            (SMALL_DOT_RADIUS * display).round().max(2.5)
        }
    };
    let ring = (1.0 * display).max(1.0);
    let pad = radius + ring * 0.5;
    let raw_x = icon_rect.right - radius * CORNER_INSET_RATIO;
    let raw_y = icon_rect.top + radius * CORNER_INSET_RATIO;
    let min_x = frame.left + pad;
    let max_x = (frame.right - pad).max(min_x);
    let min_y = frame.top + pad;
    let max_y = (frame.bottom - pad).max(min_y);
    D2D1_ELLIPSE {
        point: Vector2::new(raw_x.clamp(min_x, max_x), raw_y.clamp(min_y, max_y)),
        radiusX: radius,
        radiusY: radius,
    }
}

/// Draws the new-item dot over the upper-right corner of `icon_rect`.
///
/// # Safety
/// Call between `BeginDraw` and `EndDraw` on `ctx.target`.
pub(super) unsafe fn draw_new_dot(
    ctx: DrawContext,
    scene: &SpaceScene,
    icon_rect: D2D_RECT_F,
    frame: D2D_RECT_F,
    dot_alpha: u8,
) {
    if dot_alpha == 0 || scene.masked.icons {
        return;
    }
    let display = scene.metrics.text_dpi as f32 / BASE_DPI as f32;
    let ring_width = (1.0 * display).max(1.0);
    let ellipse = new_dot_ellipse(icon_rect, frame, scene.metrics, scene.item_layout);
    let ring_color = if scene.check_fill.luminance() > LIGHT_ACCENT_LUMINANCE {
        DARK_RING
    } else {
        LIGHT_RING
    };
    // SAFETY: caller is inside BeginDraw/EndDraw and `ctx.brush` belongs to `ctx.target`.
    unsafe {
        ctx.brush
            .SetColor(&color_f(scene.check_fill.fade(dot_alpha)));
        ctx.target.FillEllipse(&ellipse, ctx.brush);
        ctx.brush.SetColor(&color_f(ring_color.fade(dot_alpha)));
        ctx.target
            .DrawEllipse(&ellipse, ctx.brush, ring_width, None);
    }
}

#[cfg(test)]
mod tests {
    use super::super::geometry::rect_f;
    use super::*;

    fn metrics(dpi: u32) -> ItemMetrics {
        let mut m = ItemMetrics::for_scale(dpi as f32 / BASE_DPI as f32);
        m.text_dpi = dpi;
        m
    }

    #[test]
    fn dot_radius_scales_with_layout_and_dpi() {
        let icon = rect_f(20.0, 20.0, 68.0, 68.0);
        let frame = rect_f(0.0, 0.0, 100.0, 100.0);

        let grid_100 = new_dot_ellipse(icon, frame, metrics(96), ItemLayout::Grid);
        let tiles_100 = new_dot_ellipse(icon, frame, metrics(96), ItemLayout::Tiles);
        let inline_100 = new_dot_ellipse(icon, frame, metrics(96), ItemLayout::Inline);
        let details_100 = new_dot_ellipse(icon, frame, metrics(96), ItemLayout::Details);
        let content_100 = new_dot_ellipse(icon, frame, metrics(96), ItemLayout::Content);

        assert_eq!(grid_100.radiusX, 4.0);
        assert_eq!(grid_100.radiusX, grid_100.radiusY);
        assert_eq!(tiles_100.radiusX, grid_100.radiusX);
        assert_eq!(inline_100.radiusX, 3.0);
        assert_eq!(details_100.radiusX, inline_100.radiusX);
        assert_eq!(content_100.radiusX, inline_100.radiusX);

        let grid_150 = new_dot_ellipse(icon, frame, metrics(144), ItemLayout::Grid);
        let details_150 = new_dot_ellipse(icon, frame, metrics(144), ItemLayout::Details);
        assert_eq!(grid_150.radiusX, 5.0);
        assert_eq!(details_150.radiusX, 4.0);
    }

    #[test]
    fn dot_stays_inside_tight_frame_bounds() {
        let icon = rect_f(0.0, 0.0, 48.0, 48.0);
        let frame = rect_f(0.0, 0.0, 48.0, 48.0);
        let ellipse = new_dot_ellipse(icon, frame, metrics(96), ItemLayout::Grid);
        assert!(ellipse.point.X + ellipse.radiusX <= frame.right);
        assert!(ellipse.point.Y - ellipse.radiusY >= frame.top);
        assert!(ellipse.point.X - ellipse.radiusX >= frame.left);
        assert!(ellipse.point.Y + ellipse.radiusY <= frame.bottom);
    }
}
