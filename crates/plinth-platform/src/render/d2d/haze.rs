//! Direct2D heat haze pass for Burn on Windows 11 composition spaces
//! (ROADMAP D12): displaces the space's snapshot through
//! `CLSID_D2D1DisplacementMap` using a cell-grid scrolling noise map whose
//! distortion peaks 20 px above the burning edge and vanishes past 60 px.

use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_U, D2D_SIZE_F, D2D_SIZE_U, D2D1_COMPOSITE_MODE_SOURCE_OVER,
};
use windows::Win32::Graphics::Direct2D::{
    CLSID_D2D1DisplacementMap, CLSID_D2D12DAffineTransform,
    D2D1_2DAFFINETRANSFORM_PROP_TRANSFORM_MATRIX, D2D1_ANTIALIAS_MODE_ALIASED,
    D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR, D2D1_CHANNEL_SELECTOR_G,
    D2D1_CHANNEL_SELECTOR_R, D2D1_COMPATIBLE_RENDER_TARGET_OPTIONS_NONE,
    D2D1_DISPLACEMENTMAP_PROP_SCALE, D2D1_DISPLACEMENTMAP_PROP_X_CHANNEL_SELECT,
    D2D1_DISPLACEMENTMAP_PROP_Y_CHANNEL_SELECT, D2D1_INTERPOLATION_MODE_LINEAR,
    D2D1_PROPERTY_TYPE_ENUM, D2D1_PROPERTY_TYPE_FLOAT, D2D1_PROPERTY_TYPE_MATRIX_3X2, ID2D1Bitmap,
    ID2D1BitmapRenderTarget, ID2D1DeviceContext, ID2D1Effect, ID2D1RenderTarget,
};
use windows::core::Interface;
use windows_numerics::Matrix3x2;

use super::geometry::{PREMULTIPLIED_BGRA, bitmap_properties, color_f, rect_f};
use crate::error::PlatformError;
use crate::render::burn::{self, BurnField};
use crate::render::haze;
use crate::render::math::Grid;
use plinth_core::theme::Color;

/// Reusable Direct2D displacement-map pipeline for one space painter.
pub(super) struct HeatHaze {
    target: ID2D1BitmapRenderTarget,
    context: ID2D1DeviceContext,
    map_bitmap: ID2D1Bitmap,
    pixels: Vec<u32>,
    _scale_effect: ID2D1Effect,
    disp_effect: ID2D1Effect,
    made_for: ((u32, u32), Grid, u32),
}

/// Per-frame parameters for [`HeatHaze::apply`].
pub(super) struct HazeFrame<'a> {
    pub(super) field: &'a BurnField,
    pub(super) front: f32,
    pub(super) gone: f32,
    pub(super) time: f32,
    pub(super) size: (f32, f32),
}

impl HeatHaze {
    /// Creates or reuses the offscreen displacement target and effect graph,
    /// renders `snapshot` displaced by `frame`'s heat haze band, and returns
    /// the displaced `ID2D1Bitmap` (or `None` when no cell has active distortion).
    pub(super) fn apply(
        slot: &mut Option<Self>,
        base_target: &ID2D1RenderTarget,
        snapshot: &ID2D1Bitmap,
        frame: HazeFrame<'_>,
    ) -> Result<Option<ID2D1Bitmap>, PlatformError> {
        let HazeFrame {
            field,
            front,
            gone,
            time,
            size,
        } = frame;
        let pixel_size = (size.0.ceil().max(1.0) as u32, size.1.ceil().max(1.0) as u32);
        let grid = field.grid();
        let dpi = field.dpi();
        let key = (pixel_size, grid, dpi);
        if slot.as_ref().is_none_or(|h| h.made_for != key) {
            *slot = Some(Self::new(base_target, size, pixel_size, grid, dpi)?);
        }
        let haze_state = slot.as_mut().expect("created above");
        let Some(active_rows) =
            haze::fill_displacement_map(field, front, gone, time, &mut haze_state.pixels)
        else {
            return Ok(None);
        };

        let cell = burn::cell_px(dpi).max(1) as f32;
        let full = rect_f(0.0, 0.0, size.0, size.1);
        let band = rect_f(
            0.0,
            (active_rows.start as f32 * cell).clamp(0.0, size.1),
            size.0,
            (active_rows.end as f32 * cell).clamp(0.0, size.1),
        );
        // SAFETY: `map_bitmap` and `target` live on `base_target`'s device;
        // `pixels` holds `grid.cols * grid.rows` BGRA pixels, and `BeginDraw`/
        // `EndDraw` bracket the offscreen displacement render before returning
        // its bitmap. Outside `band`, the crisp untouched `snapshot` is kept
        // verbatim so 8-bit `128/255` quantization never softens text past 60 px.
        unsafe {
            haze_state.map_bitmap.CopyFromMemory(
                Some(&D2D_RECT_U {
                    left: 0,
                    top: 0,
                    right: grid.cols,
                    bottom: grid.rows,
                }),
                haze_state.pixels.as_ptr().cast(),
                grid.cols * 4,
            )?;
            haze_state.disp_effect.SetInput(0, snapshot, true);
            let output = haze_state.disp_effect.GetOutput()?;
            haze_state.target.BeginDraw();
            haze_state.target.Clear(Some(&color_f(Color::TRANSPARENT)));
            haze_state.target.DrawBitmap(
                snapshot,
                Some(&full),
                1.0,
                D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
                Some(&full),
            );
            haze_state
                .target
                .PushAxisAlignedClip(&band, D2D1_ANTIALIAS_MODE_ALIASED);
            haze_state.target.Clear(Some(&color_f(Color::TRANSPARENT)));
            haze_state.context.DrawImage(
                &output,
                None,
                Some(&full),
                D2D1_INTERPOLATION_MODE_LINEAR,
                D2D1_COMPOSITE_MODE_SOURCE_OVER,
            );
            haze_state.target.PopAxisAlignedClip();
            haze_state.target.EndDraw(None, None)?;
            Ok(Some(haze_state.target.GetBitmap()?))
        }
    }

    fn new(
        base_target: &ID2D1RenderTarget,
        size: (f32, f32),
        pixel_size: (u32, u32),
        grid: Grid,
        dpi: u32,
    ) -> Result<Self, PlatformError> {
        let cell = burn::cell_px(dpi).max(1) as f32;
        let disp_scale = haze::displacement_scale(dpi);
        // SAFETY: `base_target` is a live Direct2D render target on a
        // composition `ID2D1DeviceContext`; all property structs are initialized
        // locals.
        unsafe {
            let target = base_target.CreateCompatibleRenderTarget(
                Some(&D2D_SIZE_F {
                    width: size.0,
                    height: size.1,
                }),
                None,
                Some(&PREMULTIPLIED_BGRA),
                D2D1_COMPATIBLE_RENDER_TARGET_OPTIONS_NONE,
            )?;
            let context: ID2D1DeviceContext = target.cast()?;
            let map_bitmap = target.CreateBitmap(
                D2D_SIZE_U {
                    width: grid.cols,
                    height: grid.rows,
                },
                None,
                0,
                &bitmap_properties(),
            )?;

            let scale_effect = context.CreateEffect(&CLSID_D2D12DAffineTransform)?;
            scale_effect.SetInput(0, &map_bitmap, true);
            let m = Matrix3x2::scale(cell, cell);
            let m_vals = [m.M11, m.M12, m.M21, m.M22, m.M31, m.M32];
            let m_bytes = std::slice::from_raw_parts(m_vals.as_ptr().cast::<u8>(), 24);
            scale_effect.SetValue(
                D2D1_2DAFFINETRANSFORM_PROP_TRANSFORM_MATRIX.0 as u32,
                D2D1_PROPERTY_TYPE_MATRIX_3X2,
                m_bytes,
            )?;

            let disp_effect = context.CreateEffect(&CLSID_D2D1DisplacementMap)?;
            disp_effect.SetInput(1, &scale_effect.GetOutput()?, true);
            disp_effect.SetValue(
                D2D1_DISPLACEMENTMAP_PROP_SCALE.0 as u32,
                D2D1_PROPERTY_TYPE_FLOAT,
                &disp_scale.to_le_bytes(),
            )?;
            disp_effect.SetValue(
                D2D1_DISPLACEMENTMAP_PROP_X_CHANNEL_SELECT.0 as u32,
                D2D1_PROPERTY_TYPE_ENUM,
                &(D2D1_CHANNEL_SELECTOR_R.0 as u32).to_le_bytes(),
            )?;
            disp_effect.SetValue(
                D2D1_DISPLACEMENTMAP_PROP_Y_CHANNEL_SELECT.0 as u32,
                D2D1_PROPERTY_TYPE_ENUM,
                &(D2D1_CHANNEL_SELECTOR_G.0 as u32).to_le_bytes(),
            )?;

            Ok(Self {
                target,
                context,
                map_bitmap,
                pixels: vec![haze::NEUTRAL_PIXEL; grid.cell_count()],
                _scale_effect: scale_effect,
                disp_effect,
                made_for: (pixel_size, grid, dpi),
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use windows::Win32::Graphics::Direct2D::{
        D2D1_BITMAP_OPTIONS_CANNOT_DRAW, D2D1_BITMAP_OPTIONS_CPU_READ, D2D1_BITMAP_PROPERTIES1,
        D2D1_DEVICE_CONTEXT_OPTIONS_NONE, D2D1_MAP_OPTIONS_READ,
    };
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};

    use super::*;
    use crate::render::d2d::geometry::PIXEL_DPI;
    use crate::render::d2d::{create_device, release_graphics};
    use plinth_core::animation::DETAIL_DEFAULT;

    #[test]
    fn heat_haze_displaces_band_above_burn_edge_and_leaves_far_pixels_intact() {
        // SAFETY: COM init on test thread.
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let device = create_device().expect("D2D device");
        let (w, h) = (128u32, 192u32);
        let size = (w as f32, h as f32);
        let field = BurnField::for_space(size, DETAIL_DEFAULT, 7, 96);

        // Alternating 2-px vertical stripes so horizontal displacement changes pixels cleanly.
        let mut stripe_src = vec![0u32; (w * h) as usize];
        for y in 0..h {
            for x in 0..w {
                stripe_src[(y * w + x) as usize] = if (x / 2) % 2 == 0 {
                    0xFFFF_2020
                } else {
                    0xFFFF_FFFF
                };
            }
        }

        // SAFETY: offscreen D2D device context, source bitmap, and CPU staging readback.
        let (none_at_zero, out_pixels) = unsafe {
            let ctx = device
                .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)
                .expect("device context");
            let base: ID2D1RenderTarget = ctx.clone().into();
            let src_bmp = base
                .CreateBitmap(
                    D2D_SIZE_U {
                        width: w,
                        height: h,
                    },
                    Some(stripe_src.as_ptr().cast()),
                    w * 4,
                    &bitmap_properties(),
                )
                .expect("src bitmap");
            let mut slot = None;
            let at_zero = HeatHaze::apply(
                &mut slot,
                &base,
                &src_bmp,
                HazeFrame {
                    field: &field,
                    front: field.front(0.0),
                    gone: 0.0,
                    time: 0.25,
                    size,
                },
            )
            .expect("apply at 0");
            let at_mid = HeatHaze::apply(
                &mut slot,
                &base,
                &src_bmp,
                HazeFrame {
                    field: &field,
                    front: field.front(0.5),
                    gone: 0.5,
                    time: 0.25,
                    size,
                },
            )
            .expect("apply at 0.5")
            .expect("haze bitmap at mid-burn");

            let staging = ctx
                .CreateBitmap(
                    D2D_SIZE_U {
                        width: w,
                        height: h,
                    },
                    None,
                    0,
                    &D2D1_BITMAP_PROPERTIES1 {
                        pixelFormat: PREMULTIPLIED_BGRA,
                        dpiX: PIXEL_DPI,
                        dpiY: PIXEL_DPI,
                        bitmapOptions: D2D1_BITMAP_OPTIONS_CPU_READ
                            | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                        ..Default::default()
                    },
                )
                .expect("staging");
            staging
                .CopyFromBitmap(None, &at_mid, None)
                .expect("copy displaced bitmap");
            let mapped = staging.Map(D2D1_MAP_OPTIONS_READ).expect("map");
            let mut out = vec![0u32; (w * h) as usize];
            for row in 0..h as usize {
                let slice = std::slice::from_raw_parts(
                    mapped.bits.add(row * mapped.pitch as usize).cast::<u32>(),
                    w as usize,
                );
                out[row * w as usize..(row + 1) * w as usize].copy_from_slice(slice);
            }
            let _ = staging.Unmap();
            (at_zero.is_none(), out)
        };
        release_graphics();

        assert!(none_at_zero, "no haze before the burn starts");
        let changed: usize = out_pixels
            .iter()
            .zip(&stripe_src)
            .filter(|&(&a, &b)| a != b)
            .count();
        assert!(
            changed > 100,
            "heat haze must displace pixels above the burning edge (changed={changed})"
        );
        // Very top rows (> 60 px above mid-burn front) stay completely un-displaced.
        let top_changed = out_pixels[..(12 * w as usize)]
            .iter()
            .zip(&stripe_src[..(12 * w as usize)])
            .filter(|&(&a, &b)| a != b)
            .count();
        assert_eq!(
            top_changed, 0,
            "pixels past 60 px above the burning edge must stay undisturbed"
        );
    }
}
