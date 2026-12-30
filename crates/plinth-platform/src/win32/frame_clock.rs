//! The clock space animations run on: one `messages::FRAME` per display
//! refresh to every animating window (ROADMAP D12).
//!
//! Frames used to come from a 15 ms `WM_TIMER`, which Windows rounds to its
//! 15.6 ms tick. That drifts against a 60 Hz refresh, so now and then two
//! frames landed in one refresh and one was never seen, or none landed and
//! one showed twice: every animation stuttered, Roll most of all (seen
//! 2026-10-19). A thread now waits on DWM's composition (`DwmFlush`) while
//! any window animates, and posts each one a frame right after it, so every
//! refresh gets exactly one.
//! https://learn.microsoft.com/en-us/windows/win32/api/dwmapi/nf-dwmapi-dwmflush
//!
//! Frames go out in rounds: a new round only once every window has finished
//! the last. A composition space's drawing reaches the screen only when the
//! compositor commits, and it commits only when the UI thread's queue runs
//! dry. Each window used to get its next frame as soon as it began handling
//! the last, so when a round took longer than a refresh (several spaces
//! burning at once) a frame always waited in the queue: the spaces froze
//! mid-burn while their flames, on layered windows that need no commit, rose
//! on (seen 2026-11-18). Waiting for the whole round leaves the queue empty
//! until the next composition, every round.

use std::mem::size_of;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::Graphics::Gdi::{
    DEVMODEW, ENUM_CURRENT_SETTINGS, EnumDisplayMonitors, EnumDisplaySettingsW, GetMonitorInfoW,
    HDC, HMONITOR, MONITORINFOEXW,
};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;
use windows::core::{BOOL, PCWSTR};

use crate::win32::messages;

const DEFAULT_REFRESH_HZ: u32 = 60;
const MIN_REFRESH_HZ: u32 = 30;
const MAX_REFRESH_HZ: u32 = 500;
/// An unblocked `DwmFlush` (nothing dirty to compose) returns within a couple
/// hundred microseconds; even a 500 Hz display has a 2,000 µs refresh period.
const MIN_VBLANK_WAIT: Duration = Duration::from_micros(500);

// Process state: the animating windows and whether the frame thread runs. The
// thread reads it after every composition and the UI thread on every change;
// it lives for the process.
static CLOCK: Mutex<Clock> = Mutex::new(Clock {
    windows: Subscribers::new(),
    running: false,
});

struct Clock {
    windows: Subscribers,
    running: bool,
}

fn clock() -> MutexGuard<'static, Clock> {
    // The state stays consistent at every unlock, so a panic elsewhere while
    // it was held leaves nothing half done.
    CLOCK.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether any window is playing an animation now. The frame thread shares
/// this lock, so it is taken for the read alone and released at once.
pub(crate) fn any_animating() -> bool {
    !clock().windows.is_empty()
}

/// A window's frames: it gets one after every composition while any
/// subscription to it lives. A window may hold several, so one reason to
/// animate ending does not stop another; the frames stop when the last one
/// is dropped, however it ends, the window's destruction included.
#[derive(Debug)]
pub(crate) struct Subscription(WindowKey);

impl Subscription {
    pub(crate) fn new(window: HWND) -> Self {
        let key = WindowKey::of(window);
        let mut clock = clock();
        clock.windows.add(key);
        if !clock.running {
            clock.running = true;
            if let Err(error) = thread::Builder::new().name("frame clock".into()).spawn(run) {
                clock.running = false;
                tracing::warn!(%error, "the frame clock did not start; animations will not move");
            }
        }
        Self(key)
    }
}

impl Drop for Subscription {
    /// The thread ends once no window is left.
    fn drop(&mut self) {
        clock().windows.remove(self.0);
    }
}

/// Handles `window`'s frame with `draw`, and only then marks it handled, so
/// the next round waits for the work and not just its start.
pub(crate) fn handle(window: HWND, draw: impl FnOnce()) {
    draw();
    clock().windows.delivered(WindowKey::of(window));
}

/// A window's handle as a plain value, which the clock's thread can hold:
/// `HWND` is a pointer, so it is not `Send`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct WindowKey(isize);

impl WindowKey {
    fn of(window: HWND) -> Self {
        Self(window.0 as isize)
    }

    fn window(self) -> HWND {
        HWND(self.0 as *mut core::ffi::c_void)
    }
}

fn run() {
    let refresh = display_refresh_interval();
    let mut last_tick = Instant::now();
    let mut due = Vec::new();
    loop {
        wait_for_composition(&mut last_tick, refresh);
        if !clock().after_composition(&mut due) {
            return;
        }
        for &key in &due {
            // SAFETY: posting copies two plain values into the window's
            // queue; a window that is gone makes it fail, nothing more.
            let posted =
                unsafe { PostMessageW(Some(key.window()), messages::FRAME, WPARAM(0), LPARAM(0)) };
            if posted.is_err() {
                clock().windows.undeliverable(key);
            }
        }
    }
}

impl Clock {
    /// What the thread does after a composition: fills `due` with the
    /// windows owed a frame and goes on, or, with no window left, stops.
    fn after_composition(&mut self, due: &mut Vec<WindowKey>) -> bool {
        if self.windows.is_empty() {
            self.running = false;
            return false;
        }
        self.windows.take_due(due);
        true
    }
}

fn wait_for_composition(last_tick: &mut Instant, refresh: Duration) {
    let start = Instant::now();
    // SAFETY: takes no arguments; it only blocks this thread.
    let waited = unsafe { DwmFlush() }.is_ok();
    let now = Instant::now();
    let elapsed = now.saturating_duration_since(start);
    let since_last = now.saturating_duration_since(*last_tick);
    if let Some(rest) = rest_after(waited, elapsed, since_last, refresh) {
        if !rest.is_zero() {
            thread::sleep(rest);
        }
        *last_tick = Instant::now();
    } else {
        *last_tick = now;
    }
}

/// Extra wait needed after `DwmFlush` returned (`waited`) in `elapsed`,
/// `since_last` after the previous tick on a display of period `refresh`:
/// `None` when `DwmFlush` waited for a composition, else the remainder of
/// `refresh` so the thread paces at the display's rate without spinning.
fn rest_after(
    waited: bool,
    elapsed: Duration,
    since_last: Duration,
    refresh: Duration,
) -> Option<Duration> {
    if waited && (elapsed >= MIN_VBLANK_WAIT || since_last >= refresh / 2) {
        None
    } else {
        Some(refresh.saturating_sub(since_last))
    }
}

fn refresh_interval_for_hz(hz: u32) -> Duration {
    let clamped = if hz <= 1 {
        DEFAULT_REFRESH_HZ
    } else {
        hz.clamp(MIN_REFRESH_HZ, MAX_REFRESH_HZ)
    };
    Duration::from_nanos(1_000_000_000 / u64::from(clamped))
}

/// Refresh period of the fastest active display so fallback waits match high
/// refresh panels (120/144/240 Hz) instead of throttling to 60 Hz.
fn display_refresh_interval() -> Duration {
    unsafe extern "system" fn visit(
        monitor: HMONITOR,
        _hdc: HDC,
        _clip: *mut RECT,
        data: LPARAM,
    ) -> BOOL {
        // SAFETY: `data` points to `max_hz` on the caller's stack for the
        // synchronous `EnumDisplayMonitors` call; `info` and `mode` are plain
        // initialized structs with `cbSize`/`dmSize` set.
        unsafe {
            let max_hz = &mut *(data.0 as *mut u32);
            let mut info = MONITORINFOEXW::default();
            info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
            if GetMonitorInfoW(monitor, (&mut info as *mut MONITORINFOEXW).cast()).as_bool() {
                let mut mode = DEVMODEW {
                    dmSize: size_of::<DEVMODEW>() as u16,
                    ..DEVMODEW::default()
                };
                if EnumDisplaySettingsW(
                    PCWSTR(info.szDevice.as_ptr()),
                    ENUM_CURRENT_SETTINGS,
                    &mut mode,
                )
                .as_bool()
                {
                    *max_hz = (*max_hz).max(mode.dmDisplayFrequency);
                }
            }
        }
        BOOL(1)
    }

    let mut max_hz = 0u32;
    // SAFETY: `visit` writes only to `max_hz`, which outlives the call.
    unsafe {
        let _ = EnumDisplayMonitors(
            None,
            None,
            Some(visit),
            LPARAM(&mut max_hz as *mut u32 as isize),
        );
        if max_hz <= 1 {
            let mut mode = DEVMODEW {
                dmSize: size_of::<DEVMODEW>() as u16,
                ..DEVMODEW::default()
            };
            if EnumDisplaySettingsW(PCWSTR::null(), ENUM_CURRENT_SETTINGS, &mut mode).as_bool() {
                max_hz = mode.dmDisplayFrequency;
            }
        }
    }
    refresh_interval_for_hz(max_hz)
}

/// The animating windows, each with how many subscriptions it holds and
/// whether a frame sent to it is still unhandled. A window gets one frame per
/// round, not a backlog of them, however many subscriptions it has, and no
/// round starts while any frame of the last is unhandled.
#[derive(Debug, Default)]
struct Subscribers {
    entries: Vec<Entry>,
}

#[derive(Debug)]
struct Entry {
    window: WindowKey,
    subscriptions: u32,
    waiting: bool,
}

impl Subscribers {
    const fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    fn add(&mut self, window: WindowKey) {
        if let Some(entry) = self.entry(window) {
            entry.subscriptions += 1;
        } else {
            self.entries.push(Entry {
                window,
                subscriptions: 1,
                waiting: false,
            });
        }
    }

    /// Drops one subscription. The window leaves at its last one.
    fn remove(&mut self, window: WindowKey) {
        let Some(index) = self.index(window) else {
            return;
        };
        let entry = &mut self.entries[index];
        entry.subscriptions -= 1;
        if entry.subscriptions == 0 {
            self.entries.remove(index);
        }
    }

    fn delivered(&mut self, window: WindowKey) {
        if let Some(entry) = self.entry(window) {
            entry.waiting = false;
        }
    }

    /// A frame could not be posted to `window`, which is gone: it no longer
    /// holds up the round, and drops a subscription.
    fn undeliverable(&mut self, window: WindowKey) {
        self.delivered(window);
        self.remove(window);
    }

    fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Fills `due` with the next round, every window, and marks them
    /// waiting; or leaves it empty while any window has not finished the
    /// last round.
    fn take_due(&mut self, due: &mut Vec<WindowKey>) {
        due.clear();
        if self.entries.iter().any(|entry| entry.waiting) {
            return;
        }
        for entry in &mut self.entries {
            entry.waiting = true;
            due.push(entry.window);
        }
    }

    fn index(&self, window: WindowKey) -> Option<usize> {
        self.entries.iter().position(|entry| entry.window == window)
    }

    fn entry(&mut self, window: WindowKey) -> Option<&mut Entry> {
        let index = self.index(window)?;
        self.entries.get_mut(index)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ONE: WindowKey = WindowKey(1);
    const TWO: WindowKey = WindowKey(2);

    fn due(windows: &mut Subscribers) -> Vec<WindowKey> {
        let mut due = Vec::new();
        windows.take_due(&mut due);
        due
    }

    #[test]
    fn a_round_waits_for_every_window_to_finish_the_last() {
        let mut windows = Subscribers::new();
        windows.add(ONE);
        windows.add(TWO);
        assert_eq!(due(&mut windows), [ONE, TWO]);
        windows.delivered(TWO);
        assert!(
            due(&mut windows).is_empty(),
            "1 has not handled its frame yet, so the queue may not run dry"
        );
        windows.delivered(ONE);
        assert_eq!(due(&mut windows), [ONE, TWO]);
    }

    #[test]
    fn a_window_joining_mid_round_waits_for_the_next() {
        let mut windows = Subscribers::new();
        windows.add(ONE);
        assert_eq!(due(&mut windows), [ONE]);
        windows.add(TWO);
        assert!(due(&mut windows).is_empty());
        windows.delivered(ONE);
        assert_eq!(due(&mut windows), [ONE, TWO]);
    }

    #[test]
    fn a_window_that_cannot_be_posted_to_does_not_hold_up_the_round() {
        let mut windows = Subscribers::new();
        windows.add(ONE);
        windows.add(ONE);
        windows.add(TWO);
        assert_eq!(due(&mut windows), [ONE, TWO]);
        windows.undeliverable(ONE);
        windows.delivered(TWO);
        assert_eq!(due(&mut windows), [ONE, TWO], "1 kept a subscription");
    }

    #[test]
    fn a_window_stays_while_any_subscription_lives() {
        let mut windows = Subscribers::new();
        windows.add(ONE);
        windows.add(ONE);
        assert_eq!(due(&mut windows), [ONE]);
        windows.remove(ONE);
        assert!(!windows.is_empty(), "one subscription is left");
        windows.delivered(ONE);
        assert_eq!(due(&mut windows), [ONE], "it is listed once per frame");
        windows.remove(ONE);
        assert!(windows.is_empty());
        windows.delivered(ONE);
        assert!(due(&mut windows).is_empty());
    }

    #[test]
    fn the_thread_stops_once_no_window_is_left() {
        let mut clock = Clock {
            windows: Subscribers::new(),
            running: true,
        };
        let mut due = Vec::new();
        clock.windows.add(ONE);
        assert!(clock.after_composition(&mut due));
        assert_eq!(due, [ONE]);
        clock.windows.remove(ONE);
        assert!(!clock.after_composition(&mut due));
        assert!(!clock.running, "a new subscription starts a new thread");
    }

    #[test]
    fn refresh_interval_handles_fallback_and_high_refresh_rates() {
        assert_eq!(refresh_interval_for_hz(0), refresh_interval_for_hz(60));
        assert_eq!(refresh_interval_for_hz(1), refresh_interval_for_hz(60));
        assert_eq!(
            refresh_interval_for_hz(144),
            Duration::from_nanos(1_000_000_000 / 144)
        );
        assert_eq!(
            refresh_interval_for_hz(240),
            Duration::from_nanos(1_000_000_000 / 240)
        );
        assert_eq!(refresh_interval_for_hz(1000), refresh_interval_for_hz(500));
    }

    #[test]
    fn the_thread_rests_out_a_refresh_only_when_dwm_did_not_wait() {
        for hz in [60, 144, 240] {
            let refresh = refresh_interval_for_hz(hz);
            // Any real vblank wait (>= 500 µs, including < 4 ms on 144/240 Hz) needs no sleep.
            let vblank_wait = Duration::from_millis(2);
            assert_eq!(rest_after(true, vblank_wait, vblank_wait, refresh), None);

            // Even a 200 µs DwmFlush wait after frame work filled the refresh needs no sleep.
            let tiny_wait = Duration::from_micros(200);
            assert_eq!(rest_after(true, tiny_wait, refresh, refresh), None);

            // Immediate no-op return right after the previous tick rests for the remainder of `refresh`.
            let early = Duration::from_micros(100);
            assert_eq!(
                rest_after(true, early, early, refresh),
                Some(refresh - early)
            );
            assert_eq!(
                rest_after(false, early, early, refresh),
                Some(refresh - early)
            );
            assert_eq!(
                rest_after(
                    false,
                    Duration::from_millis(40),
                    Duration::from_millis(40),
                    refresh
                ),
                Some(Duration::ZERO)
            );
        }
    }
}
