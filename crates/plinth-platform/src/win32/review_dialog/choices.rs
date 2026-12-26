//! The two lists of a review with several things to look through, its groups
//! and the entries of the chosen one, and the drop-down of views.

use plinth_core::review::{ReviewChoice, ReviewChoices};
use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateSolidBrush, DT_END_ELLIPSIS, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, DeleteObject,
    HGDIOBJ, SelectObject, SetBkMode, SetTextColor, TRANSPARENT,
};
use windows::Win32::UI::Controls::DRAWITEMSTRUCT;
use windows::Win32::UI::WindowsAndMessaging::{
    CB_ADDSTRING, CB_GETCURSEL, CB_SETCURSEL, LB_GETCURSEL, SendMessageW,
};

use crate::win32::rail;
use crate::win32::settings_window::colorref;
use crate::win32::system::{draw_text, wide};

use super::{ID_ENTRIES, ID_GROUPS, ID_VIEW, refresh, reload_rows, with_state};

/// What list `id` shows of `choices`: its labels, and the chosen one.
fn shown(choices: &ReviewChoices, id: usize) -> (&[&'static str], usize) {
    if id == ID_GROUPS {
        (&choices.groups, choices.group)
    } else {
        (&choices.entries, choices.entry)
    }
}

/// Fills list `id` again and selects its chosen row.
pub(super) unsafe fn fill(list: HWND, id: usize, choices: &ReviewChoices) {
    let (labels, chosen) = shown(choices, id);
    // SAFETY: a live list box of ours; selecting a row sends no notification.
    unsafe { rail::refill(list, labels.iter().copied(), Some(chosen), None) };
}

/// Adds the views to the drop-down `view` and selects the chosen one.
pub(super) unsafe fn fill_views(view: HWND, choices: &ReviewChoices) {
    // SAFETY: a live combo box of ours, which copies each label.
    unsafe {
        for label in &choices.views {
            let label = wide(label);
            let text = LPARAM(label.as_ptr() as isize);
            SendMessageW(view, CB_ADDSTRING, None, Some(text));
        }
        select_view(view, choices);
    }
}

unsafe fn select_view(view: HWND, choices: &ReviewChoices) {
    // SAFETY: a live combo box of ours; this sends no notification.
    unsafe { SendMessageW(view, CB_SETCURSEL, Some(WPARAM(choices.view)), None) };
}

/// Passes the row the user selected in list or drop-down `id` to the review,
/// and shows what it chose.
pub(super) unsafe fn on_select(window: HWND, id: usize) {
    // SAFETY: the borrows end before any control is touched.
    unsafe {
        let control_of = |id: usize| {
            with_state(window, |state| match id {
                ID_VIEW => state.view,
                _ => state.rails.get(id.checked_sub(ID_GROUPS)?).copied(),
            })
            .flatten()
        };
        let Some(control) = control_of(id) else {
            return;
        };
        let (selected, choice): (_, fn(usize) -> ReviewChoice) = match id {
            ID_GROUPS => (LB_GETCURSEL, ReviewChoice::Group),
            ID_ENTRIES => (LB_GETCURSEL, ReviewChoice::Entry),
            _ => (CB_GETCURSEL, ReviewChoice::View),
        };
        let Ok(row) = usize::try_from(SendMessageW(control, selected, None, None).0) else {
            return;
        };
        let chosen = with_state(window, |state| {
            let mut review = state.review.borrow_mut();
            let before = review.choices();
            review.choose(choice(row));
            review.choices().filter(|now| before.as_ref() != Some(now))
        });
        let Some(choices) = chosen.flatten() else {
            return;
        };
        if id == ID_GROUPS
            && let Some(entries) = control_of(ID_ENTRIES)
        {
            fill(entries, ID_ENTRIES, &choices);
        }
        // A view leaves the rows as they are, and the list where it is
        // scrolled to.
        if id != ID_VIEW {
            if let Some(view) = control_of(ID_VIEW) {
                select_view(view, &choices);
            }
            reload_rows(window);
        }
        refresh(window);
    }
}

/// Draws a row of either list as the settings window draws its own.
pub(super) unsafe fn draw_row(window: HWND, item: &DRAWITEMSTRUCT) {
    // SAFETY: `item.hDC` is a live DC owned by the list box during
    // WM_DRAWITEM; the borrowed data is cloned out before any GDI call, and
    // the brush made here is deleted before returning.
    unsafe {
        let Some((choices, colors, body, font, dpi)) = with_state(window, |state| {
            let chrome = &state.chrome;
            let look = (chrome.colors, chrome.body_brush, chrome.font, chrome.dpi);
            let choices = state.review.borrow().choices();
            choices.map(|choices| (choices, look.0, look.1, look.2, look.3))
        })
        .flatten() else {
            return;
        };
        let (labels, _) = shown(&choices, item.CtlID as usize);
        let label = labels.get(item.itemID as usize);
        let selected = rail::is_selected(item) && label.is_some();
        let accent = CreateSolidBrush(colorref(colors.accent));
        rail::paint_ground(item, body, selected.then_some(accent), dpi);
        let _ = DeleteObject(HGDIOBJ(accent.0));
        let Some(label) = label else {
            return;
        };
        let color = if selected {
            colors.text
        } else {
            colors.secondary_text
        };
        SetBkMode(item.hDC, TRANSPARENT);
        SetTextColor(item.hDC, colorref(color));
        let previous = SelectObject(item.hDC, HGDIOBJ(font.0));
        let inset = (rail::INSET as i64 * dpi as i64 / 96) as i32;
        let mut text = RECT {
            left: item.rcItem.left + inset,
            right: item.rcItem.right - inset,
            ..item.rcItem
        };
        draw_text(
            item.hDC,
            label,
            &mut text,
            DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
        );
        SelectObject(item.hDC, previous);
    }
}
