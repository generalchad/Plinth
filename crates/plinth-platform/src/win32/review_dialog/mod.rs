//! The review window (ROADMAP D54): a check list beside a picture of the
//! desktop as it would look, with a tab per layout when there are any to
//! choose from, and one button that applies it. A review with several things
//! to look through has them in two lists down the left, a picture of the space
//! the chosen one opens, and the views it can open in (D58). Nothing outside the window changes until
//! the button is pressed; the content and the choices live in a `Review`,
//! which the window only draws and passes clicks to.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use plinth_core::geometry::Point;
use plinth_core::review::{Review, ReviewLayout};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    DeleteObject, HDC, HFONT, HGDIOBJ, InvalidateRect, SetBkColor,
};
use windows::Win32::UI::Controls::{
    DRAWITEMSTRUCT, HIMAGELIST, ILC_COLOR32, ImageList_Create, ImageList_Destroy, LVIF_STATE,
    LVIS_STATEIMAGEMASK, LVM_SETIMAGELIST, LVN_ITEMCHANGED, LVSIL_SMALL, LVSIL_STATE, NM_CLICK,
    NM_CUSTOMDRAW, NMHDR, NMITEMACTIVATE, NMLISTVIEW,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, SetFocus};
use windows::Win32::UI::WindowsAndMessaging::{
    CBN_SELCHANGE, DefWindowProcW, GetCursorPos, LBN_SELCHANGE, SW_HIDE, SW_SHOWNA, SendMessageW,
    SetWindowTextW, ShowWindow, WM_CLOSE, WM_COMMAND, WM_CTLCOLORBTN, WM_CTLCOLOREDIT,
    WM_CTLCOLORLISTBOX, WM_CTLCOLORSTATIC, WM_DRAWITEM, WM_ERASEBKGND, WM_NCCREATE, WM_NCDESTROY,
    WM_NOTIFY, WM_PAINT,
};
use windows::core::{PCWSTR, w};

use crate::error::PlatformError;
use crate::render::d2d::{PreviewLook, render_desktop_preview};
use crate::win32::dialog::{self, DialogChrome, ID_CANCEL, window_text};
use crate::win32::dialog_controls::{self, LIST_CHECKED};
use crate::win32::settings_window::colorref;
use crate::win32::system::{wide, work_area_at};
use crate::win32::window_class::{self, WindowClass};
use crate::win32::window_state;

mod build;
mod choices;
mod draw;
mod pictures;
mod rows;

use draw::{draw_list, draw_picture, draw_tab, semibold};
use pictures::{Canvas, Stale};
pub use pictures::{ReviewPictures, SpacePicture};

const CLASS_NAME: PCWSTR = w!("PlinthReview");
const ID_LIST: usize = 11;
/// Not `ID_OK`: Enter in the list must not apply anything.
const ID_CONFIRM: usize = 12;
/// The lists of choices, in the order of `ReviewState::rails`.
const ID_GROUPS: usize = 13;
const ID_ENTRIES: usize = 14;
/// The drop-down of views, for a review with choices.
const ID_VIEW: usize = 15;
/// The first layout tab; the others follow in `ReviewLayout::ALL` order.
const ID_TABS: usize = 20;
/// The client size, at 96 DPI, and that of a review with choices.
const CLIENT: (i32, i32) = (940, 580);
const CHOICES_CLIENT: (i32, i32) = (1140, 700);
/// What the title bar and border take of the screen, and a little air.
const FRAME_ROOM: i32 = 56;
/// A list row's height.
const ROW_HEIGHT: i32 = 22;
/// The icon in a row, which leaves a gap to the icons above and below.
const ROW_ICON: i32 = 18;

/// The wording a review is shown with.
#[derive(Debug, Clone, Copy)]
pub struct ReviewText<'a> {
    pub title: &'a str,
    /// One or two lines over the list.
    pub intro: &'a str,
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
    /// Where the icon of each app drawn so far is in `images`.
    app_images: HashMap<usize, i32>,
    /// The lists of choices: the groups, then the chosen one's entries. Empty
    /// for a review without any.
    rails: Vec<HWND>,
    /// The drop-down of views, beside the lists of choices.
    view: Option<HWND>,
    list: Option<HWND>,
    /// What there is to say of a choice without rows, in the list's place.
    note: Option<HWND>,
    /// The lists' rectangles, which each get a frame.
    frames: Vec<RECT>,
    desktop: Canvas,
    /// The space itself; without a control for a review without choices.
    space: Canvas,
    stale: Stale,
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
            if let Some(state_images) = self.state_images {
                let _ = ImageList_Destroy(Some(state_images));
            }
        }
    }
}

impl ReviewState {
    /// What the pictures are drawn on and in.
    fn look(&self) -> PreviewLook {
        PreviewLook {
            dpi: self.chrome.dpi,
            dark: self.chrome.colors.dark,
            background: self.chrome.colors.body,
            accent: self.chrome.colors.accent,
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
    pictures: Option<&mut dyn ReviewPictures>,
    dark: bool,
) -> Option<R> {
    let shared = Rc::new(RefCell::new(review));
    // SAFETY: as `show_shared` requires.
    let confirmed = unsafe { show_shared(owner, text, shared.clone(), pictures, dark) };
    let review = Rc::into_inner(shared)?.into_inner();
    confirmed.then_some(review)
}

/// Whether the user applied the review.
unsafe fn show_shared(
    owner: HWND,
    text: ReviewText<'_>,
    review: Rc<RefCell<dyn Review>>,
    mut pictures: Option<&mut dyn ReviewPictures>,
    dark: bool,
) -> bool {
    // SAFETY: Win32 window creation on the UI thread. `state` is owned here
    // and dropped after the loop; the window points at it only while alive.
    unsafe {
        let Some((window, state)) = create(owner, text, review, dark) else {
            tracing::warn!("could not create the review window");
            return false;
        };
        let mut dress = || {
            if let Some(pictures) = pictures.as_deref_mut() {
                pictures::dress(window, pictures);
            }
        };
        // Before it shows, so nothing appears a moment late.
        dress();
        dialog::present(window);
        let first = state.rails.first().copied().or(state.list);
        if first.is_some() {
            let _ = SetFocus(first);
        }
        dialog::run_modal_with(owner, window, dress);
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
        let (choices, has_icons) = {
            let review = review.borrow();
            let has_icons = review.rows().iter().any(|row| row.app.is_some());
            (review.choices(), has_icons)
        };
        let size = if choices.is_some() {
            CHOICES_CLIENT
        } else {
            CLIENT
        };
        let client = (
            chrome.s(size.0).min(work.width - spare),
            chrome.s(size.1).min(work.height - spare),
        );
        let dpi = chrome.dpi;
        let row_height = chrome.s(ROW_HEIGHT);
        let icon_width = if has_icons { row_height } else { 1 };
        let images = ImageList_Create(icon_width, row_height, ILC_COLOR32, 0, 8);
        let mut state = Box::new(ReviewState {
            owner,
            bold: semibold(chrome.font),
            chrome,
            headings: Vec::new(),
            review,
            state_images: None,
            images,
            app_images: HashMap::new(),
            rails: Vec::new(),
            view: None,
            list: None,
            note: None,
            frames: Vec::new(),
            desktop: Canvas::default(),
            space: Canvas::default(),
            stale: Stale {
                icons: true,
                space: true,
            },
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
        build::build(window, &mut state, client, text.intro);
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
            rows::add_columns(list);
        }
        if let Some(choices) = choices {
            for (&list, id) in state.rails.iter().zip([ID_GROUPS, ID_ENTRIES]) {
                choices::fill(list, id, &choices);
            }
            if let Some(view) = state.view {
                choices::fill_views(view, &choices);
            }
        }
        reload_rows(window);
        refresh(window);
        Some((window, state))
    }
}

/// Fills the check list with the review's rows, which `refresh` checks, or
/// shows its note instead.
unsafe fn reload_rows(window: HWND) {
    // SAFETY: the borrow ends before the controls are touched, and `syncing`
    // marks the notifications that raises as our own.
    unsafe {
        let filled = with_state(window, |state| {
            let (rows, note) = {
                let review = state.review.borrow();
                (review.rows(), review.note())
            };
            state.syncing = true;
            state.stale.icons = true;
            state.headings = rows.iter().map(|row| row.heading).collect();
            (state.list, rows, state.note, note)
        });
        let Some((list, rows, note, says)) = filled else {
            return;
        };
        let show = |shown| if shown { SW_SHOWNA } else { SW_HIDE };
        if let Some(list) = list {
            let _ = ShowWindow(list, show(says.is_none()));
            rows::fill(list, &rows);
        }
        if let Some(note) = note {
            let text = wide(says.as_deref().unwrap_or_default());
            let _ = SetWindowTextW(note, PCWSTR(text.as_ptr()));
            let _ = ShowWindow(note, show(says.is_some()));
        }
    }
}

/// Brings the checks, the picture of the desktop, the summary, and the Apply
/// button in line with the review, and has the space drawn again.
unsafe fn refresh(window: HWND) {
    // SAFETY: everything the messages need is copied out under short borrows,
    // and `syncing` marks the notifications they raise as our own.
    unsafe {
        let Some((review, look, size)) = with_state(window, |state| {
            state.syncing = true;
            state.stale.space = true;
            (state.review.clone(), state.look(), state.desktop.pixels())
        }) else {
            return;
        };
        let (checks, picture, summary, empty) = {
            let review = review.borrow();
            let checks: Vec<bool> = review.rows().iter().map(|row| row.checked).collect();
            let scene = &review.stage().scene;
            let picture = render_desktop_preview(size, scene, &review.shapes(), look);
            (checks, picture, review.summary(), review.is_empty())
        };
        let Some((list, preview, summary_label, confirm)) = with_state(window, |state| {
            let preview = state.desktop.show(picture.as_ref());
            (state.list, preview, state.summary, state.confirm)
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
                let code = (wparam.0 >> 16) & 0xFFFF;
                match wparam.0 & 0xFFFF {
                    ID_CONFIRM => finish(window, true),
                    ID_CANCEL => finish(window, false),
                    id @ (ID_GROUPS | ID_ENTRIES) if code == LBN_SELCHANGE as usize => {
                        choices::on_select(window, id);
                    }
                    ID_VIEW if code == CBN_SELCHANGE as usize => {
                        choices::on_select(window, ID_VIEW);
                    }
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
                let item = &*(lparam.0 as *const DRAWITEMSTRUCT);
                match item.CtlID as usize {
                    ID_GROUPS | ID_ENTRIES => choices::draw_row(window, item),
                    _ => draw_picture(window, item),
                }
                LRESULT(1)
            }
            WM_CTLCOLORSTATIC | WM_CTLCOLORBTN | WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX => {
                let control = HWND(lparam.0 as *mut core::ffi::c_void);
                with_state(window, |state| {
                    // Below their rows, too, the rails show the window's body.
                    if state.rails.contains(&control) {
                        let dc = HDC(wparam.0 as *mut core::ffi::c_void);
                        SetBkColor(dc, colorref(state.chrome.colors.body));
                        return Some(LRESULT(state.chrome.body_brush.0 as isize));
                    }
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
                if let Some((top, paint, frames)) = with_state(window, |state| {
                    let frames = state.frames.clone();
                    (state.command_bar_top, state.chrome.paint(), frames)
                }) {
                    dialog_controls::paint_dialog_chrome(window, top, paint, &[], &frames);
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
    use plinth_core::collections::{
        AppFacts, CollectionReview, FolderFacts, OfferedView, StandardFolder, SuggestionReview,
    };
    use plinth_core::geometry::{Rect, Size};
    use plinth_core::review::{Contents, DesktopScene, OpenedSpace, ReviewStage, SpaceFit};
    use plinth_core::source::FolderView;
    use plinth_core::view_layout::ViewMetrics;
    use plinth_core::{Command, Desktop, SpaceIcon, SpaceView, ViewMode};
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
    use windows::Win32::UI::Controls::LVM_GETITEMCOUNT;
    use windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
    use windows::Win32::UI::WindowsAndMessaging::{
        BM_CLICK, CB_GETCOUNT, CB_GETCURSEL, CB_SETCURSEL, DestroyWindow, GWL_STYLE, GetDlgItem,
        GetWindowLongPtrW, IsWindow, LB_GETCOUNT, LB_GETCURSEL, LB_SETCURSEL, WS_VISIBLE,
    };

    use crate::render::Icon;
    use crate::render::d2d::tests::focused_item_scene;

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
        let shared = Rc::new(RefCell::new(
            SuggestionReview::new("Games", games, stage, places).unwrap(),
        ));
        let text = ReviewText {
            title: "Suggested apps: Games",
            intro: "",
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
            let [list] = state.frames[..] else {
                panic!("no lists of choices");
            };
            assert_eq!(state.desktop.size.1, list.bottom - list.top);
            assert!(state.desktop.bitmap.is_some());
            assert!(state.space.control.is_none() && state.view.is_none());

            // Row 0 is the heading, which clears both games.
            dialog_controls::set_row_checked(state.list.unwrap(), 0, false);
            assert!(!IsWindowEnabled(state.confirm.unwrap()).as_bool());
            let _ = DestroyWindow(window);
        }
        assert!(shared.borrow().is_empty());
    }

    /// Draws every icon and the same space for all, and notes what it was
    /// asked for.
    #[derive(Default)]
    struct FakePictures {
        icons: Vec<usize>,
        spaces: Vec<OpenedSpace>,
        changed: bool,
    }

    impl ReviewPictures for FakePictures {
        fn icon(&mut self, app: usize) -> Option<Icon> {
            self.icons.push(app);
            Some(Icon::new(1, 1, [0xFF; 4].into()))
        }

        fn changed(&mut self) -> bool {
            std::mem::take(&mut self.changed)
        }

        fn space(&mut self, opened: &OpenedSpace) -> Option<SpacePicture> {
            self.spaces.push(opened.clone());
            Some(SpacePicture {
                scene: focused_item_scene().scene().clone(),
                size: opened.placed.rect.size(),
                dpi: 96,
            })
        }
    }

    /// What a new space and a new lens in `mode` are measured with on the
    /// default grid.
    fn view(name: &'static str, mode: ViewMode, work: Rect) -> OfferedView {
        let view = SpaceView::default().with_mode(mode);
        let fit = |create: Command| {
            let mut desktop = Desktop::default();
            let (id, grid) = (desktop.next_space_id(), desktop.layout);
            desktop.apply(create, work);
            let like = desktop.space(id).unwrap().clone();
            let metrics = ViewMetrics::for_view(like.view(), grid);
            SpaceFit {
                like,
                grid,
                metrics,
            }
        };
        let (title, at, size, locked) = (String::new(), Point::ZERO, Size::new(100, 100), false);
        OfferedView {
            mode,
            name,
            space: fit(Command::CreateSpace {
                title: title.clone(),
                at,
                size,
                locked,
                icon: SpaceIcon::None,
                view: view.clone(),
            }),
            lens: fit(Command::CreateLens {
                title,
                at,
                size,
                folder: FolderView::default(),
                locked,
                view,
            }),
        }
    }

    /// Two games, a browser, and the Downloads folder.
    fn collections() -> CollectionReview {
        let app = |name, target| AppFacts {
            name,
            id: "",
            target,
        };
        let apps = [
            app("Alpine", "steam://rungameid/1"),
            app("Firefox", "firefox.exe"),
            app("Zebra Racer", "steam://rungameid/2"),
        ];
        let stage = review().stage;
        let views = [("Icons", ViewMode::Icons), ("List", ViewMode::List)];
        let views = views.map(|(name, mode)| view(name, mode, stage.scene.work));
        let downloads = FolderFacts {
            folder: StandardFolder::Downloads,
            path: r"C:\Users\me\Downloads".into(),
            lens: None,
        };
        CollectionReview::new(apps, vec![downloads], stage, views.to_vec()).unwrap()
    }

    #[test]
    fn a_review_with_choices_shows_the_apps_and_the_space_of_the_chosen_one() {
        let shared = Rc::new(RefCell::new(collections()));
        let text = ReviewText {
            title: "New collection",
            intro: "",
        };
        let mut pictures = FakePictures::default();
        // SAFETY: COM for this test thread, as WIC needs, then a window of
        // this thread without an owner, destroyed before its state.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let (window, state) =
                create(HWND::default(), text, shared.clone(), true).expect("window");
            let list = state.list.unwrap();
            let [groups, entries] = state.rails[..] else {
                panic!("two lists of choices");
            };
            let view = state.view.expect("a drop-down of views");
            let ask = |list, message| SendMessageW(list, message, None, None).0;
            let select = |id: usize, list, row: usize| {
                let (set, selected) = match id {
                    ID_VIEW => (CB_SETCURSEL, CBN_SELCHANGE),
                    _ => (LB_SETCURSEL, LBN_SELCHANGE),
                };
                SendMessageW(list, set, Some(WPARAM(row)), None);
                let selected = WPARAM(id | (selected as usize) << 16);
                SendMessageW(window, WM_COMMAND, Some(selected), Some(LPARAM(0)));
            };
            assert_eq!(ask(groups, LB_GETCOUNT), 3);
            assert_eq!(ask(entries, LB_GETCOUNT), 2, "Gaming and Games");
            assert_eq!((ask(view, CB_GETCOUNT), ask(view, CB_GETCURSEL)), (2, 1));
            assert!(state.space.bitmap.is_none(), "not drawn yet");
            pictures::dress(window, &mut pictures);
            assert!(state.space.bitmap.is_some());
            assert_eq!(pictures.icons, [0, 2]);
            assert_eq!(pictures.spaces[0].title, "Gaming");
            assert_eq!(pictures.spaces[0].holds, Contents::Apps(vec![0, 2]));
            assert_eq!(pictures.spaces[0].view, ViewMode::List);

            // Without a game, the space shrinks; nothing else is drawn again.
            dialog_controls::set_row_checked(list, 2, false);
            pictures::dress(window, &mut pictures);
            pictures::dress(window, &mut pictures);
            assert_eq!(pictures.icons.len(), 2, "each icon is drawn once");
            assert_eq!(pictures.spaces.len(), 2, "drawn only when it changed");
            assert_eq!(pictures.spaces[1].holds, Contents::Apps(vec![0]));
            let height = |space: usize| pictures.spaces[space].placed.rect.height;
            assert!(height(1) < height(0));

            select(ID_GROUPS, groups, 1);
            assert_eq!(ask(entries, LB_GETCOUNT), 1);
            assert_eq!(ask(list, LVM_GETITEMCOUNT), 2, "a heading and Firefox");
            assert_eq!(state.headings, [true, false]);
            assert!(dialog_controls::is_row_checked(list, 1));
            pictures::dress(window, &mut pictures);
            assert_eq!(pictures.icons, [0, 2, 1]);
            assert_eq!(pictures.spaces[2].title, "Web browsers");
            assert_eq!(ask(view, CB_GETCURSEL), 0, "in its own view");
            select(ID_VIEW, view, 1);
            pictures::dress(window, &mut pictures);
            assert_eq!(pictures.spaces[3].view, ViewMode::List);
            assert_eq!(pictures.icons.len(), 3, "the rows are left alone");

            // Back where the first choices were left.
            select(ID_GROUPS, groups, 0);
            assert_eq!(ask(entries, LB_GETCURSEL), 0);
            assert!(!dialog_controls::is_row_checked(list, 2));
            select(ID_ENTRIES, entries, 1);
            assert!(dialog_controls::is_row_checked(list, 2));
            let _ = DestroyWindow(window);
        }
        assert_eq!(shared.borrow().titles(), ["Games"]);
    }

    #[test]
    fn a_folder_has_a_note_in_place_of_the_check_list() {
        let shared = Rc::new(RefCell::new(collections()));
        let text = ReviewText {
            title: "New collection",
            intro: "",
        };
        let mut pictures = FakePictures::default();
        // SAFETY: COM for this test thread, as WIC needs, then a window of
        // this thread without an owner, destroyed before its state.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let (window, state) =
                create(HWND::default(), text, shared.clone(), true).expect("window");
            let (list, note) = (state.list.unwrap(), state.note.unwrap());
            // Each control's own style: the window itself is never shown.
            let shows = || {
                let shown = |control| {
                    let style = GetWindowLongPtrW(control, GWL_STYLE) as u32;
                    style & WS_VISIBLE.0 != 0
                };
                (shown(list), shown(note))
            };
            let mut select = |row: usize| {
                SendMessageW(state.rails[0], LB_SETCURSEL, Some(WPARAM(row)), None);
                let selected = WPARAM(ID_GROUPS | (LBN_SELCHANGE as usize) << 16);
                SendMessageW(window, WM_COMMAND, Some(selected), Some(LPARAM(0)));
                pictures::dress(window, &mut pictures);
            };
            assert_eq!(shows(), (true, false));
            select(2);
            assert_eq!(shows(), (false, true));
            assert!(window_text(note).contains(r"C:\Users\me\Downloads"));
            assert!(IsWindowEnabled(state.confirm.unwrap()).as_bool());
            select(0);
            assert_eq!(shows(), (true, false));
            select(2);

            // The folder's files arrive: it is drawn again, once.
            let drawn = pictures.spaces.len();
            let downloads = Contents::Folder(r"C:\Users\me\Downloads".into());
            assert_eq!(pictures.spaces[drawn - 1].holds, downloads);
            pictures::dress(window, &mut pictures);
            assert_eq!(pictures.spaces.len(), drawn);
            pictures.changed = true;
            pictures::dress(window, &mut pictures);
            pictures::dress(window, &mut pictures);
            assert_eq!(pictures.spaces.len(), drawn + 1);
            let _ = DestroyWindow(window);
        }
        assert_eq!(shared.borrow().titles(), ["Downloads"]);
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
        assert!(open.state.desktop.bitmap.is_some());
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
