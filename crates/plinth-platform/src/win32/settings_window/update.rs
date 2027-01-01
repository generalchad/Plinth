//! Refreshes an open settings window in place from a new SettingsForm.

use super::commands::{show_page, window_text};
use super::frame::relayout;
use super::nav::{NavRow, entry_row, nav_rows};
use super::place::place_page;
use super::*;
use crate::win32::rail;
use windows::Win32::UI::WindowsAndMessaging::CB_RESETCONTENT;

/// Selects `row` in a rail list, or nothing for `None` (an entry inside a
/// collapsed group). Edits arrive on every slider tick; touching the list
/// only when it changed keeps it from repainting each time.
unsafe fn sync_selection(list: HWND, row: Option<usize>) {
    // -1 (usize::MAX) is "no selection" to LB_SETCURSEL and LB_GETCURSEL.
    let row = row.unwrap_or(usize::MAX);
    // SAFETY: `list` is a live list box of the settings window.
    unsafe {
        let current = SendMessageW(list, LB_GETCURSEL, None, None).0;
        if current != row as isize {
            SendMessageW(list, LB_SETCURSEL, Some(WPARAM(row)), None);
            let _ = InvalidateRect(Some(list), None, false);
        }
    }
}

/// Enables or disables a field's input control and repaints its labels,
/// which take their color from the field's enabled state.
pub(super) unsafe fn apply_enabled(controls: &FieldControls, enabled: bool) {
    // SAFETY: the handles are live controls of the settings window.
    unsafe {
        if let Some(main) = controls.main {
            let _ = EnableWindow(main, enabled);
        }
        if let Some(edit) = controls.value_edit {
            let _ = EnableWindow(edit, enabled);
        }
        for label in controls.labels() {
            let _ = InvalidateRect(Some(label), None, true);
        }
    }
}

/// An edit the window must make to a control, collected under the state
/// borrow and applied after it, because control messages can re-enter
/// `wndproc` (for example SetWindowText raises EN_CHANGE).
pub(super) enum Update {
    /// The field's main control, an optional value edit, and its labels (see
    /// `apply_enabled`).
    Enable(Option<HWND>, Option<HWND>, Vec<HWND>, bool),
    Text(HWND, String),
    Choice(HWND, usize),
    /// A drop-down whose list changed, and its new selection.
    Options(HWND, Vec<String>, usize),
    Check(HWND, bool),
    Slider(HWND, i32),
    Repaint(HWND),
}

/// The controls to update after a plan is made, collected so no state borrow
/// is held while control messages run.
struct UpdatePlan {
    updates: Vec<Update>,
    apply: Option<HWND>,
    rail: Option<(HWND, Vec<NavRow>, bool, Option<usize>)>,
    page: Option<usize>,
    scopes: Option<(HWND, Vec<SettingsScope>, bool, usize)>,
    /// Whether the lines above the page or the number of scopes changed.
    frame: bool,
}

/// Refreshes control values, labels, and enabled state from `form`. Returns
/// false when `form` has a different shape and the window must be rebuilt.
/// The panes, the header, and the shown page are touched only when they
/// change, because a slider drag sends an update per tick.
pub(crate) fn update(hwnd: HWND, form: &SettingsForm) -> bool {
    // SAFETY: `plan_update` only borrows the window's state and handles.
    let Some(plan) = (unsafe { plan_update(hwnd, form) }) else {
        return false;
    };
    // SAFETY: every handle in the plan is a live control of this window.
    unsafe {
        // An icon arriving or a renamed space can rebuild a hidden list.
        // Keep search destinations and list visibility in sync with the form.
        let rebuilt = plan
            .rail
            .as_ref()
            .is_some_and(|(_, _, rebuild, _)| *rebuild)
            || plan
                .scopes
                .as_ref()
                .is_some_and(|(_, _, rebuild, _)| *rebuild);
        update_pages(plan.updates, plan.apply, form);
        if plan.frame {
            relayout(hwnd);
        }
        update_panes(hwnd, plan.rail, plan.page, plan.scopes);
        // Only a page with a changed text has anything to place.
        if let Some(shown) = form.nav.page_of(form.nav.selected) {
            place_page(hwnd, shown);
        }
        with_state(hwnd, |state| state.updating = false);
        if rebuilt
            && let Some(Some(edit)) =
                with_state(hwnd, |s| s.search.as_ref().map(|search| search.edit))
            && !commands::window_text(edit).trim().is_empty()
        {
            nav::filter(hwnd);
        }
    }
    true
}

/// Collects the changes `form` makes, or `None` when the window must be
/// rebuilt because its shape changed.
unsafe fn plan_update(hwnd: HWND, form: &SettingsForm) -> Option<UpdatePlan> {
    // SAFETY: the borrow only reads/writes state and creates brushes; control
    // messages are sent after it ends.
    unsafe {
        with_state(hwnd, |state| {
            if !state.form.same_shape(form) {
                return None;
            }
            let mut updates = Vec::new();
            let mut fields = state.fields.iter_mut();
            for (page, placed) in form.pages.iter().zip(&mut state.placed) {
                for (new, (old, controls)) in page.fields.iter().zip(&mut fields) {
                    plan_field(old, controls, new, &mut updates);
                    if texts(old) != texts(new) {
                        *placed = None;
                    }
                    *old = new.clone();
                }
            }
            let new_rows = nav_rows(&form.nav, &state.collapsed);
            let rebuild = state.nav_rows != new_rows;
            let selected_row = entry_row(&new_rows, form.nav.selected);
            let page = form.nav.page_of(form.nav.selected);
            let old_page = state.form.nav.page_of(state.form.nav.selected);
            let scope_changed = state.form.nav.selected_scope != form.nav.selected_scope;
            let page_hidden = page.is_some_and(|index| {
                state
                    .pages
                    .get(index)
                    .copied()
                    .flatten()
                    .is_none_or(|hwnd| {
                        !windows::Win32::UI::WindowsAndMessaging::IsWindowVisible(hwnd).as_bool()
                    })
            });
            // Re-showing an already-visible unchanged page on every edit would
            // flicker, but any scope change, rail rebuild, or hidden target
            // page always swaps the shown page immediately.
            let page = page
                .filter(|page| rebuild || scope_changed || page_hidden || Some(*page) != old_page);
            let new_scopes = form.nav.scopes.clone();
            let scopes = state.scopes_list.map(|list| {
                let rebuild = state.scope_rows != new_scopes;
                let selected = form.nav.selected_scope;
                (list, new_scopes.clone(), rebuild, selected)
            });
            let old_nav = &state.form.nav;
            let frame = scope_changed
                || old_nav.header != form.nav.header
                || state.scope_rows.len() != new_scopes.len()
                || old_nav.selected_entry() != form.nav.selected_entry();
            state.nav_rows = new_rows.clone();
            if state.scope_rows != new_scopes {
                state.scope_tip_row = None;
            }
            state.scope_rows = new_scopes;
            state.form = form.clone();
            state.updating = true;
            let rail = state
                .list
                .map(|list| (list, new_rows, rebuild, selected_row));
            Some(UpdatePlan {
                updates,
                apply: state.buttons[2],
                rail,
                page,
                scopes,
                frame,
            })
        })
        .flatten()
    }
}

/// Applies the planned field updates and the Apply button's state.
unsafe fn update_pages(updates: Vec<Update>, apply: Option<HWND>, form: &SettingsForm) {
    // SAFETY: every handle is a live control of this window.
    unsafe {
        for update in updates {
            match update {
                Update::Enable(main, edit, labels, enabled) => {
                    if let Some(main) = main {
                        let _ = EnableWindow(main, enabled);
                    }
                    if let Some(edit) = edit {
                        let _ = EnableWindow(edit, enabled);
                    }
                    for label in labels {
                        let _ = InvalidateRect(Some(label), None, true);
                    }
                }
                Update::Text(control, text) => {
                    if window_text(control) != text {
                        let text = wide(&text);
                        let _ = SetWindowTextW(control, PCWSTR(text.as_ptr()));
                    }
                }
                Update::Choice(control, index) => {
                    if SendMessageW(control, CB_GETCURSEL, None, None).0 != index as isize {
                        SendMessageW(control, CB_SETCURSEL, Some(WPARAM(index)), None);
                    }
                }
                Update::Options(control, options, index) => {
                    SendMessageW(control, CB_RESETCONTENT, None, None);
                    super::field::fill_combo(control, &options, index);
                    let _ = InvalidateRect(Some(control), None, true);
                }
                Update::Check(control, on) => {
                    SendMessageW(control, BM_SETCHECK, Some(WPARAM(on as usize)), None);
                }
                Update::Slider(control, value) => {
                    SendMessageW(
                        control,
                        TBM_SETPOS,
                        Some(WPARAM(1)),
                        Some(LPARAM(value as isize)),
                    );
                }
                Update::Repaint(control) => {
                    let _ = InvalidateRect(Some(control), None, true);
                }
            }
        }
        if let Some(apply) = apply {
            let _ = EnableWindow(apply, form.apply_enabled);
        }
    }
}

/// Rebuilds or selects the rail and scopes pane, and shows the named page.
unsafe fn update_panes(
    settings: HWND,
    rail: Option<(HWND, Vec<NavRow>, bool, Option<usize>)>,
    page: Option<usize>,
    scopes: Option<(HWND, Vec<SettingsScope>, bool, usize)>,
) {
    // SAFETY: every handle is a live control of this window.
    unsafe {
        if let Some((list, rows, rebuild, selected_row)) = rail {
            if rebuild {
                rail::refill(list, rows.iter().map(NavRow::label), selected_row, None);
            } else {
                sync_selection(list, selected_row);
            }
            if let Some(page) = page {
                show_page(settings, page);
            }
        }
        if let Some((list, scopes, rebuild, selected)) = scopes {
            if rebuild {
                rail::refill(
                    list,
                    scopes.iter().map(|scope| scope.label.as_str()),
                    Some(selected),
                    None,
                );
            } else {
                sync_selection(list, Some(selected));
            }
        }
    }
}

/// The texts of `field` that its page is laid out around.
fn texts(field: &Field) -> (&str, Option<&str>) {
    let caption = match &field.kind {
        FieldKind::Button { caption } => Some(caption.as_str()),
        _ => None,
    };
    (&field.label, caption)
}

fn plan_field(old: &Field, controls: &mut FieldControls, new: &Field, updates: &mut Vec<Update>) {
    let built =
        controls.main.is_some() || controls.value_edit.is_some() || !controls.labels().is_empty();
    if old.enabled != new.enabled && built {
        updates.push(Update::Enable(
            controls.main,
            controls.value_edit,
            controls.labels(),
            new.enabled,
        ));
    }
    if old.label != new.label {
        let target = match new.kind {
            FieldKind::Toggle { .. } => controls.main,
            _ => controls.label,
        };
        if let Some(target) = target {
            updates.push(Update::Text(target, new.label.clone()));
        }
    }
    let Some(main) = controls.main else {
        return;
    };
    match (&old.kind, &new.kind) {
        // A font's list holds its current size or family when no preset
        // does, so it can change with the value; an index alone would then
        // name another option.
        (
            FieldKind::Choice { options: a, .. },
            FieldKind::Choice {
                options: b,
                selected,
            },
        ) if a != b => {
            updates.push(Update::Options(main, b.clone(), *selected));
        }
        (FieldKind::Choice { selected: a, .. }, FieldKind::Choice { selected: b, .. })
            if a != b =>
        {
            updates.push(Update::Choice(main, *b));
        }
        (FieldKind::Toggle { on: a }, FieldKind::Toggle { on: b }) if a != b => {
            updates.push(Update::Check(main, *b));
        }
        (
            FieldKind::Slider { value: a, .. },
            FieldKind::Slider {
                value: b, suffix, ..
            },
        ) if a != b => {
            updates.push(Update::Slider(main, *b));
            if let Some(edit) = controls.value_edit {
                updates.push(Update::Text(edit, b.to_string()));
            } else if let Some(text) = controls.value_text {
                updates.push(Update::Text(text, format!("{b}{suffix}")));
            }
        }
        (FieldKind::Color { color: a }, FieldKind::Color { color: b }) if a != b => {
            set_swatch(controls, *b, updates);
        }
        (FieldKind::Text { value: a, .. }, FieldKind::Text { value: b, .. }) if a != b => {
            updates.push(Update::Text(main, b.clone()));
        }
        (FieldKind::Button { caption: a }, FieldKind::Button { caption: b }) if a != b => {
            updates.push(Update::Text(main, b.clone()));
        }
        // The preview paints from the field, which the caller replaces with
        // the new one, so a repaint shows the change.
        (FieldKind::SpacePreview(a), FieldKind::SpacePreview(b)) if a != b => {
            updates.push(Update::Repaint(main));
        }
        _ => {}
    }
}

pub(super) fn set_swatch(controls: &mut FieldControls, color: Color, updates: &mut Vec<Update>) {
    if let Some(swatch) = controls.swatch {
        updates.push(Update::Repaint(swatch));
    }
    if let Some(text) = controls.value_text {
        updates.push(Update::Text(text, color.to_rgb_hex()));
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::ui::{
        SettingsBanner, SettingsHeader, SettingsNavEntry, SettingsNavGroup, SettingsPage,
    };
    use std::sync::atomic::{AtomicUsize, Ordering};
    use windows::Win32::Graphics::Gdi::{UpdateWindow, ValidateRect};
    use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
    use windows::Win32::UI::WindowsAndMessaging::{
        IsWindowVisible, LB_GETCOUNT, SW_SHOWNOACTIVATE,
    };

    const TEST_PAINT_WATCH: usize = 99;

    pub(in super::super) struct TestWindow(pub(in super::super) HWND);

    impl Drop for TestWindow {
        fn drop(&mut self) {
            // SAFETY: owns the live test window created below.
            unsafe {
                let _ = DestroyWindow(self.0);
            }
        }
    }

    unsafe extern "system" fn count_paints(
        control: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
        id: usize,
        data: usize,
    ) -> LRESULT {
        // SAFETY: `data` points to an `AtomicUsize` on the test stack that
        // outlives `TestWindow`, and the subclass removes itself in `WM_NCDESTROY`.
        unsafe {
            if message == WM_PAINT && data != 0 {
                let counter = &*(data as *const AtomicUsize);
                counter.fetch_add(1, Ordering::Relaxed);
            }
            if message == WM_NCDESTROY {
                let _ = RemoveWindowSubclass(control, Some(count_paints), id);
            }
            DefSubclassProc(control, message, wparam, lparam)
        }
    }

    pub(in super::super) fn test_form(selected_scope: usize) -> SettingsForm {
        let scopes = vec![
            SettingsScope {
                label: "Plinth".into(),
                glyph: None,
                icon: None,
                indent: false,
                marked: false,
            },
            SettingsScope {
                label: "All spaces".into(),
                glyph: None,
                icon: None,
                indent: false,
                marked: false,
            },
        ];
        let (groups, header_title) = if selected_scope == 0 {
            (
                vec![SettingsNavGroup {
                    title: String::new(),
                    entries: vec![SettingsNavEntry {
                        label: "General".into(),
                        page: 1,
                        banner: SettingsBanner {
                            text: "These settings are for Plinth itself.".into(),
                            button: None,
                        },
                    }],
                }],
                "Plinth",
            )
        } else {
            (
                vec![SettingsNavGroup {
                    title: "Look".into(),
                    entries: vec![
                        SettingsNavEntry {
                            label: "Theme & colors".into(),
                            page: 0,
                            banner: SettingsBanner {
                                text: "Spaces follow this look.".into(),
                                button: None,
                            },
                        },
                        SettingsNavEntry {
                            label: "Background".into(),
                            page: 1,
                            banner: SettingsBanner {
                                text: "Spaces follow this look.".into(),
                                button: None,
                            },
                        },
                    ],
                }],
                "All spaces",
            )
        };
        SettingsForm {
            title: "Plinth Settings".into(),
            pages: vec![
                SettingsPage {
                    title: "Theme & colors".into(),
                    fields: vec![Field::toggle(1, "Use custom colors", false)],
                },
                SettingsPage {
                    title: "General".into(),
                    fields: vec![Field::toggle(2, "Start with Windows", false)],
                },
            ],
            apply_enabled: false,
            nav: SettingsNav {
                search_pages: vec![(0, 1), (1, 0)],
                scopes,
                selected_scope,
                groups,
                selected: 0,
                header: Some(SettingsHeader {
                    title: header_title.into(),
                    button: None,
                    button_tip: String::new(),
                    icon: None,
                    renamable: false,
                }),
            },
        }
    }

    /// Creates a real off-screen settings window without stealing focus.
    pub(in super::super) unsafe fn create_test_window(form: &SettingsForm) -> TestWindow {
        // SAFETY: Win32 window creation on the test thread; ownership passes to
        // `WM_NCCREATE` and `TestWindow::drop` destroys the window.
        unsafe {
            let work = Rect::new(-32000, -32000, 1920, 1040);
            let hwnd = create_hidden(form, false, None, work).expect("settings test window");
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            TestWindow(hwnd)
        }
    }

    #[test]
    fn search_replaces_both_lists_and_clearing_keeps_the_original_selection() {
        use windows::Win32::UI::Input::KeyboardAndMouse::VK_DOWN;
        use windows::Win32::UI::WindowsAndMessaging::{MSG, WM_KEYDOWN};

        // SAFETY: the off-screen window and its child controls live on this thread.
        unsafe {
            let form = test_form(0);
            let window = create_test_window(&form);
            let (edit, results, scopes, rail) = with_state(window.0, |s| {
                let search = s.search.as_ref().unwrap();
                (
                    search.edit,
                    search.results,
                    s.scopes_list.unwrap(),
                    s.list.unwrap(),
                )
            })
            .unwrap();
            SetWindowTextW(edit, w!("COLORS spaces")).unwrap();
            let mut refreshed = form.clone();
            refreshed.nav.scopes[0].label = "Plinth app".into();
            assert!(update(window.0, &refreshed));
            assert!(IsWindowVisible(results).as_bool());
            assert!(!IsWindowVisible(scopes).as_bool());
            assert!(!IsWindowVisible(rail).as_bool());
            assert_eq!(SendMessageW(results, LB_GETCOUNT, None, None).0, 1);
            let down = MSG {
                hwnd: edit,
                message: WM_KEYDOWN,
                wParam: WPARAM(VK_DOWN.0.into()),
                ..Default::default()
            };
            assert!(on_page_key(window.0, &down));
            assert_eq!(SendMessageW(results, LB_GETCURSEL, None, None).0, 0);
            SetWindowTextW(edit, w!("")).unwrap();
            assert!(!IsWindowVisible(results).as_bool());
            for pane in [scopes, rail] {
                assert!(IsWindowVisible(pane).as_bool());
                assert_eq!(SendMessageW(pane, LB_GETCURSEL, None, None).0, 0);
            }
        }
    }

    #[test]
    fn wheel_steps_a_closed_choice_one_item_per_notch_without_focus() {
        use windows::Win32::UI::WindowsAndMessaging::WHEEL_DELTA;

        let mut form = test_form(1);
        form.pages[0].fields = vec![Field::choice(1, "Theme", &["A", "B", "C"], 1)];
        // SAFETY: the test window owns the combo on this thread. Release the
        // state borrow before sending messages that can notify its parent.
        unsafe {
            let window = create_test_window(&form);
            let combo = with_state(window.0, |state| state.fields[0].1.main)
                .flatten()
                .expect("choice control");
            let up = WHEEL_DELTA as i16;
            for (delta, expected) in [(-up, 2), (-up, 2), (up, 1), (up, 0), (up, 0)] {
                let wheel = WPARAM((delta as u16 as usize) << 16);
                SendMessageW(combo, WM_MOUSEWHEEL, Some(wheel), None);
                assert_eq!(SendMessageW(combo, CB_GETCURSEL, None, None).0, expected);
            }
        }
    }

    #[test]
    fn scope_switch_repaints_categories_rail_and_header_title() {
        let initial = test_form(1);
        let plinth = test_form(0);
        let list_paints = AtomicUsize::new(0);
        let title_paints = AtomicUsize::new(0);
        // SAFETY: `window` is a live test settings window owned by this thread,
        // and both counters outlive `window`.
        unsafe {
            let window = create_test_window(&initial);
            let (list, scopes_list, title, page0) = with_state(window.0, |state| {
                (
                    state.list.expect("categories list"),
                    state.scopes_list.expect("scopes list"),
                    state.header.title.expect("header title"),
                    state.pages[0].expect("initial page built"),
                )
            })
            .expect("window state");
            assert_eq!(
                with_state(window.0, |state| state.pages[1]),
                Some(None),
                "unvisited page starts unbuilt"
            );
            let _ = SetWindowSubclass(
                list,
                Some(count_paints),
                TEST_PAINT_WATCH,
                (&raw const list_paints) as usize,
            );
            let _ = SetWindowSubclass(
                title,
                Some(count_paints),
                TEST_PAINT_WATCH,
                (&raw const title_paints) as usize,
            );
            for each in [window.0, list, scopes_list, title, page0] {
                let _ = ValidateRect(Some(each), None);
            }
            list_paints.store(0, Ordering::Relaxed);
            title_paints.store(0, Ordering::Relaxed);

            assert!(update(window.0, &plinth));
            let _ = UpdateWindow(list);
            let _ = UpdateWindow(title);

            let page1 = with_state(window.0, |state| state.pages[1])
                .flatten()
                .expect("switched page built");
            assert!(!IsWindowVisible(page0).as_bool());
            assert!(IsWindowVisible(page1).as_bool());
            assert_eq!(SendMessageW(list, LB_GETCOUNT, None, None).0, 1);
            assert!(list_paints.load(Ordering::Relaxed) >= 1);
            assert!(title_paints.load(Ordering::Relaxed) >= 1);
            assert_eq!(window_text(title), "Plinth \u{203A} General");
        }
    }

    #[test]
    fn page_switch_does_not_discard_pending_sibling_invalidations() {
        let initial = test_form(1);
        let list_paints = AtomicUsize::new(0);
        // SAFETY: `window` is a live test settings window owned by this thread,
        // and `list_paints` outlives `window`.
        unsafe {
            let window = create_test_window(&initial);
            let (list, page0) = with_state(window.0, |state| {
                (
                    state.list.expect("categories list"),
                    state.pages[0].expect("initial page built"),
                )
            })
            .expect("window state");
            let _ = SetWindowSubclass(
                list,
                Some(count_paints),
                TEST_PAINT_WATCH,
                (&raw const list_paints) as usize,
            );
            for each in [window.0, list, page0] {
                let _ = ValidateRect(Some(each), None);
            }
            list_paints.store(0, Ordering::Relaxed);
            let _ = InvalidateRect(Some(list), None, true);

            show_page(window.0, 1);
            let _ = UpdateWindow(list);

            let page1 = with_state(window.0, |state| state.pages[1])
                .flatten()
                .expect("shown page built");
            assert!(!IsWindowVisible(page0).as_bool());
            assert!(IsWindowVisible(page1).as_bool());
            assert!(list_paints.load(Ordering::Relaxed) >= 1);
        }
    }

    #[test]
    fn lazy_pages_materialize_only_when_shown_with_latest_values_theme_and_dpi() {
        use windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
        let mut form = test_form(1);
        form.pages.push(SettingsPage {
            title: "Extra".into(),
            fields: vec![Field::toggle(50, "Extra toggle", false).enabled(true)],
        });
        // SAFETY: test window lives on this thread.
        unsafe {
            let window = create_test_window(&form);
            let built: Vec<bool> = with_state(window.0, |state| {
                state.pages.iter().map(Option::is_some).collect()
            })
            .unwrap();
            assert_eq!(built, [true, false, false]);

            // Update an unbuilt page's field value & enabled flag, plus dark mode and DPI.
            form.pages[2].fields[0] = Field::toggle(50, "Extra toggle", true).enabled(false);
            assert!(update(window.0, &form));
            assert_eq!(
                with_state(window.0, |state| state.pages[2]),
                Some(None),
                "updating an unbuilt page leaves it unbuilt"
            );

            set_dark(window.0, true);
            let rect = RECT {
                left: -32000,
                top: -32000,
                right: -32000 + 1200,
                bottom: -32000 + 900,
            };
            SendMessageW(
                window.0,
                WM_DPICHANGED,
                Some(WPARAM((144u32 << 16 | 144u32) as usize)),
                Some(LPARAM(&raw const rect as isize)),
            );

            show_page(window.0, 2);
            let (page, control, dark) = with_state(window.0, |state| {
                let page = state.pages[2].expect("page 2 materialized");
                let control = state
                    .fields
                    .iter()
                    .find(|(f, _)| f.id == 50)
                    .and_then(|(_, c)| c.main)
                    .expect("toggle control created");
                (page, control, state.colors.dark)
            })
            .unwrap();
            assert!(dark);
            assert!(IsWindowVisible(page).as_bool());
            assert_eq!(SendMessageW(control, BM_GETCHECK, None, None).0, 1);
            assert!(!IsWindowEnabled(control).as_bool());
        }
    }
}
