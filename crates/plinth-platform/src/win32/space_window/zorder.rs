//! Keeping top-level space windows and the desktop layer anchored directly
//! above the desktop shell window (`Progman` / `WorkerW` hosting
//! `SHELLDLL_DefView`), so Show Desktop (`Win+D`) cannot bury them behind the
//! raised desktop.

use std::cell::{Cell, RefCell};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    BeginDeferWindowPos, DeferWindowPos, EndDeferWindowPos, GW_HWNDNEXT, GW_HWNDPREV, GW_OWNER,
    GWL_EXSTYLE, GetClassNameW, GetTopWindow, GetWindow, GetWindowLongW, HWND_BOTTOM,
    HWND_NOTOPMOST, HWND_TOP, HWND_TOPMOST, IsIconic, IsWindow, IsWindowVisible, SW_SHOWNOACTIVATE,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOSENDCHANGING, SWP_NOSIZE, SWP_NOZORDER,
    SetWindowPos, ShowWindow, WINDOW_EX_STYLE, WINDOWPOS, WS_EX_TOPMOST,
};

use crate::win32::shadow_window::ShadowWindow;
use crate::win32::{desktop_shell, runtime};

use super::zorder_plan::{
    ShieldAction, TopWindow, decide_shield, floor_for, insert_after, keep_above_desktop,
    lowest_topmost_outside, plan_reanchor, should_shield_for_show_desktop,
};
use super::{shadow_of, with_state};

/// Safety ceiling for the temporary bottom-of-topmost shield raised on
/// `Win+D`, so spaces never stay topmost if Show Desktop did not complete.
const SHIELD_MAX_DURATION: Duration = Duration::from_millis(120);

const ZORDER_FLAGS: windows::Win32::UI::WindowsAndMessaging::SET_WINDOW_POS_FLAGS =
    windows::Win32::UI::WindowsAndMessaging::SET_WINDOW_POS_FLAGS(
        SWP_NOMOVE.0 | SWP_NOSIZE.0 | SWP_NOACTIVATE.0 | SWP_NOOWNERZORDER.0 | SWP_NOSENDCHANGING.0,
    );

#[derive(Debug, Clone)]
struct Shield {
    windows: Vec<(HWND, Option<HWND>)>,
    // None while Explorer owns Show Desktop. A failed preflight times out.
    started: Option<Instant>,
}

impl Shield {
    fn contains(&self, hwnd: HWND) -> bool {
        self.windows
            .iter()
            .any(|&(space, shadow)| space == hwnd || shadow == Some(hwnd))
    }
}

type PeekWindows = Vec<(HWND, Option<HWND>)>;

thread_local! {
    // Process state: re-entrancy guard while `apply_stack_order`,
    // `apply_shield`, or shield release repositions windows with
    // `DeferWindowPos` / `SetWindowPos`, so `on_window_pos_changing` does not
    // rewrite the batch's explicit z-order.
    static REANCHORING: Cell<bool> = const { Cell::new(false) };
    // Process state: active temporary `Win+D` shield holding pinned spaces
    // (and their shadows) at the bottom of the topmost band until the desktop
    // lowers or the safety timeout expires; cleared by `reanchor_desktop_stack`
    // and `release_show_desktop_shield`.
    static SHIELD: RefCell<Option<Shield>> = const { RefCell::new(None) };
    // Process state: spaces (and their shadows) temporarily promoted to the
    // topmost band by Peek (D32), isolated from `runtime.on_top` and `SHIELD`.
    static PEEK: RefCell<Option<PeekWindows>> = const { RefCell::new(None) };
}

struct ReanchoringGuard;

impl ReanchoringGuard {
    fn enter() -> Self {
        REANCHORING.with(|cell| cell.set(true));
        Self
    }
}

impl Drop for ReanchoringGuard {
    fn drop(&mut self) {
        REANCHORING.with(|cell| cell.set(false));
    }
}

/// Moves a top-level space between its two placements: above every window
/// (`--on-top`), or directly above the desktop layer / desktop shell, where
/// `on_window_pos_changing` pins it as at creation. A desktop-hosted space
/// has only one placement.
pub(crate) fn set_on_top(hwnd: HWND, on_top: bool) {
    // SAFETY: `hwnd` is a live space window; the state borrow is short and
    // ends before SetWindowPos, whose WM_WINDOWPOSCHANGING reads the state.
    unsafe {
        let hosted = with_state(hwnd, |state| {
            state.on_top = on_top;
            state.hosted
        });
        if hosted != Some(false) {
            return;
        }
        let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
        if on_top {
            let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, flags);
        } else {
            let _ = SetWindowPos(hwnd, Some(HWND_NOTOPMOST), 0, 0, 0, 0, flags);
            let _ = SetWindowPos(hwnd, Some(HWND_BOTTOM), 0, 0, 0, 0, flags);
        }
    }
}

/// Seats a hidden pinned space above the desktop floor without showing it.
pub(crate) fn seat_hidden(hwnd: HWND) {
    // SAFETY: live window of this thread; `on_window_pos_changing` keeps it hidden.
    unsafe {
        let skip = IsWindowVisible(hwnd).as_bool() || is_shielded(hwnd) || is_peeked(hwnd);
        if skip || !is_pinned_space(hwnd) {
            return;
        }
        let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
        let _ = SetWindowPos(hwnd, Some(HWND_BOTTOM), 0, 0, 0, 0, flags);
    }
}

/// Sends `hwnd` to the bottom of its siblings, where the desktop layer
/// belongs: a top-level window lands where `on_window_pos_changing` pins it,
/// and a desktop-hosted one below the hosted spaces. A window kept above the
/// others (`--on-top`) stays there, since the bottom would drop its topmost
/// style.
pub(crate) fn sink(hwnd: HWND) {
    // SAFETY: `hwnd` is a live space window; the state borrow is short and
    // ends before SetWindowPos.
    unsafe {
        if with_state(hwnd, |state| state.on_top) != Some(false) {
            return;
        }
        let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
        let _ = SetWindowPos(hwnd, Some(HWND_BOTTOM), 0, 0, 0, 0, flags);
    }
}

/// Keeps top-level spaces under normal windows and directly above the desktop
/// layer (or the desktop shell when takeover is off).
pub(super) unsafe fn on_window_pos_changing(window: HWND, lparam: LPARAM) {
    if REANCHORING.with(Cell::get) || is_shielded(window) || is_peeked(window) {
        return;
    }
    // SAFETY: for WM_WINDOWPOSCHANGING lParam is null or a live WINDOWPOS the
    // system lets us edit; the state borrow is short.
    unsafe {
        let position = lparam.0 as *mut WINDOWPOS;
        let pinned = with_state(window, |state| {
            let shadow = state.shadow.as_ref().map(ShadowWindow::hwnd);
            (!state.hosted && !state.on_top).then_some(shadow)
        })
        .flatten();
        let Some(shadow) = pinned else {
            return;
        };
        if position.is_null() || (*position).flags.contains(SWP_NOZORDER) {
            return;
        }
        let layer = runtime::desktop_layer_window().filter(|&hwnd| IsWindowVisible(hwnd).as_bool());
        let desktop = desktop_shell::icon_host();
        let floor = floor_for(window, layer, desktop);
        // The space's own shadow sits right under it, so the space is
        // directly above the floor when only its shadow is between them.
        let above_floor = floor.and_then(window_above).and_then(|above| {
            if Some(above) == shadow {
                window_above(above)
            } else {
                Some(above)
            }
        });
        match insert_after(window, floor, above_floor) {
            Some(after) => (*position).hwndInsertAfter = after,
            None => (*position).flags |= SWP_NOZORDER,
        }
    }
}

fn is_shielded(hwnd: HWND) -> bool {
    SHIELD.with_borrow(|shield| shield.as_ref().is_some_and(|s| s.contains(hwnd)))
}

fn is_peeked(hwnd: HWND) -> bool {
    PEEK.with_borrow(|peek| {
        peek.as_ref().is_some_and(|windows| {
            windows
                .iter()
                .any(|&(space, shadow)| space == hwnd || shadow == Some(hwnd))
        })
    })
}

fn is_peek_active() -> bool {
    PEEK.with_borrow(Option::is_some)
}

/// Promotes visible non-hosted pinned spaces (and their shadows) into the
/// topmost band below foreign topmost windows (such as taskbars), or demotes
/// them back directly above `desktop_shell::icon_host()` on dismiss (D32).
pub(crate) fn set_peek(active: bool) {
    if active {
        if runtime::has_host() || is_peek_active() {
            return;
        }
        if let Some(shield) = SHIELD.with_borrow_mut(Option::take) {
            let still_topmost = collect_still_topmost(&shield);
            // SAFETY: `still_topmost` contains live HWNDs belonging to this thread.
            unsafe { demote_windows(&still_topmost) };
        }
        let (spaces_visible, spaces) = runtime::active_space_windows();
        let pinned_spaces: Vec<HWND> = spaces
            .into_iter()
            .filter(|&hwnd| is_pinned_space(hwnd))
            .collect();
        // SAFETY: plain window state and z-order queries on live windows of
        // this thread (and read-only queries on top-level windows).
        unsafe {
            let mut target_spaces: Vec<HWND> = pinned_spaces
                .into_iter()
                .filter(|&hwnd| {
                    if !IsWindow(Some(hwnd)).as_bool() {
                        return false;
                    }
                    if IsWindowVisible(hwnd).as_bool() {
                        if IsIconic(hwnd).as_bool() {
                            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                        }
                        true
                    } else {
                        spaces_visible
                    }
                })
                .collect();
            if target_spaces.is_empty() {
                return;
            }
            let z_order = enumerate_top_windows(&target_spaces);
            target_spaces.sort_by_key(|&hwnd| {
                z_order
                    .iter()
                    .position(|entry| entry.hwnd == hwnd)
                    .unwrap_or(usize::MAX)
            });
            let mut peek_pairs = Vec::with_capacity(target_spaces.len());
            let mut peek_stack = Vec::with_capacity(target_spaces.len() * 2);
            for space in target_spaces {
                let shadow = shadow_of(space);
                peek_pairs.push((space, shadow));
                peek_stack.push(space);
                if let Some(shadow) = shadow {
                    peek_stack.push(shadow);
                }
            }
            let lowest_topmost = lowest_topmost_outside(&z_order, &peek_stack);
            apply_shield(&peek_stack, lowest_topmost);
            PEEK.with_borrow_mut(|slot| *slot = Some(peek_pairs));
        }
    } else {
        let Some(pairs) = PEEK.with_borrow_mut(Option::take) else {
            return;
        };
        let mut still_topmost = Vec::with_capacity(pairs.len() * 2);
        for (space, shadow) in pairs {
            // SAFETY: read-only window validity check; `is_pinned_space` reads
            // short-lived window state on this thread.
            unsafe {
                if !IsWindow(Some(space)).as_bool()
                    || (Some(space) != runtime::desktop_layer_window() && !is_pinned_space(space))
                {
                    continue;
                }
                still_topmost.push(space);
                if let Some(shadow) = shadow
                    && IsWindow(Some(shadow)).as_bool()
                {
                    still_topmost.push(shadow);
                }
            }
        }
        // SAFETY: `still_topmost` contains only live HWNDs belonging to this
        // thread whose spaces are still pinned non-topmost.
        unsafe { demote_windows(&still_topmost) };
        if !runtime::has_host() && desktop_shell::icon_host().is_some() {
            reanchor_desktop_stack();
        }
    }
}

fn is_pinned_space(hwnd: HWND) -> bool {
    // SAFETY: short non-re-entrant state read on a space window.
    let pinned = unsafe { with_state(hwnd, |state| !state.hosted && !state.on_top) };
    pinned == Some(true)
}

/// Preflight only the first Win+D. Leave the return chord to Explorer.
pub(crate) fn shield_for_show_desktop() -> bool {
    if is_peek_active() || SHIELD.with_borrow(Option::is_some) {
        return false;
    }
    anchor(true);
    SHIELD.with_borrow(Option::is_some)
}

/// Releases any active temporary `Win+D` shield immediately (used on shutdown
/// or when `desktop_watch` stops) and re-seats the stack if a host exists.
pub(crate) fn release_show_desktop_shield() {
    let Some(shield) = SHIELD.with_borrow_mut(Option::take) else {
        return;
    };
    let still_topmost = collect_still_topmost(&shield);
    // SAFETY: `still_topmost` contains only live HWNDs belonging to this
    // thread whose spaces are still pinned non-topmost.
    unsafe {
        demote_windows(&still_topmost);
    }
}

/// Ensures every visible, pinned top-level space (with its shadow) and the
/// visible top-level desktop layer sit directly above the desktop shell
/// window (`desktop_shell::icon_host`), restoring any window that was
/// minimized directly. No-op when desktop-hosted or already seated.
pub(crate) fn reanchor_desktop_stack() {
    anchor(false);
}

fn anchor(preflight: bool) {
    if runtime::has_host() || REANCHORING.with(Cell::get) {
        return;
    }
    let Some(desktop) = desktop_shell::icon_host() else {
        release_show_desktop_shield();
        return;
    };
    let (layer, spaces) = runtime::pinned_surface_windows();
    let pinned_spaces: Vec<HWND> = spaces
        .into_iter()
        .filter(|&hwnd| is_pinned_space(hwnd) && !is_peeked(hwnd))
        .collect();
    reanchor_against_desktop(desktop, &pinned_spaces, layer, preflight);
}

fn reanchor_against_desktop(desktop: HWND, spaces: &[HWND], layer: Option<HWND>, preflight: bool) {
    // SAFETY: plain window state and z-order queries on live windows of this
    // thread (and read-only queries on top-level windows).
    unsafe {
        let shield_active = SHIELD.with_borrow(Option::is_some);
        let mut visible_spaces: Vec<HWND> = spaces
            .iter()
            .copied()
            .filter(|&hwnd| is_live_visible_restored(hwnd))
            .collect();
        let visible_layer = layer.filter(|&hwnd| is_live_visible_restored(hwnd));
        if !shield_active && visible_spaces.is_empty() && visible_layer.is_none() {
            return;
        }
        let z_order = enumerate_top_windows(&visible_spaces);
        visible_spaces.sort_by_key(|&hwnd| {
            z_order
                .iter()
                .position(|entry| entry.hwnd == hwnd)
                .unwrap_or(usize::MAX)
        });
        let pairs: Vec<_> = visible_spaces
            .iter()
            .map(|&space| {
                (
                    space,
                    shadow_of(space).filter(|&s| IsWindowVisible(s).as_bool()),
                )
            })
            .chain(visible_layer.map(|layer| (layer, None)))
            .collect();
        let stack: Vec<_> = pairs
            .iter()
            .flat_map(|&(space, shadow)| std::iter::once(space).chain(shadow))
            .collect();
        // Explorer needs its desktop at the front of the ordinary band for
        // the second Win+D. Keep our stack below the taskbars in the other
        // band only while the raised desktop actually has the foreground.
        let foreground = windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow();
        // The taskbar button has no keyboard preflight. Explorer can raise
        // its window before the foreground event arrives. Cover that gap
        // with the same bounded wait as for the shortcut.
        let focused = desktop_shell::is_desktop_window(foreground);
        let showing = !is_peek_active()
            && desktop_shell::is_desktop_window(desktop)
            && keep_above_desktop(&z_order, &stack, desktop, focused, shield_active);
        if showing || (preflight && should_shield_for_show_desktop(&z_order, &stack, desktop)) {
            if let Some(anchor) = lowest_topmost_outside(&z_order, &stack) {
                if !shield_active {
                    apply_shield(&stack, Some(anchor));
                    SHIELD.with_borrow_mut(|slot| {
                        *slot = Some(Shield {
                            windows: pairs,
                            started: (!(showing && focused)).then(Instant::now),
                        })
                    });
                    if showing && !focused {
                        crate::win32::desktop_watch::schedule_reanchor();
                    }
                } else {
                    SHIELD.with_borrow_mut(|slot| {
                        if let Some(s) = slot {
                            s.started = None;
                        }
                    });
                }
                return;
            }
            // No safe topmost anchor (for example a secondary taskbar is
            // currently non-topmost): drop any active shield so the desktop
            // layer never sits above a taskbar, then seat in the normal band.
            if let Some(shield) = SHIELD.with_borrow_mut(Option::take) {
                let still_topmost = collect_still_topmost(&shield);
                demote_windows(&still_topmost);
                let z_order = enumerate_top_windows(&visible_spaces);
                reanchor_stack(&visible_spaces, &stack, desktop, &z_order);
                return;
            }
        }
        if let Some(expired) = SHIELD.with_borrow(|s| {
            s.as_ref()
                .map(|s| s.started.is_none_or(|t| t.elapsed() >= SHIELD_MAX_DURATION))
        }) {
            match decide_shield(&z_order, &stack, desktop, expired) {
                ShieldAction::Hold => return,
                ShieldAction::ReleaseOntoRaisedDesktop => {
                    if let Some(shield) = SHIELD.with_borrow_mut(Option::take) {
                        let still_topmost = collect_still_topmost(&shield);
                        release_onto_raised_desktop(&stack, &still_topmost);
                    }
                    return;
                }
                ShieldAction::ExpireAndReseat => {
                    if let Some(shield) = SHIELD.with_borrow_mut(Option::take) {
                        let still_topmost = collect_still_topmost(&shield);
                        demote_windows(&still_topmost);
                    }
                    if stack.is_empty() {
                        return;
                    }
                    let z_order = enumerate_top_windows(&visible_spaces);
                    reanchor_stack(&visible_spaces, &stack, desktop, &z_order);
                    return;
                }
            }
        }
        reanchor_stack(&visible_spaces, &stack, desktop, &z_order);
    }
}

/// Moves `stack` directly above `desktop`, retrying briefly if the foreign
/// anchor window chosen by `plan_reanchor` disappears before `SetWindowPos`.
unsafe fn reanchor_stack(
    visible_spaces: &[HWND],
    stack: &[HWND],
    desktop: HWND,
    initial_z: &[TopWindow],
) {
    const MAX_ATTEMPTS: usize = 3;
    let mut refreshed;
    let mut z_order = initial_z;
    for attempt in 0..MAX_ATTEMPTS {
        let Some(after) = plan_reanchor(z_order, stack, desktop) else {
            return;
        };
        // SAFETY: caller ensures `stack` holds live windows on this thread.
        if unsafe { apply_stack_order(stack, after) } || attempt + 1 == MAX_ATTEMPTS {
            return;
        }
        // SAFETY: read-only enumeration of top-level windows.
        refreshed = unsafe { enumerate_top_windows(visible_spaces) };
        z_order = &refreshed;
    }
}

fn collect_still_topmost(shield: &Shield) -> Vec<HWND> {
    // Explorer can hold Show Desktop for minutes. A destroyed HWND may
    // already have been reused for a window with a different state type.
    let (layer, spaces) = runtime::pinned_surface_windows();
    let mut list = Vec::with_capacity(shield.windows.len() * 2);
    for &(space, shadow) in &shield.windows {
        // SAFETY: read-only window validity check; `is_pinned_space` reads
        // short-lived window state on this thread.
        unsafe {
            if (Some(space) != layer && !spaces.contains(&space))
                || !IsWindow(Some(space)).as_bool()
                || !is_pinned_space(space)
            {
                continue;
            }
            list.push(space);
            if let Some(shadow) = shadow
                && shadow_of(space) == Some(shadow)
                && IsWindow(Some(shadow)).as_bool()
            {
                list.push(shadow);
            }
        }
    }
    list
}

/// True if `hwnd` is a live, visible window; restores it without activation if
/// it was minimized directly.
unsafe fn is_live_visible_restored(hwnd: HWND) -> bool {
    // SAFETY: caller ensures `hwnd` came from our runtime; `ShowWindow`
    // only runs if something minimized a space directly.
    unsafe {
        if !IsWindow(Some(hwnd)).as_bool() || !IsWindowVisible(hwnd).as_bool() {
            return false;
        }
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        }
        true
    }
}

/// Top-level windows in z-order, top first.
unsafe fn enumerate_top_windows(pinned_spaces: &[HWND]) -> Vec<TopWindow> {
    let mut list = Vec::new();
    // SAFETY: read-only traversal of top-level windows via `GetTopWindow` and
    // `GetWindow`; neither sends window messages.
    unsafe {
        let mut current = GetTopWindow(None).ok();
        while let Some(hwnd) = current {
            if hwnd.is_invalid() {
                break;
            }
            let style = WINDOW_EX_STYLE(GetWindowLongW(hwnd, GWL_EXSTYLE) as u32);
            let owner = GetWindow(hwnd, GW_OWNER).ok();
            let owned_overlay = owner.is_some_and(|owner| pinned_spaces.contains(&owner));
            let visible = IsWindowVisible(hwnd).as_bool() && !IsIconic(hwnd).as_bool();
            let taskbar = visible && is_taskbar_class(hwnd);
            list.push(TopWindow {
                hwnd,
                topmost: style.contains(WS_EX_TOPMOST),
                visible,
                owned_overlay,
                taskbar,
            });
            current = GetWindow(hwnd, GW_HWNDNEXT).ok();
        }
    }
    list
}

/// Whether `hwnd` is a primary (`Shell_TrayWnd`) or secondary
/// (`Shell_SecondaryTrayWnd`) Explorer taskbar.
unsafe fn is_taskbar_class(hwnd: HWND) -> bool {
    let mut class = [0u16; 32];
    // SAFETY: reads `hwnd`'s class name into a stack buffer sized for the call.
    let len = unsafe { GetClassNameW(hwnd, &mut class) }.max(0) as usize;
    let name = &class[..len];
    // SAFETY: both `w!` literals are static NUL-terminated UTF-16 slices.
    unsafe {
        name == windows::core::w!("Shell_TrayWnd").as_wide()
            || name == windows::core::w!("Shell_SecondaryTrayWnd").as_wide()
    }
}

/// Moves `stack` (top-to-bottom) atomically so its top window sits directly
/// below `insert_after`. Never passes `SWP_SHOWWINDOW` or activates. Returns
/// whether every window in `stack` was positioned.
unsafe fn apply_stack_order(stack: &[HWND], insert_after: HWND) -> bool {
    let mut pairs = Vec::with_capacity(stack.len());
    let mut after = insert_after;
    for &hwnd in stack {
        pairs.push((hwnd, after));
        after = hwnd;
    }
    // SAFETY: caller's contract (`stack` holds live windows on this thread).
    unsafe { apply_zorder_batch(&pairs) }
}

unsafe fn apply_shield(shield_stack: &[HWND], lowest_topmost: Option<HWND>) {
    let promote: Vec<(HWND, HWND)> = shield_stack
        .iter()
        .rev()
        .map(|&hwnd| (hwnd, HWND_TOPMOST))
        .collect();
    // SAFETY: caller's contract (`shield_stack` holds live windows on this thread).
    unsafe {
        apply_zorder_batch(&promote);
        if let Some(anchor) = lowest_topmost {
            apply_stack_order(shield_stack, anchor);
        }
    }
}

unsafe fn release_onto_raised_desktop(full_stack: &[HWND], still_topmost: &[HWND]) {
    let mut pairs = Vec::with_capacity(full_stack.len() + still_topmost.len());
    for &hwnd in full_stack.iter().rev() {
        let after = if still_topmost.contains(&hwnd) {
            HWND_NOTOPMOST
        } else {
            HWND_TOP
        };
        pairs.push((hwnd, after));
    }
    for &hwnd in still_topmost {
        if !full_stack.contains(&hwnd) {
            pairs.push((hwnd, HWND_NOTOPMOST));
        }
    }
    // SAFETY: caller's contract (every HWND is a live window on this thread).
    unsafe { apply_zorder_batch(&pairs) };
}

unsafe fn demote_windows(windows: &[HWND]) {
    let pairs: Vec<(HWND, HWND)> = windows
        .iter()
        .rev()
        .map(|&hwnd| (hwnd, HWND_NOTOPMOST))
        .collect();
    // SAFETY: caller's contract (every HWND is a live window on this thread).
    unsafe { apply_zorder_batch(&pairs) };
}

/// Applies `(hwnd, hwndInsertAfter)` pairs atomically with `DeferWindowPos`,
/// falling back to `SetWindowPos` if `BeginDeferWindowPos` / `EndDeferWindowPos`
/// fails. Never passes `SWP_SHOWWINDOW` or activates. Returns whether every
/// window in `pairs` succeeded.
unsafe fn apply_zorder_batch(pairs: &[(HWND, HWND)]) -> bool {
    if pairs.is_empty() {
        return true;
    }
    crate::win32::restack_guard::note_move();
    let _guard = ReanchoringGuard::enter();
    // SAFETY: every HWND in `pairs` is a live window on this thread, and
    // `ReanchoringGuard` prevents `on_window_pos_changing` from fighting
    // the batch. Falls back to individual `SetWindowPos` calls if DWP fails.
    unsafe {
        if let Ok(mut hdwp) = BeginDeferWindowPos(pairs.len() as i32) {
            let mut ok = true;
            for &(hwnd, after) in pairs {
                match DeferWindowPos(hdwp, hwnd, Some(after), 0, 0, 0, 0, ZORDER_FLAGS) {
                    Ok(next) => hdwp = next,
                    Err(_) => {
                        ok = false;
                        break;
                    }
                }
            }
            if ok && EndDeferWindowPos(hdwp).is_ok() {
                return true;
            }
        }
        let mut all_ok = true;
        for &(hwnd, after) in pairs {
            if SetWindowPos(hwnd, Some(after), 0, 0, 0, 0, ZORDER_FLAGS).is_err() {
                all_ok = false;
            }
        }
        all_ok
    }
}

/// Puts `window` directly above `below` in the z-order, outside the pin
/// `on_window_pos_changing` keeps: a tab shown in place of another takes its
/// slot among the spaces, which `reanchor_desktop_stack` then keeps, since
/// it preserves the spaces' order.
pub(crate) fn place_above(window: HWND, below: HWND) {
    let after = window_above(below).unwrap_or(HWND_TOP);
    if after == window {
        return;
    }
    let _guard = ReanchoringGuard::enter();
    // SAFETY: both are live windows of this thread; the WM_WINDOWPOSCHANGING
    // this sends returns at once while the guard is held.
    unsafe {
        let _ = SetWindowPos(
            window,
            Some(after),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
    }
}

/// The window directly above `window` in the z-order, unless it is topmost.
/// Then `HWND_TOP` names the same slot for a non-topmost window, without
/// positioning it relative to a topmost one.
/// https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setwindowpos#remarks
fn window_above(window: HWND) -> Option<HWND> {
    // SAFETY: plain z-order and style queries; neither sends a message.
    unsafe {
        let above = GetWindow(window, GW_HWNDPREV).ok()?;
        let style = WINDOW_EX_STYLE(GetWindowLongW(above, GWL_EXSTYLE) as u32);
        (!style.contains(WS_EX_TOPMOST)).then_some(above)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Mutex, PoisonError};

    use super::*;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP,
    };
    use windows::core::w;

    /// Serializes live Win32 z-order tests so concurrent test popups do not
    /// race on `HWND_TOP` or disappear while another test anchors to them.
    static WIN32_ZORDER_TEST_LOCK: Mutex<()> = Mutex::new(());

    fn describe_order(
        z: &[TopWindow],
        named: &[(&str, HWND)],
        stack: &[HWND],
        desktop: HWND,
    ) -> String {
        let positions: Vec<String> = named
            .iter()
            .map(|(name, hwnd)| {
                let pos = z.iter().position(|w| w.hwnd == *hwnd);
                format!("{name}({:?})={pos:?}", hwnd.0)
            })
            .collect();
        let anchor = plan_reanchor(z, stack, desktop).map(|hwnd| hwnd.0);
        format!("order=[{}], plan_reanchor={anchor:?}", positions.join(", "))
    }

    #[test]
    fn win32_reanchor_tracks_a_mock_desktop_window_up_and_down() {
        let _lock = WIN32_ZORDER_TEST_LOCK
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let make = |title| -> HWND {
            // SAFETY: creates visible off-screen static popups on this thread;
            // all are destroyed before the test returns.
            unsafe {
                CreateWindowExW(
                    WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                    w!("Static"),
                    title,
                    WS_POPUP | windows::Win32::UI::WindowsAndMessaging::WS_VISIBLE,
                    -30000,
                    -30000,
                    40,
                    40,
                    None,
                    None,
                    None,
                    None,
                )
                .expect("test popup window")
            }
        };
        let app = make(w!("app"));
        let desktop = make(w!("desktop"));
        let space = make(w!("space"));
        let layer = make(w!("layer"));
        let named = [
            ("app", app),
            ("desktop", desktop),
            ("space", space),
            ("layer", layer),
        ];
        let stack = [space, layer];

        // Initially: simulate Win+D raising `desktop` above `app`, burying `space` and `layer`.
        // SAFETY: all four HWNDs are live on this thread.
        unsafe {
            let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
            let _ = SetWindowPos(desktop, Some(HWND_TOP), 0, 0, 0, 0, flags);
            let _ = SetWindowPos(app, Some(desktop), 0, 0, 0, 0, flags);
            let _ = SetWindowPos(space, Some(app), 0, 0, 0, 0, flags);
            let _ = SetWindowPos(layer, Some(space), 0, 0, 0, 0, flags);

            let before1 = enumerate_top_windows(&[space]);
            let planned1 = plan_reanchor(&before1, &stack, desktop).map(|h| h.0);
            reanchor_against_desktop(desktop, &[space], Some(layer), false);

            let z = enumerate_top_windows(&[space]);
            let pos = |h| z.iter().position(|w| w.hwnd == h).unwrap();
            let diag1 = || {
                format!(
                    "step1 planned_before={planned1:?}; after: {}",
                    describe_order(&z, &named, &stack, desktop)
                )
            };
            assert!(pos(space) < pos(layer), "{}", diag1());
            assert!(pos(layer) < pos(desktop), "{}", diag1());
            assert!(pos(desktop) < pos(app), "{}", diag1());

            // Simulate 2nd Win+D: `app` rises above `desktop`, `desktop` sinks below `app`.
            let _ = SetWindowPos(app, Some(HWND_TOP), 0, 0, 0, 0, flags);
            let _ = SetWindowPos(desktop, Some(app), 0, 0, 0, 0, flags);

            let before2 = enumerate_top_windows(&[space]);
            let planned2 = plan_reanchor(&before2, &stack, desktop).map(|h| h.0);
            reanchor_against_desktop(desktop, &[space], Some(layer), false);

            let z2 = enumerate_top_windows(&[space]);
            let pos2 = |h| z2.iter().position(|w| w.hwnd == h).unwrap();
            let diag2 = || {
                format!(
                    "step2 planned_before={planned2:?}; after: {}",
                    describe_order(&z2, &named, &stack, desktop)
                )
            };
            assert!(pos2(app) < pos2(space), "{}", diag2());
            assert!(pos2(space) < pos2(layer), "{}", diag2());
            assert!(pos2(layer) < pos2(desktop), "{}", diag2());

            for w in [app, desktop, space, layer] {
                let _ = DestroyWindow(w);
            }
        }
    }

    #[test]
    fn win32_reanchor_retries_when_planned_anchor_vanishes() {
        let _lock = WIN32_ZORDER_TEST_LOCK
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let make = |title| -> HWND {
            // SAFETY: creates visible off-screen static popups on this thread;
            // all are destroyed before the test returns.
            unsafe {
                CreateWindowExW(
                    WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                    w!("Static"),
                    title,
                    WS_POPUP | windows::Win32::UI::WindowsAndMessaging::WS_VISIBLE,
                    -30000,
                    -30000,
                    40,
                    40,
                    None,
                    None,
                    None,
                    None,
                )
                .expect("test popup window")
            }
        };
        let app = make(w!("app"));
        let ephemeral = make(w!("ephemeral"));
        let desktop = make(w!("desktop"));
        let space = make(w!("space"));
        let layer = make(w!("layer"));
        let stack = [space, layer];

        // SAFETY: all five HWNDs are live on this thread; `ephemeral` is
        // deliberately destroyed after capturing `stale_z` so the first
        // attempt fails and `reanchor_stack` must re-enumerate and retry.
        unsafe {
            let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
            let _ = SetWindowPos(app, Some(HWND_TOP), 0, 0, 0, 0, flags);
            let _ = SetWindowPos(ephemeral, Some(app), 0, 0, 0, 0, flags);
            let _ = SetWindowPos(desktop, Some(ephemeral), 0, 0, 0, 0, flags);
            let _ = SetWindowPos(space, Some(desktop), 0, 0, 0, 0, flags);
            let _ = SetWindowPos(layer, Some(space), 0, 0, 0, 0, flags);

            let stale_z = enumerate_top_windows(&[space]);
            assert_eq!(plan_reanchor(&stale_z, &stack, desktop), Some(ephemeral));
            let _ = DestroyWindow(ephemeral);

            reanchor_stack(&[space], &stack, desktop, &stale_z);

            let z = enumerate_top_windows(&[space]);
            let pos = |h| z.iter().position(|w| w.hwnd == h).unwrap();
            assert!(pos(app) < pos(space));
            assert!(pos(space) < pos(layer));
            assert!(pos(layer) < pos(desktop));

            for w in [app, desktop, space, layer] {
                let _ = DestroyWindow(w);
            }
        }
    }

    #[test]
    fn win32_shield_keeps_spaces_above_rising_desktop_and_releases_cleanly() {
        let _lock = WIN32_ZORDER_TEST_LOCK
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let make = |title, ex_style: WINDOW_EX_STYLE| -> HWND {
            // SAFETY: creates visible off-screen static popups on this thread;
            // all are destroyed before the test returns.
            unsafe {
                CreateWindowExW(
                    WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | ex_style,
                    w!("Static"),
                    title,
                    WS_POPUP | windows::Win32::UI::WindowsAndMessaging::WS_VISIBLE,
                    -30000,
                    -30000,
                    40,
                    40,
                    None,
                    None,
                    None,
                    None,
                )
                .expect("test popup window")
            }
        };
        let taskbar = make(w!("taskbar"), WS_EX_TOPMOST);
        let app = make(w!("app"), WINDOW_EX_STYLE(0));
        let desktop = make(w!("desktop"), WINDOW_EX_STYLE(0));
        let space = make(w!("space"), WINDOW_EX_STYLE(0));
        let shadow = make(w!("shadow"), WINDOW_EX_STYLE(0));
        let layer = make(w!("layer"), WINDOW_EX_STYLE(0));

        // SAFETY: all six HWNDs are live on this thread.
        unsafe {
            let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
            let is_topmost =
                |h| WINDOW_EX_STYLE(GetWindowLongW(h, GWL_EXSTYLE) as u32).contains(WS_EX_TOPMOST);
            // Initial state: [taskbar(topmost), app, space, shadow, layer, desktop]
            let _ = SetWindowPos(app, Some(HWND_TOP), 0, 0, 0, 0, flags);
            let _ = SetWindowPos(space, Some(app), 0, 0, 0, 0, flags);
            let _ = SetWindowPos(shadow, Some(space), 0, 0, 0, 0, flags);
            let _ = SetWindowPos(layer, Some(shadow), 0, 0, 0, 0, flags);
            let _ = SetWindowPos(desktop, Some(layer), 0, 0, 0, 0, flags);

            let ours = [taskbar, app, desktop, space, shadow, layer];
            let scoped = |z: &[TopWindow]| -> Vec<TopWindow> {
                z.iter()
                    .copied()
                    .filter(|w| ours.contains(&w.hwnd))
                    .collect()
            };

            let full_stack = [space, shadow, layer];
            let shield_stack = full_stack;
            let z0 = scoped(&enumerate_top_windows(&[space]));
            assert!(should_shield_for_show_desktop(&z0, &full_stack, desktop));
            let anchor = lowest_topmost_outside(&z0, &shield_stack);
            assert_eq!(anchor, Some(taskbar));

            // Keep the whole stack below the taskbar during Show Desktop.
            apply_shield(&shield_stack, anchor);
            assert!(is_topmost(space));
            assert!(is_topmost(shadow));
            assert!(is_topmost(layer));

            let z1 = scoped(&enumerate_top_windows(&[space]));
            let pos1 = |h| z1.iter().position(|w| w.hwnd == h).unwrap();
            assert!(pos1(taskbar) < pos1(space));
            assert!(pos1(space) < pos1(shadow));
            assert!(pos1(shadow) < pos1(layer));
            assert!(pos1(layer) < pos1(app));

            // 2. Simulate Explorer raising `desktop` to HWND_TOP: space & shadow stay above `desktop`.
            let _ = SetWindowPos(desktop, Some(HWND_TOP), 0, 0, 0, 0, flags);
            let z2 = scoped(&enumerate_top_windows(&[space]));
            let pos2 = |h| z2.iter().position(|w| w.hwnd == h).unwrap();
            assert!(pos2(space) < pos2(desktop));
            assert!(pos2(layer) < pos2(desktop));
            assert_eq!(
                decide_shield(&z2, &full_stack, desktop, false),
                ShieldAction::Hold
            );

            // 3. Release onto raised desktop: WS_EX_TOPMOST cleared, stack seated above `desktop`.
            release_onto_raised_desktop(&full_stack, &shield_stack);
            assert!(!is_topmost(space));
            assert!(!is_topmost(shadow));
            assert!(!is_topmost(layer));

            let z3 = scoped(&enumerate_top_windows(&[space]));
            let pos3 = |h| z3.iter().position(|w| w.hwnd == h).unwrap();
            assert!(pos3(taskbar) < pos3(space));
            assert!(pos3(space) < pos3(shadow));
            assert!(pos3(shadow) < pos3(layer));
            assert!(pos3(layer) < pos3(desktop));
            assert!(pos3(desktop) < pos3(app));

            // 4. Test expiry fallback when desktop never rose (e.g. Win+D blocked):
            let _ = SetWindowPos(app, Some(HWND_TOP), 0, 0, 0, 0, flags);
            let _ = SetWindowPos(desktop, Some(app), 0, 0, 0, 0, flags);
            let z4 = scoped(&enumerate_top_windows(&[space]));
            apply_shield(&shield_stack, lowest_topmost_outside(&z4, &shield_stack));
            assert!(is_topmost(space));
            let z5 = scoped(&enumerate_top_windows(&[space]));
            assert_eq!(
                decide_shield(&z5, &full_stack, desktop, true),
                ShieldAction::ExpireAndReseat
            );
            demote_windows(&shield_stack);
            assert!(!is_topmost(space));
            assert!(!is_topmost(shadow));
            let z6 = scoped(&enumerate_top_windows(&[space]));
            if let Some(after) = plan_reanchor(&z6, &full_stack, desktop) {
                apply_stack_order(&full_stack, after);
            }
            let z7 = scoped(&enumerate_top_windows(&[space]));
            let pos7 = |h| z7.iter().position(|w| w.hwnd == h).unwrap();
            assert!(pos7(app) < pos7(space));
            assert!(pos7(space) < pos7(shadow));
            assert!(pos7(shadow) < pos7(layer));
            assert!(pos7(layer) < pos7(desktop));

            for w in [taskbar, app, desktop, space, shadow, layer] {
                let _ = DestroyWindow(w);
            }
        }
    }

    #[test]
    fn win32_peek_promotes_below_taskbar_and_demotes_above_desktop() {
        let _lock = WIN32_ZORDER_TEST_LOCK
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let make = |title, ex_style: WINDOW_EX_STYLE| -> HWND {
            // SAFETY: creates visible off-screen static popups on this thread;
            // all are destroyed before the test returns.
            unsafe {
                CreateWindowExW(
                    WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | ex_style,
                    w!("Static"),
                    title,
                    WS_POPUP | windows::Win32::UI::WindowsAndMessaging::WS_VISIBLE,
                    -30000,
                    -30000,
                    40,
                    40,
                    None,
                    None,
                    None,
                    None,
                )
                .expect("test popup window")
            }
        };
        let taskbar = make(w!("taskbar"), WS_EX_TOPMOST);
        let app = make(w!("app"), WINDOW_EX_STYLE(0));
        let desktop = make(w!("desktop"), WINDOW_EX_STYLE(0));
        let space = make(w!("space"), WINDOW_EX_STYLE(0));
        let shadow = make(w!("shadow"), WINDOW_EX_STYLE(0));

        // SAFETY: all five HWNDs are live on this thread.
        unsafe {
            let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
            let is_topmost =
                |h| WINDOW_EX_STYLE(GetWindowLongW(h, GWL_EXSTYLE) as u32).contains(WS_EX_TOPMOST);
            let _ = SetWindowPos(app, Some(HWND_TOP), 0, 0, 0, 0, flags);
            let _ = SetWindowPos(space, Some(app), 0, 0, 0, 0, flags);
            let _ = SetWindowPos(shadow, Some(space), 0, 0, 0, 0, flags);
            let _ = SetWindowPos(desktop, Some(shadow), 0, 0, 0, 0, flags);

            let ours = [taskbar, app, desktop, space, shadow];
            let scoped = |z: &[TopWindow]| -> Vec<TopWindow> {
                z.iter()
                    .copied()
                    .filter(|w| ours.contains(&w.hwnd))
                    .collect()
            };

            let peek_stack = [space, shadow];
            let z0 = scoped(&enumerate_top_windows(&[space]));
            let anchor = lowest_topmost_outside(&z0, &peek_stack);
            assert_eq!(anchor, Some(taskbar));

            // Enter Peek: promoted into topmost band below taskbar, above maximized app.
            apply_shield(&peek_stack, anchor);
            assert!(is_topmost(space));
            assert!(is_topmost(shadow));
            let z1 = scoped(&enumerate_top_windows(&[space]));
            let pos1 = |h| z1.iter().position(|w| w.hwnd == h).unwrap();
            assert!(pos1(taskbar) < pos1(space));
            assert!(pos1(space) < pos1(shadow));
            assert!(pos1(shadow) < pos1(app));

            // Dismiss Peek: demoted back to non-topmost and anchored directly above desktop.
            demote_windows(&peek_stack);
            assert!(!is_topmost(space));
            assert!(!is_topmost(shadow));
            let z2 = scoped(&enumerate_top_windows(&[space]));
            if let Some(after) = plan_reanchor(&z2, &peek_stack, desktop) {
                apply_stack_order(&peek_stack, after);
            }
            let z3 = scoped(&enumerate_top_windows(&[space]));
            let pos3 = |h| z3.iter().position(|w| w.hwnd == h).unwrap();
            assert!(pos3(app) < pos3(space));
            assert!(pos3(space) < pos3(shadow));
            assert!(pos3(shadow) < pos3(desktop));

            for w in [taskbar, app, desktop, space, shadow] {
                let _ = DestroyWindow(w);
            }
        }
    }
}
