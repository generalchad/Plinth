//! What the review window paints itself: the list's text, the layout tabs, and
//! the finished pictures.

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT};
use windows::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleDC, CreateFontIndirectW, CreateSolidBrush, DT_CENTER, DT_NOPREFIX,
    DT_SINGLELINE, DT_VCENTER, DeleteDC, DeleteObject, DrawFocusRect, FW_SEMIBOLD, FillRect,
    GetObjectW, HFONT, HGDIOBJ, LOGFONTW, SRCCOPY, SelectObject, SetBkMode, SetTextColor,
    TRANSPARENT,
};
use windows::Win32::UI::Controls::{
    BST_CHECKED, CDDS_ITEMPREPAINT, CDDS_PREPAINT, CDDS_SUBITEM, CDIS_FOCUS, CDIS_HOT,
    CDRF_NEWFONT, CDRF_NOTIFYITEMDRAW, CDRF_NOTIFYSUBITEMDRAW, CDRF_SKIPDEFAULT, DRAWITEMSTRUCT,
    NMCUSTOMDRAW, NMLVCUSTOMDRAW,
};
use windows::Win32::UI::WindowsAndMessaging::{BM_GETCHECK, SendMessageW};

use crate::win32::dialog::window_text;
use crate::win32::settings_window::colorref;
use crate::win32::system::draw_text;

use super::with_state;

/// The bar under the chosen tab, at 96 DPI.
const TAB_MARK: i32 = 3;

/// `font` in a semibold weight.
pub(super) fn semibold(font: HFONT) -> HFONT {
    let mut face = LOGFONTW::default();
    // SAFETY: `font` is a live font and `face` is sized for the call; the new
    // font is owned by the caller.
    unsafe {
        GetObjectW(
            HGDIOBJ(font.0),
            std::mem::size_of::<LOGFONTW>() as i32,
            Some((&raw mut face).cast()),
        );
        face.lfWeight = FW_SEMIBOLD.0 as i32;
        CreateFontIndirectW(&face)
    }
}

/// Draws the list's headings in semibold and the detail column quieter.
pub(super) unsafe fn draw_list(window: HWND, lparam: LPARAM) -> LRESULT {
    // SAFETY: Windows passes a live NMLVCUSTOMDRAW with this notification.
    let draw = unsafe { &mut *(lparam.0 as *mut NMLVCUSTOMDRAW) };
    let stage = draw.nmcd.dwDrawStage;
    if stage == CDDS_PREPAINT {
        return LRESULT(CDRF_NOTIFYITEMDRAW as isize);
    }
    if stage == CDDS_ITEMPREPAINT {
        return LRESULT(CDRF_NOTIFYSUBITEMDRAW as isize);
    }
    if stage.0 != CDDS_ITEMPREPAINT.0 | CDDS_SUBITEM.0 {
        return LRESULT(0);
    }
    // SAFETY: the borrow makes no Win32 calls; the DC is live for the message
    // and the list restores its font.
    unsafe {
        let look = with_state(window, |state| {
            let heading = state.headings.get(draw.nmcd.dwItemSpec).copied();
            let font = if heading == Some(true) {
                state.bold
            } else {
                state.chrome.font
            };
            (font, state.chrome.colors)
        });
        let Some((font, colors)) = look else {
            return LRESULT(0);
        };
        let color = if draw.iSubItem == 0 {
            colors.text
        } else {
            colors.secondary_text
        };
        draw.clrText = colorref(color);
        SelectObject(draw.nmcd.hdc, HGDIOBJ(font.0));
    }
    LRESULT(CDRF_NEWFONT as isize)
}

/// Draws a layout tab: its name, and a mark under the chosen one. Windows'
/// own pressed look for these buttons is too faint in dark mode to tell which
/// is chosen.
pub(super) unsafe fn draw_tab(window: HWND, lparam: LPARAM) -> LRESULT {
    // SAFETY: Windows passes a live NMCUSTOMDRAW with this notification; the
    // brushes made here are deleted before returning.
    unsafe {
        let draw = &*(lparam.0 as *const NMCUSTOMDRAW);
        if draw.dwDrawStage != CDDS_PREPAINT {
            return LRESULT(0);
        }
        let Some((colors, body, card, font, bold, mark)) = with_state(window, |state| {
            let chrome = &state.chrome;
            (
                chrome.colors,
                chrome.body_brush,
                chrome.card_brush,
                chrome.font,
                state.bold,
                chrome.s(TAB_MARK),
            )
        }) else {
            return LRESULT(0);
        };
        let button = draw.hdr.hwndFrom;
        let checked = SendMessageW(button, BM_GETCHECK, None, None).0 as u32 == BST_CHECKED.0;
        let hot = draw.uItemState.0 & CDIS_HOT.0 != 0;
        let dc = draw.hdc;
        FillRect(dc, &draw.rc, if hot && !checked { card } else { body });
        let line = RECT {
            top: draw.rc.bottom - if checked { mark } else { 1 },
            ..draw.rc
        };
        let brush = CreateSolidBrush(colorref(if checked {
            colors.accent
        } else {
            colors.divider
        }));
        FillRect(dc, &line, brush);
        let _ = DeleteObject(HGDIOBJ(brush.0));
        let previous = SelectObject(dc, HGDIOBJ(if checked { bold.0 } else { font.0 }));
        SetBkMode(dc, TRANSPARENT);
        let color = if checked {
            colors.text
        } else {
            colors.secondary_text
        };
        SetTextColor(dc, colorref(color));
        let mut text = draw.rc;
        draw_text(
            dc,
            &window_text(button),
            &mut text,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
        SelectObject(dc, previous);
        if draw.uItemState.0 & CDIS_FOCUS.0 != 0 {
            let focus = RECT {
                left: draw.rc.left + 2,
                top: draw.rc.top + 2,
                right: draw.rc.right - 2,
                bottom: draw.rc.bottom - mark - 1,
            };
            let _ = DrawFocusRect(dc, &focus);
        }
        LRESULT(CDRF_SKIPDEFAULT as isize)
    }
}

/// Copies the finished picture of the control `item` names to the screen.
pub(super) unsafe fn draw_picture(window: HWND, item: &DRAWITEMSTRUCT) {
    // SAFETY: `item` carries a live DC; the memory DC is released here with
    // the picture selected out of it.
    unsafe {
        let Some(Some(picture)) = with_state(window, |state| {
            let canvases = [&state.desktop, &state.space];
            let canvas = canvases
                .into_iter()
                .find(|canvas| canvas.control == Some(item.hwndItem));
            canvas?.bitmap
        }) else {
            return;
        };
        let memory = CreateCompatibleDC(Some(item.hDC));
        let previous = SelectObject(memory, HGDIOBJ(picture.0));
        let (width, height) = (
            item.rcItem.right - item.rcItem.left,
            item.rcItem.bottom - item.rcItem.top,
        );
        let _ = BitBlt(item.hDC, 0, 0, width, height, Some(memory), 0, 0, SRCCOPY);
        SelectObject(memory, previous);
        let _ = DeleteDC(memory);
    }
}
