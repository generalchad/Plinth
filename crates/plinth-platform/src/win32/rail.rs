//! Rails: the owner-drawn lists down the left of the settings window and the
//! review window that choose what the rest of the window shows.

use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    FillRect, HBRUSH, RDW_ERASE, RDW_FRAME, RDW_INVALIDATE, RedrawWindow,
};
use windows::Win32::UI::Controls::{DRAWITEMSTRUCT, ODS_SELECTED};
use windows::Win32::UI::WindowsAndMessaging::{
    LB_ADDSTRING, LB_RESETCONTENT, LB_SETCURSEL, LB_SETITEMHEIGHT, LB_SETTOPINDEX, LBS_HASSTRINGS,
    LBS_NOTIFY, LBS_OWNERDRAWFIXED, SendMessageW, WM_SETREDRAW, WS_TABSTOP, WS_VSCROLL,
};

use crate::win32::system::wide;

/// A row's height, at 96 DPI.
pub(crate) const ROW_HEIGHT: i32 = 30;
/// The room a row keeps beside its text, at 96 DPI.
pub(crate) const INSET: i32 = 12;
/// The width of the accent bar on the selected row, at 96 DPI.
const BAR: i32 = 3;

/// The list box style of a rail.
pub(crate) const STYLE: u32 =
    (LBS_OWNERDRAWFIXED | LBS_NOTIFY | LBS_HASSTRINGS) as u32 | WS_VSCROLL.0 | WS_TABSTOP.0;

/// Converts 96-DPI layout units to pixels at `dpi`.
fn scaled(value: i32, dpi: u32) -> i32 {
    (value as i64 * dpi as i64 / 96) as i32
}

/// Makes `list`'s rows as high as they are at `dpi`.
pub(crate) unsafe fn set_row_height(list: HWND, dpi: u32) {
    let height = LPARAM(scaled(ROW_HEIGHT, dpi) as isize);
    // SAFETY: a live list box of ours.
    unsafe {
        SendMessageW(list, LB_SETITEMHEIGHT, Some(WPARAM(0)), Some(height));
    }
}

/// Replaces a rail list's rows with `labels`.
pub(crate) unsafe fn fill<'a>(list: HWND, labels: impl Iterator<Item = &'a str>) {
    // SAFETY: `list` is a live list box; each string outlives its message.
    unsafe {
        SendMessageW(list, LB_RESETCONTENT, None, None);
        for label in labels {
            let text = wide(label);
            SendMessageW(
                list,
                LB_ADDSTRING,
                None,
                Some(LPARAM(text.as_ptr() as isize)),
            );
        }
    }
}

/// Replaces a rail list's rows with `labels`, restores its selection and
/// optional top scroll index without intermediate redraws, and repaints both
/// the client area and non-client frame (including scroll bars).
pub(crate) unsafe fn refill<'a>(
    list: HWND,
    labels: impl Iterator<Item = &'a str>,
    selected: Option<usize>,
    top_index: Option<usize>,
) {
    // SAFETY: `list` is a live leaf list box.
    unsafe {
        SendMessageW(list, WM_SETREDRAW, Some(WPARAM(0)), None);
        fill(list, labels);
        // -1 (usize::MAX) clears the selection.
        SendMessageW(
            list,
            LB_SETCURSEL,
            Some(WPARAM(selected.unwrap_or(usize::MAX))),
            None,
        );
        if let Some(top) = top_index {
            SendMessageW(list, LB_SETTOPINDEX, Some(WPARAM(top)), None);
        }
        SendMessageW(list, WM_SETREDRAW, Some(WPARAM(1)), None);
        let _ = RedrawWindow(
            Some(list),
            None,
            None,
            RDW_INVALIDATE | RDW_ERASE | RDW_FRAME,
        );
    }
}

/// Whether the row being drawn is the selected one.
pub(crate) fn is_selected(item: &DRAWITEMSTRUCT) -> bool {
    item.itemState.0 & ODS_SELECTED.0 != 0
}

/// Fills a row's ground with `body`, and draws the bar in `accent`, if any,
/// that marks the selected row.
pub(crate) unsafe fn paint_ground(
    item: &DRAWITEMSTRUCT,
    body: HBRUSH,
    accent: Option<HBRUSH>,
    dpi: u32,
) {
    // SAFETY: `item.hDC` is a live DC owned by the list box during
    // WM_DRAWITEM, and both brushes are live.
    unsafe {
        FillRect(item.hDC, &item.rcItem, body);
        if let Some(accent) = accent {
            let bar = RECT {
                right: item.rcItem.left + scaled(BAR, dpi),
                ..item.rcItem
            };
            FillRect(item.hDC, &bar, accent);
        }
    }
}
