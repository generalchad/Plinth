//! The windows an effect draws on beside the space's own (ROADMAP D12,
//! amended 2026-10-19): what an effect draws past the space's frame, where
//! the space's own window would put blur behind it. Magic lamp draws the
//! whole space on its overlay. `kind_for` says which effect draws on
//! which, with a match that holds every effect to an answer.

use plinth_core::animation::Effect;
use plinth_core::geometry::Rect;
use windows::Win32::Foundation::HWND;

use crate::render::{Mask, Play, TransitionFrame, Way};
use crate::win32::black_hole_overlay::BlackHoleOverlay;
use crate::win32::flame_overlay::FlameOverlay;
use crate::win32::gpu_flame_overlay::GpuFlameOverlay;
use crate::win32::lamp_overlay::LampOverlay;
use crate::win32::smoke_overlay::SmokeOverlay;
use crate::win32::space_window;

/// Which overlay an effect draws on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OverlayKind {
    /// Burn's flames, rising past the space's frame.
    Flames,
    /// Smoke's tinted plumes and flying title/item sprites.
    Smoke,
    /// Magic lamp's poured slices (and flying title), drawn while the window is hidden.
    Lamp,
    /// Black hole's centered event-horizon disk above the spiraling space.
    BlackHole,
}

/// The overlay `effect` draws on, if any. A new effect is a compile error
/// here until it says.
fn kind_for(effect: Effect) -> Option<OverlayKind> {
    match effect {
        Effect::Burn => Some(OverlayKind::Flames),
        Effect::Smoke => Some(OverlayKind::Smoke),
        Effect::MagicLamp => Some(OverlayKind::Lamp),
        Effect::BlackHole => Some(OverlayKind::BlackHole),
        Effect::None
        | Effect::Roll
        | Effect::Fade
        | Effect::Pixelate
        | Effect::Gradient
        | Effect::Dissolve
        | Effect::Fly
        | Effect::Crt
        | Effect::Bounce
        | Effect::Scroll => None,
    }
}

/// An overlay window, made when its effect starts and dropped, window and
/// all, when it ends.
pub(crate) enum Overlay {
    Flames(Box<FlameOverlay>),
    GpuFlames(Box<GpuFlameOverlay>),
    Smoke(Box<SmokeOverlay>),
    Lamp(LampOverlay),
    BlackHole(BlackHoleOverlay),
}

impl Overlay {
    /// The overlay `play`'s effect draws on, for the space window `owner` at
    /// `rect` (screen coordinates) on a display of `dpi`. `None` for an
    /// effect with none, or when Windows refuses the window.
    pub(crate) fn for_play(
        owner: HWND,
        rect: Rect,
        dpi: u32,
        play: &Play,
        folded: Option<Rect>,
    ) -> Option<Self> {
        match play.effect.builtin().and_then(kind_for)? {
            OverlayKind::Flames => {
                if space_window::uses_composition(owner)
                    && let Some(gpu) =
                        GpuFlameOverlay::create(owner, rect, dpi, play.detail, play.seed)
                {
                    return Some(Self::GpuFlames(Box::new(gpu)));
                }
                FlameOverlay::create(owner, rect, dpi, play.detail, play.seed)
                    .map(Box::new)
                    .map(Self::Flames)
            }
            OverlayKind::Smoke => SmokeOverlay::create(owner, rect, play.detail, play.seed)
                .map(Box::new)
                .map(Self::Smoke),
            OverlayKind::Lamp => LampOverlay::create(owner, rect, folded).map(Self::Lamp),
            OverlayKind::BlackHole => BlackHoleOverlay::create(owner, rect).map(Self::BlackHole),
        }
    }

    /// Whether this overlay paints the whole space itself and needs the
    /// space's own window hidden while running.
    pub(crate) fn hides_window(&self) -> bool {
        matches!(self, Self::Lamp(_))
    }

    /// Whether this overlay paints the space's title and items as sprites, so
    /// the window draws only its backdrop and frame while running.
    pub(crate) fn hides_contents(&self) -> bool {
        matches!(self, Self::Smoke(smoke) if smoke.has_contents())
    }

    /// Whether this overlay should paint the final frame on `way` before
    /// `finish` repaints the window and hands off.
    pub(crate) fn needs_final_frame(&self, way: Way) -> bool {
        self.hides_window() || (way == Way::In && self.hides_contents())
    }

    /// Whether a composed space should keep this overlay parked for two
    /// refreshes after a show so DWM commits the live surface underneath.
    pub(crate) fn needs_handoff(&self) -> bool {
        self.hides_window() || self.hides_contents()
    }

    /// Re-captures any start snapshot held by this overlay after a live scene
    /// change and redraws it when `redraw` carries the active frame and clock.
    pub(crate) fn refresh_snapshot(
        &mut self,
        owner: HWND,
        redraw: Option<(&TransitionFrame, f32)>,
    ) {
        let refreshed = match self {
            Self::Lamp(lamp) => {
                lamp.refresh_snapshot(owner);
                true
            }
            Self::Smoke(smoke) => {
                smoke.refresh_snapshot(owner);
                true
            }
            Self::Flames(_) | Self::GpuFlames(_) | Self::BlackHole(_) => false,
        };
        if refreshed && let Some((frame, time)) = redraw {
            self.draw(frame, time);
        }
    }

    /// Draws `frame`, returning whether the overlay has taken over the
    /// space's entire image and the live window can now hide.
    pub(crate) fn draw(&mut self, frame: &TransitionFrame, time: f32) -> bool {
        match self {
            Self::Flames(flames) => {
                if let Mask::Burn { gone, .. } = frame.mask {
                    flames.draw(gone, time);
                }
            }
            Self::GpuFlames(flames) => {
                if let Mask::Burn { gone, .. } = frame.mask {
                    flames.draw(gone, time);
                }
            }
            Self::Smoke(smoke) => smoke.draw(frame.shown),
            Self::Lamp(lamp) => return lamp.draw(1.0 - frame.shown),
            Self::BlackHole(hole) => hole.draw(1.0 - frame.shown, time),
        }
        false
    }

    /// Follows the space to `rect`, where its window now ends up. Returns
    /// false when the overlay must be made again for it (another size).
    pub(crate) fn follow(&mut self, rect: Rect) -> bool {
        match self {
            Self::Flames(flames) => flames.follow(rect),
            Self::GpuFlames(flames) => flames.follow(rect),
            Self::Smoke(smoke) => smoke.follow(rect),
            Self::Lamp(lamp) => lamp.follow(rect),
            Self::BlackHole(hole) => hole.follow(rect),
        }
    }
}

/// Keeps a finished replacement overlay above its space for a few compositions
/// while `Windows.UI.Composition` commits the live shown or resized surface.
pub(crate) struct HandoffOverlay {
    _overlay: Overlay,
    frames_left: u8,
    _frames: crate::win32::frame_clock::Subscription,
}

impl HandoffOverlay {
    pub(crate) fn new(owner: HWND, overlay: Overlay, frames_left: u8) -> Self {
        Self {
            _overlay: overlay,
            frames_left,
            _frames: crate::win32::frame_clock::Subscription::new(owner),
        }
    }

    /// Advances one composition refresh; returns `true` when this overlay may
    /// be dropped.
    pub(crate) fn tick(&mut self) -> bool {
        self.frames_left = self.frames_left.saturating_sub(1);
        self.frames_left == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use plinth_core::animation::EFFECTS;

    #[test]
    fn only_overlay_effects_report_an_overlay_kind() {
        for spec in EFFECTS {
            let expected = match spec.effect {
                Effect::Burn => Some(OverlayKind::Flames),
                Effect::Smoke => Some(OverlayKind::Smoke),
                Effect::MagicLamp => Some(OverlayKind::Lamp),
                Effect::BlackHole => Some(OverlayKind::BlackHole),
                _ => None,
            };
            assert_eq!(kind_for(spec.effect), expected, "{:?}", spec.effect);
        }
    }
}
