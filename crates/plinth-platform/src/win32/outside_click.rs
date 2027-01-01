//! Reports mouse presses outside every space, and empty-desktop double-clicks
//! when Explorer owns the desktop (ROADMAP F-10, D35, D27).
//!
//! Spaces are never activated, so they get no focus-loss message when the
//! user clicks the desktop or another app. A low-level mouse hook is the only
//! way to see those clicks. It runs for every mouse event in the session, so
//! it is installed only while the app asks for it, and it runs on
//! `hook_thread`'s thread, not the UI thread: Windows drops a hook whose
//! thread is slow to answer (LowLevelHooksTimeout). Both outside-click
//! watching and empty-desktop double-click detection share this single
//! `WH_MOUSE_LL` hook (D27). The callback only posts the point to the
//! controller, which does the hit test on the UI thread.
//! https://learn.microsoft.com/en-us/windows/win32/winmsg/lowlevelmouseproc

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::time::{Duration, Instant};

use plinth_core::geometry::Size;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::Variant::{VARIANT, VT_I4};
use windows::Win32::UI::Accessibility::{AccessibleObjectFromPoint, IAccessible};
use windows::Win32::UI::Input::KeyboardAndMouse::GetDoubleClickTime;
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GA_ROOT, GetAncestor, GetClassNameW, GetForegroundWindow, GetSystemMetrics,
    HC_ACTION, MSLLHOOKSTRUCT, PostMessageW, SM_CXDOUBLECLK, SM_CYDOUBLECLK, WM_LBUTTONDOWN,
    WM_MBUTTONDOWN, WM_MOUSEHWHEEL, WM_RBUTTONDOWN, WM_RBUTTONUP, WindowFromPoint,
};

use crate::win32::hook_thread::{self, Hook};
use crate::win32::{desktop_icons, desktop_shell, messages, runtime};

/// Window class of popup menus. Clicking one of Plinth's own menus (such
/// as an item's context menu) must not clear the selection it applies to.
/// https://learn.microsoft.com/en-us/windows/win32/winmsg/about-window-classes#system-classes
const MENU_CLASS: &str = "#32768";

/// MSAA object roles that represent an empty desktop surface (rather than a
/// desktop icon list item).
const ROLE_WINDOW: i32 = 0x09;
const ROLE_CLIENT: i32 = 0x0A;
const ROLE_LIST: i32 = 0x21;

// Process state: the controller window a press is reported to, as the
// handle's value, or 0. A hook procedure gets no context; `watch` sets it,
// and it stays set, since only a held hook reads it.
static CONTROLLER: AtomicIsize = AtomicIsize::new(0);
static WATCH_OUTSIDE: AtomicBool = AtomicBool::new(false);
static WATCH_DESKTOP_DBLCLICK: AtomicBool = AtomicBool::new(false);
static WATCH_DESKTOP_TILT: AtomicBool = AtomicBool::new(false);
static WATCH_DESKTOP_LASSO: AtomicBool = AtomicBool::new(false);

thread_local! {
    // UI-thread state for tracking consecutive empty-desktop left clicks.
    static DETECTOR: RefCell<DoubleClickDetector> = const { RefCell::new(DoubleClickDetector::new()) };
    // UI-thread state for tracking a right-drag lasso on Explorer's desktop.
    static LASSO_TRACKER: RefCell<LassoTracker> = const { RefCell::new(LassoTracker::new()) };
}

fn sync_hook() {
    let wanted = WATCH_OUTSIDE.load(Ordering::SeqCst)
        || WATCH_DESKTOP_DBLCLICK.load(Ordering::SeqCst)
        || WATCH_DESKTOP_TILT.load(Ordering::SeqCst)
        || WATCH_DESKTOP_LASSO.load(Ordering::SeqCst);
    hook_thread::set(Hook::Mouse, wanted);
}

/// Starts or stops reporting presses to `controller`. Idempotent.
pub(crate) fn watch(controller: HWND, enabled: bool) {
    if enabled {
        CONTROLLER.store(controller.0 as isize, Ordering::SeqCst);
    }
    WATCH_OUTSIDE.store(enabled, Ordering::SeqCst);
    sync_hook();
}

/// Starts or stops watching empty-desktop double-clicks for Quick-hide
/// (ROADMAP F-10, D35, D27). Shares the single `Hook::Mouse` with `watch`.
pub(crate) fn watch_desktop_double_click(controller: HWND, enabled: bool) {
    if enabled {
        CONTROLLER.store(controller.0 as isize, Ordering::SeqCst);
    } else {
        DETECTOR.with_borrow_mut(DoubleClickDetector::reset);
    }
    WATCH_DESKTOP_DBLCLICK.store(enabled, Ordering::SeqCst);
    sync_hook();
}

/// Starts or stops watching horizontal mouse wheel / tilt gestures on empty
/// spots of Explorer's desktop (ROADMAP F-12, D40). Shares `Hook::Mouse`.
pub(crate) fn watch_desktop_page_tilt(controller: HWND, enabled: bool) {
    if enabled {
        CONTROLLER.store(controller.0 as isize, Ordering::SeqCst);
    }
    WATCH_DESKTOP_TILT.store(enabled, Ordering::SeqCst);
    sync_hook();
}

/// Starts or stops watching right-drag lassos on empty spots of Explorer's
/// desktop when takeover is off (ROADMAP F-69, D27). Shares `Hook::Mouse`.
pub(crate) fn watch_desktop_lasso(controller: HWND, enabled: bool) {
    if enabled {
        CONTROLLER.store(controller.0 as isize, Ordering::SeqCst);
    } else {
        LASSO_TRACKER.with_borrow_mut(LassoTracker::cancel);
    }
    WATCH_DESKTOP_LASSO.store(enabled, Ordering::SeqCst);
    sync_hook();
}

/// Whether outside clicks are being watched now (the hook is installed).
pub(crate) fn is_watching() -> bool {
    hook_thread::holds(Hook::Mouse)
}

/// Removes the hook if it is installed.
pub(crate) fn stop() {
    WATCH_OUTSIDE.store(false, Ordering::SeqCst);
    WATCH_DESKTOP_DBLCLICK.store(false, Ordering::SeqCst);
    WATCH_DESKTOP_TILT.store(false, Ordering::SeqCst);
    WATCH_DESKTOP_LASSO.store(false, Ordering::SeqCst);
    DETECTOR.with_borrow_mut(DoubleClickDetector::reset);
    LASSO_TRACKER.with_borrow_mut(LassoTracker::cancel);
    hook_thread::set(Hook::Mouse, false);
}

fn pack_desktop_hwheel(point: POINT, delta: i32) -> (WPARAM, LPARAM) {
    let packed = ((point.y as i16 as u16 as u32) << 16) | (point.x as i16 as u16 as u32);
    (
        WPARAM(delta as isize as usize),
        LPARAM(packed as usize as isize),
    )
}

pub(crate) fn unpack_desktop_hwheel(wparam: WPARAM, lparam: LPARAM) -> (POINT, i32) {
    let delta = wparam.0 as isize as i32;
    let packed = lparam.0 as usize as u32;
    let x = (packed & 0xFFFF) as u16 as i16 as i32;
    let y = (packed >> 16) as u16 as i16 as i32;
    (POINT { x, y }, delta)
}

pub(crate) fn is_empty_desktop_tilt(point: POINT) -> bool {
    is_outside(point) && is_desktop(point) && is_empty_desktop_spot(point)
}

/// The hook procedure, which `hook_thread` installs and Windows calls on that
/// thread. Never swallows or delays events.
pub(crate) unsafe extern "system" fn hook_proc(
    code: i32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let msg = wparam.0 as u32;
    let press = matches!(msg, WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN);
    let controller = CONTROLLER.load(Ordering::SeqCst);
    if code == HC_ACTION as i32 && press && controller != 0 {
        // SAFETY: for HC_ACTION, lParam points at the event's MSLLHOOKSTRUCT.
        let point = unsafe { (*(lparam.0 as *const MSLLHOOKSTRUCT)).pt };
        let target = HWND(controller as *mut core::ffi::c_void);
        if WATCH_OUTSIDE.load(Ordering::SeqCst) {
            // SAFETY: posting copies plain values into our controller's queue,
            // from any thread; a window that is gone makes it fail, nothing more.
            unsafe {
                let _ = PostMessageW(
                    Some(target),
                    messages::OUTSIDE_PROBE,
                    WPARAM(point.x as isize as usize),
                    LPARAM(point.y as isize),
                );
            }
        }
        if msg == WM_LBUTTONDOWN && WATCH_DESKTOP_DBLCLICK.load(Ordering::SeqCst) {
            // SAFETY: same plain-value post to the controller window.
            unsafe {
                let _ = PostMessageW(
                    Some(target),
                    messages::DESKTOP_LBUTTON_DOWN,
                    WPARAM(point.x as isize as usize),
                    LPARAM(point.y as isize),
                );
            }
        }
        if msg == WM_RBUTTONDOWN && WATCH_DESKTOP_LASSO.load(Ordering::SeqCst) {
            // SAFETY: same plain-value post to the controller window.
            unsafe {
                let _ = PostMessageW(
                    Some(target),
                    messages::DESKTOP_RBUTTON_DOWN,
                    WPARAM(point.x as isize as usize),
                    LPARAM(point.y as isize),
                );
            }
        }
    } else if code == HC_ACTION as i32
        && msg == WM_RBUTTONUP
        && controller != 0
        && WATCH_DESKTOP_LASSO.load(Ordering::SeqCst)
    {
        // SAFETY: for HC_ACTION, lParam points at the event's MSLLHOOKSTRUCT.
        let point = unsafe { (*(lparam.0 as *const MSLLHOOKSTRUCT)).pt };
        let target = HWND(controller as *mut core::ffi::c_void);
        // SAFETY: same plain-value post to the controller window.
        unsafe {
            let _ = PostMessageW(
                Some(target),
                messages::DESKTOP_RBUTTON_UP,
                WPARAM(point.x as isize as usize),
                LPARAM(point.y as isize),
            );
        }
    } else if code == HC_ACTION as i32
        && msg == WM_MOUSEHWHEEL
        && controller != 0
        && WATCH_DESKTOP_TILT.load(Ordering::SeqCst)
    {
        // SAFETY: for HC_ACTION, lParam points at the event's MSLLHOOKSTRUCT.
        let hook = unsafe { &*(lparam.0 as *const MSLLHOOKSTRUCT) };
        let delta = ((hook.mouseData >> 16) as i16) as i32;
        if delta != 0 {
            let (wp, lp) = pack_desktop_hwheel(hook.pt, delta);
            let target = HWND(controller as *mut core::ffi::c_void);
            // SAFETY: plain-value post to our controller window.
            unsafe {
                let _ = PostMessageW(Some(target), messages::DESKTOP_HWHEEL, wp, lp);
            }
        }
    }
    // SAFETY: passing the event on unchanged, as every hook must.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

/// What a left-button press observed on the mouse hook means for the desktop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DesktopClick {
    /// Not on Explorer's desktop.
    None,
    /// Single click on a desktop icon or empty spot (counts as activity).
    Activity,
    /// Second click of a double-click on an empty spot of the desktop.
    DoubleClick,
}

fn classify_desktop_click(on_desktop: bool, empty_spot: bool, doubled: bool) -> DesktopClick {
    if !on_desktop {
        DesktopClick::None
    } else if empty_spot && doubled {
        DesktopClick::DoubleClick
    } else {
        DesktopClick::Activity
    }
}

/// Handles a left-button press observed on the mouse hook and classifies it
/// for empty-desktop double-click detection and desktop activity tracking.
pub(crate) fn on_desktop_lbutton_down(point: POINT) -> DesktopClick {
    LASSO_TRACKER.with_borrow_mut(LassoTracker::cancel);
    if !is_outside(point) || !is_desktop(point) {
        DETECTOR.with_borrow_mut(DoubleClickDetector::reset);
        return classify_desktop_click(false, false, false);
    }
    if !is_empty_desktop_spot(point) {
        DETECTOR.with_borrow_mut(DoubleClickDetector::reset);
        return classify_desktop_click(true, false, false);
    }
    // SAFETY: plain system-metric queries.
    let (ms, max_dx, max_dy) = unsafe {
        (
            GetDoubleClickTime(),
            (GetSystemMetrics(SM_CXDOUBLECLK) / 2).max(1),
            (GetSystemMetrics(SM_CYDOUBLECLK) / 2).max(1),
        )
    };
    let doubled = DETECTOR.with_borrow_mut(|detector| {
        detector.record(
            point,
            Instant::now(),
            Duration::from_millis(u64::from(ms)),
            max_dx,
            max_dy,
        )
    });
    classify_desktop_click(true, true, doubled)
}

/// Tracks a right-button press on empty Explorer desktop space until release
/// (ROADMAP F-69, D27). Pure so the drag and focus rules are tested without a
/// hook or window.
#[derive(Debug, Default)]
struct LassoTracker {
    origin: Option<POINT>,
}

impl LassoTracker {
    const fn new() -> Self {
        Self { origin: None }
    }

    fn on_press(&mut self, point: POINT, on_empty_desktop: bool) {
        self.origin = on_empty_desktop.then_some(point);
    }

    fn cancel(&mut self) {
        self.origin = None;
    }

    fn on_release(
        &mut self,
        point: POINT,
        desktop_foreground: bool,
        threshold: Size,
    ) -> Option<(POINT, POINT)> {
        let origin = self.origin.take()?;
        if !desktop_foreground {
            return None;
        }
        let dx = (point.x - origin.x).abs();
        let dy = (point.y - origin.y).abs();
        (dx >= threshold.width || dy >= threshold.height).then_some((origin, point))
    }
}

/// Records whether a right press observed on the hook started on an empty spot
/// of Explorer's desktop.
pub(crate) fn on_desktop_rbutton_down(point: POINT) {
    let empty = is_outside(point) && is_desktop(point) && is_empty_desktop_spot(point);
    LASSO_TRACKER.with_borrow_mut(|tracker| tracker.on_press(point, empty));
}

/// Completes a tracked right-drag lasso on Explorer's desktop if the desktop
/// shell still holds the foreground and the drag passed the system threshold.
pub(crate) fn on_desktop_rbutton_up(point: POINT) -> Option<(POINT, POINT)> {
    // SAFETY: plain foreground-window query.
    let foreground = unsafe { GetForegroundWindow() };
    let desktop_foreground =
        !foreground.is_invalid() && desktop_shell::is_desktop_window(foreground);
    let threshold = crate::win32::system::drag_threshold();
    LASSO_TRACKER
        .with_borrow_mut(|tracker| tracker.on_release(point, desktop_foreground, threshold))
}

/// Pure double-click detector that fires once per pair of clicks within the
/// system double-click time and distance, clearing state so a triple-click
/// does not trigger twice.
#[derive(Debug, Default)]
struct DoubleClickDetector {
    last: Option<(POINT, Instant)>,
}

impl DoubleClickDetector {
    const fn new() -> Self {
        Self { last: None }
    }

    fn reset(&mut self) {
        self.last = None;
    }

    fn record(
        &mut self,
        point: POINT,
        now: Instant,
        max_time: Duration,
        max_dx: i32,
        max_dy: i32,
    ) -> bool {
        if let Some((prev, at)) = self.last {
            let elapsed = now.saturating_duration_since(at);
            let dx = (point.x - prev.x).abs();
            let dy = (point.y - prev.y).abs();
            if elapsed <= max_time && dx <= max_dx && dy <= max_dy {
                self.last = None;
                return true;
            }
        }
        self.last = Some((point, now));
        false
    }
}

/// Whether an MSAA hit result represents empty desktop space rather than a
/// desktop icon list item. Fails safe (`false`) on unknown roles or children.
fn is_empty_desktop_accessible(child_id: i32, role: Option<i32>) -> bool {
    child_id == 0 && matches!(role, Some(ROLE_LIST | ROLE_CLIENT | ROLE_WINDOW))
}

fn variant_i4(variant: &VARIANT) -> Option<i32> {
    // SAFETY: only reads `lVal` when the variant tag is `VT_I4`.
    unsafe {
        let inner = &*variant.Anonymous.Anonymous;
        (inner.vt == VT_I4).then_some(inner.Anonymous.lVal)
    }
}

fn is_empty_desktop_spot(point: POINT) -> bool {
    if desktop_icons::is_hidden() {
        return true;
    }
    let mut acc: Option<IAccessible> = None;
    let mut var_child = VARIANT::default();
    // SAFETY: UI-thread MSAA hit-test at `point` into local out-parameters.
    let result = unsafe { AccessibleObjectFromPoint(point, &mut acc, &mut var_child) };
    if result.is_err() {
        return false;
    }
    let Some(acc) = acc else {
        return false;
    };
    let child_id = variant_i4(&var_child).unwrap_or(-1);
    if child_id != 0 {
        return false;
    }
    // SAFETY: `acc` is a live `IAccessible` and `var_child` is initialized.
    let role = unsafe { acc.get_accRole(&var_child) }
        .ok()
        .and_then(|v| variant_i4(&v));
    is_empty_desktop_accessible(child_id, role)
}

/// Whether a press at `point` (screen coordinates) landed outside every
/// space window, the desktop layer, and any popup menu.
pub(crate) fn is_outside(point: POINT) -> bool {
    // SAFETY: plain window queries; the class buffer is sized for the call.
    unsafe {
        let window = WindowFromPoint(point);
        if window.is_invalid() {
            return true;
        }
        // Hosted spaces are children of the desktop, so test the window
        // under the point itself as well as its top-level ancestor. A hosted
        // layer counts too: otherwise its root, the desktop, made the press
        // clear the selection before a Ctrl+click on the layer could add to
        // it, since the posted probe is handled before the click.
        let root = GetAncestor(window, GA_ROOT);
        if runtime::is_surface_window(window)
            || runtime::is_surface_window(root)
            || runtime::is_find_popup_window(window)
            || runtime::is_find_popup_window(root)
            || runtime::is_overview_popup_window(window)
            || runtime::is_overview_popup_window(root)
            || runtime::is_page_bar_window(window)
            || runtime::is_page_bar_window(root)
        {
            return false;
        }
        let mut class = [0u16; 16];
        let length = GetClassNameW(root, &mut class) as usize;
        if String::from_utf16_lossy(&class[..length]) == MENU_CLASS {
            return false;
        }
        // A press on a modal Plinth dialog keeps any rename behind it open.
        !crate::win32::dialog::is_modal_dialog(root)
    }
}

/// Whether a press at `point` (screen coordinates) landed on the desktop
/// background or its icon list, as opposed to another application. A press on
/// another app keeps the item selection, as it does on the desktop.
pub(crate) fn is_desktop(point: POINT) -> bool {
    // SAFETY: plain window queries.
    unsafe {
        let window = WindowFromPoint(point);
        if window.is_invalid() {
            return true;
        }
        // Desktop icons live in a child list view, so the top-level ancestor is
        // what identifies the desktop.
        let root = GetAncestor(window, GA_ROOT);
        desktop_shell::is_desktop_window(root) || desktop_shell::is_desktop_window(window)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn double_click_detector_fires_once_within_bounds_and_resets_cleanly() {
        let mut d = DoubleClickDetector::new();
        let t0 = Instant::now();
        let max_time = Duration::from_millis(500);
        let p = POINT { x: 100, y: 100 };

        assert!(!d.record(p, t0, max_time, 4, 4));
        assert!(d.record(
            POINT { x: 103, y: 98 },
            t0 + Duration::from_millis(250),
            max_time,
            4,
            4
        ));
        // Third click starts a fresh sequence instead of firing again.
        assert!(!d.record(p, t0 + Duration::from_millis(350), max_time, 4, 4));
        // Too slow resets.
        assert!(!d.record(p, t0 + Duration::from_millis(1_000), max_time, 4, 4));
        // Too far resets.
        assert!(!d.record(
            POINT { x: 120, y: 100 },
            t0 + Duration::from_millis(1_100),
            max_time,
            4,
            4
        ));
        d.reset();
        assert!(!d.record(
            POINT { x: 120, y: 100 },
            t0 + Duration::from_millis(1_150),
            max_time,
            4,
            4
        ));
    }

    #[test]
    fn classify_desktop_click_distinguishes_none_activity_and_double_click() {
        assert_eq!(
            classify_desktop_click(false, false, false),
            DesktopClick::None
        );
        assert_eq!(
            classify_desktop_click(false, true, true),
            DesktopClick::None
        );
        assert_eq!(
            classify_desktop_click(true, false, false),
            DesktopClick::Activity
        );
        assert_eq!(
            classify_desktop_click(true, false, true),
            DesktopClick::Activity
        );
        assert_eq!(
            classify_desktop_click(true, true, false),
            DesktopClick::Activity
        );
        assert_eq!(
            classify_desktop_click(true, true, true),
            DesktopClick::DoubleClick
        );
    }

    #[test]
    fn empty_desktop_accessible_rejects_children_and_list_items() {
        const ROLE_LISTITEM: i32 = 0x22;
        assert!(is_empty_desktop_accessible(0, Some(ROLE_LIST)));
        assert!(is_empty_desktop_accessible(0, Some(ROLE_CLIENT)));
        assert!(is_empty_desktop_accessible(0, Some(ROLE_WINDOW)));
        assert!(!is_empty_desktop_accessible(0, Some(ROLE_LISTITEM)));
        assert!(!is_empty_desktop_accessible(1, Some(ROLE_LIST)));
        assert!(!is_empty_desktop_accessible(0, None));
    }

    #[test]
    fn pack_and_unpack_desktop_hwheel_round_trip_signed_values() {
        for (x, y, delta) in [
            (0, 0, 120),
            (-1920, -240, -120),
            (2560, 1440, 240),
            (-400, 900, -60),
        ] {
            let (wp, lp) = pack_desktop_hwheel(POINT { x, y }, delta);
            let (pt, got_delta) = unpack_desktop_hwheel(wp, lp);
            assert_eq!((pt.x, pt.y, got_delta), (x, y, delta));
        }
    }

    #[test]
    fn lasso_tracker_accepts_drags_in_every_direction_and_filters_clicks() {
        let threshold = Size::new(4, 4);
        let origin = POINT { x: 200, y: 200 };
        let mut tracker = LassoTracker::new();

        // Plain right-click below threshold.
        tracker.on_press(origin, true);
        assert_eq!(
            tracker.on_release(POINT { x: 202, y: 199 }, true, threshold),
            None
        );

        // Drags in all four quadrants pass.
        for end in [
            POINT { x: 300, y: 280 },
            POINT { x: 100, y: 280 },
            POINT { x: 300, y: 100 },
            POINT { x: 100, y: 100 },
        ] {
            tracker.on_press(origin, true);
            let result = tracker.on_release(end, true, threshold).expect("lasso");
            assert_eq!((result.0.x, result.0.y), (origin.x, origin.y));
            assert_eq!((result.1.x, result.1.y), (end.x, end.y));
        }

        // Press on an icon never starts a lasso.
        tracker.on_press(origin, false);
        assert_eq!(
            tracker.on_release(POINT { x: 400, y: 400 }, true, threshold),
            None
        );

        // Focus lost before release cancels the lasso.
        tracker.on_press(origin, true);
        assert_eq!(
            tracker.on_release(POINT { x: 400, y: 400 }, false, threshold),
            None
        );

        // Explicit cancel clears any pending press.
        tracker.on_press(origin, true);
        tracker.cancel();
        assert_eq!(
            tracker.on_release(POINT { x: 400, y: 400 }, true, threshold),
            None
        );
    }
}
