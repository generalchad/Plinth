//! Drives per-space item glide transitions on the display's refresh clock
//! (ROADMAP F-95), keeping `frame_clock::Subscription` active only while items
//! are moving or crumpling away.

use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Gdi::InvalidateRect;

use crate::render::PreparedScene;
use crate::render::glide::ItemGlide;
use crate::win32::{frame_clock, space_animation};

use super::with_state;

/// Per-space window item glide driver.
pub(super) struct Glide {
    state: Option<ItemGlide>,
    frames: Option<frame_clock::Subscription>,
}

impl Glide {
    pub(super) fn new() -> Self {
        Self {
            state: None,
            frames: None,
        }
    }

    /// Cancels any running item glide and drops its refresh subscription.
    pub(super) fn clear(&mut self) {
        self.state = None;
        self.frames = None;
    }

    /// Starts, updates, or clears the glide as `next` replaces `previous`.
    pub(super) fn follow(
        &mut self,
        previous: Option<&PreparedScene>,
        next: &PreparedScene,
        animating_window: bool,
        window: HWND,
    ) {
        if animating_window {
            self.clear();
            return;
        }
        let now = space_animation::now();
        self.state = ItemGlide::follow(self.state.take(), previous, next, now);
        if self.state.is_some() {
            if self.frames.is_none() {
                self.frames = Some(frame_clock::Subscription::new(window));
            }
        } else {
            self.frames = None;
        }
    }

    /// Checks out the active `ItemGlide` for `WM_PAINT` without cloning.
    pub(super) fn take_state(&mut self) -> Option<ItemGlide> {
        self.state.take()
    }

    /// Restores `glide` after `WM_PAINT` unless a newer scene already replaced it.
    pub(super) fn restore(&mut self, glide: Option<ItemGlide>) {
        if self.state.is_none() {
            self.state = glide;
        }
    }

    /// Icon IDs of currently departing items so `Painter` retains their GPU
    /// bitmaps while they crumple.
    pub(super) fn departing_icon_ids(&self) -> Vec<u64> {
        self.state
            .as_ref()
            .map_or_else(Vec::new, ItemGlide::departing_icon_ids)
    }

    /// Advances one refresh; returns `(needs_repaint, just_finished)`.
    fn step(&mut self) -> (bool, bool) {
        let Some(state) = &self.state else {
            self.frames = None;
            return (false, false);
        };
        if state.is_done(space_animation::now()) {
            self.state = None;
            self.frames = None;
            (true, true)
        } else {
            (true, false)
        }
    }
}

/// Applies `prepared` as `window`'s new scene, updating highlight fade, item
/// glide, and retained GPU icons cleanly outside any nested borrow.
pub(super) fn apply_scene(window: HWND, prepared: PreparedScene) {
    let drop_into = prepared.scene().drop_into;
    // SAFETY: `window` is a live space window; the borrow does not re-enter.
    let applied = unsafe {
        with_state(window, |state| {
            // A folding window keeps drawing its unfolded scene until the
            // fold ends (`Animation::defer`).
            let prepared = match state.animation.as_mut() {
                Some(animation) => animation.defer(prepared),
                None => Some(prepared),
            };
            let Some(prepared) = prepared else {
                state.held_drop = Some(drop_into);
                return (false, false);
            };
            state.held_drop = None;
            let animating = state.animation.is_some();
            state
                .glide
                .follow(state.scene.as_ref(), &prepared, animating, window);
            if let Some(painter) = state.painter.as_mut() {
                let extra = state.glide.departing_icon_ids();
                painter.retain_icons_with_extra(prepared.scene(), &extra);
            }
            let previous = state.scene.as_ref().map(|scene| scene.scene().highlight);
            state.highlight.follow(previous, prepared.scene(), window);
            let opacity_changed = state.opacity.follow(prepared.scene(), window);
            state.scene = Some(prepared);
            (true, opacity_changed)
        })
    };
    if let Some((true, opacity_changed)) = applied {
        if opacity_changed {
            super::opacity::apply_visual_and_shadow(window);
        }
        space_animation::refresh_overlay(window);
        // SAFETY: `window` is live; invalidating sends no synchronous messages.
        unsafe {
            let _ = InvalidateRect(Some(window), None, false);
        }
    }
}

/// Cancels any active item glide on `window` (e.g. when a whole-space animation
/// begins).
pub(crate) fn cancel(window: HWND) {
    // SAFETY: `window` is live; clearing drops the subscription cleanly.
    unsafe {
        with_state(window, |state| state.glide.clear());
    }
}

/// Steps `window`'s item glide on `messages::FRAME`, repainting while items
/// move and releasing departing icon bitmaps once settled.
///
/// # Safety
/// As `with_state`.
pub(crate) unsafe fn on_frame(window: HWND) {
    // SAFETY: caller's contract; the borrow ends before invalidating.
    let stepped = unsafe {
        with_state(window, |state| {
            let (repaint, finished) = state.glide.step();
            if finished
                && let (Some(painter), Some(scene)) = (state.painter.as_mut(), state.scene.as_ref())
            {
                painter.retain_icons(scene.scene());
            }
            repaint
        })
    };
    if stepped == Some(true) {
        // SAFETY: live window owned by this thread.
        unsafe {
            let _ = InvalidateRect(Some(window), None, false);
        }
    }
}
