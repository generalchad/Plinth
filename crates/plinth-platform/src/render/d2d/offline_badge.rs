//! Draws the offline indicator badge on unreachable drive/share items.

use plinth_core::theme::Color;
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::Direct2D::D2D1_ELLIPSE;
use windows_numerics::Vector2;

use super::geometry::color_f;
use super::{DrawContext, SpaceScene};
use crate::render::{BASE_DPI, ItemLayout, ItemMetrics};

/// Badge radius in 96-DPI pixels for icon-dominant views (`Grid`, `Tiles`).
const LARGE_BADGE_RADIUS: f32 = 5.5;
/// Badge radius in 96-DPI pixels for compact row views (`Inline`, `Details`, `Content`).
const SMALL_BADGE_RADIUS: f32 = 4.0;
/// Pull the badge slightly inside the icon's lower-right corner.
const CORNER_INSET_RATIO: f32 = 0.25;
/// Badge fill and cross alpha so the indicator stays crisp on dimmed items.
const BADGE_ALPHA: u8 = 235;
const DARK_FILL: Color = Color::rgb(42, 42, 46);
const DARK_RING: Color = Color::rgba(255, 255, 255, 190);
const DARK_CROSS: Color = Color::rgb(255, 138, 128);
const LIGHT_FILL: Color = Color::rgb(248, 248, 250);
const LIGHT_RING: Color = Color::rgba(0, 0, 0, 150);
const LIGHT_CROSS: Color = Color::rgb(196, 43, 28);

/// Computes the ellipse geometry for the offline badge in the lower-right corner
/// of `icon_rect`, clamped inside `frame` so it never clips or overlaps the
/// upper-right new-item dot or upper-left check box. Pure, so layout is tested
/// without a render target.
pub(super) fn offline_badge_ellipse(
    icon_rect: D2D_RECT_F,
    frame: D2D_RECT_F,
    metrics: ItemMetrics,
    layout: ItemLayout,
) -> D2D1_ELLIPSE {
    let display = metrics.text_dpi as f32 / BASE_DPI as f32;
    let radius = match layout {
        ItemLayout::Grid | ItemLayout::Tiles => (LARGE_BADGE_RADIUS * display).round().max(4.5),
        ItemLayout::Inline | ItemLayout::Details | ItemLayout::Content => {
            (SMALL_BADGE_RADIUS * display).round().max(3.5)
        }
    };
    let ring = (1.0 * display).max(1.0);
    let pad = radius + ring * 0.5;
    let raw_x = icon_rect.right - radius * CORNER_INSET_RATIO;
    let raw_y = icon_rect.bottom - radius * CORNER_INSET_RATIO;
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

/// Draws a crisp circular offline badge with a diagonal slash/cross over the
/// lower-right corner of `icon_rect`.
///
/// # Safety
/// Call between `BeginDraw` and `EndDraw` on `ctx.target`.
pub(super) unsafe fn draw_offline_badge(
    ctx: DrawContext,
    scene: &SpaceScene,
    icon_rect: D2D_RECT_F,
    frame: D2D_RECT_F,
) {
    if scene.masked.icons {
        return;
    }
    let display = scene.metrics.text_dpi as f32 / BASE_DPI as f32;
    let ring_width = (1.0 * display).max(1.0);
    let cross_width = (1.25 * display).max(1.25);
    let ellipse = offline_badge_ellipse(icon_rect, frame, scene.metrics, scene.item_layout);
    let (fill, ring, cross) = if scene.style.dark {
        (DARK_FILL, DARK_RING, DARK_CROSS)
    } else {
        (LIGHT_FILL, LIGHT_RING, LIGHT_CROSS)
    };
    let arm = (ellipse.radiusX * 0.42).max(1.5);
    let cx = ellipse.point.X;
    let cy = ellipse.point.Y;
    // SAFETY: caller is inside BeginDraw/EndDraw and `ctx.brush` belongs to `ctx.target`.
    unsafe {
        ctx.brush.SetColor(&color_f(fill.fade(BADGE_ALPHA)));
        ctx.target.FillEllipse(&ellipse, ctx.brush);
        ctx.brush.SetColor(&color_f(ring.fade(BADGE_ALPHA)));
        ctx.target
            .DrawEllipse(&ellipse, ctx.brush, ring_width, None);
        ctx.brush.SetColor(&color_f(cross.fade(BADGE_ALPHA)));
        ctx.target.DrawLine(
            Vector2::new(cx - arm, cy - arm),
            Vector2::new(cx + arm, cy + arm),
            ctx.brush,
            cross_width,
            None,
        );
        ctx.target.DrawLine(
            Vector2::new(cx + arm, cy - arm),
            Vector2::new(cx - arm, cy + arm),
            ctx.brush,
            cross_width,
            None,
        );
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
    fn badge_radius_scales_with_layout_and_dpi() {
        let icon = rect_f(20.0, 20.0, 68.0, 68.0);
        let frame = rect_f(0.0, 0.0, 100.0, 100.0);

        let grid_100 = offline_badge_ellipse(icon, frame, metrics(96), ItemLayout::Grid);
        let tiles_100 = offline_badge_ellipse(icon, frame, metrics(96), ItemLayout::Tiles);
        let inline_100 = offline_badge_ellipse(icon, frame, metrics(96), ItemLayout::Inline);
        let details_100 = offline_badge_ellipse(icon, frame, metrics(96), ItemLayout::Details);
        let content_100 = offline_badge_ellipse(icon, frame, metrics(96), ItemLayout::Content);

        assert_eq!(grid_100.radiusX, 6.0);
        assert_eq!(grid_100.radiusX, grid_100.radiusY);
        assert_eq!(tiles_100.radiusX, grid_100.radiusX);
        assert_eq!(inline_100.radiusX, 4.0);
        assert_eq!(details_100.radiusX, inline_100.radiusX);
        assert_eq!(content_100.radiusX, inline_100.radiusX);

        let grid_150 = offline_badge_ellipse(icon, frame, metrics(144), ItemLayout::Grid);
        let details_150 = offline_badge_ellipse(icon, frame, metrics(144), ItemLayout::Details);
        assert_eq!(grid_150.radiusX, 8.0);
        assert_eq!(details_150.radiusX, 6.0);
    }

    #[test]
    fn badge_stays_inside_tight_frame_bounds() {
        let icon = rect_f(0.0, 0.0, 48.0, 48.0);
        let frame = rect_f(0.0, 0.0, 48.0, 48.0);
        let ellipse = offline_badge_ellipse(icon, frame, metrics(96), ItemLayout::Grid);
        assert!(ellipse.point.X + ellipse.radiusX <= frame.right);
        assert!(ellipse.point.Y + ellipse.radiusY <= frame.bottom);
        assert!(ellipse.point.X - ellipse.radiusX >= frame.left);
        assert!(ellipse.point.Y - ellipse.radiusY >= frame.top);
    }
}
