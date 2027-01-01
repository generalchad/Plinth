//! Painting a space window: checking out its painter and scene, drawing the
//! current frame, and showing the blur through the frame's mask afterwards.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use plinth_core::geometry::{Point, Rect};
use plinth_core::theme::Color;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::ValidateRect;
use windows::Win32::UI::WindowsAndMessaging::{GetClientRect, GetWindowRect};

use crate::render::contents::Contents;
use crate::render::d2d::{Snapshot, capture_contents, render_snapshot};
use crate::render::transition::VisualTransform;
use crate::win32::dpi::window_dpi;
use crate::win32::space_animation::Animation;

use super::with_state;

// Process state: whether a real space (not the desktop layer, whose id is 0)
// has painted, so the startup timeline logs the first one once. Nothing
// clears it.
static FIRST_PAINT: AtomicBool = AtomicBool::new(false);

pub(super) unsafe fn paint(window: HWND) {
    // SAFETY: for every call, `window` is live and the state borrows are
    // short.
    unsafe {
        let checked_out = with_state(window, |state| {
            let mut frame = state.frame.paint(window_dpi(window));
            frame.highlight = state.highlight.level();
            frame.composed = state.visuals.is_some();
            frame.opacity = if frame.composed {
                1.0
            } else {
                state.opacity.level()
            };
            frame.title_opacity = state.title_fade.level();
            frame.screen_origin = window_screen_origin(window);
            (
                state.id,
                state.painter.take(),
                state.scene.take(),
                state.glide.take_state(),
                frame,
                state.animation.as_ref().map(Animation::frame),
            )
        });
        let Some((id, Some(mut painter), scene, glide, frame, transition)) = checked_out else {
            let _ = ValidateRect(Some(window), None);
            return;
        };
        let started = Instant::now();
        let glide_now = glide
            .as_ref()
            .map(|active| (active, crate::win32::space_animation::now()));
        let painted = painter.paint(
            window,
            scene.as_ref(),
            frame,
            transition.as_ref(),
            glide_now,
        );
        let elapsed = started.elapsed();
        let mut client = RECT::default();
        if GetClientRect(window, &mut client).is_ok() {
            let width = client.right - client.left;
            let height = client.bottom - client.top;
            if elapsed > crate::SCENE_STEP_BUDGET {
                tracing::debug!(
                    width,
                    height,
                    elapsed_us = elapsed.as_micros(),
                    "scene: painted"
                );
            } else {
                tracing::trace!(
                    width,
                    height,
                    elapsed_us = elapsed.as_micros(),
                    "scene: painted"
                );
            }
        }
        if let Err(error) = &painted {
            tracing::error!(%error, "space paint failed");
        }
        if painted.is_ok() && id != 0 && !FIRST_PAINT.swap(true, Ordering::Relaxed) {
            tracing::debug!(
                elapsed_ms = crate::startup_millis(),
                space = id,
                "startup: first space painted"
            );
        }
        // The painter drew the blur's mask with a frame that leaves the
        // window see-through; only then does the blur show through it.
        let masked = painted.is_ok()
            && transition
                .as_ref()
                .is_some_and(|transition| !transition.covers_window());
        with_state(window, |state| {
            state.painter = Some(painter);
            if state.scene.is_none() {
                state.scene = scene;
            }
            state.glide.restore(glide);
            if let Some(visuals) = &mut state.visuals
                && let Err(error) = visuals.mask_blur(masked)
            {
                tracing::warn!(%error, "space composition backdrop not masked");
            }
        });
    }
}

/// Captures a one-shot offscreen snapshot of `window`'s scene at `rect`'s size
/// for overlays (Magic lamp), leaving the window's own painter untouched.
pub(crate) fn capture_snapshot(window: HWND, rect: Rect) -> Option<Snapshot> {
    // SAFETY: `window` is live; the borrow releases before D2D runs.
    let checked = unsafe {
        with_state(window, |state| {
            let mut frame = state.frame.paint(window_dpi(window));
            frame.highlight = state.highlight.level();
            frame.composed = state.visuals.is_some();
            frame.title_opacity = state.title_fade.level();
            frame.bake_blur = true;
            frame.screen_origin = rect.origin();
            (state.scene.take(), frame)
        })
    }?;
    let (scene, frame) = checked;
    let snapshot = scene
        .as_ref()
        .and_then(|prepared| render_snapshot(prepared, frame, rect.width, rect.height));
    // SAFETY: restoring the checked-out scene unless a newer one arrived.
    unsafe {
        with_state(window, |state| {
            if state.scene.is_none() {
                state.scene = scene;
            }
        });
    }
    snapshot
}

/// Captures `window`'s space tint and title/item sprites at `rect`'s size for
/// Smoke's overlay (`win32/smoke_overlay.rs`), leaving the window's painter
/// untouched.
pub(crate) fn capture_smoke_contents(window: HWND, rect: Rect) -> (Color, Option<Contents>) {
    // SAFETY: `window` is live; the borrow releases before D2D/WIC runs.
    let Some(scene) = (unsafe { with_state(window, |state| state.scene.take()) }).flatten() else {
        return (Color::TRANSPARENT, None);
    };
    let tint = scene.scene().tint;
    let contents = capture_contents(&scene, rect.width.max(0) as u32, rect.height.max(0) as u32);
    // SAFETY: restoring the checked-out scene unless a newer one arrived.
    unsafe {
        with_state(window, |state| {
            if state.scene.is_none() {
                state.scene = Some(scene);
            }
        });
    }
    (tint, contents)
}

fn window_screen_origin(window: HWND) -> Point {
    let mut rect = RECT::default();
    // SAFETY: `window` is a live top-level window on this thread.
    if unsafe { GetWindowRect(window, &mut rect) }.is_ok() {
        Point::new(rect.left, rect.top)
    } else {
        Point::default()
    }
}

/// Whether `window` renders through `Windows.UI.Composition` (required by
/// effects that rotate or scale the whole visual with its blur).
pub(crate) fn uses_composition(window: HWND) -> bool {
    // SAFETY: `window` is live; reading `visuals.is_some()` sends no messages.
    unsafe { with_state(window, |state| state.visuals.is_some()) }.unwrap_or(false)
}

/// Applies or resets a composition visual transform on `window`. No-op on
/// windows backed by the GDI/accent path.
pub(crate) fn set_visual_transform(window: HWND, transform: Option<VisualTransform>) {
    // SAFETY: `window` is live; setting composition transform sends no messages.
    unsafe {
        with_state(window, |state| {
            if let Some(visuals) = &state.visuals
                && let Err(error) = visuals.set_transform(window, transform)
            {
                tracing::warn!(%error, "space composition transform failed");
            }
        });
    }
}

/// Drops any overlay still parked over `window` after an animation handoff.
pub(crate) fn clear_handoff(window: HWND) {
    // SAFETY: `window` is live; drop outside the borrow so DestroyWindow cannot re-enter.
    let handoff = unsafe { with_state(window, |state| state.handoff_overlay.take()) }.flatten();
    drop(handoff);
}

/// Counts down `window`'s parked handoff overlay, dropping it once its
/// composition frames have passed.
pub(crate) fn on_handoff_frame(window: HWND) {
    // SAFETY: `window` is live; drop outside the borrow so DestroyWindow cannot re-enter.
    let done = unsafe {
        with_state(window, |state| {
            let finished = state
                .handoff_overlay
                .as_mut()
                .is_some_and(crate::win32::overlay::HandoffOverlay::tick);
            finished.then(|| state.handoff_overlay.take()).flatten()
        })
    }
    .flatten();
    drop(done);
}

/// Parks a replacement or content-holding `overlay` over a composed `window`
/// for two refreshes so DWM commits the live space underneath before the
/// overlay disappears.
pub(crate) fn handoff_or_drop(window: HWND, overlay: Option<crate::win32::overlay::Overlay>) {
    let Some(overlay) = overlay else {
        return;
    };
    if !overlay.needs_handoff() || !uses_composition(window) {
        return;
    }
    let handoff = crate::win32::overlay::HandoffOverlay::new(window, overlay, 2);
    // SAFETY: `window` is live; drop any previous handoff outside the borrow.
    let prev =
        unsafe { with_state(window, |state| state.handoff_overlay.replace(handoff)) }.flatten();
    drop(prev);
}

/// Drops owned child/overlay windows when `window` is destroyed, outside any
/// state borrow.
pub(super) fn on_destroy(window: HWND) {
    // SAFETY: `window` is live; drop outside the borrow.
    let dropped = unsafe {
        with_state(window, |state| {
            (state.shadow.take(), state.handoff_overlay.take())
        })
    };
    drop(dropped);
    crate::win32::layered_overlay::release_owner(window);
}
