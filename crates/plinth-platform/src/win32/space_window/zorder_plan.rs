//! Pure z-order planning for pinned top-level spaces, shadows, and the
//! desktop layer relative to the desktop shell window.

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{HWND_BOTTOM, HWND_TOP};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct TopWindow {
    pub(super) hwnd: HWND,
    pub(super) topmost: bool,
    pub(super) visible: bool,
    pub(super) owned_overlay: bool,
    /// `Shell_TrayWnd` or `Shell_SecondaryTrayWnd`.
    pub(super) taskbar: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ShieldAction {
    Hold,
    ReleaseOntoRaisedDesktop,
    ExpireAndReseat,
}

pub(super) fn keep_above_desktop(
    z: &[TopWindow],
    stack: &[HWND],
    desktop: HWND,
    focused: bool,
    active: bool,
) -> bool {
    (focused || !active)
        && !stack.is_empty()
        && desktop_is_raised(z, stack, desktop)
        && (active
            || z.iter()
                .position(|w| w.hwnd == desktop)
                .is_some_and(|pos| z[pos + 1..].iter().any(|w| stack.contains(&w.hwnd))))
}

/// True when `desktop` sits above every visible non-topmost foreign window.
pub(super) fn desktop_is_raised(z_order: &[TopWindow], stack: &[HWND], desktop: HWND) -> bool {
    let Some(desktop_pos) = z_order.iter().position(|w| w.hwnd == desktop) else {
        return false;
    };
    !z_order[..desktop_pos]
        .iter()
        .any(|w| w.visible && !w.topmost && !w.owned_overlay && !stack.contains(&w.hwnd))
}

/// True when `Win+D` should shield spaces: `stack` is non-empty and at least
/// one visible non-topmost foreign window is above `desktop` (so Show Desktop
/// will raise `desktop` over apps rather than restore apps).
pub(super) fn should_shield_for_show_desktop(
    z_order: &[TopWindow],
    stack: &[HWND],
    desktop: HWND,
) -> bool {
    if stack.is_empty() || !z_order.iter().any(|w| w.hwnd == desktop) {
        return false;
    }
    !desktop_is_raised(z_order, stack, desktop)
}

/// The lowest-in-z-order visible topmost window in the topmost band outside
/// `stack` and its owned overlays (typically `Shell_TrayWnd` or
/// `Shell_SecondaryTrayWnd`), so shielded spaces and the desktop layer sit
/// beneath every taskbar. Returns `None` when any visible taskbar is currently
/// non-topmost (for example behind a fullscreen app or during a shell
/// transition), refusing to promote the stack above that taskbar.
pub(super) fn lowest_topmost_outside(z_order: &[TopWindow], stack: &[HWND]) -> Option<HWND> {
    if z_order.iter().any(|w| w.visible && w.taskbar && !w.topmost) {
        return None;
    }
    z_order
        .iter()
        .take_while(|w| w.topmost)
        .filter(|w| w.visible && !stack.contains(&w.hwnd) && !w.owned_overlay)
        .map(|w| w.hwnd)
        .last()
}

pub(super) fn decide_shield(
    z_order: &[TopWindow],
    stack: &[HWND],
    desktop: HWND,
    expired: bool,
) -> ShieldAction {
    if !expired {
        ShieldAction::Hold
    } else if desktop_is_raised(z_order, stack, desktop) {
        ShieldAction::ReleaseOntoRaisedDesktop
    } else {
        ShieldAction::ExpireAndReseat
    }
}

/// The window `window` must sit directly above:
/// - the desktop shell window when `window` is the layer, or when no layer
///   exists;
/// - the layer when `window` is a space and a layer exists.
pub(super) fn floor_for(window: HWND, layer: Option<HWND>, desktop: Option<HWND>) -> Option<HWND> {
    match layer {
        Some(layer) if layer == window => desktop,
        Some(layer) => Some(layer),
        None => desktop,
    }
}

/// Where a pinned top-level window goes when its z-order changes, as the
/// `hwndInsertAfter` to use, or `None` to stay where it is. `above_floor` is
/// the non-topmost window directly above `floor`, if any.
pub(super) fn insert_after(
    window: HWND,
    floor: Option<HWND>,
    above_floor: Option<HWND>,
) -> Option<HWND> {
    match floor {
        None => Some(HWND_BOTTOM),
        Some(floor) if floor == window => Some(HWND_BOTTOM),
        Some(_) => match above_floor {
            Some(above) if above == window => None,
            Some(above) => Some(above),
            // Only topmost windows are above the floor, so the top of the
            // non-topmost band is the slot directly above it.
            None => Some(HWND_TOP),
        },
    }
}

/// Plans whether `stack` needs re-anchoring above `desktop`. Returns `None`
/// when every window in `stack` is already in order directly above `desktop`
/// with no foreign visible window between them and `desktop`. Otherwise
/// returns the `hwndInsertAfter` target for the top window of `stack`.
pub(super) fn plan_reanchor(z_order: &[TopWindow], stack: &[HWND], desktop: HWND) -> Option<HWND> {
    if stack.is_empty() {
        return None;
    }
    let desktop_pos = z_order.iter().position(|w| w.hwnd == desktop)?;
    if is_already_seated(z_order, stack, desktop_pos) {
        return None;
    }
    for w in z_order[..desktop_pos].iter().rev() {
        if !w.visible || stack.contains(&w.hwnd) || w.owned_overlay {
            continue;
        }
        if w.topmost {
            return Some(HWND_TOP);
        }
        return Some(w.hwnd);
    }
    Some(HWND_TOP)
}

fn is_already_seated(z_order: &[TopWindow], stack: &[HWND], desktop_pos: usize) -> bool {
    let mut previous = None;
    let mut first = None;
    for &hwnd in stack {
        let Some(pos) = z_order.iter().position(|w| w.hwnd == hwnd) else {
            return false;
        };
        if pos >= desktop_pos {
            return false;
        }
        if let Some(prev) = previous
            && pos <= prev
        {
            return false;
        }
        if first.is_none() {
            first = Some(pos);
        }
        previous = Some(pos);
    }
    let Some(first) = first else {
        return true;
    };
    !z_order[first..desktop_pos]
        .iter()
        .any(|w| w.visible && !w.owned_overlay && !stack.contains(&w.hwnd))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(id: usize) -> HWND {
        HWND(id as *mut core::ffi::c_void)
    }

    fn row(id: usize, topmost: bool, visible: bool, owned_overlay: bool) -> TopWindow {
        TopWindow {
            hwnd: window(id),
            topmost,
            visible,
            owned_overlay,
            taskbar: false,
        }
    }

    fn taskbar_row(id: usize, topmost: bool, visible: bool) -> TopWindow {
        TopWindow {
            hwnd: window(id),
            topmost,
            visible,
            owned_overlay: false,
            taskbar: true,
        }
    }

    #[test]
    fn without_a_floor_a_space_goes_to_the_bottom() {
        assert_eq!(insert_after(window(1), None, None), Some(HWND_BOTTOM));
    }

    #[test]
    fn floor_for_selects_desktop_for_layer_and_layer_for_spaces() {
        let (space, layer, desktop) = (window(1), window(9), window(99));
        assert_eq!(floor_for(layer, Some(layer), Some(desktop)), Some(desktop));
        assert_eq!(floor_for(space, Some(layer), Some(desktop)), Some(layer));
        assert_eq!(floor_for(space, None, Some(desktop)), Some(desktop));
        assert_eq!(floor_for(space, None, None), None);
    }

    #[test]
    fn a_space_goes_directly_above_its_floor() {
        let (space, other, layer) = (window(1), window(2), window(9));
        assert_eq!(insert_after(space, Some(layer), Some(other)), Some(other));
        // Already directly above the floor: it stays put.
        assert_eq!(insert_after(space, Some(layer), Some(space)), None);
        // Nothing but topmost windows above the floor.
        assert_eq!(insert_after(space, Some(layer), None), Some(HWND_TOP));
    }

    #[test]
    fn plan_reanchor_skips_when_already_seated_above_desktop() {
        // [Taskbar(topmost), App1, Space1, Shadow1, Layer, Desktop]
        let z = [
            row(100, true, true, false),
            row(200, false, true, false),
            row(1, false, true, false),
            row(2, false, true, false),
            row(3, false, true, false),
            row(99, false, true, false),
        ];
        let stack = [window(1), window(2), window(3)];
        assert_eq!(plan_reanchor(&z, &stack, window(99)), None);
    }

    #[test]
    fn plan_reanchor_raises_stack_above_raised_desktop_on_win_d() {
        // Win+D raised Desktop above App1 and the stack:
        // [Taskbar(topmost), Desktop, App1, Space1, Shadow1, Layer]
        let z = [
            row(100, true, true, false),
            row(99, false, true, false),
            row(200, false, true, false),
            row(1, false, true, false),
            row(2, false, true, false),
            row(3, false, true, false),
        ];
        let stack = [window(1), window(2), window(3)];
        assert_eq!(plan_reanchor(&z, &stack, window(99)), Some(HWND_TOP));

        // Once placed directly above Desktop, a repeat pass does nothing:
        // [Taskbar(topmost), Space1, Shadow1, Layer, Desktop, App1]
        let seated = [
            row(100, true, true, false),
            row(1, false, true, false),
            row(2, false, true, false),
            row(3, false, true, false),
            row(99, false, true, false),
            row(200, false, true, false),
        ];
        assert_eq!(plan_reanchor(&seated, &stack, window(99)), None);
    }

    #[test]
    fn plan_reanchor_places_stack_below_apps_when_desktop_lowers() {
        // 2nd Win+D restored App1 and App2, with App2 ending up between Layer and Desktop:
        // [Taskbar(topmost), App1, Space1, Shadow1, Layer, App2, Desktop]
        let z = [
            row(100, true, true, false),
            row(200, false, true, false),
            row(1, false, true, false),
            row(2, false, true, false),
            row(3, false, true, false),
            row(201, false, true, false),
            row(99, false, true, false),
        ];
        let stack = [window(1), window(2), window(3)];
        assert_eq!(plan_reanchor(&z, &stack, window(99)), Some(window(201)));
    }

    #[test]
    fn plan_reanchor_places_stack_under_app_opened_over_raised_desktop() {
        // User opened App1 after Win+D:
        // [Taskbar(topmost), App1, Desktop, Space1, Shadow1, Layer]
        let z = [
            row(100, true, true, false),
            row(200, false, true, false),
            row(99, false, true, false),
            row(1, false, true, false),
            row(2, false, true, false),
            row(3, false, true, false),
        ];
        let stack = [window(1), window(2), window(3)];
        assert_eq!(plan_reanchor(&z, &stack, window(99)), Some(window(200)));
    }

    #[test]
    fn plan_reanchor_works_without_takeover_layer() {
        // Takeover off: stack is just [Space1, Shadow1].
        let z = [
            row(100, true, true, false),
            row(99, false, true, false),
            row(1, false, true, false),
            row(2, false, true, false),
        ];
        let stack = [window(1), window(2)];
        assert_eq!(plan_reanchor(&z, &stack, window(99)), Some(HWND_TOP));
    }

    #[test]
    fn plan_reanchor_fixes_space_that_fell_below_layer() {
        // [App1, Layer, Space1, Desktop] -> stack order is wrong
        let z = [
            row(200, false, true, false),
            row(3, false, true, false),
            row(1, false, true, false),
            row(99, false, true, false),
        ];
        let stack = [window(1), window(3)];
        assert_eq!(plan_reanchor(&z, &stack, window(99)), Some(window(200)));
    }

    #[test]
    fn plan_reanchor_ignores_invisible_windows_and_owned_overlays() {
        // Hidden window and owned overlay inside the stack do not trigger churn.
        let z = [
            row(200, false, true, false),
            row(1, false, true, false),
            row(50, false, true, true), // owned overlay
            row(2, false, true, false),
            row(60, false, false, false), // invisible foreign window
            row(3, false, true, false),
            row(99, false, true, false),
        ];
        let stack = [window(1), window(2), window(3)];
        assert_eq!(plan_reanchor(&z, &stack, window(99)), None);
    }

    #[test]
    fn plan_reanchor_skips_invisible_non_topmost_and_topmost_windows() {
        let stack = [window(1), window(2)];

        // Invisible non-topmost window directly above Desktop must not become
        // the anchor when a visible app sits above it.
        let hidden_below_app = [
            row(100, true, true, false),
            row(200, false, true, false),
            row(60, false, false, false),
            row(99, false, true, false),
            row(1, false, true, false),
            row(2, false, true, false),
        ];
        assert_eq!(
            plan_reanchor(&hidden_below_app, &stack, window(99)),
            Some(window(200))
        );

        // Windows keeps invisible topmost windows below normal apps; skipping
        // them keeps spaces below App1 instead of promoting to HWND_TOP.
        let hidden_topmost_below_app = [
            row(100, true, true, false),
            row(200, false, true, false),
            row(61, true, false, false),
            row(99, false, true, false),
            row(1, false, true, false),
            row(2, false, true, false),
        ];
        assert_eq!(
            plan_reanchor(&hidden_topmost_below_app, &stack, window(99)),
            Some(window(200))
        );

        // Invisible window above raised Desktop falls through to HWND_TOP.
        let hidden_above_raised = [
            row(100, true, true, false),
            row(60, false, false, false),
            row(99, false, true, false),
            row(1, false, true, false),
            row(2, false, true, false),
        ];
        assert_eq!(
            plan_reanchor(&hidden_above_raised, &stack, window(99)),
            Some(HWND_TOP)
        );
    }

    #[test]
    fn plan_reanchor_sinks_below_non_topmost_taskbar_and_handles_missing_desktop() {
        let z = [
            row(1, false, true, false),
            row(3, false, true, false),
            row(77, false, true, false), // non-topmost taskbar below layer
            row(99, false, true, false),
        ];
        let stack = [window(1), window(3)];
        assert_eq!(plan_reanchor(&z, &stack, window(99)), Some(window(77)));

        // Desktop missing from z-order -> None
        assert_eq!(plan_reanchor(&z[..3], &stack, window(99)), None);
    }

    #[test]
    fn should_shield_only_when_non_topmost_foreign_app_is_above_desktop() {
        let stack = [window(1), window(2), window(3)];
        // [Taskbar(topmost), App1, Space1, Shadow1, Layer, Desktop] -> shield!
        let with_app = [
            row(100, true, true, false),
            row(200, false, true, false),
            row(1, false, true, false),
            row(2, false, true, false),
            row(3, false, true, false),
            row(99, false, true, false),
        ];
        assert!(should_shield_for_show_desktop(
            &with_app,
            &stack,
            window(99)
        ));
        assert!(!desktop_is_raised(&with_app, &stack, window(99)));

        // Already Show Desktop (no non-topmost foreign app above Desktop) -> no shield.
        let raised = [
            row(100, true, true, false),
            row(1, false, true, false),
            row(2, false, true, false),
            row(3, false, true, false),
            row(99, false, true, false),
            row(200, false, true, false),
        ];
        assert!(!should_shield_for_show_desktop(&raised, &stack, window(99)));
        assert!(desktop_is_raised(&raised, &stack, window(99)));

        // Invisible foreign app above desktop -> not counted.
        let invisible_app = [
            row(100, true, true, false),
            row(200, false, false, false),
            row(1, false, true, false),
            row(2, false, true, false),
            row(3, false, true, false),
            row(99, false, true, false),
        ];
        assert!(!should_shield_for_show_desktop(
            &invisible_app,
            &stack,
            window(99)
        ));

        // Empty stack or missing desktop -> no shield.
        assert!(!should_shield_for_show_desktop(&with_app, &[], window(99)));
        assert!(!should_shield_for_show_desktop(
            &with_app[..5],
            &stack,
            window(99)
        ));
    }

    #[test]
    fn lowest_topmost_outside_skips_shielded_windows_and_overlays() {
        let stack = [window(1), window(2)];
        let z = [
            row(100, true, true, false),  // primary taskbar
            row(101, true, true, false),  // secondary taskbar (lowest outside)
            row(102, true, false, false), // invisible topmost window in band
            row(1, true, true, false),    // shielded space
            row(50, true, true, true),    // owned overlay
            row(2, true, true, false),    // shielded shadow
            row(200, false, true, false), // normal app
            row(201, true, false, false), // invisible topmost below normal apps
        ];
        assert_eq!(lowest_topmost_outside(&z, &stack), Some(window(101)));

        let no_topmost = [row(1, true, true, false), row(200, false, true, false)];
        assert_eq!(lowest_topmost_outside(&no_topmost, &stack), None);

        // Dual monitors: if a secondary taskbar temporarily dropped out of
        // WS_EX_TOPMOST (e.g. fullscreen/shell transition), refuse to shield
        // so the desktop layer can never rise above that taskbar.
        let secondary_non_topmost = [
            taskbar_row(100, true, true),
            row(200, false, true, false),
            taskbar_row(101, false, true),
            row(1, false, true, false),
        ];
        assert_eq!(lowest_topmost_outside(&secondary_non_topmost, &stack), None);

        // An invisible non-topmost taskbar does not block shielding.
        let hidden_taskbar = [
            taskbar_row(100, true, true),
            taskbar_row(101, false, false),
            row(200, false, true, false),
        ];
        assert_eq!(
            lowest_topmost_outside(&hidden_taskbar, &stack),
            Some(window(100))
        );
    }

    #[test]
    fn show_desktop_keeps_the_shell_first_until_focus_or_order_changes() {
        let stack = [window(1), window(2)];
        let desktop = window(99);
        let raised = [
            row(99, false, true, false),
            row(1, false, true, false),
            row(2, false, true, false),
        ];
        assert!(keep_above_desktop(&raised, &stack, desktop, false, false));
        assert!(keep_above_desktop(&raised, &stack, desktop, true, false));
        let protected = [
            row(1, true, true, false),
            row(2, true, true, false),
            row(99, false, true, false),
        ];
        assert!(keep_above_desktop(&protected, &stack, desktop, true, true));
        assert!(!keep_above_desktop(
            &protected, &stack, desktop, false, true
        ));
        let restored = [
            row(1, true, true, false),
            row(2, true, true, false),
            row(8, false, true, false),
            row(99, false, true, false),
        ];
        assert!(!keep_above_desktop(&restored, &stack, desktop, true, true));
    }

    #[test]
    fn decide_shield_holds_releases_or_expires() {
        let stack = [window(1), window(2), window(3)];
        let waiting = [
            row(100, true, true, false),
            row(1, true, true, false),
            row(2, true, true, false),
            row(200, false, true, false),
            row(3, false, true, false),
            row(99, false, true, false),
        ];
        assert_eq!(
            decide_shield(&waiting, &stack, window(99), false),
            ShieldAction::Hold
        );
        assert_eq!(
            decide_shield(&waiting, &stack, window(99), true),
            ShieldAction::ExpireAndReseat
        );

        let raised = [
            row(100, true, true, false),
            row(1, true, true, false),
            row(2, true, true, false),
            row(99, false, true, false),
            row(3, false, true, false),
            row(200, false, true, false),
        ];
        assert_eq!(
            decide_shield(&raised, &stack, window(99), true),
            ShieldAction::ReleaseOntoRaisedDesktop
        );
    }
}
