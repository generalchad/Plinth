//! Draws a space's items, applying live glide and crumple transforms when an
//! `ItemGlide` is active (ROADMAP F-95) without allocating during `WM_PAINT`.

use std::time::Duration;

use windows::Win32::Graphics::Direct2D::ID2D1Layer;

use super::effects::with_layer;
use super::*;
use crate::render::glide::{ItemGlide, ItemMotion, ItemPose, item_pose};

/// Active glide render context passed through `draw_scene` into `draw_items`.
#[derive(Clone, Copy)]
pub(super) struct GlideDraw<'a> {
    pub(super) glide: &'a ItemGlide,
    pub(super) now: Duration,
    pub(super) layer: Option<&'a ID2D1Layer>,
}

impl Painter {
    /// Draws every item of `prepared`, gliding moving items and crumpling
    /// departing ones when `glide` is active.
    ///
    /// # Safety
    /// Call between `BeginDraw` and `EndDraw` on `ctx.target`.
    pub(super) unsafe fn draw_items(
        &mut self,
        ctx: DrawContext,
        prepared: &PreparedScene,
        glide: Option<GlideDraw<'_>>,
    ) {
        if let Some(glide) = glide {
            // SAFETY: caller is inside BeginDraw/EndDraw.
            unsafe { self.draw_items_gliding(ctx, prepared, glide) };
            return;
        }
        let scene = &prepared.scene;
        let editing = prepared.edit_item.as_ref().map(|(id, _)| *id);
        for (item, text) in scene.items.iter().zip(prepared.item_texts()) {
            if Some(item.id) == editing {
                continue;
            }
            let bitmap = item
                .icon
                .as_ref()
                .and_then(|icon| self.item_bitmap(ctx.target, icon, scene.masked.icons));
            // SAFETY: caller is inside BeginDraw/EndDraw.
            unsafe { draw_item(ctx, scene, item, text, bitmap.as_ref(), None) };
        }
        // The rename box grows over the items below it, as Explorer's does, so
        // draw the item being renamed last.
        let Some((id, buffer)) = &prepared.edit_item else {
            return;
        };
        let Some((item, text)) = scene
            .items
            .iter()
            .zip(prepared.item_texts())
            .find(|(item, _)| item.id == *id)
        else {
            return;
        };
        let bitmap = item
            .icon
            .as_ref()
            .and_then(|icon| self.item_bitmap(ctx.target, icon, scene.masked.icons));
        // SAFETY: caller is inside BeginDraw/EndDraw.
        unsafe {
            draw_item(
                ctx,
                scene,
                item,
                text,
                bitmap.as_ref(),
                Some(buffer.as_slice()),
            )
        };
    }

    /// Draws departing (crumpling) items behind live gliding/arriving items.
    ///
    /// # Safety
    /// Call between `BeginDraw` and `EndDraw` on `ctx.target`.
    unsafe fn draw_items_gliding(
        &mut self,
        ctx: DrawContext,
        prepared: &PreparedScene,
        glide_draw: GlideDraw<'_>,
    ) {
        let scene = &prepared.scene;
        let t = glide_draw.glide.progress(glide_draw.now);
        let mut saved = Matrix3x2::identity();
        // SAFETY: live render target inside BeginDraw/EndDraw.
        unsafe { ctx.target.GetTransform(&mut saved) };

        // 1. Deleted items crumple behind live items.
        for dep in glide_draw.glide.departing() {
            let pose = dep.pose(t);
            if pose.opacity <= 0.01 {
                continue;
            }
            let bitmap = dep
                .visual
                .icon
                .as_ref()
                .and_then(|icon| self.item_bitmap(ctx.target, icon, scene.masked.icons));
            // SAFETY: caller is inside BeginDraw/EndDraw.
            unsafe {
                draw_posed_item(ctx, saved, glide_draw.layer, pose, dep.visual.rect, || {
                    draw_item(ctx, scene, &dep.visual, dep.text(), bitmap.as_ref(), None)
                });
            }
        }

        // 2. Live items glide from their previous rects or scale/fade in.
        let motions = glide_draw.glide.motions();
        for (idx, (item, text)) in scene.items.iter().zip(prepared.item_texts()).enumerate() {
            let motion = motions.get(idx).copied().unwrap_or(ItemMotion::Still);
            let pose = item_pose(item.rect, motion, t);
            let bitmap = item
                .icon
                .as_ref()
                .and_then(|icon| self.item_bitmap(ctx.target, icon, scene.masked.icons));
            if pose.rect == item.rect && pose.is_identity() {
                // SAFETY: caller is inside BeginDraw/EndDraw.
                unsafe { draw_item(ctx, scene, item, text, bitmap.as_ref(), None) };
            } else {
                // SAFETY: caller is inside BeginDraw/EndDraw.
                unsafe {
                    draw_posed_item(ctx, saved, glide_draw.layer, pose, item.rect, || {
                        draw_item(ctx, scene, item, text, bitmap.as_ref(), None)
                    });
                }
            }
        }
        // SAFETY: restoring the caller's transform.
        unsafe { ctx.target.SetTransform(&saved) };
    }
}

/// Applies `pose`'s translation, center-anchored scale/rotation, and optional
/// opacity layer over `saved`, invokes `draw`, and restores `saved`.
///
/// # Safety
/// Call between `BeginDraw` and `EndDraw` on `ctx.target`.
unsafe fn draw_posed_item(
    ctx: DrawContext,
    saved: Matrix3x2,
    layer: Option<&ID2D1Layer>,
    pose: ItemPose,
    base_rect: Rect,
    draw: impl FnOnce(),
) {
    let dx = (pose.rect.x - base_rect.x) as f32;
    let dy = (pose.rect.y - base_rect.y) as f32;
    let local = if pose.is_identity() {
        Matrix3x2::translation(dx, dy)
    } else {
        let cx = base_rect.x as f32 + base_rect.width as f32 * 0.5;
        let cy = base_rect.y as f32 + base_rect.height as f32 * 0.5;
        let angle = pose.rotation_deg.to_radians();
        let (sin, cos) = angle.sin_cos();
        let s = pose.scale;
        let rot_scale = Matrix3x2 {
            M11: cos * s,
            M12: sin * s,
            M21: -sin * s,
            M22: cos * s,
            M31: 0.0,
            M32: 0.0,
        };
        Matrix3x2::translation(-cx, -cy) * rot_scale * Matrix3x2::translation(cx + dx, cy + dy)
    };
    let transform = local * saved;
    // SAFETY: caller is inside BeginDraw/EndDraw.
    unsafe {
        ctx.target.SetTransform(&transform);
        if pose.opacity < 0.999
            && let Some(layer) = layer
        {
            with_layer(ctx.target, layer, pose.opacity, None, draw);
        } else {
            draw();
        }
        ctx.target.SetTransform(&saved);
    }
}
