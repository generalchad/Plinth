//! Pure request queue and generation tracking for off-thread icon-picker
//! glyph rendering (ROADMAP D16).

use std::collections::{HashSet, VecDeque};

use plinth_core::Glyph;
use plinth_core::theme::Color;

use crate::render::Icon;

/// One glyph rasterization request for the icon picker worker thread.
#[derive(Debug, Clone)]
pub(super) struct GlyphJob {
    pub(super) generation: u64,
    pub(super) key: String,
    pub(super) glyph: Glyph,
    pub(super) size: i32,
    pub(super) color: Color,
}

/// One finished glyph rasterization from the icon picker worker thread.
#[derive(Debug)]
pub(super) struct GlyphResult {
    pub(super) generation: u64,
    pub(super) key: String,
    pub(super) icon: Option<Icon>,
    pub(super) elapsed_us: u128,
}

/// Coordinates requested, in-flight, and finished glyph jobs across the UI
/// thread and the picker worker thread. Stale generations (from a search or
/// set switch) are discarded without stalling the UI.
#[derive(Debug, Default)]
pub(super) struct PickerQueue {
    generation: u64,
    pending: VecDeque<GlyphJob>,
    pending_keys: HashSet<String>,
    in_flight: HashSet<String>,
    finished: Vec<GlyphResult>,
    reported: bool,
    closed: bool,
}

impl PickerQueue {
    pub(super) fn new() -> Self {
        Self::default()
    }

    /// Advances the generation and drops queued and finished work for earlier
    /// searches or sets.
    pub(super) fn bump_generation(&mut self) -> u64 {
        self.generation += 1;
        self.pending.clear();
        self.pending_keys.clear();
        self.in_flight.clear();
        self.finished.clear();
        self.reported = false;
        self.generation
    }

    /// Replaces the pending cache-hint range with `jobs` for `generation`,
    /// dropping rows that scrolled out of view while skipping keys already in
    /// flight.
    pub(super) fn set_hint(&mut self, generation: u64, jobs: Vec<GlyphJob>) {
        if self.closed || generation != self.generation {
            return;
        }
        self.pending.clear();
        self.pending_keys.clear();
        for job in jobs {
            if job.generation != self.generation {
                continue;
            }
            if self.in_flight.contains(&job.key) || !self.pending_keys.insert(job.key.clone()) {
                continue;
            }
            self.pending.push_back(job);
        }
    }

    /// Prioritizes a currently painted row at the front of the queue so
    /// visible cells fill in ahead of prefetched neighbors.
    pub(super) fn enqueue_visible(&mut self, job: GlyphJob) {
        if self.closed || job.generation != self.generation {
            return;
        }
        if self.in_flight.contains(&job.key) || !self.pending_keys.insert(job.key.clone()) {
            return;
        }
        self.pending.push_front(job);
    }

    /// Takes the next job for the worker thread, or `None` when empty or
    /// closed.
    pub(super) fn pop(&mut self) -> Option<GlyphJob> {
        if self.closed {
            return None;
        }
        let job = self.pending.pop_front()?;
        self.pending_keys.remove(&job.key);
        self.in_flight.insert(job.key.clone());
        Some(job)
    }

    /// Records a finished glyph. Returns `true` when the worker should notify
    /// the picker window (never `true` after `close` or for a stale
    /// generation).
    pub(super) fn complete(&mut self, result: GlyphResult, batch_due: bool) -> bool {
        if result.generation == self.generation {
            self.in_flight.remove(&result.key);
        }
        if self.closed || result.generation != self.generation {
            return false;
        }
        self.finished.push(result);
        if !self.reported && (self.pending.is_empty() || batch_due) {
            self.reported = true;
            true
        } else {
            false
        }
    }

    /// Drains all finished results matching `generation` and allows the next
    /// completion batch to post a notification.
    pub(super) fn take_finished(&mut self, generation: u64) -> Vec<GlyphResult> {
        self.reported = false;
        if generation != self.generation {
            self.finished.clear();
            return Vec::new();
        }
        std::mem::take(&mut self.finished)
    }

    /// Marks the queue closed so the worker stops popping and never posts to
    /// a destroyed window.
    pub(super) fn close(&mut self) {
        self.closed = true;
        self.pending.clear();
        self.pending_keys.clear();
        self.in_flight.clear();
        self.finished.clear();
    }

    pub(super) fn is_closed(&self) -> bool {
        self.closed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn job(generation: u64, name: &str) -> GlyphJob {
        GlyphJob {
            generation,
            key: format!("fluent:{name}"),
            glyph: Glyph {
                key: format!("fluent:{name}"),
                body: String::new(),
                width: 20,
                height: 20,
            },
            size: 32,
            color: Color::rgb(255, 255, 255),
        }
    }

    fn done(generation: u64, name: &str) -> GlyphResult {
        GlyphResult {
            generation,
            key: format!("fluent:{name}"),
            icon: Some(Icon::new(1, 1, Box::new([0, 0, 0, 255]))),
            elapsed_us: 100,
        }
    }

    #[test]
    fn generation_bump_drops_queued_and_stale_in_flight_work() {
        let mut queue = PickerQueue::new();
        let g0 = 0;
        queue.enqueue_visible(job(g0, "old-a"));
        queue.enqueue_visible(job(g0, "old-b"));
        let popped = queue.pop().expect("popped old-b");
        assert_eq!(popped.key, "fluent:old-b");

        let g1 = queue.bump_generation();
        assert_eq!(g1, 1);
        assert!(queue.pop().is_none(), "old queued work was cleared");
        // Stale completion does not notify or enter finished results.
        assert!(!queue.complete(done(g0, "old-b"), true));
        assert!(queue.take_finished(g1).is_empty());

        // Stale hint/enqueue requests are ignored.
        queue.set_hint(g0, vec![job(g0, "stale")]);
        queue.enqueue_visible(job(g0, "stale-2"));
        assert!(queue.pop().is_none());
    }

    #[test]
    fn set_hint_drops_scrolled_out_rows_and_skips_in_flight_keys() {
        let mut queue = PickerQueue::new();
        queue.set_hint(0, vec![job(0, "a"), job(0, "b"), job(0, "c")]);
        assert_eq!(queue.pop().unwrap().key, "fluent:a");

        // Replace hint: "b" scrolled out, "a" is already in flight, "d" is new.
        queue.set_hint(0, vec![job(0, "a"), job(0, "c"), job(0, "d"), job(0, "d")]);
        assert_eq!(queue.pop().unwrap().key, "fluent:c");
        assert_eq!(queue.pop().unwrap().key, "fluent:d");
        assert!(queue.pop().is_none());
    }

    #[test]
    fn enqueue_visible_prioritizes_and_deduplicates() {
        let mut queue = PickerQueue::new();
        queue.set_hint(0, vec![job(0, "hint-1"), job(0, "hint-2")]);
        queue.enqueue_visible(job(0, "vis-1"));
        queue.enqueue_visible(job(0, "vis-1"));
        queue.enqueue_visible(job(0, "vis-2"));
        assert_eq!(queue.pop().unwrap().key, "fluent:vis-2");
        assert_eq!(queue.pop().unwrap().key, "fluent:vis-1");
        assert_eq!(queue.pop().unwrap().key, "fluent:hint-1");
        assert_eq!(queue.pop().unwrap().key, "fluent:hint-2");
        assert!(queue.pop().is_none());
    }

    #[test]
    fn batch_notifications_coalesce_until_take_finished() {
        let mut queue = PickerQueue::new();
        queue.set_hint(0, vec![job(0, "a"), job(0, "b"), job(0, "c")]);
        let _ = queue.pop();
        let _ = queue.pop();
        let _ = queue.pop();

        // Pending is empty, so first completion notifies; second waits until drained.
        assert!(queue.complete(done(0, "a"), false));
        assert!(!queue.complete(done(0, "b"), true));
        let first_batch = queue.take_finished(0);
        assert_eq!(first_batch.len(), 2);

        // After draining, the next completion may notify again.
        assert!(queue.complete(done(0, "c"), false));
        assert_eq!(queue.take_finished(0).len(), 1);
    }

    #[test]
    fn close_halts_popping_and_blocks_notifications() {
        let mut queue = PickerQueue::new();
        queue.set_hint(0, vec![job(0, "a"), job(0, "b")]);
        let _ = queue.pop();
        queue.close();
        assert!(queue.is_closed());
        assert!(queue.pop().is_none());
        assert!(!queue.complete(done(0, "a"), true));
        assert!(queue.take_finished(0).is_empty());
    }
}
