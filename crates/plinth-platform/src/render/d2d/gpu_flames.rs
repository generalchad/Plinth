//! Direct2D GPU renderer for Burn's flame overlay on Windows 11 (ROADMAP D12).
//!
//! Draws every overlay frame in exact order — **smoke → flames (+ sparks +
//! additive Gaussian bloom) → ash** — using a dedicated offscreen
//! `ID2D1DeviceContext` on the composition device before compositing onto the
//! `CompositionDrawingSurface` context. All bitmaps, geometry, brushes, and
//! effects are created once per overlay lifetime so per-frame painting allocates
//! nothing.

use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_U, D2D_SIZE_U, D2D1_BEZIER_SEGMENT, D2D1_BORDER_MODE_SOFT,
    D2D1_COLORMATRIX_ALPHA_MODE_PREMULTIPLIED, D2D1_COMPOSITE_MODE_DESTINATION_IN,
    D2D1_COMPOSITE_MODE_SOURCE_OVER, D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_END_CLOSED,
    D2D1_GRADIENT_STOP,
};
use windows::Win32::Graphics::Direct2D::{
    CLSID_D2D1ArithmeticComposite, CLSID_D2D1Border, CLSID_D2D1ColorMatrix, CLSID_D2D1Composite,
    CLSID_D2D1GaussianBlur, CLSID_D2D1TableTransfer, CLSID_D2D12DAffineTransform,
    D2D1_2DAFFINETRANSFORM_PROP_TRANSFORM_MATRIX, D2D1_ARITHMETICCOMPOSITE_PROP_CLAMP_OUTPUT,
    D2D1_ARITHMETICCOMPOSITE_PROP_COEFFICIENTS, D2D1_BITMAP_OPTIONS_NONE,
    D2D1_BITMAP_OPTIONS_TARGET, D2D1_BITMAP_PROPERTIES1, D2D1_BORDER_EDGE_MODE_WRAP,
    D2D1_BORDER_PROP_EDGE_MODE_X, D2D1_BORDER_PROP_EDGE_MODE_Y, D2D1_COLORMATRIX_PROP_ALPHA_MODE,
    D2D1_COLORMATRIX_PROP_CLAMP_OUTPUT, D2D1_COLORMATRIX_PROP_COLOR_MATRIX,
    D2D1_COMPOSITE_PROP_MODE, D2D1_DEVICE_CONTEXT_OPTIONS_NONE, D2D1_ELLIPSE,
    D2D1_EXTEND_MODE_CLAMP, D2D1_GAMMA_2_2, D2D1_GAUSSIANBLUR_OPTIMIZATION_SPEED,
    D2D1_GAUSSIANBLUR_PROP_BORDER_MODE, D2D1_GAUSSIANBLUR_PROP_OPTIMIZATION,
    D2D1_GAUSSIANBLUR_PROP_STANDARD_DEVIATION, D2D1_INTERPOLATION_MODE_LINEAR,
    D2D1_PRIMITIVE_BLEND_ADD, D2D1_PRIMITIVE_BLEND_SOURCE_OVER, D2D1_PROPERTY_TYPE_BLOB,
    D2D1_PROPERTY_TYPE_BOOL, D2D1_PROPERTY_TYPE_ENUM, D2D1_PROPERTY_TYPE_FLOAT,
    D2D1_PROPERTY_TYPE_MATRIX_3X2, D2D1_PROPERTY_TYPE_MATRIX_5X4, D2D1_PROPERTY_TYPE_VECTOR4,
    D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES, D2D1_TABLETRANSFER_PROP_ALPHA_TABLE,
    D2D1_TABLETRANSFER_PROP_BLUE_TABLE, D2D1_TABLETRANSFER_PROP_GREEN_TABLE,
    D2D1_TABLETRANSFER_PROP_RED_TABLE, ID2D1Bitmap1, ID2D1Device, ID2D1DeviceContext, ID2D1Effect,
    ID2D1Image, ID2D1PathGeometry, ID2D1RadialGradientBrush, ID2D1RenderTarget,
    ID2D1SolidColorBrush,
};
use windows::core::Interface;
use windows_numerics::{Matrix3x2, Vector2};

use super::geometry::{PIXEL_DPI, PREMULTIPLIED_BGRA, color_f, rect_f};
use super::graphics::graphics;
use crate::error::PlatformError;
use crate::render::ash::Flake;
use crate::render::flames::{Rows, Tongue};
use crate::render::gpu_flames::{
    BLOOM_OPACITY, NOISE_SIZE, SparkStreak, bloom_std_dev, fire_transfer_tables, noise_scroll_y,
    noise_tile, tongue_sway,
};
use plinth_core::theme::Color;

/// Reusable GPU flame, bloom, smoke, and ash renderer bound to one overlay's
/// `(width, height)`, `dpi`, and `seed`.
pub(crate) struct GpuFlameRenderer {
    work_ctx: ID2D1DeviceContext,
    heat_target: ID2D1Bitmap1,
    flame_target: ID2D1Bitmap1,
    bloom_target: ID2D1Bitmap1,
    smoke_bitmap: ID2D1Bitmap1,
    _noise_bitmap: ID2D1Bitmap1,
    teardrop: ID2D1PathGeometry,
    heat_brush: ID2D1RadialGradientBrush,
    solid_brush: ID2D1SolidColorBrush,
    scroll_effect: ID2D1Effect,
    ramp_effect: ID2D1Effect,
    bloom_opacity: ID2D1Effect,
    width: u32,
    height: u32,
    scale: f32,
}

impl GpuFlameRenderer {
    /// Creates all offscreen targets, noise texture, teardrop geometry, and
    /// Direct2D effect graphs on `device`.
    pub(crate) fn new(
        device: &ID2D1Device,
        size: (u32, u32),
        dpi: u32,
        seed: u32,
    ) -> Result<Self, PlatformError> {
        let (width, height) = (size.0.max(1), size.1.max(1));
        let scale = dpi.max(1) as f32 / 96.0;
        let graphics = graphics()?;
        // SAFETY: `device` is a live Direct2D device created from `graphics.d2d`.
        unsafe {
            let work_ctx = device.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            work_ctx.SetDpi(PIXEL_DPI, PIXEL_DPI);
            let target_props = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: PREMULTIPLIED_BGRA,
                dpiX: PIXEL_DPI,
                dpiY: PIXEL_DPI,
                bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET,
                ..Default::default()
            };
            let plain_props = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: PREMULTIPLIED_BGRA,
                dpiX: PIXEL_DPI,
                dpiY: PIXEL_DPI,
                bitmapOptions: D2D1_BITMAP_OPTIONS_NONE,
                ..Default::default()
            };
            let dim = D2D_SIZE_U { width, height };
            let heat_target = work_ctx.CreateBitmap(dim, None, 0, &target_props)?;
            let flame_target = work_ctx.CreateBitmap(dim, None, 0, &target_props)?;
            let bloom_target = work_ctx.CreateBitmap(dim, None, 0, &target_props)?;
            let smoke_bitmap = work_ctx.CreateBitmap(dim, None, 0, &plain_props)?;

            let tile = noise_tile(seed);
            let noise_bitmap = work_ctx.CreateBitmap(
                D2D_SIZE_U {
                    width: NOISE_SIZE,
                    height: NOISE_SIZE,
                },
                Some(tile.as_ptr().cast()),
                NOISE_SIZE * 4,
                &plain_props,
            )?;

            let teardrop = create_teardrop_geometry(&graphics.d2d)?;
            let heat_brush = create_heat_brush(&work_ctx)?;
            let solid_brush = work_ctx.CreateSolidColorBrush(&color_f(Color::TRANSPARENT), None)?;

            // Scrolling tileable turbulence noise: Border(WRAP) -> 2DAffineTransform.
            let border = work_ctx.CreateEffect(&CLSID_D2D1Border)?;
            border.SetInput(0, &noise_bitmap, true);
            set_enum(
                &border,
                D2D1_BORDER_PROP_EDGE_MODE_X.0,
                D2D1_BORDER_EDGE_MODE_WRAP.0,
            )?;
            set_enum(
                &border,
                D2D1_BORDER_PROP_EDGE_MODE_Y.0,
                D2D1_BORDER_EDGE_MODE_WRAP.0,
            )?;

            let scroll_effect = work_ctx.CreateEffect(&CLSID_D2D12DAffineTransform)?;
            scroll_effect.SetInput(0, &border.GetOutput()?, true);

            // Modulate tongue heat by scrolling turbulence:
            // result = 1.1 * heat * noise + 0.45 * heat = heat * (0.45 + 1.1 * noise).
            let turb_effect = work_ctx.CreateEffect(&CLSID_D2D1ArithmeticComposite)?;
            turb_effect.SetInput(0, &heat_target, true);
            turb_effect.SetInput(1, &scroll_effect.GetOutput()?, true);
            let coeffs: [f32; 4] = [1.1, 0.45, 0.0, 0.0];
            set_vec4(
                &turb_effect,
                D2D1_ARITHMETICCOMPOSITE_PROP_COEFFICIENTS.0,
                coeffs,
            )?;
            set_bool(
                &turb_effect,
                D2D1_ARITHMETICCOMPOSITE_PROP_CLAMP_OUTPUT.0,
                true,
            )?;

            // Map modulated heat (R=G=B=h, A=1) directly through TableTransfer
            // into straight fire RGB (with A=1 so TableTransfer never divides by
            // a varying alpha).
            let tables = fire_transfer_tables();
            let rgb_ramp = work_ctx.CreateEffect(&CLSID_D2D1TableTransfer)?;
            rgb_ramp.SetInput(0, &turb_effect.GetOutput()?, true);
            set_f32_blob(&rgb_ramp, D2D1_TABLETRANSFER_PROP_RED_TABLE.0, &tables.red)?;
            set_f32_blob(
                &rgb_ramp,
                D2D1_TABLETRANSFER_PROP_GREEN_TABLE.0,
                &tables.green,
            )?;
            set_f32_blob(
                &rgb_ramp,
                D2D1_TABLETRANSFER_PROP_BLUE_TABLE.0,
                &tables.blue,
            )?;
            set_f32_blob(
                &rgb_ramp,
                D2D1_TABLETRANSFER_PROP_ALPHA_TABLE.0,
                &[1.0, 1.0],
            )?;

            // Map modulated heat (R=h) to alpha = ((h - HEAT_CUTOFF) * FIRE_ALPHA_GAIN).clamp(0, 1)
            // using ColorMatrix on the premultiplied (h, h, h, 1) output.
            let alpha_mask = work_ctx.CreateEffect(&CLSID_D2D1ColorMatrix)?;
            alpha_mask.SetInput(0, &turb_effect.GetOutput()?, true);
            set_enum(
                &alpha_mask,
                D2D1_COLORMATRIX_PROP_ALPHA_MODE.0,
                D2D1_COLORMATRIX_ALPHA_MODE_PREMULTIPLIED.0,
            )?;
            set_bool(&alpha_mask, D2D1_COLORMATRIX_PROP_CLAMP_OUTPUT.0, true)?;
            let gain = crate::render::flames::FIRE_ALPHA_GAIN;
            let cutoff = crate::render::flames::HEAT_CUTOFF * gain;
            let r_to_alpha: [f32; 20] = [
                0.0, 0.0, 0.0, gain, // R -> A * FIRE_ALPHA_GAIN
                0.0, 0.0, 0.0, 0.0, // G
                0.0, 0.0, 0.0, 0.0, // B
                0.0, 0.0, 0.0, 0.0, // A
                0.0, 0.0, 0.0, -cutoff, // offset clears pixels below HEAT_CUTOFF
            ];
            set_matrix5x4(
                &alpha_mask,
                D2D1_COLORMATRIX_PROP_COLOR_MATRIX.0,
                &r_to_alpha,
            )?;

            // Premultiply fire RGB (dst, input 0) by alpha (src, input 1) via
            // DESTINATION_IN: dst * src.a = (r*a, g*a, b*a, a).
            let ramp_effect = work_ctx.CreateEffect(&CLSID_D2D1Composite)?;
            ramp_effect.SetInput(0, &rgb_ramp.GetOutput()?, true);
            ramp_effect.SetInput(1, &alpha_mask.GetOutput()?, true);
            set_enum(
                &ramp_effect,
                D2D1_COMPOSITE_PROP_MODE.0,
                D2D1_COMPOSITE_MODE_DESTINATION_IN.0,
            )?;

            // Bloom pass: GaussianBlur(std dev = 6 * scale) scaled to 60% opacity.
            let bloom_blur = work_ctx.CreateEffect(&CLSID_D2D1GaussianBlur)?;
            bloom_blur.SetInput(0, &flame_target, true);
            set_f32(
                &bloom_blur,
                D2D1_GAUSSIANBLUR_PROP_STANDARD_DEVIATION.0,
                bloom_std_dev(scale),
            )?;
            set_enum(
                &bloom_blur,
                D2D1_GAUSSIANBLUR_PROP_BORDER_MODE.0,
                D2D1_BORDER_MODE_SOFT.0,
            )?;
            set_enum(
                &bloom_blur,
                D2D1_GAUSSIANBLUR_PROP_OPTIMIZATION.0,
                D2D1_GAUSSIANBLUR_OPTIMIZATION_SPEED.0,
            )?;

            let bloom_opacity = work_ctx.CreateEffect(&CLSID_D2D1ColorMatrix)?;
            bloom_opacity.SetInput(0, &bloom_blur.GetOutput()?, true);
            set_enum(
                &bloom_opacity,
                D2D1_COLORMATRIX_PROP_ALPHA_MODE.0,
                D2D1_COLORMATRIX_ALPHA_MODE_PREMULTIPLIED.0,
            )?;
            let scale_alpha: [f32; 20] = [
                BLOOM_OPACITY,
                0.0,
                0.0,
                0.0,
                0.0,
                BLOOM_OPACITY,
                0.0,
                0.0,
                0.0,
                0.0,
                BLOOM_OPACITY,
                0.0,
                0.0,
                0.0,
                0.0,
                BLOOM_OPACITY,
                0.0,
                0.0,
                0.0,
                0.0,
            ];
            set_matrix5x4(
                &bloom_opacity,
                D2D1_COLORMATRIX_PROP_COLOR_MATRIX.0,
                &scale_alpha,
            )?;

            Ok(Self {
                work_ctx,
                heat_target,
                flame_target,
                bloom_target,
                smoke_bitmap,
                _noise_bitmap: noise_bitmap,
                teardrop,
                heat_brush,
                solid_brush,
                scroll_effect,
                ramp_effect,
                bloom_opacity,
                width,
                height,
                scale,
            })
        }
    }

    /// Uploads dirty rows of the CPU-shaded smoke buffer into `smoke_bitmap`.
    pub(crate) fn upload_smoke(&self, pixels: &[u32], dirty: Rows) -> windows::core::Result<()> {
        if dirty.is_empty() {
            return Ok(());
        }
        let top = dirty.top().min(self.height);
        let bottom = dirty.bottom().min(self.height);
        if top >= bottom {
            return Ok(());
        }
        let start = top as usize * self.width as usize;
        // SAFETY: `pixels` holds `width * height` premultiplied BGRA pixels;
        // `dirty` rows are clamped within `0..height`.
        unsafe {
            self.smoke_bitmap.CopyFromMemory(
                Some(&D2D_RECT_U {
                    left: 0,
                    top,
                    right: self.width,
                    bottom,
                }),
                pixels.as_ptr().add(start).cast(),
                self.width * 4,
            )
        }
    }

    /// Renders tongues, sparks, and bloom into offscreen GPU targets BEFORE the
    /// composition surface draw begins.
    pub(crate) fn prepare_flames(
        &self,
        tongues: &[Tongue],
        sparks: &[SparkStreak],
        time: f32,
    ) -> windows::core::Result<()> {
        if tongues.is_empty() {
            return Ok(());
        }
        let ctx = &self.work_ctx;
        let full = rect_f(0.0, 0.0, self.width as f32, self.height as f32);
        // SAFETY: all targets, brushes, geometry, and effects were created on
        // `self.work_ctx`; each `BeginDraw` is paired with `EndDraw` and the
        // target is unbound before returning.
        unsafe {
            // 1. Accumulate teardrop tongue heat additively into `heat_target`.
            ctx.SetTarget(Some(&self.heat_target.cast::<ID2D1Image>()?));
            ctx.BeginDraw();
            ctx.SetTransform(&Matrix3x2::identity());
            ctx.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_SOURCE_OVER);
            ctx.Clear(Some(&color_f(Color::rgb(0, 0, 0))));
            ctx.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_ADD);
            for tongue in tongues {
                let brightness = (0.6 + 0.4 * tongue.heat).clamp(0.0, 1.0);
                let sway = tongue_sway(tongue, time);
                let transform = Matrix3x2 {
                    M11: tongue.width,
                    M12: 0.0,
                    M21: -sway,
                    M22: tongue.height,
                    M31: tongue.x,
                    M32: tongue.y,
                };
                self.heat_brush.SetOpacity(brightness);
                ctx.SetTransform(&transform);
                ctx.FillGeometry(&self.teardrop, &self.heat_brush, None);
            }
            ctx.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_SOURCE_OVER);
            ctx.EndDraw(None, None)?;

            // 2. Scroll turbulence noise and apply TableTransfer heat ramp + sparks.
            let scroll = Matrix3x2::scale(self.scale.max(0.5), self.scale.max(0.5))
                * Matrix3x2::translation(0.0, noise_scroll_y(time, self.scale));
            set_matrix3x2(
                &self.scroll_effect,
                D2D1_2DAFFINETRANSFORM_PROP_TRANSFORM_MATRIX.0,
                scroll,
            )?;

            ctx.SetTarget(Some(&self.flame_target.cast::<ID2D1Image>()?));
            ctx.BeginDraw();
            ctx.SetTransform(&Matrix3x2::identity());
            ctx.Clear(Some(&color_f(Color::TRANSPARENT)));
            let ramp_out = self.ramp_effect.GetOutput()?;
            ctx.DrawImage(
                &ramp_out,
                None,
                Some(&full),
                D2D1_INTERPOLATION_MODE_LINEAR,
                D2D1_COMPOSITE_MODE_SOURCE_OVER,
            );
            if !sparks.is_empty() {
                ctx.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_ADD);
                for spark in sparks {
                    self.solid_brush
                        .SetColor(&straight_color_from_premul(spark.color));
                    ctx.DrawLine(
                        Vector2::new(spark.tail.0, spark.tail.1),
                        Vector2::new(spark.head.0, spark.head.1),
                        &self.solid_brush,
                        spark.thickness,
                        None,
                    );
                }
                ctx.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_SOURCE_OVER);
            }
            ctx.EndDraw(None, None)?;

            // 3. Bloom pass: Gaussian blur (6 * scale) at 60% opacity into `bloom_target`.
            ctx.SetTarget(Some(&self.bloom_target.cast::<ID2D1Image>()?));
            ctx.BeginDraw();
            ctx.SetTransform(&Matrix3x2::identity());
            ctx.Clear(Some(&color_f(Color::TRANSPARENT)));
            let bloom_out = self.bloom_opacity.GetOutput()?;
            ctx.DrawImage(
                &bloom_out,
                None,
                Some(&full),
                D2D1_INTERPOLATION_MODE_LINEAR,
                D2D1_COMPOSITE_MODE_SOURCE_OVER,
            );
            ctx.EndDraw(None, None)?;

            ctx.SetTarget(None::<&ID2D1Image>);
            Ok(())
        }
    }

    /// Composites **smoke → flames (+ bloom) → ash** onto `surface_ctx` at
    /// `origin`. Call inside `surface.BeginDraw()` / `EndDraw()` after
    /// `upload_smoke` and `prepare_flames`.
    ///
    /// # Safety
    /// `surface_ctx` is inside `BeginDraw`/`EndDraw` on the same `ID2D1Device`
    /// this renderer was created on.
    pub(crate) unsafe fn composite(
        &self,
        surface_ctx: &ID2D1DeviceContext,
        origin: Vector2,
        has_smoke: bool,
        has_flames: bool,
        flakes: &[Flake],
    ) {
        let full = rect_f(0.0, 0.0, self.width as f32, self.height as f32);
        // SAFETY: caller's contract — active draw on the shared device.
        unsafe {
            surface_ctx.SetTransform(&Matrix3x2::translation(origin.X, origin.Y));
            surface_ctx.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_SOURCE_OVER);
            surface_ctx.Clear(Some(&color_f(Color::TRANSPARENT)));

            // 1. Smoke behind flames.
            if has_smoke {
                surface_ctx.DrawBitmap(
                    &self.smoke_bitmap,
                    Some(&full),
                    1.0,
                    D2D1_INTERPOLATION_MODE_LINEAR,
                    Some(&full),
                    None,
                );
            }

            // 2. Flames and additive Gaussian bloom.
            if has_flames {
                surface_ctx.DrawBitmap(
                    &self.flame_target,
                    Some(&full),
                    1.0,
                    D2D1_INTERPOLATION_MODE_LINEAR,
                    Some(&full),
                    None,
                );
                surface_ctx.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_ADD);
                surface_ctx.DrawBitmap(
                    &self.bloom_target,
                    Some(&full),
                    1.0,
                    D2D1_INTERPOLATION_MODE_LINEAR,
                    Some(&full),
                    None,
                );
                surface_ctx.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_SOURCE_OVER);
            }

            // 3. Tumbling ash flakes on top of flames and bloom.
            for flake in flakes {
                let center = Vector2::new(flake.x, flake.y);
                let rx = flake.rx.max(0.5);
                let ry = flake.ry.max(0.5);
                if let Some(rim) = flake.rim {
                    self.solid_brush.SetColor(&straight_color_from_premul(rim));
                    surface_ctx.FillEllipse(
                        &D2D1_ELLIPSE {
                            point: center,
                            radiusX: rx + flake.rim_px,
                            radiusY: ry + flake.rim_px,
                        },
                        &self.solid_brush,
                    );
                }
                let coverage = (flake.rx / rx).min(1.0);
                let mut body = straight_color_from_premul(flake.body);
                body.a *= coverage;
                self.solid_brush.SetColor(&body);
                surface_ctx.FillEllipse(
                    &D2D1_ELLIPSE {
                        point: center,
                        radiusX: rx,
                        radiusY: ry,
                    },
                    &self.solid_brush,
                );
            }
        }
    }
}

/// Builds a unit teardrop geometry: foot at `(0, 0)`, tip at `(0, -1)`, widest
/// near `y = -0.25` with half-width `0.5`, waisted smoothly to the tip.
unsafe fn create_teardrop_geometry(
    factory: &windows::Win32::Graphics::Direct2D::ID2D1Factory,
) -> windows::core::Result<ID2D1PathGeometry> {
    // SAFETY: plain factory path geometry creation.
    unsafe {
        let geometry = factory.CreatePathGeometry()?;
        let sink = geometry.Open()?;
        sink.BeginFigure(Vector2::new(0.0, 0.0), D2D1_FIGURE_BEGIN_FILLED);
        // Right side: wide rounded base curving into a narrow flame neck and tip.
        sink.AddBezier(&D2D1_BEZIER_SEGMENT {
            point1: Vector2::new(0.52, -0.04),
            point2: Vector2::new(0.48, -0.45),
            point3: Vector2::new(0.0, -1.0),
        });
        // Left side: symmetric curve back to the foot.
        sink.AddBezier(&D2D1_BEZIER_SEGMENT {
            point1: Vector2::new(-0.48, -0.45),
            point2: Vector2::new(-0.52, -0.04),
            point3: Vector2::new(0.0, 0.0),
        });
        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
        sink.Close()?;
        Ok(geometry)
    }
}

/// Builds the unit teardrop's radial heat gradient: bright at the lower core,
/// fading smoothly to 0 at edges and tip.
unsafe fn create_heat_brush(
    ctx: &ID2D1DeviceContext,
) -> windows::core::Result<ID2D1RadialGradientBrush> {
    let stops = [
        D2D1_GRADIENT_STOP {
            position: 0.0,
            color: color_f(Color::rgba(255, 255, 255, 255)),
        },
        D2D1_GRADIENT_STOP {
            position: 0.45,
            color: color_f(Color::rgba(255, 255, 255, 190)),
        },
        D2D1_GRADIENT_STOP {
            position: 0.8,
            color: color_f(Color::rgba(255, 255, 255, 70)),
        },
        D2D1_GRADIENT_STOP {
            position: 1.0,
            color: color_f(Color::rgba(255, 255, 255, 0)),
        },
    ];
    // SAFETY: live device context and fully initialised locals.
    unsafe {
        let rt: ID2D1RenderTarget = ctx.cast()?;
        let collection =
            rt.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
        ctx.CreateRadialGradientBrush(
            &D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                center: Vector2::new(0.0, -0.32),
                gradientOriginOffset: Vector2::new(0.0, 0.14),
                radiusX: 0.52,
                radiusY: 0.68,
            },
            None,
            &collection,
        )
    }
}

/// Converts a premultiplied `0xAARRGGBB` pixel into a straight `D2D1_COLOR_F`
/// for `ID2D1SolidColorBrush::SetColor`.
fn straight_color_from_premul(px: u32) -> windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F {
    let a = ((px >> 24) & 0xFF) as f32 / 255.0;
    if a <= 0.0 {
        return color_f(Color::TRANSPARENT);
    }
    let inv = 1.0 / (a * 255.0);
    windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F {
        r: (((px >> 16) & 0xFF) as f32 * inv).clamp(0.0, 1.0),
        g: (((px >> 8) & 0xFF) as f32 * inv).clamp(0.0, 1.0),
        b: ((px & 0xFF) as f32 * inv).clamp(0.0, 1.0),
        a,
    }
}

unsafe fn set_enum(effect: &ID2D1Effect, prop: i32, value: i32) -> windows::core::Result<()> {
    // SAFETY: `value` is a 4-byte enum value matching `D2D1_PROPERTY_TYPE_ENUM`.
    unsafe {
        effect.SetValue(
            prop as u32,
            D2D1_PROPERTY_TYPE_ENUM,
            &(value as u32).to_le_bytes(),
        )
    }
}

unsafe fn set_f32(effect: &ID2D1Effect, prop: i32, value: f32) -> windows::core::Result<()> {
    // SAFETY: `value` is a 4-byte float matching `D2D1_PROPERTY_TYPE_FLOAT`.
    unsafe { effect.SetValue(prop as u32, D2D1_PROPERTY_TYPE_FLOAT, &value.to_le_bytes()) }
}

unsafe fn set_bool(effect: &ID2D1Effect, prop: i32, value: bool) -> windows::core::Result<()> {
    let raw: u32 = u32::from(value);
    // SAFETY: Direct2D encodes BOOL properties as 32-bit integers.
    unsafe { effect.SetValue(prop as u32, D2D1_PROPERTY_TYPE_BOOL, &raw.to_le_bytes()) }
}

unsafe fn set_vec4(effect: &ID2D1Effect, prop: i32, value: [f32; 4]) -> windows::core::Result<()> {
    // SAFETY: `[f32; 4]` is 16 contiguous bytes matching `D2D1_PROPERTY_TYPE_VECTOR4`.
    unsafe {
        let bytes = std::slice::from_raw_parts(value.as_ptr().cast::<u8>(), 16);
        effect.SetValue(prop as u32, D2D1_PROPERTY_TYPE_VECTOR4, bytes)
    }
}

unsafe fn set_matrix3x2(
    effect: &ID2D1Effect,
    prop: i32,
    matrix: Matrix3x2,
) -> windows::core::Result<()> {
    let values = [
        matrix.M11, matrix.M12, matrix.M21, matrix.M22, matrix.M31, matrix.M32,
    ];
    // SAFETY: 6 `f32` values = 24 bytes matching `D2D1_PROPERTY_TYPE_MATRIX_3X2`.
    unsafe {
        let bytes = std::slice::from_raw_parts(values.as_ptr().cast::<u8>(), 24);
        effect.SetValue(prop as u32, D2D1_PROPERTY_TYPE_MATRIX_3X2, bytes)
    }
}

unsafe fn set_matrix5x4(
    effect: &ID2D1Effect,
    prop: i32,
    matrix: &[f32; 20],
) -> windows::core::Result<()> {
    // SAFETY: 20 `f32` values = 80 bytes matching `D2D1_PROPERTY_TYPE_MATRIX_5X4`.
    unsafe {
        let bytes = std::slice::from_raw_parts(matrix.as_ptr().cast::<u8>(), 80);
        effect.SetValue(prop as u32, D2D1_PROPERTY_TYPE_MATRIX_5X4, bytes)
    }
}

unsafe fn set_f32_blob(
    effect: &ID2D1Effect,
    prop: i32,
    values: &[f32],
) -> windows::core::Result<()> {
    // SAFETY: `values` is a valid slice of `f32` bytes passed to `SetValue`.
    unsafe {
        let bytes =
            std::slice::from_raw_parts(values.as_ptr().cast::<u8>(), std::mem::size_of_val(values));
        effect.SetValue(prop as u32, D2D1_PROPERTY_TYPE_BLOB, bytes)
    }
}

#[cfg(test)]
mod tests {
    use windows::Win32::Graphics::Direct2D::{
        D2D1_BITMAP_OPTIONS_CANNOT_DRAW, D2D1_BITMAP_OPTIONS_CPU_READ, D2D1_MAP_OPTIONS_READ,
    };
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};

    use super::*;
    use crate::render::d2d::{create_device, release_graphics};

    fn read_target(ctx: &ID2D1DeviceContext, target: &ID2D1Bitmap1, w: u32, h: u32) -> Vec<u32> {
        // SAFETY: creating a temporary CPU-readable staging bitmap on `ctx`.
        unsafe {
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
                .expect("staging bitmap");
            staging
                .CopyFromBitmap(None, target, None)
                .expect("copy target to staging");
            let mapped = staging.Map(D2D1_MAP_OPTIONS_READ).expect("map staging");
            let mut out = vec![0u32; (w * h) as usize];
            for row in 0..h as usize {
                let src = std::slice::from_raw_parts(
                    mapped.bits.add(row * mapped.pitch as usize).cast::<u32>(),
                    w as usize,
                );
                out[row * w as usize..(row + 1) * w as usize].copy_from_slice(src);
            }
            let _ = staging.Unmap();
            out
        }
    }

    #[test]
    fn gpu_flame_renderer_produces_fire_bloom_and_respects_smoke_flame_ash_order() {
        // SAFETY: COM init on test thread.
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let device = create_device().expect("D2D device");
        let (w, h) = (128, 128);
        let renderer = GpuFlameRenderer::new(&device, (w, h), 96, 7).expect("gpu flame renderer");
        let tongue = Tongue {
            x: 64.0,
            y: 100.0,
            height: 60.0,
            width: 28.0,
            heat: 1.0,
            phase: 0.0,
            scale: 1.0,
            seed: 7,
            col: 1,
        };
        let sparks = [SparkStreak {
            tail: (64.0, 35.0),
            head: (64.0, 28.0),
            color: 0xFFFF_D240,
            thickness: 2.0,
        }];
        let smoke = vec![0x4040_4040u32; (w * h) as usize];
        renderer
            .upload_smoke(&smoke, Rows::ALL)
            .expect("upload smoke");
        renderer
            .prepare_flames(&[tongue], &sparks, 0.25)
            .expect("prepare flames");

        // Composite onto an offscreen target on the same device (mirroring
        // `CompositionDrawingSurface`'s context).
        // SAFETY: live Direct2D device and offscreen target created for this test.
        let (pixels, flame_only, raw_flame) = unsafe {
            let ctx = device
                .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)
                .expect("surface ctx");
            ctx.SetDpi(PIXEL_DPI, PIXEL_DPI);
            let raw_flame = read_target(&ctx, &renderer.flame_target, w, h);
            let out_bmp = ctx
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
                        bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET,
                        ..Default::default()
                    },
                )
                .expect("out bmp");

            // First check flame + bloom alone (no smoke/ash) to verify fire colors + halo.
            ctx.SetTarget(Some(&out_bmp.cast::<ID2D1Image>().unwrap()));
            ctx.BeginDraw();
            renderer.composite(&ctx, Vector2::zero(), false, true, &[]);
            ctx.EndDraw(None, None).expect("end flame composite");
            let flame_only = read_target(&ctx, &out_bmp, w, h);

            // Now composite smoke + flames + a dark ash flake centered on the bright core.
            let ash = Flake {
                x: 64.0,
                y: 80.0,
                rx: 4.0,
                ry: 4.0,
                body: 0xFF14_1210,
                rim: None,
                rim_px: 1.0,
            };
            ctx.BeginDraw();
            renderer.composite(&ctx, Vector2::zero(), true, true, &[ash]);
            ctx.EndDraw(None, None).expect("end full composite");
            let full = read_target(&ctx, &out_bmp, w, h);
            ctx.SetTarget(None::<&ID2D1Image>);
            (full, flame_only, raw_flame)
        };
        release_graphics();

        // Raw flame before bloom follows FIRE_RAMP: bright yellow-white core and
        // warm orange-red pixels across the tongue.
        let raw_core = raw_flame[(80 * w + 64) as usize];
        let (rca, rcr, rcg, rcb) = (
            (raw_core >> 24) & 0xFF,
            (raw_core >> 16) & 0xFF,
            (raw_core >> 8) & 0xFF,
            raw_core & 0xFF,
        );
        assert!(
            rca > 180,
            "raw flame core is opaque/bright: {raw_core:#010X}"
        );
        assert!(
            rcr >= rcg && rcg >= rcb && rcr > rcb + 30,
            "raw flame core follows warm fire ramp (R={rcr}, G={rcg}, B={rcb})"
        );
        let orange_pixels = raw_flame
            .iter()
            .filter(|&&px| {
                let (a, r, g, b) = (
                    (px >> 24) & 0xFF,
                    (px >> 16) & 0xFF,
                    (px >> 8) & 0xFF,
                    px & 0xFF,
                );
                a > 80 && r > g + 20 && g > b + 20
            })
            .count();
        assert!(
            orange_pixels > 40,
            "tongue edges/upper body must shade warm orange (found {orange_pixels})"
        );

        // Bloom spills soft warm glow outside the tongue's unblurred silhouette.
        let halo_pixels = flame_only
            .iter()
            .zip(&raw_flame)
            .filter(|&(&with_bloom, &raw)| {
                raw == 0
                    && (with_bloom >> 24) > 5
                    && ((with_bloom >> 16) & 0xFF) >= (with_bloom & 0xFF)
            })
            .count();
        assert!(
            halo_pixels > 100,
            "bloom must extend warm glow past the unblurred tongue silhouette (found {halo_pixels})"
        );

        // Far corner (0, 0) stays transparent without smoke, and shows smoke when enabled.
        assert_eq!(flame_only[0], 0, "far corner is clear without smoke");
        assert!(
            (pixels[0] >> 24) > 40,
            "smoke draws across background: {:#010X}",
            pixels[0]
        );

        // Dark ash flake drawn AFTER flames darkens the bright flame core at (64, 80).
        let with_ash = pixels[(80 * w + 64) as usize];
        let ar = (with_ash >> 16) & 0xFF;
        assert!(
            ar < 50,
            "ash flake must draw on top of flames (core R={rcr} -> with ash R={ar})"
        );
    }
}
