//! Pure detector for a rapid horizontal shake gesture during a title-bar drag.

use std::time::{Duration, Instant};

use plinth_core::geometry::Point;

const SHAKE_WINDOW: Duration = Duration::from_millis(650);
const SHAKE_LEG_MIN_PX: i32 = 24;
const SHAKE_REVERSALS: usize = 3;

/// Tracks horizontal direction reversals during a `Drag::Space` gesture and
/// fires once per drag when the user shakes a space to tidy its items.
#[derive(Debug, Default)]
pub(in crate::app) struct ShakeDetector {
    anchor_x: Option<i32>,
    dir: i8,
    reversals: Vec<Instant>,
    triggered: bool,
}

impl ShakeDetector {
    pub(in crate::app) fn reset(&mut self) {
        self.anchor_x = None;
        self.dir = 0;
        self.reversals.clear();
        self.triggered = false;
    }

    pub(in crate::app) fn feed(&mut self, point: Point, now: Instant) -> bool {
        if self.triggered {
            return false;
        }
        let Some(anchor_x) = self.anchor_x else {
            self.anchor_x = Some(point.x);
            return false;
        };
        let dx = point.x - anchor_x;
        if self.dir == 0 {
            if dx.abs() >= SHAKE_LEG_MIN_PX {
                self.dir = if dx > 0 { 1 } else { -1 };
                self.anchor_x = Some(point.x);
            }
            return false;
        }
        let extending =
            (self.dir > 0 && point.x > anchor_x) || (self.dir < 0 && point.x < anchor_x);
        if extending {
            self.anchor_x = Some(point.x);
            return false;
        }
        let reversed_far = (self.dir > 0 && anchor_x - point.x >= SHAKE_LEG_MIN_PX)
            || (self.dir < 0 && point.x - anchor_x >= SHAKE_LEG_MIN_PX);
        if !reversed_far {
            return false;
        }
        self.dir = -self.dir;
        self.anchor_x = Some(point.x);
        self.reversals.push(now);
        self.reversals
            .retain(|&at| now.saturating_duration_since(at) <= SHAKE_WINDOW);
        if self.reversals.len() >= SHAKE_REVERSALS {
            self.triggered = true;
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pt(x: i32, y: i32) -> Point {
        Point::new(x, y)
    }

    #[test]
    fn rapid_horizontal_shake_triggers_once_until_reset() {
        let mut detector = ShakeDetector::default();
        let t0 = Instant::now();
        let at = |ms: u64| t0 + Duration::from_millis(ms);

        assert!(!detector.feed(pt(100, 50), at(0)));
        assert!(!detector.feed(pt(140, 52), at(60))); // initial leg right
        assert!(!detector.feed(pt(100, 48), at(140))); // reversal 1 left
        assert!(!detector.feed(pt(140, 50), at(220))); // reversal 2 right
        assert!(detector.feed(pt(100, 51), at(300))); // reversal 3 left -> fire!
        // Further shaking in the same drag does not re-fire.
        assert!(!detector.feed(pt(140, 50), at(360)));
        assert!(!detector.feed(pt(100, 50), at(420)));

        // Reset allows a fresh gesture to fire again.
        detector.reset();
        assert!(!detector.feed(pt(100, 50), at(500)));
        assert!(!detector.feed(pt(60, 50), at(560)));
        assert!(!detector.feed(pt(100, 50), at(620)));
        assert!(!detector.feed(pt(60, 50), at(680)));
        assert!(detector.feed(pt(100, 50), at(740)));
    }

    #[test]
    fn straight_jitter_slow_and_vertical_drags_never_trigger() {
        let t0 = Instant::now();
        let at = |ms: u64| t0 + Duration::from_millis(ms);

        // Straight drag.
        let mut straight = ShakeDetector::default();
        for step in 0..10 {
            assert!(!straight.feed(pt(step * 40, 0), at(step as u64 * 40)));
        }

        // Tiny horizontal jitter under threshold.
        let mut jitter = ShakeDetector::default();
        for step in 0..10 {
            let x = if step % 2 == 0 { 100 } else { 115 };
            assert!(!jitter.feed(pt(x, 0), at(step * 40)));
        }

        // Slow reversals past the window.
        let mut slow = ShakeDetector::default();
        assert!(!slow.feed(pt(100, 0), at(0)));
        assert!(!slow.feed(pt(150, 0), at(100)));
        assert!(!slow.feed(pt(100, 0), at(200)));
        assert!(!slow.feed(pt(150, 0), at(1_000)));
        assert!(!slow.feed(pt(100, 0), at(1_800)));

        // Vertical drag only.
        let mut vertical = ShakeDetector::default();
        for step in 0..10 {
            let y = if step % 2 == 0 { 0 } else { 80 };
            assert!(!vertical.feed(pt(100, y), at(step * 40)));
        }
    }
}
