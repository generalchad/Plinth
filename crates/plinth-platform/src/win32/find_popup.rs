//! The Find anything global search pop-up window (ROADMAP F-87): never
//! activated, topmost, and driven by the keyboard hook while open.

use plinth_core::geometry::{Point, Rect};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{InvalidateRect, ValidateRect};
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetCapture, GetKeyState, ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT,
    TrackMouseEvent, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, HWND_TOPMOST, IsWindowVisible, MA_NOACTIVATE, SW_HIDE,
    SWP_NOACTIVATE, SWP_SHOWWINDOW, SetWindowPos, ShowWindow, WM_CAPTURECHANGED, WM_DPICHANGED,
    WM_ERASEBKGND, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_NCCREATE,
    WM_NCDESTROY, WM_PAINT, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::{PCWSTR, w};

use crate::error::PlatformError;
use crate::input::{Event, FindPopupEvent};
use crate::render::SpaceStyle;
use crate::render::d2d::FindPopupPainter;
use crate::render::find_popup::{FindPopup, FindPopupLayout, find_popup_origin_for};
use crate::win32::system::{cursor_pos, hiword, loword, work_area_at};
use crate::win32::window_class::{self, WindowClass};
use crate::win32::{dpi, dwm, runtime, window_state};

const CLASS_NAME: PCWSTR = w!("PlinthFindPopup");

struct FindPopupState {
    popup: Option<FindPopup>,
    /// Monitor work area anchored when the pop-up transitions from hidden to
    /// visible, so caret blinks never teleport it across monitors.
    work_area: Option<Rect>,
    scale: f32,
    hovered: Option<usize>,
    pressed: Option<usize>,
    tracking_leave: bool,
    applied_style: Option<SpaceStyle>,
    painter: Option<FindPopupPainter>,
}

/// Creates the Find anything pop-up window, hidden.
pub(crate) fn create() -> Result<HWND, PlatformError> {
    window_class::register(WindowClass::new(CLASS_NAME, Some(wndproc)).arrow_cursor())?;
    let state = Box::into_raw(Box::new(FindPopupState {
        popup: None,
        work_area: None,
        scale: 1.0,
        hovered: None,
        pressed: None,
        tracking_leave: false,
        applied_style: None,
        painter: Some(FindPopupPainter::default()),
    }));
    // SAFETY: plain Win32 window creation. Ownership of `state` transfers in
    // WM_NCCREATE and is freed in WM_NCDESTROY.
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST,
            CLASS_NAME,
            w!("Find anything"),
            WS_POPUP,
            0,
            0,
            1,
            1,
            None,
            None,
            Some(window_class::instance()?),
            Some(state as *const core::ffi::c_void),
        )?
    };
    Ok(hwnd)
}

pub(crate) fn show(hwnd: HWND, popup: FindPopup) {
    // SAFETY: plain query of a live window.
    let was_visible = unsafe { IsWindowVisible(hwnd).as_bool() };
    let show_empty = popup.rows.is_empty() && !popup.query.trim().is_empty();
    let layout = FindPopupLayout::for_popup(popup.rows.len(), show_empty);
    let style = popup.style;
    // SAFETY: `hwnd` is live and the borrow does not re-enter.
    let info = unsafe {
        with_state(hwnd, |state| {
            let (work_area, scale) = if was_visible && let Some(area) = state.work_area {
                (area, state.scale)
            } else {
                let anchor = cursor_pos();
                let area = work_area_at(anchor);
                let scale = dpi::scale_for(dpi::monitor_dpi_at(anchor));
                state.work_area = Some(area);
                (area, scale)
            };
            state.scale = scale;
            state.hovered = state.hovered.filter(|&i| i < popup.rows.len());
            state.popup = Some(popup);
            let restyle = state.applied_style.replace(style) != Some(style);
            (work_area, scale, restyle)
        })
    };
    let Some((work_area, scale, restyle)) = info else {
        return;
    };
    let width = (layout.width as f32 * scale).round() as i32;
    let height = (layout.height as f32 * scale).round() as i32;
    let origin = find_popup_origin_for(work_area, width, height);
    if restyle {
        dwm::apply_style(hwnd, style, dwm::Material::Accent, dwm::BorderOwner::Dwm);
    }
    // SAFETY: `hwnd` is live; SWP_NOACTIVATE keeps focus on the foreground app.
    unsafe {
        let _ = SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            origin.x,
            origin.y,
            width,
            height,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
        let _ = InvalidateRect(Some(hwnd), None, false);
    }
}

pub(crate) fn hide(hwnd: HWND) {
    // SAFETY: `hwnd` is live; borrow does not re-enter.
    unsafe {
        if GetCapture() == hwnd {
            let _ = ReleaseCapture();
        }
        with_state(hwnd, |state| {
            state.work_area = None;
            state.hovered = None;
            state.pressed = None;
        });
        let _ = ShowWindow(hwnd, SW_HIDE);
    }
}

unsafe fn with_state<R>(window: HWND, f: impl FnOnce(&mut FindPopupState) -> R) -> Option<R> {
    // SAFETY: this window class always stores a `FindPopupState`.
    unsafe { window_state::with_state::<FindPopupState, R>(window, f) }
}

unsafe fn row_at(window: HWND, lparam: LPARAM) -> Option<usize> {
    // SAFETY: live window state borrow.
    unsafe {
        with_state(window, |state| {
            let popup = state.popup.as_ref()?;
            let show_empty = popup.rows.is_empty() && !popup.query.trim().is_empty();
            let point = Point::new(
                (loword(lparam.0) as f32 / state.scale) as i32,
                (hiword(lparam.0) as f32 / state.scale) as i32,
            );
            FindPopupLayout::for_popup(popup.rows.len(), show_empty).row_at(point)
        })
        .flatten()
    }
}

unsafe fn paint(window: HWND) {
    // SAFETY: state borrows are short; painter and popup are checked out.
    unsafe {
        let checked_out = with_state(window, |state| {
            let popup = state.popup.take()?;
            let painter = state.painter.take()?;
            Some((painter, popup, state.hovered, state.scale))
        })
        .flatten();
        let Some((mut painter, popup, hovered, scale)) = checked_out else {
            let _ = ValidateRect(Some(window), None);
            return;
        };
        if let Err(error) = painter.paint(window, &popup, hovered, scale) {
            tracing::error!(%error, "find pop-up paint failed");
        }
        with_state(window, |state| {
            state.painter = Some(painter);
            if state.popup.is_none() {
                state.popup = Some(popup);
            }
        });
    }
}

unsafe fn set_hovered(window: HWND, hovered: Option<usize>) {
    // SAFETY: live window state borrow.
    unsafe {
        let changed = with_state(window, |state| {
            std::mem::replace(&mut state.hovered, hovered) != hovered
        });
        if changed == Some(true) {
            let _ = InvalidateRect(Some(window), None, false);
        }
    }
}

unsafe extern "system" fn wndproc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: called by Windows with valid message arguments.
    unsafe {
        match message {
            WM_NCCREATE => {
                window_state::attach_create_param::<FindPopupState>(window, lparam);
                DefWindowProcW(window, message, wparam, lparam)
            }
            WM_PAINT => {
                paint(window);
                LRESULT(0)
            }
            WM_ERASEBKGND => LRESULT(1),
            WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
            WM_DPICHANGED => LRESULT(0),
            WM_MOUSEMOVE => {
                let start_tracking = with_state(window, |state| {
                    !std::mem::replace(&mut state.tracking_leave, true)
                });
                if start_tracking == Some(true) {
                    let mut track = TRACKMOUSEEVENT {
                        cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: window,
                        dwHoverTime: 0,
                    };
                    let _ = TrackMouseEvent(&mut track);
                }
                let hovered = row_at(window, lparam);
                set_hovered(window, hovered);
                LRESULT(0)
            }
            WM_MOUSELEAVE => {
                with_state(window, |state| {
                    state.tracking_leave = false;
                    state.pressed = None;
                });
                set_hovered(window, None);
                LRESULT(0)
            }
            WM_LBUTTONDOWN => {
                SetCapture(window);
                let pressed = row_at(window, lparam);
                with_state(window, |state| state.pressed = pressed);
                LRESULT(0)
            }
            WM_LBUTTONUP => {
                let _ = ReleaseCapture();
                let released = row_at(window, lparam);
                let pressed = with_state(window, |state| state.pressed.take()).flatten();
                if let Some(index) = pressed.filter(|index| Some(*index) == released) {
                    let shift = GetKeyState(VK_SHIFT.0 as i32) < 0;
                    runtime::dispatch(Event::FindPopup(FindPopupEvent::Click { index, shift }));
                }
                LRESULT(0)
            }
            WM_CAPTURECHANGED => {
                with_state(window, |state| state.pressed = None);
                LRESULT(0)
            }
            WM_NCDESTROY => {
                window_state::free::<FindPopupState>(window);
                DefWindowProcW(window, message, wparam, lparam)
            }
            _ => DefWindowProcW(window, message, wparam, lparam),
        }
    }
}
