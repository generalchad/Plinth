//! Per-space whole-window hover opacity driver (ROADMAP F-32, D63).
//! Drives `OpacityFade` on `frame_clock`, applying opacity directly to the
//! composition `ContainerVisual` on Windows 11 (zero D2D redraws) or through
//! `PaintFrame::opacity` on accent spaces, and syncing the drawn shadow alpha.

use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Gdi::InvalidateRect;

use crate::render::SpaceScene;
use crate::render::opacity::{OpacityFade, percent_to_unit};
use crate::win32::{frame_clock, space_animation};

use super::{sync_shadow, with_state};

/// A space window's hover opacity state and optional refresh subscription.
pub(super) struct HoverOpacity {
    fade: OpacityFade,
    target: u8,
    frames: Option<frame_clock::Subscription>,
}

impl HoverOpacity {
    pub(super) fn new() -> Self {
        Self {
            fade: OpacityFade::at_rest(1.0),
            target: 100,
            frames: None,
        }
    }

    /// Current opacity in `0.1..=1.0`.
    pub(super) fn level(&self) -> f32 {
        self.fade.level(space_animation::now())
    }

    /// Follows `scene`'s `rest_opacity`, fading smoothly when `opacity_fades`
    /// is on and switching immediately otherwise. Returns whether the opacity
    /// target changed.
    pub(super) fn follow(&mut self, scene: &SpaceScene, window: HWND) -> bool {
        let next = scene.rest_opacity.clamp(10, 100);
        if next == self.target {
            return false;
        }
        self.target = next;
        let level = percent_to_unit(next);
        let now = space_animation::now();
        if scene.opacity_fades {
            self.fade.toward(level, now);
            if self.frames.is_none() {
                self.frames = Some(frame_clock::Subscription::new(window));
            }
        } else {
            self.frames = None;
            self.fade.jump(level);
        }
        true
    }

    /// Advances one refresh; returns `(changed, level)`.
    fn step(&mut self) -> (bool, f32) {
        let running = self.frames.is_some();
        let now = space_animation::now();
        let level = self.fade.level(now);
        if running && self.fade.is_done(now) {
            self.frames = None;
        }
        (running, level)
    }
}

/// A space window's `OnHover` title-bar reveal opacity and optional refresh
/// subscription (ROADMAP F-28, D64).
pub(super) struct TitleBarFade {
    fade: OpacityFade,
    target: bool,
    frames: Option<frame_clock::Subscription>,
}

impl TitleBarFade {
    pub(super) fn new() -> Self {
        Self {
            fade: OpacityFade::at_rest(1.0),
            target: true,
            frames: None,
        }
    }

    /// Current title-bar opacity in `0.0..=1.0`.
    pub(super) fn level(&self) -> f32 {
        self.fade.level(space_animation::now())
    }

    /// Follows `scene.title_bar_visible`. Snaps on the window's very first
    /// scene so idle `OnHover` spaces never flash their title bars on startup.
    pub(super) fn follow(&mut self, first: bool, scene: &SpaceScene, window: HWND) {
        let next = scene.title_bar_visible;
        if !first && next == self.target {
            return;
        }
        self.target = next;
        let level = if next { 1.0 } else { 0.0 };
        let now = space_animation::now();
        if !first && scene.opacity_fades {
            self.fade.toward(level, now);
            if self.frames.is_none() {
                self.frames = Some(frame_clock::Subscription::new(window));
            }
        } else {
            self.frames = None;
            self.fade.jump(level);
        }
    }

    /// Advances one refresh; returns whether the window must repaint.
    fn step(&mut self) -> bool {
        let running = self.frames.is_some();
        if running && self.fade.is_done(space_animation::now()) {
            self.frames = None;
        }
        running
    }
}

/// Applies the current hover opacity to `window`'s composition root (if any)
/// and updates its drawn shadow alpha. Call outside any `with_state` borrow.
pub(super) fn apply_visual_and_shadow(window: HWND) {
    // SAFETY: `window` is live; composition property calls send no messages.
    let updated = unsafe {
        with_state(window, |state| {
            let level = state.opacity.level();
            if let Some(visuals) = &mut state.visuals
                && let Err(error) = visuals.set_opacity(level)
            {
                tracing::warn!(%error, "space composition opacity failed");
            }
        })
    };
    if updated.is_some() {
        sync_shadow(window);
    }
}

/// Steps hover opacity and `OnHover` title-bar fades on `messages::FRAME`:
/// updates composition opacity with zero D2D repaint on Windows 11, invalidates
/// when accent opacity or title-bar opacity steps, and keeps shadow alpha synced.
///
/// # Safety
/// As `with_state`.
pub(crate) unsafe fn on_frame(window: HWND) {
    // SAFETY: caller's contract; borrow ends before invalidating or syncing shadow.
    let stepped = unsafe {
        with_state(window, |state| {
            let (opacity_running, level) = state.opacity.step();
            let title_running = state.title_fade.step();
            if !opacity_running && !title_running {
                return None;
            }
            let mut needs_paint = title_running;
            if opacity_running {
                if let Some(visuals) = &mut state.visuals {
                    if let Err(error) = visuals.set_opacity(level) {
                        tracing::warn!(%error, "space composition opacity failed");
                    }
                } else {
                    needs_paint = true;
                }
            }
            Some((needs_paint, opacity_running))
        })
    }
    .flatten();
    if let Some((needs_paint, opacity_running)) = stepped {
        if needs_paint {
            // SAFETY: live window owned by this thread.
            unsafe {
                let _ = InvalidateRect(Some(window), None, false);
            }
        }
        if opacity_running {
            sync_shadow(window);
        }
    }
}
