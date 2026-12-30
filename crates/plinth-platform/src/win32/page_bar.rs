//! Floating desktop page switcher bar window (ROADMAP F-12, D40): mirrors
//! `win32/zoom_bar.rs` at the bottom center of the active monitor's work area.
//! Never activates, so showing or clicking it never steals focus.

use plinth_core::geometry::Point;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{InvalidateRect, ValidateRect};
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, GetWindowRect, HWND_TOPMOST, IsWindowVisible, MA_NOACTIVATE,
    SW_HIDE, SWP_NOACTIVATE, SWP_SHOWWINDOW, SetWindowPos, ShowWindow, WM_DPICHANGED,
    WM_ERASEBKGND, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEHWHEEL, WM_MOUSEMOVE,
    WM_MOUSEWHEEL, WM_NCCREATE, WM_NCDESTROY, WM_PAINT, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::{PCWSTR, w};

use crate::error::PlatformError;
use crate::input::{Event, PageBarAction};
use crate::render::SpaceStyle;
use crate::render::d2d::PageBarPainter;
use crate::render::page_bar::{PAGE_BAR_MARGIN, PageBar, PageBarLayout, page_bar_origin};
use crate::win32::system::{cursor_pos, hiword, loword};
use crate::win32::window_class::{self, WindowClass};
use crate::win32::{dpi, dwm, runtime, window_state};

const CLASS_NAME: PCWSTR = w!("PlinthPageBar");

struct PageBarState {
    bar: Option<PageBar>,
    labels: Vec<Vec<u16>>,
    layout: Option<PageBarLayout>,
    scale: f32,
    hovered: Option<PageBarAction>,
    pressed: Option<PageBarAction>,
    tracking_leave: bool,
    applied_style: Option<SpaceStyle>,
    painter: Option<PageBarPainter>,
}

pub(crate) fn create() -> Result<HWND, PlatformError> {
    window_class::register(WindowClass::new(CLASS_NAME, Some(wndproc)).arrow_cursor())?;
    let state = Box::into_raw(Box::new(PageBarState {
        bar: None,
        labels: Vec::new(),
        layout: None,
        scale: 1.0,
        hovered: None,
        pressed: None,
        tracking_leave: false,
        applied_style: None,
        painter: Some(PageBarPainter::default()),
    }));
    // SAFETY: plain Win32 window creation. Ownership passes to WM_NCCREATE and
    // is freed once in WM_NCDESTROY.
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST,
            CLASS_NAME,
            w!("Plinth pages"),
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

pub(crate) fn show(hwnd: HWND, bar: PageBar) {
    let scale = dpi::scale_for(dpi::monitor_dpi_at(bar.work_area.center()));
    let scaled = |value: i32| (value as f32 * scale).round() as i32;
    let max_logical_width =
        ((bar.work_area.width as f32 / scale).round() as i32 - 2 * PAGE_BAR_MARGIN).max(200);
    let layout = PageBarLayout::for_pages(&bar.pages, max_logical_width);
    let (width, height) = (scaled(layout.width), scaled(layout.height));
    let origin = page_bar_origin(bar.work_area, width, height, scaled(PAGE_BAR_MARGIN));
    let style = bar.style;
    let labels: Vec<Vec<u16>> = bar
        .pages
        .iter()
        .map(|page| page.name.encode_utf16().collect())
        .collect();
    // SAFETY: `hwnd` is the live page bar; the borrow does not re-enter.
    let restyle = unsafe {
        with_state(hwnd, |state| {
            state.labels = labels;
            state.layout = Some(layout);
            state.scale = scale;
            state.bar = Some(bar);
            state.applied_style.replace(style) != Some(style)
        })
    };
    if restyle == Some(true) {
        dwm::apply_style(hwnd, style, dwm::Material::Accent, dwm::BorderOwner::Dwm);
    }
    // SAFETY: `hwnd` is live; SetWindowPos only hits DefWindowProcW here.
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
    // SAFETY: `hwnd` is live; the borrow does not re-enter.
    unsafe {
        with_state(hwnd, |state| {
            state.hovered = None;
            state.pressed = None;
        });
        let _ = ShowWindow(hwnd, SW_HIDE);
    }
}

pub(crate) fn is_hovered(hwnd: HWND) -> bool {
    let mut rect = RECT::default();
    // SAFETY: plain queries on a live window.
    let visible =
        unsafe { IsWindowVisible(hwnd).as_bool() && GetWindowRect(hwnd, &mut rect).is_ok() };
    let cursor = cursor_pos();
    visible
        && cursor.x >= rect.left
        && cursor.x < rect.right
        && cursor.y >= rect.top
        && cursor.y < rect.bottom
}

unsafe fn with_state<R>(window: HWND, f: impl FnOnce(&mut PageBarState) -> R) -> Option<R> {
    // SAFETY: this window class always stores a `PageBarState`.
    unsafe { window_state::with_state::<PageBarState, R>(window, f) }
}

unsafe fn action_at(window: HWND, lparam: LPARAM) -> Option<PageBarAction> {
    // SAFETY: caller's contract on `window`.
    unsafe {
        with_state(window, |state| {
            let layout = state.layout.as_ref()?;
            let point = Point::new(
                (loword(lparam.0) as f32 / state.scale) as i32,
                (hiword(lparam.0) as f32 / state.scale) as i32,
            );
            layout.hit(point)
        })
        .flatten()
    }
}

unsafe fn paint(window: HWND) {
    // SAFETY: check out painter and data so rendering holds no state borrow.
    unsafe {
        let checked_out = with_state(window, |state| {
            let bar = state.bar.take()?;
            let layout = state.layout.take()?;
            let painter = state.painter.take()?;
            Some((
                painter,
                bar,
                std::mem::take(&mut state.labels),
                layout,
                state.hovered,
                state.scale,
            ))
        })
        .flatten();
        let Some((mut painter, bar, labels, layout, hovered, scale)) = checked_out else {
            let _ = ValidateRect(Some(window), None);
            return;
        };
        if let Err(error) = painter.paint(window, &bar, &labels, &layout, hovered, scale) {
            tracing::error!(%error, "page bar paint failed");
        }
        with_state(window, |state| {
            state.painter = Some(painter);
            if state.bar.is_none() {
                state.bar = Some(bar);
            }
            if state.layout.is_none() {
                state.layout = Some(layout);
            }
            if state.labels.is_empty() {
                state.labels = labels;
            }
        });
    }
}

unsafe fn on_mouse_move(window: HWND, lparam: LPARAM) {
    // SAFETY: short non-reentrant state borrows on a live window.
    unsafe {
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
        let hovered = action_at(window, lparam);
        set_hovered(window, hovered);
    }
}

unsafe fn set_hovered(window: HWND, hovered: Option<PageBarAction>) {
    // SAFETY: caller's contract on `window`.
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
    // SAFETY: called by Windows with valid arguments for `message`.
    unsafe {
        match message {
            WM_NCCREATE => {
                window_state::attach_create_param::<PageBarState>(window, lparam);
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
                on_mouse_move(window, lparam);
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
                let pressed = action_at(window, lparam);
                with_state(window, |state| state.pressed = pressed);
                LRESULT(0)
            }
            WM_LBUTTONUP => {
                let _ = ReleaseCapture();
                let released = action_at(window, lparam);
                let pressed = with_state(window, |state| state.pressed.take()).flatten();
                if let Some(action) = pressed.filter(|action| Some(*action) == released) {
                    // Last: the handler updates and re-shows the bar.
                    runtime::dispatch(Event::PageBar(action));
                }
                LRESULT(0)
            }
            WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
                let delta = hiword(wparam.0 as isize);
                if delta != 0 {
                    let forward = if message == WM_MOUSEHWHEEL {
                        delta > 0
                    } else {
                        delta < 0
                    };
                    let action = if forward {
                        PageBarAction::Next
                    } else {
                        PageBarAction::Prev
                    };
                    runtime::dispatch(Event::PageBar(action));
                }
                LRESULT(0)
            }
            WM_NCDESTROY => {
                window_state::free::<PageBarState>(window);
                DefWindowProcW(window, message, wparam, lparam)
            }
            _ => DefWindowProcW(window, message, wparam, lparam),
        }
    }
}
