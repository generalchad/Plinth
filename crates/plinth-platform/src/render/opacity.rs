//! Smooth whole-space hover opacity fade (ROADMAP F-32, D63): eases a space's
//! opacity between its inactive level and full opacity on `frame_clock`.

use std::time::Duration;

use crate::render::math::{lerp, smoothstep};

/// How long a full fade-in toward active opacity takes.
pub(crate) const OPACITY_FADE_IN: Duration = Duration::from_millis(150);
/// How long a full fade-out toward inactive opacity takes.
pub(crate) const OPACITY_FADE_OUT: Duration = Duration::from_millis(250);

/// Converts a percentage (`10..=100`) to a unit opacity (`0.1..=1.0`).
pub(crate) fn percent_to_unit(percent: u8) -> f32 {
    f32::from(percent.clamp(10, 100)) / 100.0
}

/// Whole-space opacity fade between arbitrary unit levels (`0.1..=1.0`).
/// Duration scales proportionally to the distance traveled so reversing
/// mid-fade starts smoothly without jumping.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct OpacityFade {
    from: f32,
    to: f32,
    start: Duration,
}

impl OpacityFade {
    pub(crate) fn at_rest(level: f32) -> Self {
        let level = level.clamp(0.1, 1.0);
        Self {
            from: level,
            to: level,
            start: Duration::ZERO,
        }
    }

    pub(crate) fn level(&self, now: Duration) -> f32 {
        let length = self.length();
        if length.is_zero() {
            return self.to;
        }
        let traveled = now.saturating_sub(self.start).min(length);
        let t = traveled.as_secs_f32() / length.as_secs_f32();
        lerp(self.from, self.to, smoothstep(t))
    }

    pub(crate) fn toward(&mut self, target: f32, now: Duration) {
        self.from = self.level(now);
        self.to = target.clamp(0.1, 1.0);
        self.start = now;
    }

    pub(crate) fn jump(&mut self, target: f32) {
        *self = Self::at_rest(target);
    }

    pub(crate) fn is_done(&self, now: Duration) -> bool {
        now.saturating_sub(self.start) >= self.length()
    }

    fn length(&self) -> Duration {
        let distance = (self.to - self.from).abs();
        if distance < 1e-4 {
            return Duration::ZERO;
        }
        let full = if self.to > self.from {
            OPACITY_FADE_IN
        } else {
            OPACITY_FADE_OUT
        };
        full.mul_f32(distance)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(millis: u64) -> Duration {
        Duration::from_millis(millis)
    }

    #[test]
    fn percent_clamps_to_valid_range() {
        assert_eq!(percent_to_unit(0), 0.1);
        assert_eq!(percent_to_unit(50), 0.5);
        assert_eq!(percent_to_unit(100), 1.0);
        assert_eq!(percent_to_unit(250), 1.0);
    }

    #[test]
    fn fade_eases_monotonically_and_reverses_without_jumping() {
        let mut fade = OpacityFade::at_rest(0.5);
        fade.toward(1.0, Duration::ZERO);
        // Distance 0.5 * 150ms = 75ms.
        let mid = fade.level(ms(37));
        assert!(mid > 0.5 && mid < 1.0);
        assert!(!fade.is_done(ms(37)));
        assert_eq!(fade.level(ms(75)), 1.0);
        assert!(fade.is_done(ms(75)));

        // Reversing mid-flight keeps current level continuous.
        let mut rev = OpacityFade::at_rest(0.5);
        rev.toward(1.0, Duration::ZERO);
        let at_mid = rev.level(ms(37));
        rev.toward(0.5, ms(37));
        assert!((rev.level(ms(37)) - at_mid).abs() < 1e-5);
        assert!(rev.level(ms(60)) < at_mid);
        assert_eq!(rev.level(ms(200)), 0.5);
        assert!(rev.is_done(ms(200)));
    }

    #[test]
    fn jump_switches_immediately_and_is_done() {
        let mut fade = OpacityFade::at_rest(1.0);
        fade.jump(0.35);
        assert_eq!(fade.level(Duration::ZERO), 0.35);
        assert!(fade.is_done(Duration::ZERO));
    }
}
