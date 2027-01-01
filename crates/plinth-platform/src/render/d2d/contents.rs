//! Renders a space's title text and items once, as separate sprites for Smoke
//! (`render::contents`). The tint, title-bar fill, and border are left to the
//! window; this is only what flies in on the smoke's current.

use windows::Win32::Graphics::Imaging::WICRect;

use super::graphics::graphics;
use super::*;
use crate::render::contents::{Contents, Sprite};

/// `prepared`'s title text and items at `width` by `height` window pixels, or
/// `None` when the device or the bitmap cannot be made. Needs COM on this
/// thread (for WIC).
pub(crate) fn capture(prepared: &PreparedScene, width: u32, height: u32) -> Option<Contents> {
    if width == 0 || height == 0 {
        return None;
    }
    let scene = prepared.scene();
    let title_height = scene.title_height.max(0) as u32;
    let mut sprites = Vec::new();
    if scene.chrome && title_height > 0 {
        sprites.push(Sprite {
            target: Rect::new(0, 0, width as i32, title_height.min(height) as i32),
            title: true,
        });
    }
    if !scene.folded {
        sprites.extend(
            scene
                .items
                .iter()
                .filter(|item| !item.rect.is_empty())
                .map(|item| Sprite {
                    target: item.rect,
                    title: false,
                }),
        );
    }

    let graphics = graphics().ok()?;
    let text = graphics.text_for(scene.metrics.text_dpi, scene.typography.as_ref());
    let pixel_len = width as usize * height as usize;
    let mut out = vec![0u32; pixel_len];

    // SAFETY: the WIC bitmap and its render target live for this call only;
    // drawing happens between BeginDraw and EndDraw, and `CopyPixels` copies
    // native little-endian 32bppPBGRA bytes into `out`.
    unsafe {
        let bitmap = graphics
            .wic
            .CreateBitmap(
                width,
                height,
                &GUID_WICPixelFormat32bppPBGRA,
                WICBitmapCacheOnLoad,
            )
            .ok()?;
        let target = graphics
            .d2d
            .CreateWicBitmapRenderTarget(&bitmap, &render_target_properties())
            .ok()?;
        target.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
        target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        let brush = target
            .CreateSolidColorBrush(&color_f(Color::TRANSPARENT), None)
            .ok()?;
        let ctx = DrawContext {
            graphics: &graphics,
            text: &text,
            target: &target,
            brush: &brush,
        };
        let mut painter = Painter::default();
        painter.mask_icons(&target, prepared);
        target.BeginDraw();
        target.Clear(Some(&color_f(Color::TRANSPARENT)));
        if scene.chrome && title_height > 0 {
            title::draw_title(
                &mut painter,
                ctx,
                prepared,
                width as f32,
                title_height as f32,
            );
        }
        if !scene.folded {
            let content_top = if scene.chrome {
                title_height as f32
            } else {
                0.0
            };
            let header_height = scene
                .details
                .as_ref()
                .map_or(0.0, |details| details.header_height as f32);
            let status_height = scene
                .status
                .as_ref()
                .map_or(0.0, |status| status.height as f32);
            let items_top = content_top + header_height;
            let content_bottom = (height as f32 - status_height).max(items_top);
            if content_bottom > items_top {
                target.PushAxisAlignedClip(
                    &rect_f(0.0, items_top, width as f32, content_bottom),
                    D2D1_ANTIALIAS_MODE_ALIASED,
                );
                painter.draw_items(ctx, prepared, None);
                target.PopAxisAlignedClip();
            }
        }
        target.EndDraw(None, None).ok()?;
        drop(target);
        let copy_rect = WICRect {
            X: 0,
            Y: 0,
            Width: width as i32,
            Height: height as i32,
        };
        let byte_slice =
            std::slice::from_raw_parts_mut(out.as_mut_ptr().cast::<u8>(), pixel_len * 4);
        bitmap.CopyPixels(&copy_rect, width * 4, byte_slice).ok()?;
        Some(Contents::new(
            width,
            height,
            out.into_boxed_slice(),
            sprites,
        ))
    }
}
