//! Magic lamp overlay on a layered popup window (ROADMAP D12).

use plinth_core::geometry::{Point, Rect};
use windows::Win32::Foundation::HWND;

use crate::render::d2d::Snapshot;
use crate::render::lamp::{self, LampCanvas, LampEnd, LampJob, LampPyramid, LampSource, LampStyle};
use crate::render::lamp_spans::LampSpans;
use crate::win32::layered_overlay::LayeredOverlay;
use crate::win32::{runtime, space_window, system, tray};

/// Animated Magic lamp overlay holding the space's start snapshot and slicing
/// it onto a click-through layered window across one or two monitors.
pub(crate) struct LampOverlay {
    surface: LayeredOverlay,
    snapshot: Snapshot,
    pyramid: LampPyramid,
    space_rect: Rect,
    overlay_rect: Rect,
    end: LampEnd,
    spans: LampSpans,
}

impl LampOverlay {
    /// Captures a snapshot of `owner` at `space_rect` and builds its overlay.
    pub(crate) fn create(owner: HWND, space_rect: Rect, folded: Option<Rect>) -> Option<Self> {
        let snapshot = space_window::capture_snapshot(owner, space_rect)?;
        let (end, overlay_rect) = resolve_end(space_rect, folded);
        let pyramid = LampPyramid::new(&snapshot.pixels, (snapshot.width, snapshot.height), end);
        let surface = LayeredOverlay::create(owner, overlay_rect)?;
        let spans = LampSpans::new(overlay_rect.height);
        Some(Self {
            surface,
            snapshot,
            pyramid,
            space_rect,
            overlay_rect,
            end,
            spans,
        })
    }

    /// Re-captures the space's scene snapshot if a live scene update arrived
    /// while the animation was running.
    pub(crate) fn refresh_snapshot(&mut self, owner: HWND) {
        if let Some(snapshot) = space_window::capture_snapshot(owner, self.space_rect) {
            self.pyramid = LampPyramid::new(
                &snapshot.pixels,
                (snapshot.width, snapshot.height),
                self.end,
            );
            self.snapshot = snapshot;
        }
    }

    /// Updates `space_rect` if its size is unchanged and it remains inside
    /// `overlay_rect`; returns `false` so a resized or moved-out space rebuilds
    /// the overlay.
    pub(crate) fn follow(&mut self, space_rect: Rect) -> bool {
        if space_rect.width != self.snapshot.width
            || space_rect.height != self.snapshot.height
            || space_rect.x < self.overlay_rect.x
            || space_rect.y < self.overlay_rect.y
            || space_rect.right() > self.overlay_rect.right()
            || space_rect.bottom() > self.overlay_rect.bottom()
        {
            return false;
        }
        self.space_rect = space_rect;
        true
    }

    /// Renders one frame at `gone` (`0.0` = open, `1.0` = collapsed into end).
    pub(crate) fn draw(&mut self, gone: f32) -> bool {
        let (width, height) = self.surface.pixel_size();
        self.spans.begin_frame(height as i32);
        let style = LampStyle {
            title_height: self.snapshot.title_height,
            title_right_keep: self.snapshot.title_right_keep,
            corner_radius: self.snapshot.corner_radius,
        };
        let dst_origin = Point::new(self.overlay_rect.x, self.overlay_rect.y);
        let mut canvas = LampCanvas {
            pixels: self.surface.pixels(),
            origin: dst_origin,
            size: (width as i32, height as i32),
        };
        let src = LampSource {
            pixels: &self.snapshot.pixels,
            size: (self.snapshot.width, self.snapshot.height),
        };
        lamp::paint_lamp_tracked(
            &mut canvas,
            LampJob {
                src,
                pyramid: &self.pyramid,
                progress: gone,
                space_rect: self.space_rect,
                style,
                end: self.end,
            },
            Some(&mut self.spans),
        );
        let dirty = self.spans.reconcile(self.surface.pixels(), width as i32);
        let presented = self.surface.present_rect(dirty);
        self.spans.commit(presented);
        presented
    }
}

fn resolve_end(space_rect: Rect, folded: Option<Rect>) -> (LampEnd, Rect) {
    if let Some(folded_rect) = folded {
        let end = LampEnd::Fold(folded_rect);
        return (end, lamp::lamp_overlay_rect(space_rect, end));
    }
    let center = Point::new(
        space_rect.x + space_rect.width / 2,
        space_rect.y + space_rect.height / 2,
    );
    let space_monitor = system::monitor_rect_at(center);
    let space_work_area = system::work_area_at(center);
    let target_tray = cached_tray_rects();
    let target = lamp::lamp_target(target_tray.0, space_monitor, space_work_area, target_tray.1);
    let end = LampEnd::Fly(target);
    (end, lamp::lamp_overlay_rect(space_rect, end))
}

#[derive(Clone, Copy)]
struct CachedTray {
    at: std::time::Instant,
    controller: isize,
    icon: Option<Rect>,
    notify: Option<Rect>,
}

fn cached_tray_rects() -> (Option<Rect>, Option<Rect>) {
    use std::cell::Cell;
    use std::time::{Duration, Instant};

    const TTL: Duration = Duration::from_millis(250);
    thread_local! {
        static CACHE: Cell<Option<CachedTray>> = const { Cell::new(None) };
    }

    let controller = runtime::controller_window();
    let raw = controller.map_or(0, |hwnd| hwnd.0 as isize);
    let now = Instant::now();
    if let Some(cached) = CACHE.with(Cell::get)
        && cached.controller == raw
        && now.saturating_duration_since(cached.at) < TTL
    {
        return (cached.icon, cached.notify);
    }
    let icon = controller.and_then(tray::icon_rect);
    let notify = tray::primary_notification_rect();
    CACHE.with(|cell| {
        cell.set(Some(CachedTray {
            at: now,
            controller: raw,
            icon,
            notify,
        }))
    });
    (icon, notify)
}
