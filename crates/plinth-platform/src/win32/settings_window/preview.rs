//! The space preview field (`FieldKind::SpacePreview`): a styled picture of a
//! space in the settings window with an X on each item and a trailing + tile
//! (ROADMAP F-53). It is a child window of its page, painted with GDI into a
//! back buffer, and reports clicks as `SettingsEvent`s.
//!
//! Its data lives with the field in the settings window's state (found from
//! the control id, like every field control), so a refreshed form only needs
//! a repaint. The window's own state is the view: the scroll offset, the hover,
//! and the pressed target, behind `GWLP_USERDATA` and freed in `WM_NCDESTROY`.
//!
//! It scrolls with the wheel and supports keyboard navigation (`WS_TABSTOP`,
//! arrow keys scrolling the focused tile into view, `Delete` to remove a
//! focused item, and `Enter` on the `+` tile to add one), leaving `Tab` and
//! `Esc` to the dialog manager.

use plinth_core::geometry::{Point, Rect, Size};
use windows::Win32::Foundation::{POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    BitBlt, ClientToScreen, CreateCompatibleBitmap, CreateCompatibleDC, DT_EDITCONTROL, DT_LEFT,
    DeleteDC, GetStockObject, IntersectClipRect, NULL_BRUSH, NULL_PEN, PS_DASH, RestoreDC, SRCCOPY,
    SaveDC,
};
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SetFocus, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, VK_DELETE, VK_DOWN, VK_LEFT, VK_RETURN,
    VK_RIGHT, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DLGC_WANTARROWS, DLGC_WANTMESSAGE, GA_ROOT, GetAncestor, GetDlgCtrlID, IDC_ARROW, IDC_HAND,
    LoadCursorW, MSG, SetCursor, WM_CHAR, WM_GETDLGCODE, WM_KEYDOWN, WM_KILLFOCUS, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_SETCURSOR, WM_SETFOCUS,
};

use super::build::scaled;
use super::commands::colorref;
use super::paint::{blend, blit_icon};
pub(super) use super::preview_layout::PREVIEW_HEIGHT;
use super::preview_layout::{PreviewHit, PreviewLayout, PreviewNav, TILE_HEIGHT};
use super::*;
use crate::ui::SpacePreview;

const RADIUS: i32 = 8;
const SCROLL_THUMB_WIDTH: i32 = 4;
/// Half the length and the thickness of the + tile's bars.
const PLUS_ARM: i32 = 9;
const PLUS_THICKNESS: i32 = 2;
/// Bit 30 of `WM_KEYDOWN`'s `lParam`: set on auto-repeated key presses.
const KEY_REPEAT_BIT: isize = 1 << 30;

/// The window's view state.
#[derive(Debug, Default)]
struct PreviewView {
    scroll: i32,
    hover: Option<PreviewHit>,
    pressed: Option<PreviewHit>,
    focused: bool,
    focus_tile: usize,
    tracking: bool,
}

/// What painting and clicks need from the settings window's state.
struct FieldData {
    field: u32,
    enabled: bool,
    preview: SpacePreview,
    colors: UiColors,
    /// The field's background: a card's fill when it sits on one.
    background: Color,
    font: HFONT,
    dpi: u32,
}

/// The field this preview window shows, read from the settings window.
unsafe fn field_data(window: HWND) -> Option<FieldData> {
    // SAFETY: `window` is our live preview window; the settings window's
    // state is only read and cloned under the borrow.
    unsafe {
        let settings = GetAncestor(window, GA_ROOT);
        let index = (GetDlgCtrlID(window) as usize).checked_sub(CONTROL_BASE)? / 4;
        with_state(settings, |state| {
            let (field, _) = state.fields.get(index)?;
            let FieldKind::SpacePreview(preview) = &field.kind else {
                return None;
            };
            Some(FieldData {
                field: field.id,
                enabled: field.enabled,
                preview: preview.clone(),
                colors: state.colors,
                background: state.field_background(index).0,
                font: state.fonts.body,
                dpi: state.dpi,
            })
        })
        .flatten()
    }
}

/// Runs `f` with a short-lived borrow of the preview's own view state. `f`
/// must not call anything that can re-enter `preview_wndproc`.
unsafe fn with_view<R>(window: HWND, f: impl FnOnce(&mut PreviewView) -> R) -> Option<R> {
    // SAFETY: preview windows always hold a `PreviewView`; the caller rules
    // out re-entry.
    unsafe { window_state::with_state(window, f) }
}

unsafe fn layout_of(window: HWND, data: &FieldData) -> PreviewLayout {
    let mut client = RECT::default();
    // SAFETY: `window` is our live window.
    let _ = unsafe { GetClientRect(window, &mut client) };
    PreviewLayout::new(
        Size::new(client.right, client.bottom),
        data.dpi,
        data.preview.items.len(),
    )
}

pub(super) unsafe extern "system" fn preview_wndproc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: called by Windows with valid arguments for `message`. The view
    // is only touched within one message, and the event dispatch that may
    // destroy the window is the last thing a branch does.
    unsafe {
        match message {
            WM_NCCREATE => {
                let view = Box::into_raw(Box::new(PreviewView::default()));
                window_state::attach(window, view);
                DefWindowProcW(window, message, wparam, lparam)
            }
            WM_ERASEBKGND => LRESULT(1),
            WM_GETDLGCODE => preview_dlg_code(lparam),
            WM_SETFOCUS => {
                on_focus_gained(window);
                LRESULT(0)
            }
            WM_KILLFOCUS => {
                with_view(window, |view| view.focused = false);
                let _ = InvalidateRect(Some(window), None, false);
                LRESULT(0)
            }
            WM_KEYDOWN => {
                let vk = wparam.0 as u16;
                if let Some(dir) = nav_key(vk) {
                    move_focus(window, dir);
                    LRESULT(0)
                } else if vk == VK_DELETE.0 || vk == VK_RETURN.0 {
                    on_activate_key(window, vk, lparam);
                    LRESULT(0)
                } else {
                    DefWindowProcW(window, message, wparam, lparam)
                }
            }
            WM_CHAR if wparam.0 == 0x0D => LRESULT(0),
            WM_PAINT => {
                paint(window);
                LRESULT(0)
            }
            WM_MOUSEMOVE => {
                on_mouse_move(window, mouse_point(lparam));
                LRESULT(0)
            }
            WM_MOUSELEAVE => {
                let had_hover = with_view(window, |view| {
                    view.tracking = false;
                    view.pressed = None;
                    view.hover.take().is_some()
                });
                if had_hover == Some(true) {
                    let _ = InvalidateRect(Some(window), None, false);
                }
                LRESULT(0)
            }
            WM_LBUTTONDOWN => {
                on_button_down(window, mouse_point(lparam));
                LRESULT(0)
            }
            WM_LBUTTONUP => {
                on_click(window, mouse_point(lparam));
                LRESULT(0)
            }
            WM_MOUSEWHEEL => {
                let delta = ((wparam.0 >> 16) & 0xFFFF) as u16 as i16 as i32;
                scroll_by(window, delta);
                LRESULT(0)
            }
            WM_SETCURSOR => {
                let hand = with_view(window, |view| {
                    matches!(view.hover, Some(PreviewHit::Remove(_) | PreviewHit::Add))
                }) == Some(true);
                let shape = if hand { IDC_HAND } else { IDC_ARROW };
                if let Ok(cursor) = LoadCursorW(None, shape) {
                    SetCursor(Some(cursor));
                }
                LRESULT(1)
            }
            WM_NCDESTROY => {
                window_state::free::<PreviewView>(window);
                DefWindowProcW(window, message, wparam, lparam)
            }
            _ => DefWindowProcW(window, message, wparam, lparam),
        }
    }
}

/// Claims arrow keys for tile navigation and Enter/Delete for tile activation
/// while leaving Tab and Esc to `IsDialogMessageW`.
unsafe fn preview_dlg_code(lparam: LPARAM) -> LRESULT {
    let mut code = DLGC_WANTARROWS;
    let msg = lparam.0 as *const MSG;
    if !msg.is_null() {
        // SAFETY: Windows passes a valid `MSG` pointer when `lparam` is non-null.
        let msg = unsafe { &*msg };
        let wants = (msg.message == WM_KEYDOWN
            && (msg.wParam.0 == VK_RETURN.0 as usize || msg.wParam.0 == VK_DELETE.0 as usize))
            || (msg.message == WM_CHAR && msg.wParam.0 == 0x0D);
        if wants {
            code |= DLGC_WANTMESSAGE;
        }
    }
    LRESULT(code as isize)
}

fn nav_key(vk: u16) -> Option<PreviewNav> {
    match vk {
        k if k == VK_LEFT.0 => Some(PreviewNav::Left),
        k if k == VK_RIGHT.0 => Some(PreviewNav::Right),
        k if k == VK_UP.0 => Some(PreviewNav::Up),
        k if k == VK_DOWN.0 => Some(PreviewNav::Down),
        _ => None,
    }
}

unsafe fn on_focus_gained(window: HWND) {
    // SAFETY: our own window; borrows end before invalidation.
    unsafe {
        if let Some(data) = field_data(window) {
            let layout = layout_of(window, &data);
            with_view(window, |view| {
                view.focused = true;
                view.focus_tile = view.focus_tile.min(layout.tiles - 1);
                view.scroll = layout.scroll_to_tile(view.focus_tile, view.scroll);
            });
        } else {
            with_view(window, |view| view.focused = true);
        }
        let _ = InvalidateRect(Some(window), None, false);
    }
}

unsafe fn move_focus(window: HWND, dir: PreviewNav) {
    // SAFETY: our own window and view.
    unsafe {
        let Some(data) = field_data(window) else {
            return;
        };
        if !data.enabled {
            return;
        }
        let layout = layout_of(window, &data);
        let changed = with_view(window, |view| {
            let next = layout.move_focus(view.focus_tile, dir);
            let scroll = layout.scroll_to_tile(next, view.scroll);
            let scrolled = scroll != view.scroll;
            let moved = next != view.focus_tile;
            if moved {
                view.focus_tile = next;
            }
            if scrolled {
                view.scroll = scroll;
                view.hover = None;
            }
            moved || scrolled
        });
        if changed == Some(true) {
            let _ = InvalidateRect(Some(window), None, false);
        }
    }
}

unsafe fn on_button_down(window: HWND, point: Point) {
    // SAFETY: our own window; state borrows end before `SetFocus`.
    unsafe {
        let Some(data) = field_data(window) else {
            return;
        };
        if !data.enabled {
            return;
        }
        let layout = layout_of(window, &data);
        let hit = with_view(window, |view| {
            let hit = layout.hit(point, view.scroll);
            view.pressed = hit;
            if let Some(hit) = hit {
                view.focus_tile = layout.tile_of(hit);
            }
            hit
        })
        .flatten();
        let _ = SetFocus(Some(window));
        if hit.is_some() {
            let _ = InvalidateRect(Some(window), None, false);
        }
    }
}

/// The client point in a mouse message's `lparam` (signed, because a
/// captured pointer can be left of or above the window).
fn mouse_point(lparam: LPARAM) -> Point {
    Point::new(
        (lparam.0 & 0xFFFF) as u16 as i16 as i32,
        ((lparam.0 >> 16) & 0xFFFF) as u16 as i16 as i32,
    )
}

unsafe fn hit_at(window: HWND, point: Point) -> Option<PreviewHit> {
    // SAFETY: reads our own window and the settings state.
    unsafe {
        let data = field_data(window)?;
        if !data.enabled {
            return None;
        }
        let scroll = with_view(window, |view| view.scroll).unwrap_or(0);
        layout_of(window, &data).hit(point, scroll)
    }
}

unsafe fn on_mouse_move(window: HWND, point: Point) {
    // SAFETY: our own window; TrackMouseEvent only arms WM_MOUSELEAVE.
    unsafe {
        let hit = hit_at(window, point);
        let Some((tracking, hover_changed)) = with_view(window, |view| {
            let changed = view.hover != hit;
            view.hover = hit;
            (view.tracking, changed)
        }) else {
            return;
        };
        if !tracking {
            // Ask for WM_MOUSELEAVE so the hover clears when the pointer
            // leaves.
            // https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-trackmouseevent
            let mut track = TRACKMOUSEEVENT {
                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: window,
                dwHoverTime: 0,
            };
            let tracking = TrackMouseEvent(&mut track).is_ok();
            with_view(window, |view| view.tracking = tracking);
        }
        if hover_changed {
            let _ = InvalidateRect(Some(window), None, false);
        }
    }
}

unsafe fn scroll_by(window: HWND, delta: i32) {
    // SAFETY: our own window and view.
    unsafe {
        let Some(data) = field_data(window) else {
            return;
        };
        let layout = layout_of(window, &data);
        // One wheel notch (WHEEL_DELTA, 120) scrolls half a tile row.
        let step = scaled(TILE_HEIGHT, data.dpi) / 2;
        let scrolled = with_view(window, |view| {
            let scroll = (view.scroll - delta * step / 120).clamp(0, layout.max_scroll());
            let changed = scroll != view.scroll;
            if changed {
                view.scroll = scroll;
                view.hover = None;
            }
            changed
        });
        if scrolled == Some(true) {
            let _ = InvalidateRect(Some(window), None, false);
        }
    }
}

/// Dispatches `hit`'s `SettingsEvent` (`Remove` or `Add`). Must be the final
/// action in its window-procedure branch because the handler may refresh or
/// destroy the settings window.
unsafe fn activate_hit(window: HWND, data: &FieldData, hit: PreviewHit) {
    let field = data.field;
    // SAFETY: `window` is our live preview; no state borrow is held when
    // `settings_event` runs as the final statement.
    unsafe {
        match hit {
            PreviewHit::Remove(index) => {
                settings_event(SettingsEvent::PreviewRemove { field, index });
            }
            PreviewHit::Add => {
                let layout = layout_of(window, data);
                let scroll = with_view(window, |view| view.scroll).unwrap_or(0);
                let tile = layout.tile(layout.tile_of(PreviewHit::Add), scroll);
                let mut anchor = POINT {
                    x: tile.x,
                    y: tile.y + tile.height,
                };
                let _ = ClientToScreen(window, &mut anchor);
                settings_event(SettingsEvent::PreviewAdd {
                    field,
                    x: anchor.x,
                    y: anchor.y,
                });
            }
            PreviewHit::Item(_) => {}
        }
    }
}

/// Handles `Delete` (remove focused item) and `Enter` (activate trailing `+`
/// tile) on the preview.
unsafe fn on_activate_key(window: HWND, vk: u16, lparam: LPARAM) {
    if lparam.0 & KEY_REPEAT_BIT != 0 {
        return;
    }
    // SAFETY: our own window; borrows end before `activate_hit` dispatches.
    unsafe {
        let Some(data) = field_data(window) else {
            return;
        };
        if !data.enabled {
            return;
        }
        let layout = layout_of(window, &data);
        let Some((hit, scrolled)) = with_view(window, |view| {
            view.focus_tile = view.focus_tile.min(layout.tiles - 1);
            let scroll = layout.scroll_to_tile(view.focus_tile, view.scroll);
            let scrolled = scroll != view.scroll;
            if scrolled {
                view.scroll = scroll;
                view.hover = None;
            }
            (
                layout.key_action(view.focus_tile, vk == VK_DELETE.0, vk == VK_RETURN.0),
                scrolled,
            )
        }) else {
            return;
        };
        if scrolled {
            let _ = InvalidateRect(Some(window), None, false);
        }
        if let Some(hit) = hit {
            activate_hit(window, &data, hit);
        }
    }
}

/// A release over the same X or + it was pressed on reports it.
unsafe fn on_click(window: HWND, point: Point) {
    // SAFETY: our own window; `activate_hit` dispatches as the last call,
    // because the handler may rebuild or destroy the settings window.
    unsafe {
        let hit = hit_at(window, point);
        let pressed = with_view(window, |view| view.pressed.take()).flatten();
        if hit.is_none() || hit != pressed {
            return;
        }
        let Some(data) = field_data(window) else {
            return;
        };
        if let Some(hit) = hit {
            activate_hit(window, &data, hit);
        }
    }
}

/// Paints the preview into a back buffer, then copies it to the window.
unsafe fn paint(window: HWND) {
    // SAFETY: standard BeginPaint/EndPaint on our window; every GDI object
    // created here is selected out and deleted before returning.
    unsafe {
        let mut ps = PAINTSTRUCT::default();
        let dc = BeginPaint(window, &mut ps);
        let mut client = RECT::default();
        let _ = GetClientRect(window, &mut client);
        let (width, height) = (client.right, client.bottom);
        if let Some(data) = field_data(window)
            && width > 0
            && height > 0
        {
            let buffer = CreateCompatibleDC(Some(dc));
            let bitmap = CreateCompatibleBitmap(dc, width, height);
            let previous = SelectObject(buffer, HGDIOBJ(bitmap.0));
            let layout = layout_of(window, &data);
            let (scroll, hover, focus) = with_view(window, |view| {
                let focus =
                    (view.focused && data.enabled).then_some(view.focus_tile.min(layout.tiles - 1));
                (view.scroll, view.hover, focus)
            })
            .unwrap_or((0, None, None));
            let scroll = scroll.min(layout.max_scroll());
            draw(buffer, &data, &layout, scroll, hover, focus, client);
            let _ = BitBlt(dc, 0, 0, width, height, Some(buffer), 0, 0, SRCCOPY);
            SelectObject(buffer, previous);
            let _ = DeleteObject(HGDIOBJ(bitmap.0));
            let _ = DeleteDC(buffer);
        }
        let _ = EndPaint(window, &ps);
    }
}

unsafe fn draw(
    dc: HDC,
    data: &FieldData,
    layout: &PreviewLayout,
    scroll: i32,
    hover: Option<PreviewHit>,
    focus: Option<usize>,
    client: RECT,
) {
    let s = |value| scaled(value, data.dpi);
    let preview = &data.preview;
    let dim = |color: Color| {
        if data.enabled {
            color
        } else {
            blend(color, data.background, 0.5)
        }
    };
    let radius = s(RADIUS);
    // SAFETY: `dc` is the back buffer; objects are restored and deleted.
    unsafe {
        fill_rect(dc, client, data.background);
        // The space: its body, then the title bar clipped to its height, so
        // both share the rounded outline.
        round_rect(dc, client, radius, Some(dim(preview.fill)), None);
        let saved = SaveDC(dc);
        let title = layout.title;
        IntersectClipRect(
            dc,
            title.x,
            title.y,
            title.x + title.width,
            title.y + title.height,
        );
        round_rect(dc, client, radius, Some(dim(preview.title_fill)), None);
        let _ = RestoreDC(dc, saved);
        SetBkMode(dc, TRANSPARENT);
        draw_text(
            dc,
            data.font,
            &preview.title,
            RECT {
                left: s(12),
                top: 0,
                right: title.width - s(12),
                bottom: title.height,
            },
            dim(preview.text),
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
        );

        let content = layout.content;
        let saved = SaveDC(dc);
        IntersectClipRect(
            dc,
            content.x,
            content.y,
            content.x + content.width,
            content.y + content.height - s(2),
        );
        let hovered_tile = hover.map(|hit| layout.tile_of(hit));
        for index in 0..=preview.items.len() {
            let tile = layout.tile(index, scroll);
            if !tile.intersects(content) {
                continue;
            }
            if hovered_tile == Some(index) {
                let wash = blend(preview.fill, preview.text, 0.10);
                round_rect(dc, rect_of(tile), s(6), Some(wash), None);
            }
            match preview.items.get(index) {
                Some(item) => {
                    draw_icon(dc, item.icon.as_ref(), layout.icon(tile), preview, data);
                    draw_text(
                        dc,
                        data.font,
                        &item.label,
                        rect_of(layout.label(tile)),
                        dim(preview.text),
                        DT_CENTER | DT_WORDBREAK | DT_EDITCONTROL | DT_END_ELLIPSIS,
                    );
                    let remove_hovered = hover == Some(PreviewHit::Remove(index));
                    draw_remove_button(dc, layout.remove_button(tile), remove_hovered, data);
                }
                None => draw_add_tile(dc, layout, tile, data),
            }
            if focus == Some(index) {
                let inset = s(1);
                let mut ring = rect_of(tile);
                ring.left += inset;
                ring.top += inset;
                ring.right -= inset;
                ring.bottom -= inset;
                let _ = DrawFocusRect(dc, &ring);
            }
        }
        let _ = RestoreDC(dc, saved);

        let max_scroll = layout.max_scroll();
        if max_scroll > 0 {
            let track = content.height - s(8);
            let total = track + max_scroll;
            let thumb = (track * track / total).max(s(24));
            let top = content.y + s(4) + (track - thumb) * scroll / max_scroll;
            let width = s(SCROLL_THUMB_WIDTH);
            let bar = RECT {
                left: content.width - width - s(3),
                top,
                right: content.width - s(3),
                bottom: top + thumb,
            };
            round_rect(
                dc,
                bar,
                width,
                Some(blend(preview.fill, preview.text, 0.35)),
                None,
            );
        }
        // The outline last, over everything.
        round_rect(dc, client, radius, None, Some(data.colors.divider));
    }
}

unsafe fn draw_icon(
    dc: HDC,
    icon: Option<&crate::render::Icon>,
    at: Rect,
    preview: &SpacePreview,
    data: &FieldData,
) {
    // SAFETY: drawing into the back buffer.
    unsafe {
        let Some(icon) = icon else {
            let placeholder = blend(preview.fill, preview.text, 0.2);
            round_rect(
                dc,
                rect_of(at),
                scaled(6, data.dpi),
                Some(placeholder),
                None,
            );
            return;
        };
        blit_icon(dc, icon, rect_of(at), if data.enabled { 255 } else { 128 });
    }
}

/// The X: a small circle, red while hovered, with a cross.
unsafe fn draw_remove_button(dc: HDC, at: Rect, hovered: bool, data: &FieldData) {
    let preview = &data.preview;
    let (fill, ink) = if hovered {
        (DELETE_RED, Color::rgb(0xFF, 0xFF, 0xFF))
    } else {
        (blend(preview.fill, preview.text, 0.25), preview.text)
    };
    // SAFETY: drawing into the back buffer.
    unsafe {
        round_rect(dc, rect_of(at), at.width, Some(fill), None);
        draw_text(
            dc,
            data.font,
            "\u{2715}",
            rect_of(at),
            ink,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );
    }
}

/// The + tile: a dashed outline around a large plus, and a caption.
unsafe fn draw_add_tile(dc: HDC, layout: &PreviewLayout, tile: Rect, data: &FieldData) {
    let preview = &data.preview;
    let s = |value| scaled(value, data.dpi);
    let ink = blend(preview.fill, preview.text, 0.7);
    let icon = layout.icon(tile);
    // SAFETY: drawing into the back buffer; the pen is deleted below.
    unsafe {
        let pen = CreatePen(PS_DASH, 1, colorref(ink));
        let old_pen = SelectObject(dc, HGDIOBJ(pen.0));
        let old_brush = SelectObject(dc, GetStockObject(NULL_BRUSH));
        let _ = RoundRect(
            dc,
            icon.x,
            icon.y,
            icon.x + icon.width,
            icon.y + icon.height,
            s(8),
            s(8),
        );
        SelectObject(dc, old_brush);
        SelectObject(dc, old_pen);
        let _ = DeleteObject(HGDIOBJ(pen.0));
        // The plus as two bars, so it is crisp and in scale with the tile at
        // any DPI (a text glyph at the UI font size looked lost in it).
        let center = icon.center();
        let (half, thick) = (s(PLUS_ARM), s(PLUS_THICKNESS).max(2));
        for bar in [
            Rect::new(center.x - half, center.y - thick / 2, 2 * half, thick),
            Rect::new(center.x - thick / 2, center.y - half, thick, 2 * half),
        ] {
            fill_rect(dc, rect_of(bar), ink);
        }
        draw_text(
            dc,
            data.font,
            "New shortcut",
            rect_of(layout.label(tile)),
            ink,
            DT_CENTER | DT_WORDBREAK | DT_EDITCONTROL | DT_END_ELLIPSIS,
        );
    }
}

fn rect_of(rect: Rect) -> RECT {
    RECT {
        left: rect.x,
        top: rect.y,
        right: rect.x + rect.width,
        bottom: rect.y + rect.height,
    }
}

unsafe fn fill_rect(dc: HDC, rect: RECT, color: Color) {
    // SAFETY: the brush is deleted after the fill.
    unsafe {
        let brush = CreateSolidBrush(colorref(color));
        FillRect(dc, &rect, brush);
        let _ = DeleteObject(HGDIOBJ(brush.0));
    }
}

/// A rounded rectangle filled with `fill` and outlined with `edge`; `None`
/// leaves that part out.
unsafe fn round_rect(dc: HDC, rect: RECT, radius: i32, fill: Option<Color>, edge: Option<Color>) {
    // SAFETY: created objects are selected out and deleted; stock objects
    // need no deletion.
    unsafe {
        let brush = fill.map(|color| CreateSolidBrush(colorref(color)));
        let pen = edge.map(|color| CreatePen(PS_SOLID, 1, colorref(color)));
        let old_brush = SelectObject(
            dc,
            brush.map_or(GetStockObject(NULL_BRUSH), |brush| HGDIOBJ(brush.0)),
        );
        let old_pen = SelectObject(
            dc,
            pen.map_or(GetStockObject(NULL_PEN), |pen| HGDIOBJ(pen.0)),
        );
        // A null pen draws nothing, and GDI then stops one pixel short on the
        // right and bottom, so grow the shape to cover the whole rectangle.
        let grow = i32::from(edge.is_none());
        let _ = RoundRect(
            dc,
            rect.left,
            rect.top,
            rect.right + grow,
            rect.bottom + grow,
            radius,
            radius,
        );
        SelectObject(dc, old_pen);
        SelectObject(dc, old_brush);
        if let Some(brush) = brush {
            let _ = DeleteObject(HGDIOBJ(brush.0));
        }
        if let Some(pen) = pen {
            let _ = DeleteObject(HGDIOBJ(pen.0));
        }
    }
}

unsafe fn draw_text(
    dc: HDC,
    font: HFONT,
    text: &str,
    mut rect: RECT,
    color: Color,
    format: windows::Win32::Graphics::Gdi::DRAW_TEXT_FORMAT,
) {
    // SAFETY: the font is selected back out after drawing.
    unsafe {
        SetTextColor(dc, colorref(color));
        let previous = SelectObject(dc, HGDIOBJ(font.0));
        crate::win32::system::draw_text(dc, text, &mut rect, format | DT_NOPREFIX);
        SelectObject(dc, previous);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_has_tab_stop_claims_arrows_and_enter_and_tracks_focus() {
        use super::super::update::tests::{create_test_window, test_form};
        use crate::ui::PreviewItem;
        use windows::Win32::UI::Input::KeyboardAndMouse::{VK_ESCAPE, VK_LEFT, VK_TAB};
        use windows::Win32::UI::WindowsAndMessaging::{GWL_STYLE, GetWindowLongW};

        let mut form = test_form(1);
        form.pages[0].fields = vec![Field {
            id: 1,
            label: String::new(),
            kind: FieldKind::SpacePreview(SpacePreview {
                title: "Work".into(),
                items: vec![PreviewItem {
                    label: "App".into(),
                    icon: None,
                }],
                ..SpacePreview::default()
            }),
            enabled: true,
        }];
        // SAFETY: off-screen test settings window lives on this thread.
        unsafe {
            let window = create_test_window(&form);
            let preview = with_state(window.0, |state| state.fields[0].1.main)
                .flatten()
                .expect("preview control");
            assert_ne!(GetWindowLongW(preview, GWL_STYLE) as u32 & WS_TABSTOP.0, 0);

            let dlg_code = |vk: u16| {
                let msg = MSG {
                    hwnd: preview,
                    message: WM_KEYDOWN,
                    wParam: WPARAM(vk as usize),
                    ..Default::default()
                };
                SendMessageW(
                    preview,
                    WM_GETDLGCODE,
                    Some(WPARAM(vk as usize)),
                    Some(LPARAM(&raw const msg as isize)),
                )
                .0 as u32
            };
            assert_eq!(dlg_code(VK_LEFT.0), DLGC_WANTARROWS);
            assert_eq!(dlg_code(VK_TAB.0), DLGC_WANTARROWS);
            assert_eq!(dlg_code(VK_ESCAPE.0), DLGC_WANTARROWS);
            assert_eq!(dlg_code(VK_RETURN.0), DLGC_WANTARROWS | DLGC_WANTMESSAGE);
            assert_eq!(dlg_code(VK_DELETE.0), DLGC_WANTARROWS | DLGC_WANTMESSAGE);

            SendMessageW(preview, WM_SETFOCUS, None, None);
            assert_eq!(with_view(preview, |view| view.focused), Some(true));
            SendMessageW(preview, WM_KILLFOCUS, None, None);
            assert_eq!(with_view(preview, |view| view.focused), Some(false));
        }
    }

    #[test]
    fn arrow_keys_move_focus_and_scroll_focused_tile_into_view() {
        use super::super::update::tests::{create_test_window, test_form};
        use crate::ui::PreviewItem;

        let mut form = test_form(1);
        let items = (0..30)
            .map(|i| PreviewItem {
                label: format!("Item {i}"),
                icon: None,
            })
            .collect();
        form.pages[0].fields = vec![Field {
            id: 1,
            label: String::new(),
            kind: FieldKind::SpacePreview(SpacePreview {
                title: "Work".into(),
                items,
                ..SpacePreview::default()
            }),
            enabled: true,
        }];
        // SAFETY: off-screen test settings window lives on this thread.
        unsafe {
            let window = create_test_window(&form);
            let preview = with_state(window.0, |state| state.fields[0].1.main)
                .flatten()
                .expect("preview control");
            SendMessageW(preview, WM_SETFOCUS, None, None);

            // Step right once, then down across several rows to trigger scrolling.
            SendMessageW(preview, WM_KEYDOWN, Some(WPARAM(VK_RIGHT.0 as usize)), None);
            assert_eq!(with_view(preview, |view| view.focus_tile), Some(1));
            for _ in 0..6 {
                SendMessageW(preview, WM_KEYDOWN, Some(WPARAM(VK_DOWN.0 as usize)), None);
            }
            let (focus, scroll) =
                with_view(preview, |view| (view.focus_tile, view.scroll)).unwrap();
            assert!(focus > 1);
            assert!(scroll > 0, "navigating below the fold scrolls the preview");

            // Stepping back up returns to the top.
            for _ in 0..6 {
                SendMessageW(preview, WM_KEYDOWN, Some(WPARAM(VK_UP.0 as usize)), None);
            }
            assert_eq!(with_view(preview, |view| view.scroll), Some(0));

            // Pressing Delete on item 0 and Enter on the trailing + tile run
            // cleanly without holding any state borrow; Enter reveals + first.
            with_view(preview, |view| view.focus_tile = 30);
            SendMessageW(
                preview,
                WM_KEYDOWN,
                Some(WPARAM(VK_RETURN.0 as usize)),
                None,
            );
            assert!(
                with_view(preview, |view| view.scroll).unwrap() > 0,
                "activating the off-screen + tile reveals it before anchoring"
            );
            with_view(preview, |view| view.focus_tile = 0);
            SendMessageW(
                preview,
                WM_KEYDOWN,
                Some(WPARAM(VK_DELETE.0 as usize)),
                None,
            );
            // Auto-repeat keydown is ignored.
            SendMessageW(
                preview,
                WM_KEYDOWN,
                Some(WPARAM(VK_DELETE.0 as usize)),
                Some(LPARAM(KEY_REPEAT_BIT)),
            );
        }
    }
}
