//! Native topmost never-activated Direct2D Desktop overview map window
//! (ROADMAP F-47, D67).

use plinth_core::geometry::{Point, Rect};
use plinth_core::{OverviewHit, OverviewLayout, PageId, SpaceId, overview_popup_origin_for};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{InvalidateRect, ValidateRect};
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetCapture, ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, HWND_TOPMOST, IsWindowVisible, MA_NOACTIVATE, SW_HIDE,
    SWP_NOACTIVATE, SWP_SHOWWINDOW, SetWindowPos, ShowWindow, WM_CAPTURECHANGED, WM_DPICHANGED,
    WM_ERASEBKGND, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_NCCREATE,
    WM_NCDESTROY, WM_PAINT, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::{PCWSTR, w};

use crate::error::PlatformError;
use crate::input::{Event, OverviewEvent};
use crate::render::SpaceStyle;
use crate::render::d2d::{OverviewDrawState, OverviewPainter};
use crate::render::overview::OverviewPopup;
use crate::win32::system::{cursor_pos, drag_threshold, hiword, loword, work_area_at};
use crate::win32::window_class::{self, WindowClass};
use crate::win32::{dpi, dwm, runtime, window_state};

const CLASS_NAME: PCWSTR = w!("PlinthOverviewPopup");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OverviewPress {
    PagePill {
        monitor_index: usize,
        page: PageId,
    },
    Space {
        id: SpaceId,
        origin: Point,
        current: Point,
        dragging: bool,
        can_drag: bool,
    },
}

struct OverviewState {
    popup: Option<OverviewPopup>,
    layout: Option<OverviewLayout>,
    work_area: Option<Rect>,
    scale: f32,
    hovered: OverviewHit,
    press: Option<OverviewPress>,
    tracking_leave: bool,
    applied_style: Option<SpaceStyle>,
    painter: Option<OverviewPainter>,
}

/// Creates the Desktop overview pop-up window, initially hidden.
pub(crate) fn create() -> Result<HWND, PlatformError> {
    window_class::register(WindowClass::new(CLASS_NAME, Some(wndproc)).arrow_cursor())?;
    let state = Box::into_raw(Box::new(OverviewState {
        popup: None,
        layout: None,
        work_area: None,
        scale: 1.0,
        hovered: OverviewHit::None,
        press: None,
        tracking_leave: false,
        applied_style: None,
        painter: Some(OverviewPainter::default()),
    }));
    // SAFETY: plain Win32 window creation. Ownership of `state` transfers in
    // WM_NCCREATE and is freed once in WM_NCDESTROY.
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST,
            CLASS_NAME,
            w!("Desktop overview"),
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

pub(crate) fn show(hwnd: HWND, popup: OverviewPopup) {
    // SAFETY: plain visibility query on a live window.
    let was_visible = unsafe { IsWindowVisible(hwnd).as_bool() };
    let layout = OverviewLayout::compute(&popup.map);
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
            state.hovered = OverviewHit::None;
            state.press = None;
            let width = (layout.width as f32 * scale).round() as i32;
            let height = (layout.height as f32 * scale).round() as i32;
            state.popup = Some(popup);
            state.layout = Some(layout);
            let restyle = state.applied_style.replace(style) != Some(style);
            (work_area, width, height, restyle)
        })
    };
    let Some((work_area, width, height, restyle)) = info else {
        return;
    };
    let origin = overview_popup_origin_for(work_area, width, height);
    if restyle {
        dwm::apply_style(hwnd, style, dwm::Material::Accent, dwm::BorderOwner::Dwm);
    }
    // SAFETY: `hwnd` is live; SWP_NOACTIVATE avoids stealing foreground focus.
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
    // SAFETY: `hwnd` is live; state borrow does not re-enter.
    unsafe {
        if GetCapture() == hwnd {
            let _ = ReleaseCapture();
        }
        with_state(hwnd, |state| {
            state.work_area = None;
            state.hovered = OverviewHit::None;
            state.press = None;
        });
        let _ = ShowWindow(hwnd, SW_HIDE);
    }
}

unsafe fn with_state<R>(window: HWND, f: impl FnOnce(&mut OverviewState) -> R) -> Option<R> {
    // SAFETY: this window class always owns an `OverviewState`.
    unsafe { window_state::with_state::<OverviewState, R>(window, f) }
}

fn local_point(lparam: LPARAM, scale: f32) -> Point {
    let inv = 1.0 / scale.max(0.1);
    Point::new(
        (loword(lparam.0) as f32 * inv).round() as i32,
        (hiword(lparam.0) as f32 * inv).round() as i32,
    )
}

fn update_drag(
    press: &mut OverviewPress,
    point: Point,
    threshold_x: i32,
    threshold_y: i32,
) -> bool {
    let OverviewPress::Space {
        origin,
        current,
        dragging,
        can_drag,
        ..
    } = press
    else {
        return false;
    };
    if !*can_drag {
        return false;
    }
    *current = point;
    if !*dragging {
        let dx = (point.x - origin.x).abs();
        let dy = (point.y - origin.y).abs();
        if dx >= threshold_x.max(2) || dy >= threshold_y.max(2) {
            *dragging = true;
        }
    }
    *dragging
}

fn resolve_release(
    press: OverviewPress,
    released_hit: OverviewHit,
    popup: &OverviewPopup,
    layout: &OverviewLayout,
) -> Option<OverviewEvent> {
    match press {
        OverviewPress::PagePill {
            monitor_index,
            page,
        } => (released_hit
            == OverviewHit::PagePill {
                monitor_index,
                page,
            })
        .then_some(OverviewEvent::ClickPage(page)),
        OverviewPress::Space {
            id,
            origin,
            current,
            dragging,
            ..
        } => {
            if dragging {
                let delta = Point::new(current.x - origin.x, current.y - origin.y);
                let orig_rect = popup
                    .map
                    .spaces
                    .iter()
                    .find(|s| s.id == id)
                    .map(|s| s.rect)?;
                let drop = layout.map_drag(id, orig_rect, delta)?;
                Some(OverviewEvent::DragSpace {
                    id,
                    rect: drop.rect,
                    monitor: drop.monitor,
                })
            } else if released_hit == OverviewHit::Space(id) {
                Some(OverviewEvent::ClickSpace(id))
            } else {
                None
            }
        }
    }
}

unsafe fn paint(window: HWND) {
    // SAFETY: state borrows are short; painter, popup, and layout are checked out.
    unsafe {
        let checked_out = with_state(window, |state| {
            let popup = state.popup.take()?;
            let layout = state.layout.take()?;
            let painter = state.painter.take()?;
            let drag = match state.press {
                Some(OverviewPress::Space {
                    id,
                    origin,
                    current,
                    dragging: true,
                    ..
                }) => Some((id, Point::new(current.x - origin.x, current.y - origin.y))),
                _ => None,
            };
            Some((painter, popup, layout, state.hovered, drag, state.scale))
        })
        .flatten();
        let Some((mut painter, popup, layout, hovered, drag, scale)) = checked_out else {
            let _ = ValidateRect(Some(window), None);
            return;
        };
        let draw_state = OverviewDrawState {
            popup: &popup,
            layout: &layout,
            hovered,
            drag,
            scale,
        };
        if let Err(error) = painter.paint(window, &draw_state) {
            tracing::error!(%error, "overview pop-up paint failed");
        }
        with_state(window, |state| {
            state.painter = Some(painter);
            if state.popup.is_none() {
                state.popup = Some(popup);
                state.layout = Some(layout);
            }
        });
    }
}

unsafe extern "system" fn wndproc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: invoked by Windows with valid window-procedure arguments.
    unsafe {
        match message {
            WM_NCCREATE => {
                window_state::attach_create_param::<OverviewState>(window, lparam);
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
                let threshold = drag_threshold();
                let repaint = with_state(window, |state| {
                    let point = local_point(lparam, state.scale);
                    if let Some(press) = &mut state.press {
                        let tx = (threshold.width as f32 / state.scale.max(0.1)).round() as i32;
                        let ty = (threshold.height as f32 / state.scale.max(0.1)).round() as i32;
                        return update_drag(press, point, tx, ty);
                    }
                    let next = state
                        .layout
                        .as_ref()
                        .map_or(OverviewHit::None, |layout| layout.hit_test(point));
                    std::mem::replace(&mut state.hovered, next) != next
                });
                if repaint == Some(true) {
                    let _ = InvalidateRect(Some(window), None, false);
                }
                LRESULT(0)
            }
            WM_MOUSELEAVE => {
                let repaint = with_state(window, |state| {
                    state.tracking_leave = false;
                    std::mem::replace(&mut state.hovered, OverviewHit::None) != OverviewHit::None
                });
                if repaint == Some(true) {
                    let _ = InvalidateRect(Some(window), None, false);
                }
                LRESULT(0)
            }
            WM_LBUTTONDOWN => {
                SetCapture(window);
                with_state(window, |state| {
                    let point = local_point(lparam, state.scale);
                    let Some(layout) = &state.layout else {
                        return;
                    };
                    let desktop_locked = state.popup.as_ref().is_some_and(|p| p.desktop_locked);
                    state.press = match layout.hit_test(point) {
                        OverviewHit::PagePill {
                            monitor_index,
                            page,
                        } => Some(OverviewPress::PagePill {
                            monitor_index,
                            page,
                        }),
                        OverviewHit::Space(id) => {
                            let can_drag = !desktop_locked
                                && layout.space(id).is_some_and(|mini| !mini.locked);
                            Some(OverviewPress::Space {
                                id,
                                origin: point,
                                current: point,
                                dragging: false,
                                can_drag,
                            })
                        }
                        OverviewHit::None => None,
                    };
                });
                LRESULT(0)
            }
            WM_LBUTTONUP => {
                let _ = ReleaseCapture();
                let (event, repaint) = with_state(window, |state| {
                    let point = local_point(lparam, state.scale);
                    let Some(press) = state.press.take() else {
                        return (None, false);
                    };
                    let was_dragging = matches!(press, OverviewPress::Space { dragging: true, .. });
                    let (Some(popup), Some(layout)) = (&state.popup, &state.layout) else {
                        return (None, was_dragging);
                    };
                    let released_hit = layout.hit_test(point);
                    let event = resolve_release(press, released_hit, popup, layout);
                    (event, was_dragging)
                })
                .unwrap_or((None, false));
                if repaint {
                    let _ = InvalidateRect(Some(window), None, false);
                }
                if let Some(event) = event {
                    runtime::dispatch(Event::Overview(event));
                }
                LRESULT(0)
            }
            WM_CAPTURECHANGED => {
                let repaint = with_state(window, |state| state.press.take().is_some());
                if repaint == Some(true) {
                    let _ = InvalidateRect(Some(window), None, false);
                }
                LRESULT(0)
            }
            WM_NCDESTROY => {
                window_state::free::<OverviewState>(window);
                DefWindowProcW(window, message, wparam, lparam)
            }
            _ => DefWindowProcW(window, message, wparam, lparam),
        }
    }
}

#[cfg(test)]
mod tests {
    use plinth_core::theme::Color;
    use plinth_core::{MonitorId, OverviewMap, OverviewMonitor, OverviewPagePill, OverviewSpace};

    use super::*;

    fn sample_popup(locked: bool, desktop_locked: bool) -> (OverviewPopup, OverviewLayout) {
        let map = OverviewMap {
            monitors: vec![OverviewMonitor {
                id: MonitorId::new("m1"),
                name: "Primary".into(),
                rect: Rect::new(0, 0, 1920, 1080),
                work: Rect::new(0, 0, 1920, 1040),
                dpi: 96,
                primary: true,
                pages: vec![
                    OverviewPagePill {
                        id: PageId(1),
                        name: "Work".into(),
                        active: true,
                    },
                    OverviewPagePill {
                        id: PageId(2),
                        name: "Play".into(),
                        active: false,
                    },
                ],
                active_page: Some(PageId(1)),
            }],
            spaces: vec![OverviewSpace {
                id: SpaceId(1),
                title: "Apps".into(),
                rect: Rect::new(100, 100, 320, 240),
                monitor_index: Some(0),
                page: Some(PageId(1)),
                pinned: false,
                folded: false,
                locked,
                is_lens: false,
                tab_count: 1,
                on_active_page: true,
                parked: false,
            }],
        };
        let layout = OverviewLayout::compute(&map);
        let popup = OverviewPopup {
            map,
            focused: None,
            desktop_locked,
            style: SpaceStyle::default(),
            tint: Color::rgb(30, 30, 30),
            text: Color::rgb(240, 240, 240),
            muted: Color::rgb(160, 160, 160),
            accent: Color::rgb(0, 120, 215),
            hover: Color::rgba(255, 255, 255, 40),
            selected_fill: Color::rgba(0, 120, 215, 80),
            border: Color::rgba(255, 255, 255, 60),
        };
        (popup, layout)
    }

    #[test]
    fn small_move_clicks_space_and_large_drag_emits_drag_space() {
        let (popup, layout) = sample_popup(false, false);
        let center = layout.space(SpaceId(1)).unwrap().rect.center();
        let mut press = OverviewPress::Space {
            id: SpaceId(1),
            origin: center,
            current: center,
            dragging: false,
            can_drag: true,
        };
        assert!(!update_drag(
            &mut press,
            Point::new(center.x + 1, center.y + 1),
            4,
            4
        ));
        assert_eq!(
            resolve_release(press, OverviewHit::Space(SpaceId(1)), &popup, &layout),
            Some(OverviewEvent::ClickSpace(SpaceId(1)))
        );

        assert!(update_drag(
            &mut press,
            Point::new(center.x + 40, center.y + 20),
            4,
            4
        ));
        let event = resolve_release(press, OverviewHit::None, &popup, &layout);
        assert!(matches!(
            event,
            Some(OverviewEvent::DragSpace {
                id: SpaceId(1),
                monitor: Some(_),
                ..
            })
        ));
    }

    #[test]
    fn locked_space_cannot_drag_and_falls_back_to_click() {
        let (popup, layout) = sample_popup(true, false);
        let center = layout.space(SpaceId(1)).unwrap().rect.center();
        let mut press = OverviewPress::Space {
            id: SpaceId(1),
            origin: center,
            current: center,
            dragging: false,
            can_drag: false,
        };
        assert!(!update_drag(
            &mut press,
            Point::new(center.x + 50, center.y + 30),
            4,
            4
        ));
        assert_eq!(
            resolve_release(press, OverviewHit::Space(SpaceId(1)), &popup, &layout),
            Some(OverviewEvent::ClickSpace(SpaceId(1)))
        );
    }

    #[test]
    fn page_pill_press_emits_click_page_only_when_released_on_same_pill() {
        let (popup, layout) = sample_popup(false, false);
        let press = OverviewPress::PagePill {
            monitor_index: 0,
            page: PageId(2),
        };
        assert_eq!(
            resolve_release(
                press,
                OverviewHit::PagePill {
                    monitor_index: 0,
                    page: PageId(2),
                },
                &popup,
                &layout,
            ),
            Some(OverviewEvent::ClickPage(PageId(2)))
        );
        assert_eq!(
            resolve_release(press, OverviewHit::None, &popup, &layout),
            None
        );
    }
}
