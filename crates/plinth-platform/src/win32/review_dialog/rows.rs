//! The check list: its columns, its rows, and their icons.

use plinth_core::review::ReviewRow;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Gdi::{DeleteObject, HGDIOBJ, InvalidateRect};
use windows::Win32::UI::Controls::{
    HIMAGELIST, I_IMAGENONE, ImageList_Add, LVCF_WIDTH, LVCOLUMNW, LVIF_IMAGE, LVIF_PARAM,
    LVIF_TEXT, LVITEMW, LVM_DELETEALLITEMS, LVM_GETCOLUMNWIDTH, LVM_INSERTCOLUMNW, LVM_INSERTITEMW,
    LVM_SETCOLUMNWIDTH, LVM_SETITEMW, LVSCW_AUTOSIZE,
};
use windows::Win32::UI::WindowsAndMessaging::{SendMessageW, WM_SETREDRAW};
use windows::core::PWSTR;

use crate::render::Icon;
use crate::win32::drag_image::dib;
use crate::win32::icons::resample;
use crate::win32::system::wide;

/// The text and the detail of a row.
const COLUMNS: usize = 2;

/// Adds `icon` to `images`, `side` pixels wide in a cell of `cell`, and
/// returns its place there, `I_IMAGENONE` without one.
pub(super) unsafe fn add_icon(
    images: HIMAGELIST,
    icon: Option<&Icon>,
    (side, cell): (i32, i32),
) -> i32 {
    let Some(bitmap) = icon.and_then(|icon| {
        let icon = centered(&resample(icon, side as u32), cell as u32);
        dib(&icon, false)
    }) else {
        return I_IMAGENONE;
    };
    // SAFETY: the list copies the bitmap, which is freed right after.
    let image = unsafe {
        let image = ImageList_Add(images, bitmap, None);
        let _ = DeleteObject(HGDIOBJ(bitmap.0));
        image
    };
    if image < 0 { I_IMAGENONE } else { image }
}

/// `icon` in the middle of a transparent square of `cell` pixels.
fn centered(icon: &Icon, cell: u32) -> Icon {
    let (width, height) = (icon.width().min(cell), icon.height().min(cell));
    let (left, top) = ((cell - width) / 2, (cell - height) / 2);
    let mut pixels = vec![0u8; (cell * cell * 4) as usize];
    let row = (width * 4) as usize;
    for y in 0..height {
        let from = (y * icon.width() * 4) as usize;
        let to = (((top + y) * cell + left) * 4) as usize;
        pixels[to..to + row].copy_from_slice(&icon.pixels()[from..from + row]);
    }
    Icon::new(cell, cell, pixels.into_boxed_slice())
}

/// Adds the columns to an empty list.
pub(super) unsafe fn add_columns(list: HWND) {
    // SAFETY: `list` is our live list view, which copies the struct before the
    // message returns.
    unsafe {
        for column in 0..COLUMNS {
            let spec = LVCOLUMNW {
                mask: LVCF_WIDTH,
                cx: 100,
                ..Default::default()
            };
            SendMessageW(
                list,
                LVM_INSERTCOLUMNW,
                Some(WPARAM(column)),
                Some(LPARAM(&spec as *const LVCOLUMNW as isize)),
            );
        }
    }
}

/// Replaces the rows with `rows`, unchecked and without icons; `refresh`
/// checks them and `pictures::dress` gives them their icons.
pub(super) unsafe fn fill(list: HWND, rows: &[ReviewRow]) {
    // SAFETY: `list` is our live list view, which copies each struct and
    // string before the message returns.
    unsafe {
        SendMessageW(list, WM_SETREDRAW, Some(WPARAM(0)), None);
        SendMessageW(list, LVM_DELETEALLITEMS, None, None);
        for (index, row) in rows.iter().enumerate() {
            for (column, text) in [&row.text, &row.detail].into_iter().enumerate() {
                let mut text = wide(text);
                let first = column == 0;
                let item = LVITEMW {
                    mask: if first {
                        LVIF_TEXT | LVIF_PARAM | LVIF_IMAGE
                    } else {
                        LVIF_TEXT
                    },
                    iItem: index as i32,
                    iSubItem: column as i32,
                    pszText: PWSTR(text.as_mut_ptr()),
                    lParam: LPARAM(index as isize),
                    iImage: I_IMAGENONE,
                    ..Default::default()
                };
                let message = if first { LVM_INSERTITEMW } else { LVM_SETITEMW };
                SendMessageW(
                    list,
                    message,
                    None,
                    Some(LPARAM(&item as *const LVITEMW as isize)),
                );
            }
        }
        for column in 0..COLUMNS {
            SendMessageW(
                list,
                LVM_SETCOLUMNWIDTH,
                Some(WPARAM(column)),
                Some(LPARAM(LVSCW_AUTOSIZE as isize)),
            );
            // The list measures in its own font; a heading's is wider.
            let fitted = SendMessageW(list, LVM_GETCOLUMNWIDTH, Some(WPARAM(column)), None).0;
            SendMessageW(
                list,
                LVM_SETCOLUMNWIDTH,
                Some(WPARAM(column)),
                Some(LPARAM(fitted + fitted / 5)),
            );
        }
        SendMessageW(list, WM_SETREDRAW, Some(WPARAM(1)), None);
        let _ = InvalidateRect(Some(list), None, true);
    }
}

/// Gives each row its icon by its place in the image list.
pub(super) unsafe fn set_icons(list: HWND, images: &[i32]) {
    for (row, &image) in images.iter().enumerate() {
        let item = LVITEMW {
            mask: LVIF_IMAGE,
            iItem: row as i32,
            iImage: image,
            ..Default::default()
        };
        // SAFETY: as `fill`.
        unsafe {
            SendMessageW(
                list,
                LVM_SETITEMW,
                None,
                Some(LPARAM(&item as *const LVITEMW as isize)),
            );
        }
    }
}
