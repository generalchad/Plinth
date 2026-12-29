//! The settings window's frame: how large it opens for its screen, and laying
//! its parts out again when it is resized, moves to a monitor with another
//! DPI, or shows a banner of another height. `crate::settings_layout` decides
//! where everything goes.

use plinth_core::geometry::{Point, Rect, Size};
use windows::Win32::Foundation::POINT;
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::UI::HiDpi::GetSystemMetricsForDpi;
use windows::Win32::UI::WindowsAndMessaging::{
    IsZoomed, MINMAXINFO, SM_CXVSCROLL, WS_OVERLAPPEDWINDOW,
};

use super::build::{Builder, Fonts};
use super::field::set_font;
use super::header::{HeaderLayout, apply_header, place, place_rename};
use super::nav::show_selected_from_top;
use super::place::{EDGE, place_page};
use super::title::sync_title;
use super::*;
use crate::settings_layout::{Contents, SettingsLayout, opening_client, smallest_client};
use crate::win32::rail;

/// The room a banner of several lines keeps under its text, at 96 DPI.
const BANNER_PADDING: i32 = 6;

pub(super) fn window_style() -> WINDOW_STYLE {
    WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN
}

/// What the title bar and borders add to a client area.
fn border(dpi: u32) -> Size {
    let mut frame = RECT::default();
    // SAFETY: only fills in the local out-parameter.
    unsafe {
        let _ =
            AdjustWindowRectExForDpi(&mut frame, window_style(), false, WS_EX_CONTROLPARENT, dpi);
    }
    Size::new(frame.right - frame.left, frame.bottom - frame.top)
}

/// Sizes the new window for the work area `work` and centers it there.
pub(super) unsafe fn open(window: HWND, work: Rect) {
    // SAFETY: the borrow copies plain values out; `window` is moved after it.
    unsafe {
        let Some((dpi, chosen)) = with_state(window, |state| (state.dpi, state.chosen_size)) else {
            return;
        };
        let border = border(dpi);
        let client = opening_client(Size::new(work.width, work.height), border, dpi, chosen);
        let (width, height) = (client.width + border.width, client.height + border.height);
        let _ = SetWindowPos(
            window,
            None,
            work.x + (work.width - width) / 2,
            work.y + (work.height - height) / 2,
            width,
            height,
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
        relayout(window);
        // Selecting a row in a list that had no height yet scrolled it there.
        let lists = with_state(window, |state| [state.list, state.scopes_list]);
        for list in lists.into_iter().flatten().flatten() {
            show_selected_from_top(list);
        }
    }
}

/// Gives every part its place for the window's size, DPI, and header, and the
/// shown page's fields theirs. Parts that are there already are left alone.
pub(super) unsafe fn relayout(window: HWND) {
    // SAFETY: the borrows copy handles and values out or store them; the
    // controls are measured and moved between them.
    unsafe {
        if IsIconic(window).as_bool() {
            return;
        }
        let mut client = RECT::default();
        let _ = GetClientRect(window, &mut client);
        // The window has a size before `build` has made its controls.
        let Some((builder, header, nav, scope_rows, has_search)) = with_state(window, |state| {
            (state.dpi != 0).then(|| {
                let scope_rows = match state.scopes_list {
                    Some(_) => state.scope_rows.len() as i32,
                    None => 0,
                };
                (
                    Builder::of(state),
                    state.header,
                    state.form.nav.clone(),
                    scope_rows,
                    state.search.is_some(),
                )
            })
        })
        .flatten() else {
            return;
        };
        let contents = Contents {
            client: Size::new(client.right, client.bottom),
            dpi: builder.dpi,
            scope_rows: scope_rows * builder.s(rail::ROW_HEIGHT),
            has_search,
            scroll_bar: GetSystemMetricsForDpi(SM_CXVSCROLL, builder.dpi),
            banner_text: 0,
        };
        let edge = builder.s(EDGE);
        let banner = nav.selected_entry().map(|entry| &entry.banner);
        let text = banner.map_or("", |banner| &banner.text);
        let has_button = banner.is_some_and(|banner| banner.button.is_some());
        let room = HeaderLayout::new(&SettingsLayout::new(contents, edge), builder.dpi, 0)
            .banner(has_button)
            .width;
        let text_height = if text.is_empty() {
            0
        } else {
            builder.text_height(window, text, room)
        };
        let contents = Contents {
            banner_text: text_height + builder.s(BANNER_PADDING),
            ..contents
        };
        let layout = SettingsLayout::new(contents, edge);
        let header_layout = HeaderLayout::new(&layout, builder.dpi, text_height);

        let Some((is_changed, lists, buttons, page)) = with_state(window, |state| {
            state.header_layout = header_layout;
            let is_changed = state.layout != layout;
            state.layout = layout.clone();
            let search = state.search.as_ref();
            let lists = [
                (search.map(|search| search.edit), layout.search),
                (search.map(|search| search.results), Some(layout.results)),
                (state.scopes_list, layout.scopes),
                (state.list, Some(layout.categories)),
            ];
            let page = state.form.nav.page_of(state.form.nav.selected);
            (is_changed, lists, state.buttons, page)
        }) else {
            return;
        };
        if is_changed {
            for (control, rect) in lists {
                if let (Some(control), Some(rect)) = (control, rect) {
                    place(control, rect);
                }
            }
            for (button, rect) in buttons.into_iter().zip(layout.buttons) {
                if let Some(button) = button {
                    place(button, rect);
                }
            }
        }
        // The title is drawn from its motion, and setting its text can paint
        // at once, so the motion comes first.
        sync_title(window);
        apply_header(header, header_layout, &nav);
        place_rename(window);
        place_page(window, page.unwrap_or(0));
        if is_changed {
            let all = RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN;
            let _ = RedrawWindow(Some(window), None, None, all);
        }
    }
}

/// `WM_GETMINMAXINFO`: how small the user can make the window.
pub(super) unsafe fn on_min_max(window: HWND, lparam: LPARAM) {
    // SAFETY: WM_GETMINMAXINFO passes a live MINMAXINFO for this message. It
    // first arrives before the window has a state.
    unsafe {
        let dpi = with_state(window, |state| state.dpi).unwrap_or(0);
        if dpi == 0 {
            return;
        }
        let mut corner = POINT::default();
        let _ = ClientToScreen(window, &mut corner);
        let work = work_area_at(Point::new(corner.x, corner.y));
        let border = border(dpi);
        let least = smallest_client(Size::new(work.width, work.height), border, dpi);
        if let Some(info) = (lparam.0 as *mut MINMAXINFO).as_mut() {
            info.ptMinTrackSize.x = least.width + border.width;
            info.ptMinTrackSize.y = least.height + border.height;
        }
    }
}

/// `WM_DPICHANGED`: takes the size Windows suggests, no larger than the new
/// screen, with fonts and rows for the new DPI.
pub(super) unsafe fn on_dpi_changed(window: HWND, wparam: WPARAM, lparam: LPARAM) {
    let dpi = (loword(wparam.0 as isize) as u32).max(96);
    // SAFETY: WM_DPICHANGED passes the suggested window rect in `lparam`. The
    // old fonts are deleted once no control uses them.
    unsafe {
        let fonts = Fonts::new(dpi);
        let Some((old, controls, headings, lists)) = with_state(window, |state| {
            state.dpi = dpi;
            let old = std::mem::replace(&mut state.fonts, fonts);
            let lists = [
                state.list,
                state.scopes_list,
                state.search.as_ref().map(|search| search.results),
            ];
            (old, state.text_controls(), state.heading_controls(), lists)
        }) else {
            fonts.delete();
            return;
        };
        for control in controls {
            set_font(control, fonts.body);
        }
        for heading in headings {
            set_font(heading, fonts.heading);
        }
        old.delete();
        for list in lists.into_iter().flatten() {
            rail::set_row_height(list, dpi);
        }
        if let Some(rect) = (lparam.0 as *const RECT).as_ref() {
            let work = work_area_at(Point::new(
                (rect.left + rect.right) / 2,
                (rect.top + rect.bottom) / 2,
            ));
            let _ = SetWindowPos(
                window,
                None,
                rect.left,
                rect.top,
                (rect.right - rect.left).min(work.width),
                (rect.bottom - rect.top).min(work.height),
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
        relayout(window);
    }
}

/// The user finished moving or resizing the window: a size they dragged it to
/// is the one it opens at next, kept at 96 DPI so it fits another monitor.
pub(super) unsafe fn on_size_chosen(window: HWND) {
    let mut client = RECT::default();
    // SAFETY: plain window queries; the borrow only stores the size.
    unsafe {
        if IsZoomed(window).as_bool() || GetClientRect(window, &mut client).is_err() {
            return;
        }
        with_state(window, |state| {
            if std::mem::take(&mut state.is_resizing) && state.dpi != 0 {
                let logical = |pixels: i32| (i64::from(pixels) * 96 / i64::from(state.dpi)) as i32;
                state.chosen_size = Some(Size::new(logical(client.right), logical(client.bottom)));
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::super::commands::client_rect_of;
    use super::super::scroll::scroll_page;
    use super::super::update::tests::{TestWindow, create_test_window, test_form};
    use super::*;
    use crate::page_scroll::ScrollInput;
    use windows::Win32::UI::Input::KeyboardAndMouse::GetFocus;
    use windows::Win32::UI::WindowsAndMessaging::{IsWindowVisible, LB_GETTOPINDEX};

    /// A form whose first page has every kind of field, some with long texts.
    fn full_form() -> SettingsForm {
        let mut form = test_form(1);
        let marks = [(0, "Smallest"), (50, "Middle"), (100, "Largest")];
        let marks = marks.map(|(value, label)| SliderMark::new(value, label));
        let size = Field::slider(6, "Size", (0, 100), 40)
            .suffix(" px")
            .marks(marks.into());
        let long = "A setting whose text is much too long to stay on one line of a \
                    narrow window, so that it has to wrap onto a second or a third";
        form.pages[0].fields = vec![
            Field::heading(1, "Look"),
            Field::toggle(2, long, false),
            Field::note(3, long),
            Field::choice(4, "Theme", &["Light", "Dark"], 1),
            Field::text(5, "A label longer than its share of the row", "value"),
            size,
            Field::color(7, "Color", Color::rgb(1, 2, 3)),
            Field::heading(8, "Actions"),
            Field::button(9, "", "Import"),
            Field::button(10, "", "Export everything there is"),
            Field::button(11, "", "Reset"),
            Field::button(12, "Labelled", "Choose"),
        ];
        form.nav.groups[0].entries[0].banner.text = long.into();
        form
    }

    unsafe fn resize(window: &TestWindow, (width, height): (i32, i32)) {
        // SAFETY: a live window of this test.
        unsafe {
            let flags = SWP_NOZORDER | SWP_NOACTIVATE;
            SetWindowPos(window.0, None, -32000, -32000, width, height, flags).unwrap();
        }
    }

    unsafe fn change_dpi(window: &TestWindow, dpi: u32, (width, height): (i32, i32)) {
        let rect = RECT {
            left: -32000,
            top: -32000,
            right: -32000 + width,
            bottom: -32000 + height,
        };
        let wparam = WPARAM((dpi << 16 | dpi) as usize);
        // SAFETY: the rect outlives the message it is passed with.
        unsafe {
            let lparam = LPARAM(&raw const rect as isize);
            SendMessageW(window.0, WM_DPICHANGED, Some(wparam), Some(lparam));
        }
    }

    fn overlap(a: &RECT, b: &RECT) -> bool {
        a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom
    }

    /// Asserts that the shown page's controls are inside its column and its
    /// content, and that none covers another.
    unsafe fn assert_page_is_tidy(window: &TestWindow, context: &str) {
        // SAFETY: the borrow copies handles out; the rest are plain queries.
        unsafe {
            let (page, controls, column, scroll) = with_state(window.0, |state| {
                let controls: Vec<(u32, HWND)> = state.fields[..state.form.pages[0].fields.len()]
                    .iter()
                    .flat_map(|(field, controls)| {
                        let own = [controls.main, controls.value_edit];
                        let labels = controls.labels().into_iter();
                        let labels = labels.filter(|each| Some(*each) != controls.main);
                        let all = own.into_iter().flatten().chain(labels);
                        all.map(|each| (field.id, each)).collect::<Vec<_>>()
                    })
                    .collect();
                (
                    state.pages[0].unwrap(),
                    controls,
                    state.layout.column,
                    state.scrolls[0],
                )
            })
            .unwrap();
            let rects: Vec<(u32, RECT)> = controls
                .iter()
                .map(|(id, control)| (*id, client_rect_of(page, *control)))
                .collect();
            assert!(rects.len() > 18);
            for (index, (id, rect)) in rects.iter().enumerate() {
                let context = format!("{context}: field {id} at {rect:?}");
                assert!(
                    rect.right > rect.left && rect.bottom > rect.top,
                    "{context}"
                );
                assert!(rect.left >= column.0, "{context}");
                assert!(rect.right <= column.0 + column.1, "{context}");
                assert!(rect.top + scroll.offset() >= 0, "{context}");
                assert!(
                    rect.bottom + scroll.offset() <= scroll.content(),
                    "{context}"
                );
                for (other, theirs) in &rects[index + 1..] {
                    assert!(
                        !overlap(rect, theirs),
                        "{context} meets {other}: {theirs:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_page_stays_tidy_at_every_size_and_scale() {
        // SAFETY: the off-screen window lives on this thread.
        unsafe {
            let window = create_test_window(&full_form());
            assert_page_is_tidy(&window, "opened");
            for size in [(700, 400), (900, 1000), (1600, 700), (1, 1), (1100, 800)] {
                resize(&window, size);
                assert_page_is_tidy(&window, &format!("{size:?}"));
            }
            for (dpi, size) in [(144, (1500, 1000)), (192, (1300, 900)), (96, (1000, 700))] {
                change_dpi(&window, dpi, size);
                assert_page_is_tidy(&window, &format!("{size:?} at {dpi}"));
                assert_eq!(with_state(window.0, |state| state.dpi), Some(dpi));
            }
        }
    }

    #[test]
    fn resizing_keeps_the_focus_and_the_scroll_position() {
        // SAFETY: as above.
        unsafe {
            let window = create_test_window(&full_form());
            resize(&window, (900, 420));
            let (page, button) = with_state(window.0, |state| {
                (state.pages[0].unwrap(), state.fields[10].1.main.unwrap())
            })
            .unwrap();
            let offset = || with_state(window.0, |state| state.scrolls[0].offset()).unwrap();
            scroll_page(window.0, page, ScrollInput::To(60));
            let _ = windows::Win32::UI::Input::KeyboardAndMouse::SetFocus(Some(button));
            let focus = GetFocus();
            resize(&window, (900, 440));
            assert_eq!(offset(), 60);
            assert_eq!(GetFocus(), focus);
            // Everything fits on a tall window, which has nowhere to scroll.
            resize(&window, (1200, 1000));
            assert_page_is_tidy(&window, "tall");
        }
    }

    #[test]
    fn a_text_that_grows_moves_what_is_below_it() {
        // SAFETY: as above.
        unsafe {
            let mut form = full_form();
            form.pages[0].fields[2] = Field::note(3, "");
            let window = create_test_window(&form);
            resize(&window, (760, 600));
            let below = with_state(window.0, |state| {
                (state.pages[0].unwrap(), state.fields[3].1.main.unwrap())
            })
            .unwrap();
            let before = client_rect_of(below.0, below.1).top;
            form.pages[0].fields[2] = full_form().pages[0].fields[2].clone();
            assert!(super::super::update(window.0, &form));
            assert!(client_rect_of(below.0, below.1).top > before);
            assert_page_is_tidy(&window, "after the note");
        }
    }

    #[test]
    fn only_a_size_the_user_dragged_is_remembered() {
        let chosen = |window: &TestWindow| {
            // SAFETY: the borrow copies a value out of the live window.
            unsafe { with_state(window.0, |state| state.chosen_size).flatten() }
        };
        // SAFETY: as above; WM_SIZING carries a live rect.
        unsafe {
            let window = create_test_window(&test_form(1));
            resize(&window, (900, 700));
            SendMessageW(window.0, WM_EXITSIZEMOVE, None, None);
            assert_eq!(chosen(&window), None, "moved, not resized");
            let mut rect = RECT::default();
            let lparam = LPARAM(&raw mut rect as isize);
            SendMessageW(window.0, WM_SIZING, None, Some(lparam));
            SendMessageW(window.0, WM_EXITSIZEMOVE, None, None);
            let mut client = RECT::default();
            GetClientRect(window.0, &mut client).unwrap();
            let dpi = with_state(window.0, |state| state.dpi).unwrap() as i32;
            let size = Size::new(client.right * 96 / dpi, client.bottom * 96 / dpi);
            assert_eq!(chosen(&window), Some(size));
        }
    }

    #[test]
    fn the_lists_open_at_their_top_on_a_small_screen() {
        // SAFETY: as above.
        unsafe {
            let work = Rect::new(-32000, -32000, 640, 360);
            let window = TestWindow(create_hidden(&full_form(), false, None, work).unwrap());
            let lists = with_state(window.0, |state| [state.scopes_list, state.list]).unwrap();
            for list in lists.into_iter().flatten() {
                assert_eq!(SendMessageW(list, LB_GETTOPINDEX, None, None).0, 0);
                assert!(SendMessageW(list, LB_GETCURSEL, None, None).0 >= 0);
            }
        }
    }

    #[test]
    fn a_page_shown_after_a_resize_is_laid_out_for_the_new_size() {
        // SAFETY: as above.
        unsafe {
            let mut form = full_form();
            form.nav.selected = 1;
            let window = create_test_window(&form);
            resize(&window, (1500, 900));
            form.nav.selected = 0;
            assert!(super::super::update(window.0, &form));
            let page = with_state(window.0, |state| state.pages[0])
                .flatten()
                .unwrap();
            assert!(IsWindowVisible(page).as_bool());
            assert_page_is_tidy(&window, "shown later");
        }
    }
}
