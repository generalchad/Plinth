//! Offscreen snapshot of a prepared space scene, for the Magic lamp overlay
//! and the picture in a review window.

use std::cell::RefCell;

use plinth_core::theme::Backdrop;
use windows::Win32::Graphics::Imaging::WICRect;

use super::*;

/// Maximum cached scratch surface area (4K UHD) so an unusually huge one-off
/// capture never pins unbounded memory on the UI thread.
const MAX_CACHED_PIXELS: usize = 3840 * 2160;
/// Soft cap on cached icon bitmaps in the scratch snapshot painter before
/// pruning to the active scene.
const MAX_CACHED_ICONS: usize = 256;

/// Reusable UI-thread WIC render target and painter so starting an overlay
/// animation skips recreating targets, noise brushes, wallpaper bitmaps, and
/// uploaded item icons on every fold or hide.
struct SnapshotScratch {
    cap_w: u32,
    cap_h: u32,
    bitmap: IWICBitmap,
    target: ID2D1RenderTarget,
    brush: ID2D1SolidColorBrush,
    painter: Painter,
}

thread_local! {
    // Process state: reusable offscreen WIC render target and painter for
    // `render_snapshot`, cleared by `release` inside `d2d::release_graphics`
    // before COM tears down.
    static SCRATCH: RefCell<Option<SnapshotScratch>> = const { RefCell::new(None) };
}

pub(super) fn release() {
    SCRATCH.with(|cell| cell.borrow_mut().take());
}

/// Premultiplied BGRA pixels of a space window captured at rest.
pub(crate) struct Snapshot {
    pub(crate) width: i32,
    pub(crate) height: i32,
    pub(crate) title_height: i32,
    pub(crate) title_right_keep: i32,
    pub(crate) corner_radius: f32,
    pub(crate) pixels: Vec<u32>,
}

impl Snapshot {
    pub(crate) fn into_icon(self) -> Icon {
        let bytes = self.pixels.into_iter().flat_map(u32::to_le_bytes);
        Icon::new(self.width as u32, self.height as u32, bytes.collect())
    }
}

fn ensure_scratch(
    graphics: &Graphics,
    existing: Option<SnapshotScratch>,
    w: u32,
    h: u32,
) -> Option<SnapshotScratch> {
    if let Some(scratch) = existing {
        if w <= scratch.cap_w && h <= scratch.cap_h {
            return Some(scratch);
        }
        let cap_w = scratch.cap_w.max(w);
        let cap_h = scratch.cap_h.max(h);
        drop(scratch);
        return create_scratch(graphics, cap_w, cap_h);
    }
    create_scratch(graphics, w, h)
}

fn create_scratch(graphics: &Graphics, cap_w: u32, cap_h: u32) -> Option<SnapshotScratch> {
    // SAFETY: live WIC and Direct2D factories on the UI thread.
    unsafe {
        let bitmap = graphics
            .wic
            .CreateBitmap(
                cap_w,
                cap_h,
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
        Some(SnapshotScratch {
            cap_w,
            cap_h,
            bitmap,
            target,
            brush,
            painter: Painter::new(),
        })
    }
}

/// Renders `prepared` at `(width, height)` into a top-down premultiplied BGRA
/// pixel buffer using a reusable scratch target so the window's own
/// device-dependent icon cache is untouched.
pub(crate) fn render_snapshot(
    prepared: &PreparedScene,
    mut frame: PaintFrame,
    width: i32,
    height: i32,
) -> Option<Snapshot> {
    if width <= 0 || height <= 0 {
        return None;
    }
    let graphics = graphics().ok()?;
    let w = width as u32;
    let h = height as u32;

    // A layered overlay has no DWM blur or DWM corner rounding behind it, so
    // draw the tint itself and keep the visible corner radius.
    frame.opaque = false;
    if frame.radius == 0 && frame.outline_radius > 0.0 {
        frame.radius = frame.outline_radius.round() as i32;
    }

    let taken = SCRATCH.with(|cell| cell.borrow_mut().take());
    let mut scratch = ensure_scratch(&graphics, taken, w, h)?;
    if scratch.painter.icons.len() > MAX_CACHED_ICONS {
        scratch.painter.retain_icons(&prepared.scene);
    }

    let text = graphics.text_for(
        prepared.scene.metrics.text_dpi,
        prepared.scene.typography.as_ref(),
    );
    if frame.bake_blur
        && !frame.opaque
        && matches!(
            frame.backdrop,
            Backdrop::Acrylic | Backdrop::Blur | Backdrop::Wallpaper
        )
    {
        scratch.painter.backdrop.prepare_wallpaper(&scratch.target);
    } else {
        scratch
            .painter
            .backdrop
            .prepare(&scratch.target, frame.backdrop);
    }
    scratch.painter.mask_icons(&scratch.target, prepared);
    if frame.title_opacity > 0.0 && frame.title_opacity < 0.999 {
        let _ = scratch.painter.effects.title_layer(&scratch.target);
    }

    let pixel_len = w as usize * h as usize;
    let mut pixels = vec![0u32; pixel_len];
    // SAFETY: `scratch`'s COM objects belong to this thread; drawing stays
    // inside BeginDraw/EndDraw, and `CopyPixels` writes `pixel_len * 4`
    // native little-endian 32bppPBGRA bytes directly into `pixels`.
    let drawn_ok = unsafe {
        let ctx = DrawContext {
            graphics: &graphics,
            text: &text,
            target: &scratch.target,
            brush: &scratch.brush,
        };
        let clip = rect_f(0.0, 0.0, width as f32, height as f32);
        scratch.target.BeginDraw();
        scratch.target.SetTransform(&Matrix3x2::identity());
        scratch
            .target
            .PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_ALIASED);
        scratch.target.Clear(Some(&color_f(Color::TRANSPARENT)));
        scratch.painter.draw_scene(
            ctx,
            prepared,
            frame,
            (width as f32, height as f32),
            true,
            None,
        );
        scratch.target.PopAxisAlignedClip();
        let ended = scratch.target.EndDraw(None, None).is_ok();
        if ended {
            let copy_rect = WICRect {
                X: 0,
                Y: 0,
                Width: width,
                Height: height,
            };
            let byte_slice =
                std::slice::from_raw_parts_mut(pixels.as_mut_ptr().cast::<u8>(), pixel_len * 4);
            scratch
                .bitmap
                .CopyPixels(&copy_rect, w * 4, byte_slice)
                .is_ok()
        } else {
            false
        }
    };

    if (scratch.cap_w as usize) * (scratch.cap_h as usize) <= MAX_CACHED_PIXELS && drawn_ok {
        SCRATCH.with(|cell| *cell.borrow_mut() = Some(scratch));
    }
    if !drawn_ok {
        return None;
    }

    let title_height = if prepared.scene.chrome {
        prepared.scene.title_height.clamp(0, height)
    } else {
        0
    };
    let title_right_keep = if !prepared.scene.chrome || prepared.scene.title_tabs.is_some() {
        0
    } else if let Some(button) = prepared.scene.fold_button {
        (width - button.rect.x + 4).clamp(0, width)
    } else if prepared.scene.locked {
        (title_height + 4).clamp(0, width)
    } else {
        frame.radius.max(12).clamp(0, width)
    };
    // A flashing lock glyph is part of what the title keeps at its right.
    let title_right_keep = match prepared.scene.lock_flash {
        Some(flash) if title_right_keep > 0 => {
            title_right_keep.max((width - flash.x + 4).clamp(0, width))
        }
        _ => title_right_keep,
    };
    Some(Snapshot {
        width,
        height,
        title_height,
        title_right_keep,
        corner_radius: frame.radius as f32,
        pixels,
    })
}

#[cfg(test)]
mod tests {
    use plinth_core::geometry::Point;
    use plinth_core::theme::Backdrop;
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};

    use super::*;

    #[test]
    fn scratch_target_reuses_and_grows_across_snapshot_sizes() {
        // SAFETY: test thread STA initialization; repeat calls are harmless.
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        crate::render::d2d::release_graphics();

        let prepared = super::super::tests::focused_item_scene();
        let frame = PaintFrame {
            opaque: false,
            composed: true,
            bake_blur: false,
            dark: true,
            backdrop: Backdrop::Acrylic,
            radius: 8,
            outline_radius: 8.0,
            border: None,
            highlight: 0.0,
            opacity: 1.0,
            title_opacity: 1.0,
            screen_origin: Point::new(0, 0),
        };

        let first = render_snapshot(&prepared, frame, 160, 120).expect("160x120");
        let second = render_snapshot(&prepared, frame, 160, 120).expect("repeat 160x120");
        assert_eq!(
            first.pixels, second.pixels,
            "reused scratch draws identically"
        );

        let smaller = render_snapshot(&prepared, frame, 96, 80).expect("96x80");
        assert_eq!(smaller.pixels.len(), 96 * 80);

        let larger = render_snapshot(&prepared, frame, 240, 180).expect("240x180");
        assert_eq!(larger.pixels.len(), 240 * 180);

        let repeat_small =
            render_snapshot(&prepared, frame, 160, 120).expect("160x120 on grown target");
        assert_eq!(
            first.pixels, repeat_small.pixels,
            "sub-rect clip and CopyPixels on grown target match exact-size render"
        );

        crate::render::d2d::release_graphics();
    }
}
