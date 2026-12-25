//! The review window (ROADMAP D54): a check list beside a picture of the
//! desktop as it would look, with a tab per layout when there are any to
//! choose from, and one button that applies it. Nothing outside the window changes until that button is
//! pressed; the content and the choices live in a `Review`, which the window
//! only draws and passes clicks to.

use std::cell::RefCell;
use std::rc::Rc;

use plinth_core::geometry::Point;
use plinth_core::review::{Review, ReviewLayout, ReviewRow};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{DeleteObject, HBITMAP, HFONT, HGDIOBJ, InvalidateRect};
use windows::Win32::UI::Controls::{
    BST_CHECKED, DRAWITEMSTRUCT, HIMAGELIST, I_IMAGENONE, ILC_COLOR32, ImageList_Add,
    ImageList_Create, ImageList_Destroy, LVCF_WIDTH, LVCOLUMNW, LVIF_IMAGE, LVIF_PARAM, LVIF_STATE,
    LVIF_TEXT, LVIS_STATEIMAGEMASK, LVITEMW, LVM_GETCOLUMNWIDTH, LVM_INSERTCOLUMNW,
    LVM_INSERTITEMW, LVM_SETCOLUMNWIDTH, LVM_SETEXTENDEDLISTVIEWSTYLE, LVM_SETIMAGELIST,
    LVM_SETITEMW, LVN_ITEMCHANGED, LVS_EX_CHECKBOXES, LVS_EX_DOUBLEBUFFER, LVS_EX_FULLROWSELECT,
    LVS_NOCOLUMNHEADER, LVS_REPORT, LVS_SHAREIMAGELISTS, LVS_SHOWSELALWAYS, LVS_SINGLESEL,
    LVSCW_AUTOSIZE, LVSIL_SMALL, LVSIL_STATE, NM_CLICK, NM_CUSTOMDRAW, NMHDR, NMITEMACTIVATE,
    NMLISTVIEW, WC_LISTVIEWW,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, SetFocus};
use windows::Win32::UI::WindowsAndMessaging::{
    BM_SETCHECK, BS_AUTORADIOBUTTON, BS_PUSHBUTTON, BS_PUSHLIKE, DefWindowProcW, GetCursorPos,
    SendMessageW, SetWindowTextW, WINDOW_EX_STYLE, WM_CLOSE, WM_COMMAND, WM_CTLCOLORBTN,
    WM_CTLCOLOREDIT, WM_CTLCOLORLISTBOX, WM_CTLCOLORSTATIC, WM_DRAWITEM, WM_ERASEBKGND,
    WM_NCCREATE, WM_NCDESTROY, WM_NOTIFY, WM_PAINT, WS_GROUP, WS_TABSTOP,
};
use windows::core::{PCWSTR, PWSTR, w};

use crate::error::PlatformError;
use crate::render::Icon;
use crate::render::d2d::{PreviewLook, render_desktop_preview};
use crate::win32::dialog::{self, ControlSpec, DialogChrome, ID_CANCEL, window_text};
use crate::win32::dialog_controls::{
    self, BUTTON_GAP, BUTTON_HEIGHT, BUTTON_WIDTH, COMMAND_BAR_PAD_Y, DIALOG_MARGIN, LIST_CHECKED,
};
use crate::win32::drag_image::dib;
use crate::win32::icons::resample;
use crate::win32::system::{wide, work_area_at};
use crate::win32::window_class::{self, WindowClass};
use crate::win32::window_state;

mod draw;

use draw::{draw_list, draw_preview, draw_tab, semibold};

const CLASS_NAME: PCWSTR = w!("PlinthReview");
const ID_LIST: usize = 11;
/// Not `ID_OK`: Enter in the list must not apply anything.
const ID_CONFIRM: usize = 12;
/// The first layout tab; the others follow in `ReviewLayout::ALL` order.
const ID_TABS: usize = 20;
/// The client size, at 96 DPI.
const CLIENT_WIDTH: i32 = 940;
const CLIENT_HEIGHT: i32 = 580;
/// What the title bar and border take of the screen, and a little air.
const FRAME_ROOM: i32 = 56;
const INTRO_HEIGHT: i32 = 40;
/// A list row's height.
const ROW_HEIGHT: i32 = 22;
/// The icon in a row, which leaves a gap to the icons above and below.
const ROW_ICON: i32 = 18;
const TAB_HEIGHT: i32 = 32;
/// SS_NOPREFIX, SS_CENTERIMAGE and SS_OWNERDRAW (WinUser.h).
const SS_NOPREFIX: u32 = 0x80;
const SS_CENTERIMAGE: u32 = 0x200;
const SS_OWNERDRAW: u32 = 0x0D;

/// The wording and pictures a review is shown with.
#[derive(Debug, Clone, Copy)]
pub struct ReviewText<'a> {
    pub title: &'a str,
    /// One or two lines over the list.
    pub intro: &'a str,
    /// The icon of each line, in order. Lines past its end have none, and an
    /// empty list leaves no room for icons.
    pub icons: &'a [Option<Icon>],
}

struct ReviewState {
    owner: HWND,
    chrome: DialogChrome,
    /// The headings' font.
    bold: HFONT,
    review: Rc<RefCell<dyn Review>>,
    headings: Vec<bool>,
    state_images: Option<HIMAGELIST>,
    /// The lines' icons. Without any it is there for its height, which sets
    /// the rows'.
    images: HIMAGELIST,
    list: Option<HWND>,
    list_rect: RECT,
    preview: Option<HWND>,
    preview_size: (i32, i32),
    picture: Option<HBITMAP>,
    summary: Option<HWND>,
    confirm: Option<HWND>,
    cancel: Option<HWND>,
    command_bar_top: i32,
    /// Set while the list is filled or brought in line with the review, so
    /// the notifications that raises are not taken as clicks.
    syncing: bool,
    confirmed: bool,
}

impl Drop for ReviewState {
    fn drop(&mut self) {
        // SAFETY: the controls that used these objects are destroyed before
        // the state is dropped (after the modal loop ends).
        unsafe {
            let _ = DeleteObject(HGDIOBJ(self.bold.0));
            let _ = ImageList_Destroy(Some(self.images));
            if let Some(picture) = self.picture {
                let _ = DeleteObject(HGDIOBJ(picture.0));
            }
            if let Some(state_images) = self.state_images {
                let _ = ImageList_Destroy(Some(state_images));
            }
        }
    }
}

/// Shows `review` over `owner` and returns it as the user left it once they
/// apply it, or `None` when they cancel, close the window, or it cannot open.
/// Blocks in a modal loop.
pub(crate) unsafe fn show<R: Review + 'static>(
    owner: HWND,
    text: ReviewText<'_>,
    review: R,
    dark: bool,
) -> Option<R> {
    let shared = Rc::new(RefCell::new(review));
    // SAFETY: as `show_shared` requires.
    let confirmed = unsafe { show_shared(owner, text, shared.clone(), dark) };
    let review = Rc::into_inner(shared)?.into_inner();
    confirmed.then_some(review)
}

/// Whether the user applied the review.
unsafe fn show_shared(
    owner: HWND,
    text: ReviewText<'_>,
    review: Rc<RefCell<dyn Review>>,
    dark: bool,
) -> bool {
    // SAFETY: Win32 window creation on the UI thread. `state` is owned here
    // and dropped after the loop; the window points at it only while alive.
    unsafe {
        let Some((window, state)) = create(owner, text, review, dark) else {
            tracing::warn!("could not create the review window");
            return false;
        };
        dialog::present(window);
        if let Some(list) = state.list {
            let _ = SetFocus(Some(list));
        }
        dialog::run_modal(owner, window);
        state.confirmed
    }
}

/// Creates the window, hidden but complete.
unsafe fn create(
    owner: HWND,
    text: ReviewText<'_>,
    review: Rc<RefCell<dyn Review>>,
    dark: bool,
) -> Option<(HWND, Box<ReviewState>)> {
    // SAFETY: as `show_shared`; the box keeps the state's address stable.
    unsafe {
        ensure_class().ok()?;
        let chrome = DialogChrome::new(dialog::dpi_of(owner), dark);
        // Smaller where a large scale would push the buttons off the screen.
        let mut cursor = Default::default();
        let _ = GetCursorPos(&mut cursor);
        let work = work_area_at(Point::new(cursor.x, cursor.y));
        let spare = chrome.s(FRAME_ROOM);
        let client = (
            chrome.s(CLIENT_WIDTH).min(work.width - spare),
            chrome.s(CLIENT_HEIGHT).min(work.height - spare),
        );
        let dpi = chrome.dpi;
        let row_height = chrome.s(ROW_HEIGHT);
        let icon_width = if text.icons.is_empty() { 1 } else { row_height };
        let images = ImageList_Create(icon_width, row_height, ILC_COLOR32, 0, 8);
        let row_images = add_icons(images, text.icons, (chrome.s(ROW_ICON), row_height));
        let headings = review.borrow().rows();
        let headings = headings.iter().map(|row| row.heading).collect();
        let mut state = Box::new(ReviewState {
            owner,
            bold: semibold(chrome.font),
            chrome,
            headings,
            review,
            state_images: None,
            images,
            list: None,
            list_rect: RECT::default(),
            preview: None,
            preview_size: (0, 0),
            picture: None,
            summary: None,
            confirm: None,
            cancel: None,
            command_bar_top: 0,
            syncing: true,
            confirmed: false,
        });
        let pointer = &mut *state as *mut ReviewState;
        let window =
            dialog::create_frame(CLASS_NAME, text.title, owner, client, dpi, pointer.cast())?;
        build(window, &mut state, client, text.intro);
        dialog::apply_theme(window, dark);
        if let Some(list) = state.list {
            state.state_images = dialog_controls::checkbox_state_images(dpi, state.chrome.colors);
            if let Some(state_images) = state.state_images {
                SendMessageW(
                    list,
                    LVM_SETIMAGELIST,
                    Some(WPARAM(LVSIL_STATE as usize)),
                    Some(LPARAM(state_images.0)),
                );
            }
            SendMessageW(
                list,
                LVM_SETIMAGELIST,
                Some(WPARAM(LVSIL_SMALL as usize)),
                Some(LPARAM(state.images.0)),
            );
            let rows = state.review.borrow().rows();
            fill_list(list, &rows, &row_images);
        }
        refresh(window);
        Some((window, state))
    }
}

/// Creates the intro, the list, the layout tabs, the picture, and the command
/// bar's summary and buttons.
unsafe fn build(window: HWND, state: &mut ReviewState, client: (i32, i32), intro: &str) {
    let s = |value| state.chrome.s(value);
    let font = state.chrome.font;
    let margin = s(DIALOG_MARGIN);
    let bar_top = dialog_controls::command_bar_top(client.1, &state.chrome);
    let top = margin + s(INTRO_HEIGHT) + s(8);
    let body_height = (bar_top - margin - top).max(1);
    let list_width = client.0 / 2;
    let tab = WS_TABSTOP.0;
    let button = |text: &str, style: u32, bounds, id| ControlSpecOwned {
        text: text.to_owned(),
        style,
        bounds,
        id,
    };
    // SAFETY: every control is a child of our live window.
    unsafe {
        let make = |class: PCWSTR, spec: ControlSpecOwned| {
            dialog::control(
                font,
                window,
                ControlSpec {
                    class,
                    text: &spec.text,
                    style: spec.style,
                    ex_style: WINDOW_EX_STYLE(0),
                    bounds: spec.bounds,
                    id: spec.id,
                },
            )
        };
        let label = w!("Static");
        let push = w!("Button");
        make(
            label,
            button(
                intro,
                SS_NOPREFIX,
                (margin, margin, client.0 - 2 * margin, s(INTRO_HEIGHT)),
                0,
            ),
        );
        state.list_rect = RECT {
            left: margin,
            top,
            right: margin + list_width,
            bottom: top + body_height,
        };
        let list_style = LVS_REPORT
            | LVS_NOCOLUMNHEADER
            | LVS_SHOWSELALWAYS
            | LVS_SINGLESEL
            | LVS_SHAREIMAGELISTS
            | tab
            | WS_GROUP.0;
        state.list = make(
            WC_LISTVIEWW,
            button(
                "",
                list_style,
                (margin, top, list_width, body_height),
                ID_LIST,
            ),
        );
        if let Some(list) = state.list {
            let style = LVS_EX_CHECKBOXES | LVS_EX_FULLROWSELECT | LVS_EX_DOUBLEBUFFER;
            SendMessageW(
                list,
                LVM_SETEXTENDEDLISTVIEWSTYLE,
                Some(WPARAM(style as usize)),
                Some(LPARAM(style as isize)),
            );
            dialog_controls::color_list(list, state.chrome.colors);
        }

        let left = state.list_rect.right + margin;
        let width = client.0 - margin - left;
        let has_home = state.review.borrow().home().is_some();
        let layouts: &[ReviewLayout] = if has_home { &[] } else { &ReviewLayout::ALL };
        let count = layouts.len() as i32;
        let chosen = state.review.borrow().stage().layout;
        for (index, &layout) in layouts.iter().enumerate() {
            let at = |index: i32| left + width * index / count;
            let index_px = index as i32;
            let first = if index == 0 { WS_GROUP.0 | tab } else { 0 };
            let control = make(
                push,
                button(
                    layout.name(),
                    (BS_AUTORADIOBUTTON | BS_PUSHLIKE) as u32 | first,
                    (
                        at(index_px),
                        top,
                        at(index_px + 1) - at(index_px),
                        s(TAB_HEIGHT),
                    ),
                    ID_TABS + index,
                ),
            );
            if let Some(control) = control
                && layout == chosen
            {
                SendMessageW(
                    control,
                    BM_SETCHECK,
                    Some(WPARAM(BST_CHECKED.0 as usize)),
                    None,
                );
            }
        }
        let tabs_height = if has_home { 0 } else { s(TAB_HEIGHT) + s(8) };
        let picture_top = top + tabs_height;
        state.preview_size = (width, top + body_height - picture_top);
        state.preview = make(
            label,
            button(
                "Preview of your desktop",
                SS_OWNERDRAW,
                (
                    left,
                    picture_top,
                    state.preview_size.0,
                    state.preview_size.1,
                ),
                0,
            ),
        );

        state.command_bar_top = bar_top;
        let buttons_y = bar_top + s(COMMAND_BAR_PAD_Y);
        let size = (s(BUTTON_WIDTH), s(BUTTON_HEIGHT));
        let cancel_x = client.0 - margin - size.0;
        let confirm_x = cancel_x - s(BUTTON_GAP) - size.0;
        state.summary = make(
            label,
            button(
                "",
                SS_NOPREFIX | SS_CENTERIMAGE,
                (margin, buttons_y, confirm_x - 2 * margin, size.1),
                0,
            ),
        );
        state.confirm = make(
            push,
            button(
                "Apply",
                BS_PUSHBUTTON as u32 | tab | WS_GROUP.0,
                (confirm_x, buttons_y, size.0, size.1),
                ID_CONFIRM,
            ),
        );
        state.cancel = make(
            push,
            button(
                "Cancel",
                BS_PUSHBUTTON as u32 | tab,
                (cancel_x, buttons_y, size.0, size.1),
                ID_CANCEL,
            ),
        );
    }
}

/// `ControlSpec` without its class, holding its text.
struct ControlSpecOwned {
    text: String,
    style: u32,
    bounds: (i32, i32, i32, i32),
    id: usize,
}

/// Adds `icons` to `images`, each `icon` pixels wide in a cell of `cell`, and
/// returns their places there, `I_IMAGENONE` where there is none.
unsafe fn add_icons(
    images: HIMAGELIST,
    icons: &[Option<Icon>],
    (icon_size, cell): (i32, i32),
) -> Vec<i32> {
    let add = |icon: &Icon| {
        let icon = centered(&resample(icon, icon_size as u32), cell as u32);
        let bitmap = dib(&icon, false)?;
        // SAFETY: the list copies the bitmap, which is freed right after.
        let image = unsafe {
            let image = ImageList_Add(images, bitmap, None);
            let _ = DeleteObject(HGDIOBJ(bitmap.0));
            image
        };
        (image >= 0).then_some(image)
    };
    icons
        .iter()
        .map(|icon| icon.as_ref().and_then(add).unwrap_or(I_IMAGENONE))
        .collect()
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

/// Adds the two columns and every row, unchecked; `refresh` checks them.
unsafe fn fill_list(list: HWND, rows: &[ReviewRow], images: &[i32]) {
    // SAFETY: `list` is our live list view, which copies each struct and
    // string before the message returns.
    unsafe {
        for column in 0..2 {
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
        for (index, row) in rows.iter().enumerate() {
            for (column, text) in [&row.text, &row.detail].into_iter().enumerate() {
                let mut text = wide(text);
                let item = LVITEMW {
                    mask: if column == 0 {
                        LVIF_TEXT | LVIF_PARAM | LVIF_IMAGE
                    } else {
                        LVIF_TEXT
                    },
                    iItem: index as i32,
                    iSubItem: column as i32,
                    pszText: PWSTR(text.as_mut_ptr()),
                    lParam: LPARAM(index as isize),
                    iImage: images.get(index).copied().unwrap_or(I_IMAGENONE),
                    ..Default::default()
                };
                let message = if column == 0 {
                    LVM_INSERTITEMW
                } else {
                    LVM_SETITEMW
                };
                SendMessageW(
                    list,
                    message,
                    None,
                    Some(LPARAM(&item as *const LVITEMW as isize)),
                );
            }
        }
        for column in 0..2 {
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
    }
}

/// Brings the checks, the picture, the summary, and the Apply button in line
/// with the review.
unsafe fn refresh(window: HWND) {
    // SAFETY: everything the messages need is copied out under short borrows,
    // and `syncing` marks the notifications they raise as our own.
    unsafe {
        let Some((review, look, size)) = with_state(window, |state| {
            state.syncing = true;
            let look = PreviewLook {
                dpi: state.chrome.dpi,
                dark: state.chrome.colors.dark,
                background: state.chrome.colors.body,
                accent: state.chrome.colors.accent,
            };
            (state.review.clone(), look, state.preview_size)
        }) else {
            return;
        };
        let (checks, picture, summary, empty) = {
            let review = review.borrow();
            let checks: Vec<bool> = review.rows().iter().map(|row| row.checked).collect();
            let size = (size.0.max(1) as u32, size.1.max(1) as u32);
            let scene = &review.stage().scene;
            let picture = render_desktop_preview(size, scene, &review.shapes(), look)
                .and_then(|icon| dib(&icon, true));
            (checks, picture, review.summary(), review.is_empty())
        };
        let Some((list, preview, summary_label, confirm)) = with_state(window, |state| {
            if let Some(old) = std::mem::replace(&mut state.picture, picture) {
                let _ = DeleteObject(HGDIOBJ(old.0));
            }
            (state.list, state.preview, state.summary, state.confirm)
        }) else {
            return;
        };
        if let Some(list) = list {
            for (row, checked) in checks.into_iter().enumerate() {
                if dialog_controls::is_row_checked(list, row) != checked {
                    dialog_controls::set_row_checked(list, row, checked);
                }
            }
        }
        if let Some(preview) = preview {
            let _ = InvalidateRect(Some(preview), None, false);
        }
        if let Some(label) = summary_label
            && window_text(label) != summary
        {
            let summary = wide(&summary);
            let _ = SetWindowTextW(label, PCWSTR(summary.as_ptr()));
        }
        if let Some(confirm) = confirm {
            let _ = EnableWindow(confirm, !empty);
        }
        with_state(window, |state| state.syncing = false);
    }
}

/// Passes a check box the user toggled to the review.
unsafe fn on_item_changed(window: HWND, change: &NMLISTVIEW) {
    let toggled = (change.uNewState ^ change.uOldState) & LVIS_STATEIMAGEMASK.0 != 0;
    if change.uChanged.0 & LVIF_STATE.0 == 0 || !toggled || change.iItem < 0 {
        return;
    }
    let checked = change.uNewState & LVIS_STATEIMAGEMASK.0 == LIST_CHECKED;
    let row = change.iItem as usize;
    // SAFETY: the borrow ends before the controls are touched.
    unsafe {
        let changed = with_state(window, |state| {
            if state.syncing {
                return false;
            }
            state.review.borrow_mut().set_checked(row, checked);
            true
        });
        if changed == Some(true) {
            refresh(window);
        }
    }
}

unsafe fn on_layout(window: HWND, layout: ReviewLayout) {
    // SAFETY: the borrow ends before the controls are touched.
    unsafe {
        let changed = with_state(window, |state| {
            let mut review = state.review.borrow_mut();
            let stage = review.stage_mut();
            std::mem::replace(&mut stage.layout, layout) != layout
        });
        if changed == Some(true) {
            refresh(window);
        }
    }
}

unsafe fn finish(window: HWND, confirmed: bool) {
    // SAFETY: the borrow ends before the dialog is closed.
    unsafe {
        let owner = with_state(window, |state| {
            state.confirmed = confirmed && !state.review.borrow().is_empty();
            state.owner
        });
        if let Some(owner) = owner {
            dialog::close(owner, window);
        }
    }
}

unsafe fn on_notify(window: HWND, lparam: LPARAM) -> LRESULT {
    // SAFETY: `lparam` starts with a live NMHDR, and each code names the
    // struct it is read as; state access follows the rules on `with_state`.
    unsafe {
        let header = &*(lparam.0 as *const NMHDR);
        let in_list = header.idFrom == ID_LIST;
        match header.code {
            LVN_ITEMCHANGED if in_list => {
                on_item_changed(window, &*(lparam.0 as *const NMLISTVIEW));
            }
            NM_CLICK if in_list => {
                let click = &*(lparam.0 as *const NMITEMACTIVATE);
                dialog_controls::toggle_clicked_row(header.hwndFrom, click.ptAction);
            }
            NM_CUSTOMDRAW if in_list => return draw_list(window, lparam),
            NM_CUSTOMDRAW if tab_layout(header.idFrom).is_some() => {
                return draw_tab(window, lparam);
            }
            NM_CUSTOMDRAW => {
                let disabled = with_state(window, |state| {
                    dialog_controls::draw_disabled_push_button(
                        lparam,
                        state.chrome.colors,
                        state.chrome.command_bar_brush,
                        state.chrome.font,
                    )
                });
                return disabled.flatten().unwrap_or(LRESULT(0));
            }
            _ => {}
        }
    }
    LRESULT(0)
}

/// The layout whose tab has control id `id`.
fn tab_layout(id: usize) -> Option<ReviewLayout> {
    ReviewLayout::ALL.get(id.checked_sub(ID_TABS)?).copied()
}

unsafe extern "system" fn wndproc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: called by Windows with valid arguments for `message`; state
    // access follows the rules on `with_state`.
    unsafe {
        match message {
            WM_NCCREATE => {
                window_state::attach_create_param::<ReviewState>(window, lparam);
                DefWindowProcW(window, message, wparam, lparam)
            }
            WM_COMMAND => {
                match wparam.0 & 0xFFFF {
                    ID_CONFIRM => finish(window, true),
                    ID_CANCEL => finish(window, false),
                    id => {
                        if let Some(layout) = tab_layout(id) {
                            on_layout(window, layout);
                        }
                    }
                }
                LRESULT(0)
            }
            WM_NOTIFY => on_notify(window, lparam),
            WM_DRAWITEM => {
                draw_preview(window, &*(lparam.0 as *const DRAWITEMSTRUCT));
                LRESULT(1)
            }
            WM_CTLCOLORSTATIC | WM_CTLCOLORBTN | WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX => {
                let control = HWND(lparam.0 as *mut core::ffi::c_void);
                with_state(window, |state| {
                    let on_bar =
                        [state.summary, state.confirm, state.cancel].contains(&Some(control));
                    state
                        .chrome
                        .control_color_for(message, wparam, lparam, false, on_bar)
                })
                .flatten()
                .unwrap_or_else(|| DefWindowProcW(window, message, wparam, lparam))
            }
            WM_ERASEBKGND => {
                let Some(brush) = with_state(window, |state| state.chrome.body_brush) else {
                    return DefWindowProcW(window, message, wparam, lparam);
                };
                dialog_controls::erase_dialog_body(window, wparam, brush)
            }
            WM_PAINT => {
                if let Some((top, paint, list_rect)) = with_state(window, |state| {
                    (state.command_bar_top, state.chrome.paint(), state.list_rect)
                }) {
                    dialog_controls::paint_dialog_chrome(window, top, paint, &[], &[list_rect]);
                }
                LRESULT(0)
            }
            WM_CLOSE => {
                finish(window, false);
                LRESULT(0)
            }
            WM_NCDESTROY => {
                // The state belongs to `show_shared`, which drops it after the
                // modal loop; only the pointer is cleared here.
                window_state::detach(window);
                DefWindowProcW(window, message, wparam, lparam)
            }
            _ => DefWindowProcW(window, message, wparam, lparam),
        }
    }
}

fn ensure_class() -> Result<(), PlatformError> {
    window_class::register(WindowClass::new(CLASS_NAME, Some(wndproc)))
}

/// Runs `f` with a short-lived borrow of the window's state. `f` must not call
/// anything that can re-enter `wndproc`.
unsafe fn with_state<R>(window: HWND, f: impl FnOnce(&mut ReviewState) -> R) -> Option<R> {
    // SAFETY: review windows hold the `ReviewState` `show_shared` owns for as
    // long as the window exists; the caller rules out re-entry.
    unsafe { window_state::with_state(window, f) }
}

#[cfg(test)]
mod tests {
    use plinth_core::cleanup::{CleanupDestination, CleanupKind, CleanupPlan, CleanupReview};
    use plinth_core::collections::{AppFacts, CollectionReview};
    use plinth_core::geometry::Rect;
    use plinth_core::review::{DesktopScene, ReviewStage};
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
    use windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
    use windows::Win32::UI::WindowsAndMessaging::{BM_CLICK, DestroyWindow, GetDlgItem, IsWindow};

    use super::*;

    fn review() -> CleanupReview {
        let desktop = std::path::Path::new(r"C:\Users\me\Desktop");
        let files = ["beach.png", "Report.docx", "song.mp3", "city.jpg"].map(|n| desktop.join(n));
        let destinations = CleanupKind::ALL.map(|kind| CleanupDestination {
            kind,
            folder: format!(r"C:\Users\me\{}", kind.name()).into(),
            lens: None,
        });
        let icons = (0..).map(|row| Rect::new(0, row * 104, 76, 100));
        CleanupReview {
            plan: CleanupPlan::new(&files, &destinations, |_| false),
            stage: ReviewStage {
                scene: DesktopScene {
                    monitors: vec![Rect::new(0, 0, 1920, 1080)],
                    work: Rect::new(0, 0, 1920, 1032),
                    scale: 1.0,
                    spaces: vec![(Rect::new(1500, 700, 380, 300), "Work".into())],
                    icons: icons.zip(files.clone()).collect(),
                },
                layout: ReviewLayout::Shelf,
            },
        }
    }

    struct Open {
        window: HWND,
        state: Box<ReviewState>,
        review: Rc<RefCell<CleanupReview>>,
    }

    impl Drop for Open {
        fn drop(&mut self) {
            // SAFETY: the window belongs to this thread, and its state
            // outlives it.
            unsafe {
                let _ = DestroyWindow(self.window);
            }
        }
    }

    /// The window, never shown.
    fn open() -> Open {
        let review = Rc::new(RefCell::new(review()));
        let text = ReviewText {
            title: "Organize desktop",
            intro: "Nothing moves until you choose Apply.",
            icons: &[],
        };
        // SAFETY: COM for this test thread, as WIC needs, then a window of
        // this thread without an owner.
        let created = unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            create(HWND::default(), text, review.clone(), true)
        };
        let (window, state) = created.expect("window");
        Open {
            window,
            state,
            review,
        }
    }

    #[test]
    fn the_checks_follow_the_review_and_the_review_follows_the_checks() {
        let open = open();
        let list = open.state.list.unwrap();
        let checks = || -> Vec<bool> {
            let rows = open.review.borrow().rows().len();
            // SAFETY: `list` is a live list view of this thread.
            (0..rows)
                .map(|row| unsafe { dialog_controls::is_row_checked(list, row) })
                .collect()
        };
        assert!(checks().iter().all(|&checked| checked));

        // Clearing the Pictures heading clears its two files, not its lens.
        // SAFETY: as above.
        unsafe { dialog_controls::set_row_checked(list, 0, false) };
        assert_eq!(checks()[..4], [false, false, false, true]);
        assert_eq!(open.review.borrow().plan.selected_files().count(), 2);

        // SAFETY: as above.
        unsafe {
            dialog_controls::set_row_checked(list, 1, true);
            dialog_controls::set_row_checked(list, 2, true);
        }
        assert!(checks()[0], "a full group checks its heading");
    }

    #[test]
    fn a_review_for_a_space_that_is_there_has_no_layout_tabs() {
        let games = ["Alpine", "Zebra Racer"].map(|name| AppFacts {
            name,
            id: "",
            target: "steam://rungameid/1",
        });
        let places = |count: usize| {
            let place = |shortcuts: usize| Rect::new(40, 40, 240, 120 + 100 * shortcuts as i32);
            (0..=count).map(place).collect()
        };
        let stage = review().stage;
        let shared = Rc::new(RefCell::new(CollectionReview::for_space(
            "Games", games, stage, places,
        )));
        let text = ReviewText {
            title: "Suggested apps: Games",
            intro: "",
            icons: &[],
        };
        // SAFETY: COM for this test thread, as WIC needs, then a window of
        // this thread without an owner, destroyed before its state.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let (window, state) =
                create(HWND::default(), text, shared.clone(), true).expect("window");
            for index in 0..ReviewLayout::ALL.len() {
                assert!(GetDlgItem(Some(window), (ID_TABS + index) as i32).is_err());
            }
            let list_height = state.list_rect.bottom - state.list_rect.top;
            assert_eq!(state.preview_size.1, list_height);
            assert!(state.picture.is_some());

            // Row 0 is the heading, which clears both games.
            dialog_controls::set_row_checked(state.list.unwrap(), 0, false);
            assert!(!IsWindowEnabled(state.confirm.unwrap()).as_bool());
            let _ = DestroyWindow(window);
        }
        assert!(shared.borrow().selected().is_empty());
    }

    #[test]
    fn a_layout_tab_redraws_the_picture() {
        let open = open();
        // SAFETY: the controls belong to this thread's live window.
        unsafe {
            let spotlight = GetDlgItem(Some(open.window), (ID_TABS + 3) as i32).unwrap();
            SendMessageW(spotlight, BM_CLICK, None, None);
        }
        assert_eq!(open.review.borrow().stage.layout, ReviewLayout::Spotlight);
        assert!(open.state.picture.is_some());
    }

    #[test]
    fn apply_needs_a_selection_and_enter_in_the_list_does_not_apply() {
        let open = open();
        let (list, apply) = (open.state.list.unwrap(), open.state.confirm.unwrap());
        let rows = open.review.borrow().rows().len();
        // SAFETY: the window and its controls belong to this thread.
        unsafe {
            SendMessageW(
                open.window,
                WM_COMMAND,
                Some(WPARAM(dialog::ID_OK)),
                Some(LPARAM(0)),
            );
            assert!(IsWindow(Some(open.window)).as_bool());
            assert!(IsWindowEnabled(apply).as_bool());
            for row in 0..rows {
                dialog_controls::set_row_checked(list, row, false);
            }
            assert!(!IsWindowEnabled(apply).as_bool());
            finish(open.window, true);
            assert!(!IsWindow(Some(open.window)).as_bool());
        }
        assert!(!open.state.confirmed);
    }

    #[test]
    fn apply_confirms_and_cancel_does_not() {
        for (id, confirmed) in [(ID_CONFIRM, true), (ID_CANCEL, false)] {
            let open = open();
            // SAFETY: the window belongs to this thread.
            unsafe {
                SendMessageW(open.window, WM_COMMAND, Some(WPARAM(id)), Some(LPARAM(0)));
                assert!(!IsWindow(Some(open.window)).as_bool());
            }
            assert_eq!(open.state.confirmed, confirmed);
        }
    }
}
