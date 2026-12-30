//! Per-row painted span tracker for Magic lamp overlays.
//!
//! Tracks the horizontal `[x0, x1)` pixel span written on each canvas row so
//! moving/shrinking frames zero only the vacated pixels instead of re-clearing
//! pixels the current frame immediately overwrites.

use plinth_core::geometry::Rect;

/// Preallocated per-row painted span tables (`(0, 0)` when a row is empty).
pub(crate) struct LampSpans {
    prev: Vec<(i32, i32)>,
    curr: Vec<(i32, i32)>,
}

impl LampSpans {
    pub(crate) fn new(height: i32) -> Self {
        let len = height.max(0) as usize;
        Self {
            prev: vec![(0, 0); len],
            curr: vec![(0, 0); len],
        }
    }

    /// Prepares `curr` for a new frame of `height` rows without allocating once
    /// sized.
    pub(crate) fn begin_frame(&mut self, height: i32) {
        let len = height.max(0) as usize;
        if self.prev.len() != len {
            self.prev.resize(len, (0, 0));
        }
        if self.curr.len() != len {
            self.curr.resize(len, (0, 0));
        }
        self.curr.fill((0, 0));
    }

    /// Records that canvas row `y` painted pixels `[x0, x1)`.
    #[inline(always)]
    pub(crate) fn record(&mut self, y: i32, x0: i32, x1: i32) {
        if x0 >= x1 || y < 0 {
            return;
        }
        let Some(slot) = self.curr.get_mut(y as usize) else {
            return;
        };
        if slot.0 >= slot.1 {
            *slot = (x0, x1);
        } else {
            slot.0 = slot.0.min(x0);
            slot.1 = slot.1.max(x1);
        }
    }

    /// Records rectangular canvas region `rect` as painted on every row it spans.
    pub(crate) fn record_rect(&mut self, rect: Rect) {
        if rect.is_empty() {
            return;
        }
        let x0 = rect.x;
        let x1 = rect.right();
        for y in rect.y..rect.bottom() {
            self.record(y, x0, x1);
        }
    }

    /// Zeroes pixels painted in `prev` that were not painted in `curr`, and
    /// returns the tight 2D dirty bounding box covering both `prev` and `curr`.
    pub(crate) fn reconcile(&self, pixels: &mut [u32], width: i32) -> Option<Rect> {
        if width <= 0 {
            return None;
        }
        let stride = width as usize;
        let max_rows = (pixels.len() / stride)
            .min(self.prev.len())
            .min(self.curr.len());
        let mut min_x = i32::MAX;
        let mut min_y = i32::MAX;
        let mut max_x = i32::MIN;
        let mut max_y = i32::MIN;

        for y in 0..max_rows {
            let (p0, p1) = self.prev[y];
            let (c0, c1) = self.curr[y];
            let p_valid = p0 < p1;
            let c_valid = c0 < c1;
            if !p_valid && !c_valid {
                continue;
            }
            if p_valid {
                let p0c = p0.clamp(0, width);
                let p1c = p1.clamp(0, width);
                if p0c < p1c {
                    let row = y * stride;
                    if !c_valid {
                        pixels[row + p0c as usize..row + p1c as usize].fill(0);
                    } else {
                        let c0c = c0.clamp(0, width);
                        let c1c = c1.clamp(0, width);
                        let left_end = c0c.min(p1c);
                        if p0c < left_end {
                            pixels[row + p0c as usize..row + left_end as usize].fill(0);
                        }
                        let right_start = c1c.max(p0c);
                        if right_start < p1c {
                            pixels[row + right_start as usize..row + p1c as usize].fill(0);
                        }
                    }
                    min_x = min_x.min(p0c);
                    max_x = max_x.max(p1c);
                    min_y = min_y.min(y as i32);
                    max_y = max_y.max(y as i32 + 1);
                }
            }
            if c_valid {
                let c0c = c0.clamp(0, width);
                let c1c = c1.clamp(0, width);
                if c0c < c1c {
                    min_x = min_x.min(c0c);
                    max_x = max_x.max(c1c);
                    min_y = min_y.min(y as i32);
                    max_y = max_y.max(y as i32 + 1);
                }
            }
        }

        if min_x < max_x && min_y < max_y {
            Some(Rect::new(min_x, min_y, max_x - min_x, max_y - min_y))
        } else {
            None
        }
    }

    /// Commits `curr` into `prev` after presentation; if Windows rejected the
    /// upload (`!presented`), retains the union of `prev` and `curr` for retry.
    pub(crate) fn commit(&mut self, presented: bool) {
        if presented {
            std::mem::swap(&mut self.prev, &mut self.curr);
            return;
        }
        for (prev, &curr) in self.prev.iter_mut().zip(&self.curr) {
            if curr.0 >= curr.1 {
                continue;
            }
            if prev.0 >= prev.1 {
                *prev = curr;
            } else {
                prev.0 = prev.0.min(curr.0);
                prev.1 = prev.1.max(curr.1);
            }
        }
    }
}
