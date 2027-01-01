//! Floating page switcher bar, animated per-monitor page transitions, and
//! optional empty-desktop swipe/tilt gestures (ROADMAP F-12, D40).

use std::time::{Duration, Instant};

use plinth_config::PageTransition;
use plinth_core::animation::{Edge, Effect as AnimationEffect};
use plinth_core::geometry::Point;
use plinth_core::{Backdrop, MonitorId};
use plinth_platform::{PageBar, PageBarAction, PageBarItem, Play, Ui, Way, work_area_at};

use super::animation::AnimationTweak;
use super::effect::Effect;
use super::{App, Surface, Timer, WHEEL_DELTA};
use crate::scene::space_style;

/// How long the floating page switcher bar stays up after a switch unless the
/// pointer hovers it.
pub(super) const PAGE_BAR_MS: u32 = 2_500;
/// Minimum tint alpha so switcher labels stay legible over bright wallpaper.
const PAGE_BAR_MIN_TINT_ALPHA: u8 = 180;
/// Base duration for Fade and Fly page transitions.
const PAGE_TRANSITION_MS: u64 = 220;
/// Cooldown between consecutive tilt-wheel page steps.
const TILT_COOLDOWN: Duration = Duration::from_millis(220);
/// Minimum horizontal drag distance (96-DPI pixels) for a swipe gesture.
const SWIPE_MIN_PX: i32 = 80;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct DesktopSwipe {
    origin: Point,
    triggered: bool,
}

/// Session-only state for page-switching gestures and the floating bar.
#[derive(Debug, Default)]
pub(super) struct PageGestureState {
    pub(super) bar_monitor: Option<MonitorId>,
    tilt_accum: i32,
    last_tilt: Option<Instant>,
    swipe: Option<DesktopSwipe>,
}

impl PageGestureState {
    /// Accumulates horizontal wheel `delta` and returns `+1` (next page),
    /// `-1` (previous page), or `0` while below threshold or cooling down.
    pub(super) fn on_tilt(&mut self, delta: i32, now: Instant) -> i32 {
        if delta == 0 {
            return 0;
        }
        if self
            .last_tilt
            .is_some_and(|last| now.saturating_duration_since(last) < TILT_COOLDOWN)
        {
            return 0;
        }
        // Reversing direction clears stale partial notches.
        if (self.tilt_accum > 0 && delta < 0) || (self.tilt_accum < 0 && delta > 0) {
            self.tilt_accum = 0;
        }
        self.tilt_accum += delta;
        if self.tilt_accum.abs() < WHEEL_DELTA {
            return 0;
        }
        let step = if self.tilt_accum > 0 { 1 } else { -1 };
        self.tilt_accum = 0;
        self.last_tilt = Some(now);
        step
    }

    pub(super) fn begin_swipe(&mut self, origin: Point) {
        self.swipe = Some(DesktopSwipe {
            origin,
            triggered: false,
        });
    }

    /// Updates an active swipe drag; emits `(origin, step)` once when
    /// horizontal motion exceeds the scaled threshold and dominates vertical
    /// motion.
    pub(super) fn update_swipe(&mut self, current: Point, scale: f32) -> Option<(Point, i32)> {
        let swipe = self.swipe.as_mut()?;
        if swipe.triggered {
            return None;
        }
        let dx = current.x - swipe.origin.x;
        let dy = current.y - swipe.origin.y;
        let threshold = ((SWIPE_MIN_PX as f32) * scale.max(0.1)).round() as i32;
        if dx.abs() < threshold || dx.abs() < dy.abs().saturating_mul(2) {
            return None;
        }
        swipe.triggered = true;
        // Swiping left advances to the next page; swiping right goes back.
        let step = if dx < 0 { 1 } else { -1 };
        Some((swipe.origin, step))
    }

    pub(super) fn end_swipe(&mut self) -> bool {
        self.swipe.take().is_some()
    }
}

/// Computes `(in_play, out_play)` for a page swap in `direction` (`>= 0`
/// forward/next, `< 0` backward/previous).
pub(super) fn page_transition_plays(
    transition: PageTransition,
    animations_on: bool,
    tweak: AnimationTweak,
    direction: i32,
) -> (Play, Play) {
    if !animations_on || transition == PageTransition::Instant {
        return (Play::instant(Way::In), Play::instant(Way::Out));
    }
    let duration = Duration::from_millis(PAGE_TRANSITION_MS) * tweak.speed.get();
    let (effect, in_edge, out_edge) = match transition {
        PageTransition::Instant => unreachable!(),
        PageTransition::Fade => (AnimationEffect::Fade, Edge::Auto, Edge::Auto),
        PageTransition::Fly if direction >= 0 => (AnimationEffect::Fly, Edge::Right, Edge::Left),
        PageTransition::Fly => (AnimationEffect::Fly, Edge::Left, Edge::Right),
    };
    let in_play = Play {
        effect: plinth_core::animation::PlayEffect::Builtin(effect),
        way: Way::In,
        duration,
        delay: Duration::ZERO,
        detail: plinth_core::animation::DETAIL_DEFAULT,
        edge: in_edge,
        seed: 0,
    };
    let out_play = Play {
        effect: plinth_core::animation::PlayEffect::Builtin(effect),
        way: Way::Out,
        duration,
        delay: Duration::ZERO,
        detail: plinth_core::animation::DETAIL_DEFAULT,
        edge: out_edge,
        seed: 0,
    };
    (in_play, out_play)
}

fn page_bar_timer_effects(hovered: bool) -> Vec<Effect> {
    if hovered {
        Vec::new()
    } else {
        vec![Effect::HidePageBar, Effect::ClearTimer(Timer::PageBar)]
    }
}

impl App {
    pub(super) fn has_multi_page_monitor(&self) -> bool {
        let mut seen: Vec<&Option<MonitorId>> = Vec::new();
        for page in self.config.desktop.pages() {
            if seen.contains(&&page.monitor) {
                return true;
            }
            seen.push(&page.monitor);
        }
        false
    }

    /// Builds the floating switcher bar data for `monitor`, or `None` when
    /// that monitor has fewer than two pages.
    pub(super) fn build_page_bar(&self, monitor: Option<&MonitorId>) -> Option<PageBar> {
        let pages = self.config.desktop.pages_for_monitor(monitor);
        if pages.len() < 2 {
            return None;
        }
        let work_area = monitor
            .and_then(|id| self.monitors.iter().find(|m| m.id == *id))
            .or_else(|| self.monitors.iter().find(|m| m.primary))
            .or_else(|| self.monitors.first())
            .map_or_else(|| work_area_at(Point::ZERO), |m| m.work);
        let mut look = self.config.theme.clone();
        if look.backdrop == Backdrop::Clear {
            look.backdrop = Backdrop::Acrylic;
        }
        let palette = self.surface_palette(Surface::Desktop);
        Some(PageBar {
            work_area,
            pages: pages
                .into_iter()
                .map(|page| PageBarItem {
                    id: page.id,
                    name: page.name.clone(),
                    active: page.active,
                })
                .collect(),
            style: space_style(&look, self.system.dark()),
            tint: palette
                .tint
                .with_alpha(palette.tint.a.max(PAGE_BAR_MIN_TINT_ALPHA)),
            text: palette.title_text,
            active_fill: palette.selected_fill,
            hover: palette.hover_fill,
            border: palette.border,
        })
    }

    pub(super) fn sync_page_swap(&mut self, ui: &mut Ui, direction: i32) {
        let (in_play, out_play) = page_transition_plays(
            self.committed_window().page_transition,
            self.animations_play(),
            self.animation_tweak,
            direction,
        );
        self.sync_groups_with_play(ui, in_play, out_play);
    }

    pub(super) fn show_page_bar(&mut self, ui: &mut Ui, monitor: Option<MonitorId>) {
        self.page_gestures.bar_monitor = monitor.clone();
        if let Some(bar) = self.build_page_bar(monitor.as_ref()) {
            ui.show_page_bar(bar);
        } else {
            ui.hide_page_bar();
        }
    }

    pub(super) fn on_page_bar_timer(&mut self, ui: &mut Ui) {
        let hovered = ui.is_page_bar_hovered();
        self.run(ui, page_bar_timer_effects(hovered));
    }

    pub(super) fn on_page_bar_action(&mut self, ui: &mut Ui, action: PageBarAction) {
        match action {
            PageBarAction::Prev => {
                let monitor = self.page_gestures.bar_monitor.clone();
                let effects = self.step_page_model(monitor.as_ref(), -1);
                self.run(ui, effects);
            }
            PageBarAction::Next => {
                let monitor = self.page_gestures.bar_monitor.clone();
                let effects = self.step_page_model(monitor.as_ref(), 1);
                self.run(ui, effects);
            }
            PageBarAction::Select(id) => self.switch_page(ui, id),
        }
    }

    pub(super) fn on_desktop_page_tilt(&mut self, ui: &mut Ui, at: Point, delta: i32) {
        if !self.committed_window().page_swipe_gesture {
            return;
        }
        let step = self.page_gestures.on_tilt(delta, Instant::now());
        if step != 0 {
            self.step_page_at(ui, at, step);
        }
    }

    pub(super) fn begin_desktop_swipe(&mut self, origin: Point) -> bool {
        if !self.committed_window().page_swipe_gesture || !self.has_multi_page_monitor() {
            return false;
        }
        self.page_gestures.begin_swipe(origin);
        true
    }

    pub(super) fn move_desktop_swipe(&mut self, ui: &mut Ui, current: Point) -> bool {
        if self.page_gestures.swipe.is_none() {
            return false;
        }
        let scale = plinth_platform::layer_dpi();
        if let Some((origin, step)) = self.page_gestures.update_swipe(current, scale) {
            self.step_page_at(ui, origin, step);
        }
        true
    }

    pub(super) fn end_desktop_swipe(&mut self) -> bool {
        self.page_gestures.end_swipe()
    }
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroU32;

    use plinth_config::{Config, ConfigStore};
    use plinth_core::{Command, MonitorInfo, Rect};

    use super::*;

    fn test_app() -> App {
        let store = ConfigStore::with_path("C:/nowhere/plinth.toml");
        App::new(Config::new(), store, false)
    }

    #[test]
    fn page_transition_plays_handles_instant_fade_fly_and_system_switch() {
        use plinth_core::animation::PlayEffect;

        let normal = AnimationTweak::default();
        let (in_p, out_p) = page_transition_plays(PageTransition::Instant, true, normal, 1);
        assert_eq!(in_p.effect, PlayEffect::Builtin(AnimationEffect::None));
        assert_eq!(out_p.effect, PlayEffect::Builtin(AnimationEffect::None));

        let (in_p, out_p) = page_transition_plays(PageTransition::Fly, false, normal, 1);
        assert_eq!(in_p.effect, PlayEffect::Builtin(AnimationEffect::None));
        assert_eq!(out_p.effect, PlayEffect::Builtin(AnimationEffect::None));

        let (in_p, out_p) = page_transition_plays(PageTransition::Fade, true, normal, 1);
        assert_eq!(in_p.effect, PlayEffect::Builtin(AnimationEffect::Fade));
        assert_eq!(out_p.effect, PlayEffect::Builtin(AnimationEffect::Fade));
        assert_eq!(in_p.way, Way::In);
        assert_eq!(out_p.way, Way::Out);

        let (in_fwd, out_fwd) = page_transition_plays(PageTransition::Fly, true, normal, 1);
        assert_eq!((in_fwd.edge, out_fwd.edge), (Edge::Right, Edge::Left));

        let (in_bwd, out_bwd) = page_transition_plays(PageTransition::Fly, true, normal, -1);
        assert_eq!((in_bwd.edge, out_bwd.edge), (Edge::Left, Edge::Right));

        let slow = AnimationTweak {
            speed: NonZeroU32::new(2).unwrap(),
            ignore_windows: false,
        };
        let (in_slow, _) = page_transition_plays(PageTransition::Fade, true, slow, 1);
        assert_eq!(
            in_slow.duration,
            Duration::from_millis(PAGE_TRANSITION_MS * 2)
        );
    }

    #[test]
    fn tilt_accumulates_respects_cooldown_and_resets_on_reversal() {
        let mut state = PageGestureState::default();
        let t0 = Instant::now();
        assert_eq!(state.on_tilt(60, t0), 0);
        assert_eq!(state.on_tilt(-60, t0), 0);
        assert_eq!(state.on_tilt(-60, t0), -1);
        // Immediate follow-up notch is ignored during cooldown.
        assert_eq!(state.on_tilt(-120, t0 + Duration::from_millis(50)), 0);
        assert_eq!(state.on_tilt(120, t0 + TILT_COOLDOWN), 1);
    }

    #[test]
    fn swipe_fires_once_for_horizontal_drag_and_ignores_vertical() {
        let mut state = PageGestureState::default();
        state.begin_swipe(Point::new(200, 200));
        assert_eq!(state.update_swipe(Point::new(240, 200), 1.0), None);
        assert_eq!(state.update_swipe(Point::new(300, 280), 1.0), None);
        assert_eq!(
            state.update_swipe(Point::new(110, 205), 1.0),
            Some((Point::new(200, 200), 1))
        );
        assert_eq!(state.update_swipe(Point::new(10, 205), 1.0), None);
        assert!(state.end_swipe());
        assert!(!state.end_swipe());

        state.begin_swipe(Point::new(200, 200));
        assert_eq!(
            state.update_swipe(Point::new(290, 200), 1.0),
            Some((Point::new(200, 200), -1))
        );
    }

    #[test]
    fn build_page_bar_requires_two_pages_and_upgrades_clear_backdrop() {
        let mut app = test_app();
        let mon = MonitorInfo {
            id: MonitorId::new("mon-a"),
            name: "Primary".into(),
            device_name: r"\\.\DISPLAY1".into(),
            rect: Rect::new(0, 0, 1920, 1080),
            work: Rect::new(0, 0, 1920, 1040),
            dpi: 96,
            primary: true,
        };
        app.monitors = vec![mon.clone()];
        app.config.theme.backdrop = Backdrop::Clear;
        app.config.theme.tint_opacity = 10;
        let bounds = Rect::new(0, 0, 1920, 1080);
        let _ = app.config.desktop.apply(
            Command::CreatePage {
                monitor: Some(mon.id.clone()),
                name: "Work".into(),
            },
            bounds,
        );
        assert!(app.build_page_bar(Some(&mon.id)).is_none());

        let _ = app.config.desktop.apply(
            Command::CreatePage {
                monitor: Some(mon.id.clone()),
                name: "Gaming".into(),
            },
            bounds,
        );
        let bar = app.build_page_bar(Some(&mon.id)).expect("page bar");
        assert_eq!(bar.work_area, mon.work);
        assert_eq!(bar.pages.len(), 2);
        assert_eq!(bar.style.backdrop, Backdrop::Acrylic);
        assert!(bar.tint.a >= PAGE_BAR_MIN_TINT_ALPHA);
    }

    #[test]
    fn page_bar_timer_keeps_bar_open_while_hovered() {
        assert!(page_bar_timer_effects(true).is_empty());
        assert_eq!(
            page_bar_timer_effects(false),
            vec![Effect::HidePageBar, Effect::ClearTimer(Timer::PageBar)]
        );
    }
}
