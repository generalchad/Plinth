//! The lines above the page: the space's icon slot, the title, and the "Delete
//! space" button, then the banner, which says what the page applies to.

use plinth_core::geometry::Rect;
use windows::Win32::Graphics::Gdi::{GetStockObject, NULL_BRUSH};
use windows::Win32::UI::Controls::{
    EM_SETSEL, TOOLTIPS_CLASSW, TTF_IDISHWND, TTF_SUBCLASS, TTM_ADDTOOLW, TTM_UPDATETIPTEXTW,
    TTS_ALWAYSTIP, TTS_NOPREFIX, TTTOOLINFOW,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetFocus, SetFocus, VK_ESCAPE, VK_F2, VK_RETURN, VK_SPACE,
};
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    DLGC_WANTALLKEYS, DLGC_WANTMESSAGE, GA_ROOTOWNER, GWL_STYLE, GetAncestor, GetWindowLongW,
    IDC_HAND, IsChild, LoadCursorW, MSG, SetCursor, SetWindowLongW, WM_CHAR, WM_GETDLGCODE,
    WM_KEYDOWN, WM_KILLFOCUS, WM_SETFOCUS, WS_EX_TOOLWINDOW, WS_POPUP,
};
use windows::core::PWSTR;

use super::build::{Builder, scaled};
use super::commands::window_text;
use super::field::{set_font, unplaced};
use super::paint::{blend, blit_icon};
use super::*;
use crate::settings_layout::SettingsLayout;
use crate::ui::{HeaderIcon, SettingsButton};
use crate::win32::dialog::ControlSpec;

/// The icon slot's side, at 96 DPI.
const ICON_SIDE: i32 = 20;
/// Between the parts of a line: after the slot and before a button.
const GAP: i32 = 8;
/// Segoe Fluent Icons / Segoe MDL2 Assets "Add": the placeholder's "+".
const GLYPH_ADD: u16 = 0xE710;
/// SS_OWNERDRAW | SS_NOTIFY (WinUser.h): the slot is drawn on WM_DRAWITEM and
/// reports its double-click.
/// https://learn.microsoft.com/en-us/windows/win32/controls/static-control-styles
const SLOT_STYLE: u32 = 0x000D | SS_NOTIFY;
/// The title: an owner-drawn label that reports its double-click, drawn
/// by Plinth so a long name can scroll.
const TITLE_STYLE: u32 = SLOT_STYLE | SS_NOPREFIX;
const SS_NOTIFY: u32 = 0x0100;
/// STN_DBLCLK (WinUser.h): a static with SS_NOTIFY was double-clicked.
/// https://learn.microsoft.com/en-us/windows/win32/controls/stn-dblclk
const STN_DBLCLK: u32 = 1;
/// The size, at 96 DPI, of the title's button (for example "Delete space")
/// and the banner's, each centred on its line.
const BUTTON: (i32, i32) = (132, 28);
/// The banner's text, which wraps.
const BANNER_STYLE: u32 = SS_LEFT | SS_NOPREFIX;
/// The name's edit, at 96 DPI: its height, centred on the title's line.
const EDIT_HEIGHT: i32 = 28;
/// The subclass's id on the name's edit (`SetWindowSubclass`).
const EDIT_SUBCLASS: usize = 1;
/// The subclass's id on the icon slot and title (`SetWindowSubclass`).
const HEADER_KEY_SUBCLASS: usize = 2;
/// Bit 30 of `WM_KEYDOWN`'s `lParam`: set on auto-repeated key presses.
const KEY_REPEAT_BIT: isize = 1 << 30;
const ICON_TIP: &str = "Double-click to change the icon. Takes effect right away.";
/// The header's controls.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct HeaderControls {
    pub(super) title: Option<HWND>,
    pub(super) button: Option<HWND>,
    pub(super) banner: Option<HWND>,
    pub(super) banner_button: Option<HWND>,
    pub(super) icon: Option<HWND>,
    /// The name's in-place edit, hidden until a double-click on the title.
    pub(super) edit: Option<HWND>,
    /// The icon slot's tooltip, owned by the settings window.
    pub(super) tooltip: Option<HWND>,
}

/// Where the header's controls go, in client pixels: the title's line and the
/// banner under it, and what they are divided into.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct HeaderLayout {
    title: Rect,
    banner: Rect,
    /// The height of the banner's text, which is centred beside its button.
    text_height: i32,
    button: (i32, i32),
    icon: i32,
    gap: i32,
}

impl HeaderLayout {
    pub(super) fn new(layout: &SettingsLayout, dpi: u32, text_height: i32) -> Self {
        Self {
            title: layout.title,
            banner: layout.banner,
            text_height,
            button: (scaled(BUTTON.0, dpi), scaled(BUTTON.1, dpi)),
            icon: scaled(ICON_SIDE, dpi),
            gap: scaled(GAP, dpi),
        }
    }

    /// The button at the end of `line`.
    fn button(self, line: Rect) -> Rect {
        let (width, height) = self.button;
        let x = line.x + line.width - width;
        Rect::new(x, line.y + (line.height - height) / 2, width, height)
    }

    /// The width of `line` left of its button, if it has one.
    fn room(self, line: Rect, has_button: bool) -> i32 {
        let taken = if has_button {
            self.button.0 + self.gap
        } else {
            0
        };
        (line.width - taken).max(0)
    }

    /// The slot's square, centred on the title's line, and the title's rect,
    /// which starts after the slot and ends before the button when `nav`
    /// shows them.
    pub(super) fn place(self, nav: &SettingsNav) -> (Rect, Rect) {
        let line = self.title;
        let slot_y = line.y + (line.height - self.icon) / 2;
        let slot = Rect::new(line.x, slot_y, self.icon, self.icon);
        let has_icon = nav.header.as_ref().is_some_and(|each| each.icon.is_some());
        let taken = if has_icon { self.icon + self.gap } else { 0 };
        let width = (self.room(line, nav.header_button().is_some()) - taken).max(0);
        (slot, Rect::new(line.x + taken, line.y, width, line.height))
    }

    /// The banner's text, under the title's line.
    pub(super) fn banner(self, has_button: bool) -> Rect {
        let line = self.banner;
        let y = line.y + (line.height - self.text_height).max(0) / 2;
        Rect::new(line.x, y, self.room(line, has_button), self.text_height)
    }

    /// The name's edit, centred on the title.
    fn edit(self, nav: &SettingsNav, dpi: u32) -> Rect {
        let (_, title) = self.place(nav);
        let height = scaled(EDIT_HEIGHT, dpi).min(title.height);
        let y = title.y + (title.height - height) / 2;
        Rect::new(title.x, y, title.width, height)
    }
}

/// Creates the icon slot, title, button, and banner above the page, and wires
/// their tooltips (along with `scopes`'s callback tooltip).
pub(super) unsafe fn build_header(
    builder: &Builder,
    hwnd: HWND,
    nav: &SettingsNav,
    scopes: Option<HWND>,
) -> HeaderControls {
    // SAFETY: every control is a child of our live window.
    unsafe {
        let make = |class: PCWSTR, style: u32, id: usize| {
            builder.control(hwnd, unplaced(class, "", style, id))
        };
        let tab = WS_TABSTOP.0;
        let renamable = nav.header.as_ref().is_some_and(|header| header.renamable);
        let title_tab = if renamable { tab } else { 0 };
        let icon = make(WC_STATICW, SLOT_STYLE | tab, ID_HEADER_ICON);
        let title = make(WC_STATICW, TITLE_STYLE | title_tab, ID_HEADER_TITLE);
        let button = make(WC_BUTTONW, BS_OWNERDRAW as u32 | tab, ID_HEADER_BUTTON);
        let banner = make(WC_STATICW, BANNER_STYLE, ID_BANNER);
        let banner_button = make(WC_BUTTONW, BS_PUSHBUTTON as u32 | tab, ID_BANNER_BUTTON);
        let edit = builder.control(
            hwnd,
            ControlSpec {
                ex_style: WS_EX_CLIENTEDGE,
                ..unplaced(WC_EDITW, "", ES_AUTOHSCROLL as u32, ID_HEADER_EDIT)
            },
        );
        for heading in [title, edit].into_iter().flatten() {
            set_font(heading, builder.fonts.heading);
        }
        if let Some(icon) = icon {
            let _ = SetWindowSubclass(
                icon,
                Some(header_key_subclass),
                HEADER_KEY_SUBCLASS,
                ID_HEADER_ICON,
            );
        }
        if let Some(title) = title {
            let _ = SetWindowSubclass(
                title,
                Some(header_key_subclass),
                HEADER_KEY_SUBCLASS,
                ID_HEADER_TITLE,
            );
        }
        if let Some(edit) = edit {
            let _ = ShowWindow(edit, SW_HIDE);
            let _ = SetWindowSubclass(edit, Some(edit_subclass), EDIT_SUBCLASS, 0);
        }
        let button_tip = nav.header.as_ref().map_or("", |header| &header.button_tip);
        let tooltip = header_tooltip(
            hwnd,
            icon,
            title,
            button.map(|each| (each, button_tip)),
            scopes,
        );
        HeaderControls {
            title,
            button,
            banner,
            banner_button,
            icon,
            edit,
            tooltip,
        }
    }
}

/// Shows the header of `nav`'s selected page in the header controls: the icon
/// slot and where the title starts, the title, the button, and the banner.
/// Called again whenever the page or the form changes.
pub(super) unsafe fn apply_header(
    controls: HeaderControls,
    layout: HeaderLayout,
    nav: &SettingsNav,
) {
    let has_icon = nav
        .header
        .as_ref()
        .is_some_and(|header| header.icon.is_some());
    let renamable = nav.header.as_ref().is_some_and(|header| header.renamable);
    let banner = nav.selected_entry().map(|entry| &entry.banner);
    // SAFETY: the handles are live controls of the settings window. Neither
    // SetWindowText on a static or button nor ShowWindow reports an edit.
    unsafe {
        let (slot, title_rect) = layout.place(nav);
        if let Some(icon) = controls.icon {
            if has_icon {
                place(icon, slot);
                let _ = ShowWindow(icon, SW_SHOW);
                let _ = InvalidateRect(Some(icon), None, false);
            } else {
                if GetFocus() == icon {
                    let _ = SetFocus(GetParent(icon).ok());
                }
                let _ = ShowWindow(icon, SW_HIDE);
            }
        }
        if let Some(title) = controls.title {
            set_tab_stop(title, renamable);
            if !renamable && GetFocus() == title {
                let _ = SetFocus(GetParent(title).ok());
            }
            place(title, title_rect);
            set_text(title, &nav.heading());
        }
        let banner_button = banner.and_then(|banner| banner.button.as_ref());
        for (button, line) in [
            (controls.button, layout.title),
            (controls.banner_button, layout.banner),
        ] {
            if let Some(button) = button {
                place(button, layout.button(line));
            }
        }
        show_button(controls.button, nav.header_button());
        show_button(controls.banner_button, banner_button);
        if let Some(control) = controls.banner {
            place(control, layout.banner(banner_button.is_some()));
            set_text(control, banner.map_or("", |banner| &banner.text));
            let _ = InvalidateRect(Some(control), None, true);
        }
    }
}

/// Keeps the name's edit, while it is open, over the title.
pub(super) unsafe fn place_rename(window: HWND) {
    // SAFETY: the borrow copies the handle and its place out.
    unsafe {
        let open = with_state(window, |state| {
            let rect = state.header_layout.edit(&state.form.nav, state.dpi);
            state.header.edit.filter(|_| state.renaming).zip(Some(rect))
        });
        if let Some(Some((edit, rect))) = open {
            place(edit, rect);
        }
    }
}

/// Shows `button`'s label on `control`, or hides it.
unsafe fn show_button(control: Option<HWND>, button: Option<&SettingsButton>) {
    // SAFETY: a live button of the settings window.
    unsafe {
        let Some(control) = control else {
            return;
        };
        match button {
            Some(button) => {
                set_text(control, &button.label);
                let _ = ShowWindow(control, SW_SHOW);
                let _ = InvalidateRect(Some(control), None, false);
            }
            None => {
                // A hidden control keeps the focus, so hand it to the window.
                if GetFocus() == control {
                    let _ = SetFocus(GetParent(control).ok());
                }
                let _ = ShowWindow(control, SW_HIDE);
            }
        }
    }
}

/// Adds or removes `WS_TABSTOP` on `control` so only interactive headers enter
/// the dialog Tab order.
unsafe fn set_tab_stop(control: HWND, on: bool) {
    // SAFETY: `control` is a live child of the settings window.
    unsafe {
        let style = GetWindowLongW(control, GWL_STYLE) as u32;
        let next = if on {
            style | WS_TABSTOP.0
        } else {
            style & !WS_TABSTOP.0
        };
        if next != style {
            SetWindowLongW(control, GWL_STYLE, next as i32);
        }
    }
}

/// Sets `control`'s text when it differs, so an unchanged one is not repainted.
unsafe fn set_text(control: HWND, text: &str) {
    // SAFETY: a live control of the settings window; the string outlives the
    // call.
    unsafe {
        if window_text(control) != text {
            let text = wide(text);
            let _ = SetWindowTextW(control, PCWSTR(text.as_ptr()));
        }
    }
}

/// The header's and scopes pane's tooltips, owned by the settings window, so
/// they close with it. The tools subclass their controls, so they show and
/// hide by themselves. The icon slot describes its double-click and the button
/// what it does; the title shows its full text while that is cut off; the
/// scopes list asks for each hovered row's label via `TTN_GETDISPINFOW`.
unsafe fn header_tooltip(
    settings: HWND,
    icon: Option<HWND>,
    title: Option<HWND>,
    button: Option<(HWND, &str)>,
    scopes: Option<HWND>,
) -> Option<HWND> {
    // SAFETY: creating a tooltip owned by our live window; TTM_ADDTOOLW
    // copies each tool and its text, which outlive the call.
    unsafe {
        if icon.is_none() && title.is_none() && scopes.is_none() {
            return None;
        }
        let tooltip = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            TOOLTIPS_CLASSW,
            PCWSTR::null(),
            WINDOW_STYLE(WS_POPUP.0 | TTS_ALWAYSTIP | TTS_NOPREFIX),
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            Some(settings),
            None,
            None,
            None,
        )
        .ok()?;
        if let Some(icon) = icon {
            add_tool(tooltip, settings, icon, ICON_TIP);
        }
        if let Some(title) = title {
            add_tool(tooltip, settings, title, "");
        }
        if let Some((button, tip)) = button {
            add_tool(tooltip, settings, button, tip);
        }
        if let Some(scopes) = scopes {
            add_callback_tool(tooltip, settings, scopes);
        }
        Some(tooltip)
    }
}

/// `LPSTR_TEXTCALLBACKW` (`(LPWSTR)-1`, CommCtrl.h): asks the tooltip's owner
/// for the text via `TTN_GETDISPINFOW`.
/// https://learn.microsoft.com/en-us/windows/win32/controls/tttoolinfo
const TEXT_CALLBACK: PWSTR = PWSTR((-1isize) as *mut u16);

/// Adds one subclassing tool to `tooltip` whose text is supplied on
/// `TTN_GETDISPINFOW`.
unsafe fn add_callback_tool(tooltip: HWND, settings: HWND, control: HWND) {
    // SAFETY: `tooltip` and `control` are live windows of ours;
    // `TEXT_CALLBACK` asks the owner for text on demand.
    unsafe {
        let tool = TTTOOLINFOW {
            cbSize: std::mem::size_of::<TTTOOLINFOW>() as u32,
            uFlags: TTF_IDISHWND | TTF_SUBCLASS,
            hwnd: settings,
            uId: control.0 as usize,
            lpszText: TEXT_CALLBACK,
            ..Default::default()
        };
        SendMessageW(
            tooltip,
            TTM_ADDTOOLW,
            None,
            Some(LPARAM(&tool as *const TTTOOLINFOW as isize)),
        );
    }
}

/// Adds one subclassing tool to `tooltip`.
unsafe fn add_tool(tooltip: HWND, settings: HWND, control: HWND, text: &str) {
    // SAFETY: `tooltip` and `control` are live windows of ours; TTM_ADDTOOLW
    // copies the text.
    unsafe {
        let mut text = wide(text);
        let tool = TTTOOLINFOW {
            cbSize: std::mem::size_of::<TTTOOLINFOW>() as u32,
            uFlags: TTF_IDISHWND | TTF_SUBCLASS,
            hwnd: settings,
            uId: control.0 as usize,
            lpszText: PWSTR(text.as_mut_ptr()),
            ..Default::default()
        };
        SendMessageW(
            tooltip,
            TTM_ADDTOOLW,
            None,
            Some(LPARAM(&tool as *const TTTOOLINFOW as isize)),
        );
    }
}

/// Sets the title tool's text. An empty string shows no tip.
pub(super) unsafe fn set_title_tip(window: HWND, controls: HeaderControls, text: &str) {
    // SAFETY: the tooltip and the title are live controls of `window`;
    // TTM_UPDATETIPTEXTW copies the text.
    unsafe {
        let (Some(tooltip), Some(title)) = (controls.tooltip, controls.title) else {
            return;
        };
        let mut text = wide(text);
        let tool = TTTOOLINFOW {
            cbSize: std::mem::size_of::<TTTOOLINFOW>() as u32,
            uFlags: TTF_IDISHWND,
            hwnd: window,
            uId: title.0 as usize,
            lpszText: PWSTR(text.as_mut_ptr()),
            ..Default::default()
        };
        SendMessageW(
            tooltip,
            TTM_UPDATETIPTEXTW,
            None,
            Some(LPARAM(&tool as *const TTTOOLINFOW as isize)),
        );
    }
}

/// Gives the icon slot's tooltip the dark or light style; it is not a child,
/// so `theme_children` does not reach it.
pub(super) fn theme_tooltip(controls: HeaderControls, dark: bool) {
    if let Some(tooltip) = controls.tooltip {
        crate::win32::dark_mode::theme_control(
            tooltip,
            crate::win32::dark_mode::ControlTheme::Explorer,
            dark,
        );
    }
}

/// A notification from the title: a double-click opens the name's edit on a
/// space's page.
pub(super) unsafe fn on_title_command(window: HWND, code: u32) {
    if code != STN_DBLCLK {
        return;
    }
    // SAFETY: the borrow copies handles out; the edit is shown after it.
    unsafe {
        let Some((controls, nav)) =
            with_state(window, |state| (state.header, state.form.nav.clone()))
        else {
            return;
        };
        let Some(header) = nav.header.as_ref().filter(|header| header.renamable) else {
            return;
        };
        let (Some(edit), Some(title)) = (controls.edit, controls.title) else {
            return;
        };
        with_state(window, |state| state.renaming = true);
        super::title::stop_title(window);
        let text = wide(&header.title);
        let _ = SetWindowTextW(edit, PCWSTR(text.as_ptr()));
        place_rename(window);
        let _ = ShowWindow(title, SW_HIDE);
        let _ = ShowWindow(edit, SW_SHOW);
        let _ = SetFocus(Some(edit));
        SendMessageW(edit, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
    }
}

/// A notification from the icon slot: a double-click asks for the picker.
pub(super) unsafe fn on_icon_command(code: u32) {
    if code == STN_DBLCLK {
        settings_event(SettingsEvent::HeaderIconPressed);
    }
}

/// Ends the name's edit: shows the title again, optionally moves keyboard
/// focus back onto the title (for Esc and Enter, never when focus is already
/// moving to another control), and when `commit`, reports the typed name last.
/// Does nothing when no edit is open, so focus moving away while it closes
/// cannot end it twice.
unsafe fn close_rename(window: HWND, commit: bool, refocus_title: bool) {
    // SAFETY: the borrow only flips the flag and copies handles out.
    unsafe {
        let Some((controls, was_open)) = with_state(window, |state| {
            (state.header, std::mem::replace(&mut state.renaming, false))
        }) else {
            return;
        };
        if !was_open {
            return;
        }
        let (Some(edit), Some(title)) = (controls.edit, controls.title) else {
            return;
        };
        let typed = window_text(edit);
        let _ = ShowWindow(title, SW_SHOW);
        if refocus_title {
            let _ = SetFocus(Some(title));
        }
        let _ = ShowWindow(edit, SW_HIDE);
        super::title::restart_title(window);
        if commit {
            settings_event(SettingsEvent::HeaderRenamed { title: typed });
        }
    }
}

/// While the name's edit is open, activating the window gives it the focus
/// back, as after the icon picker closes. Returns whether it did.
pub(super) unsafe fn refocus_rename(window: HWND) -> bool {
    // SAFETY: the borrow copies the handle out.
    unsafe {
        let edit =
            with_state(window, |state| state.header.edit.filter(|_| state.renaming)).flatten();
        match edit {
            Some(edit) => {
                let _ = SetFocus(Some(edit));
                true
            }
            None => false,
        }
    }
}

/// A hand over the icon slot, which a double-click opens the picker from.
/// Returns whether `over` was the slot.
pub(super) unsafe fn set_icon_cursor(window: HWND, over: HWND) -> bool {
    // SAFETY: the borrow copies the handle out; the cursor is a shared one.
    unsafe {
        if with_state(window, |state| state.header.icon) != Some(Some(over)) {
            return false;
        }
        if let Ok(hand) = LoadCursorW(None, IDC_HAND) {
            SetCursor(Some(hand));
        }
        true
    }
}

/// Keys the header icon slot or title activates on (`Enter`/`Space` on the
/// icon opens the picker; `Enter`/`F2` on the title starts inline rename).
fn header_wants_key(control_id: usize, vk: u16) -> bool {
    match control_id {
        ID_HEADER_ICON => vk == VK_RETURN.0 || vk == VK_SPACE.0,
        ID_HEADER_TITLE => vk == VK_RETURN.0 || vk == VK_F2.0,
        _ => false,
    }
}

/// Returns `DLGC_WANTMESSAGE` when `WM_GETDLGCODE` carries a key message the
/// control handles itself, leaving Tab, Esc, and every other dialog key to
/// `IsDialogMessageW`.
unsafe fn header_dlg_code(lparam: LPARAM, control_id: usize) -> LRESULT {
    let msg = lparam.0 as *const MSG;
    if !msg.is_null() {
        // SAFETY: Windows passes a valid `MSG` pointer with `WM_GETDLGCODE`
        // whenever `lparam` is non-null.
        let msg = unsafe { &*msg };
        if msg.message == WM_KEYDOWN && header_wants_key(control_id, msg.wParam.0 as u16) {
            return LRESULT(DLGC_WANTMESSAGE as isize);
        }
        if msg.message == WM_CHAR
            && ((msg.wParam.0 == 0x0D && header_wants_key(control_id, VK_RETURN.0))
                || (msg.wParam.0 == 0x20 && header_wants_key(control_id, VK_SPACE.0)))
        {
            return LRESULT(DLGC_WANTMESSAGE as isize);
        }
    }
    LRESULT(0)
}

/// Keyboard and focus handling for the header icon slot and title: `data` is
/// `ID_HEADER_ICON` or `ID_HEADER_TITLE`.
unsafe extern "system" fn header_key_subclass(
    control: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    id: usize,
    data: usize,
) -> LRESULT {
    // SAFETY: comctl32 calls this for the live header static; any event
    // dispatch is the last action in its branch for re-entrancy safety.
    unsafe {
        match message {
            WM_GETDLGCODE => header_dlg_code(lparam, data),
            WM_KEYDOWN if header_wants_key(data, wparam.0 as u16) => {
                if lparam.0 & KEY_REPEAT_BIT == 0 {
                    if data == ID_HEADER_ICON {
                        on_icon_command(STN_DBLCLK);
                    } else if data == ID_HEADER_TITLE
                        && let Ok(window) = GetParent(control)
                    {
                        on_title_command(window, STN_DBLCLK);
                    }
                }
                LRESULT(0)
            }
            WM_CHAR
                if (wparam.0 == 0x0D && header_wants_key(data, VK_RETURN.0))
                    || (wparam.0 == 0x20 && header_wants_key(data, VK_SPACE.0)) =>
            {
                LRESULT(0)
            }
            WM_SETFOCUS | WM_KILLFOCUS => {
                let _ = InvalidateRect(Some(control), None, false);
                DefSubclassProc(control, message, wparam, lparam)
            }
            WM_NCDESTROY => {
                let _ = RemoveWindowSubclass(control, Some(header_key_subclass), id);
                DefSubclassProc(control, message, wparam, lparam)
            }
            _ => DefSubclassProc(control, message, wparam, lparam),
        }
    }
}

/// The name's edit: Enter keeps the name and Esc drops it, both kept from the
/// dialog manager, which would press OK or Cancel; the focus leaving keeps
/// it, except to the icon picker, which opens over an open edit.
unsafe extern "system" fn edit_subclass(
    edit: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    id: usize,
    _data: usize,
) -> LRESULT {
    // SAFETY: comctl32 calls this for the live edit, whose parent is the
    // settings window; each branch ends with the dispatch, if any.
    unsafe {
        let window = GetParent(edit).unwrap_or_default();
        match message {
            WM_GETDLGCODE => LRESULT(DLGC_WANTALLKEYS as isize),
            WM_KEYDOWN if wparam.0 == VK_RETURN.0 as usize => {
                close_rename(window, true, true);
                LRESULT(0)
            }
            WM_KEYDOWN if wparam.0 == VK_ESCAPE.0 as usize => {
                close_rename(window, false, true);
                LRESULT(0)
            }
            // The edit would beep at the Enter and Esc characters.
            WM_CHAR if wparam.0 == 0x0D || wparam.0 == 0x1B => LRESULT(0),
            WM_KILLFOCUS => {
                let result = DefSubclassProc(edit, message, wparam, lparam);
                let to = HWND(wparam.0 as *mut core::ffi::c_void);
                // Re-entrant `SetFocus(edit)` from `WM_ACTIVATE` can deliver
                // `WM_KILLFOCUS` with `to == edit`; keep the edit open then.
                if to != edit && !keeps_edit_open(window, to) {
                    close_rename(window, true, false);
                }
                result
            }
            WM_NCDESTROY => {
                let _ = RemoveWindowSubclass(edit, Some(edit_subclass), id);
                DefSubclassProc(edit, message, wparam, lparam)
            }
            _ => DefSubclassProc(edit, message, wparam, lparam),
        }
    }
}

/// Whether the focus moving to `to` leaves the name's edit open: it went to
/// a window the settings window owns but does not contain, the icon picker.
unsafe fn keeps_edit_open(window: HWND, to: HWND) -> bool {
    // SAFETY: both reads take any handle, live or not.
    unsafe {
        !to.is_invalid()
            && !IsChild(window, to).as_bool()
            && to != window
            && GetAncestor(to, GA_ROOTOWNER) == window
    }
}

pub(super) fn place(window: HWND, rect: Rect) {
    // SAFETY: `window` is a live child of the settings window.
    unsafe {
        let _ = SetWindowPos(
            window,
            None,
            rect.x,
            rect.y,
            rect.width,
            rect.height,
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}

/// Draws the icon slot: the space's icon in the text color, or for a space
/// without one an outlined "+", in the text color blended halfway to the
/// body, as the desktop's placeholder is.
pub(super) unsafe fn on_draw_header_icon(window: HWND, item: &DRAWITEMSTRUCT) {
    // SAFETY: `item.hDC` is the slot's live DC during WM_DRAWITEM. The glyph
    // is drawn into the cache inside the borrow, which sends no messages;
    // the GDI drawing happens after it.
    unsafe {
        let rect = item.rcItem;
        let side = rect.right - rect.left;
        let Some((colors, body, glyph_font, dpi, shown)) = with_state(window, |state| {
            let colors = state.colors;
            let shown = match state.form.nav.header.as_ref()?.icon.as_ref()? {
                HeaderIcon::Glyph(glyph) => Some(state.glyphs.icon(
                    &glyph.key,
                    side,
                    colors.text,
                    || Some(glyph.clone()),
                )),
                HeaderIcon::Image(icon) => Some(Some(icon.clone())),
                HeaderIcon::Placeholder => None,
            };
            Some((
                colors,
                state.body_brush,
                state.fonts.glyph,
                state.dpi,
                shown,
            ))
        })
        .flatten() else {
            return;
        };
        FillRect(item.hDC, &rect, body);
        match shown {
            Some(Some(icon)) => blit_icon(item.hDC, &icon, rect, 255),
            // A glyph that could not be drawn leaves the slot empty.
            Some(None) => {}
            None => {
                let ink = blend(colors.body, colors.text, 0.5);
                let pen = CreatePen(PS_SOLID, 1, colorref(ink));
                let old_pen = SelectObject(item.hDC, HGDIOBJ(pen.0));
                let old_brush = SelectObject(item.hDC, GetStockObject(NULL_BRUSH));
                let radius = scaled(4, dpi);
                let _ = RoundRect(
                    item.hDC,
                    rect.left,
                    rect.top,
                    rect.right,
                    rect.bottom,
                    radius,
                    radius,
                );
                SelectObject(item.hDC, old_brush);
                SelectObject(item.hDC, old_pen);
                let _ = DeleteObject(HGDIOBJ(pen.0));
                crate::win32::system::draw_glyph(item.hDC, glyph_font, GLYPH_ADD, rect, ink);
            }
        }
        if GetFocus() == item.hwndItem {
            let _ = DrawFocusRect(item.hDC, &rect);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::SettingsHeader;

    fn layout() -> HeaderLayout {
        HeaderLayout {
            title: Rect::new(100, 12, 300, 44),
            banner: Rect::new(100, 56, 300, 36),
            text_height: 16,
            button: (132, 28),
            icon: 20,
            gap: 8,
        }
    }

    fn nav(icon: bool, button: bool) -> SettingsNav {
        SettingsNav {
            header: Some(SettingsHeader {
                title: "Work".into(),
                button: button.then(|| SettingsButton {
                    label: "Delete space".into(),
                }),
                button_tip: String::new(),
                icon: icon.then_some(HeaderIcon::Placeholder),
                renamable: true,
            }),
            ..Default::default()
        }
    }

    #[test]
    fn a_space_title_sits_between_its_icon_slot_and_its_button() {
        let (slot, title) = layout().place(&nav(true, true));
        assert_eq!(slot, Rect::new(100, 24, 20, 20), "centred on the line");
        assert_eq!(title, Rect::new(128, 12, 132, 44));
    }

    #[test]
    fn a_shared_scope_s_title_takes_the_whole_line() {
        let (_, title) = layout().place(&nav(false, false));
        assert_eq!(title, Rect::new(100, 12, 300, 44));
    }

    #[test]
    fn the_banner_is_under_the_title_and_leaves_room_for_its_button() {
        assert_eq!(layout().banner(false), Rect::new(100, 66, 300, 16));
        assert_eq!(layout().banner(true), Rect::new(100, 66, 160, 16));
        let button = layout().button(layout().banner);
        assert_eq!(button, Rect::new(268, 60, 132, 28));
    }

    #[test]
    fn header_keyboard_helpers_match_expected_activation_keys() {
        assert!(header_wants_key(ID_HEADER_ICON, VK_RETURN.0));
        assert!(header_wants_key(ID_HEADER_ICON, VK_SPACE.0));
        assert!(!header_wants_key(ID_HEADER_ICON, VK_F2.0));
        assert!(!header_wants_key(ID_HEADER_ICON, VK_ESCAPE.0));

        assert!(header_wants_key(ID_HEADER_TITLE, VK_RETURN.0));
        assert!(header_wants_key(ID_HEADER_TITLE, VK_F2.0));
        assert!(!header_wants_key(ID_HEADER_TITLE, VK_SPACE.0));
        assert!(!header_wants_key(ID_HEADER_TITLE, VK_ESCAPE.0));
    }

    #[test]
    fn header_tab_stops_and_keyboard_rename_flow_work() {
        use super::super::update::tests::{create_test_window, test_form};
        use windows::Win32::UI::Input::KeyboardAndMouse::VK_TAB;
        use windows::Win32::UI::WindowsAndMessaging::IsWindowVisible;

        let mut space_form = test_form(1);
        space_form.nav.header = Some(SettingsHeader {
            title: "Work".into(),
            button: None,
            button_tip: String::new(),
            icon: Some(HeaderIcon::Placeholder),
            renamable: true,
        });
        let shared_form = test_form(0);

        // SAFETY: the off-screen test window and its header controls live on
        // this thread; `TestWindow` destroys them on drop.
        unsafe {
            let window = create_test_window(&space_form);
            let (icon, title, edit) = with_state(window.0, |state| {
                (
                    state.header.icon.expect("header icon"),
                    state.header.title.expect("header title"),
                    state.header.edit.expect("header edit"),
                )
            })
            .expect("window state");

            assert_ne!(GetWindowLongW(icon, GWL_STYLE) as u32 & WS_TABSTOP.0, 0);
            assert_ne!(GetWindowLongW(title, GWL_STYLE) as u32 & WS_TABSTOP.0, 0);
            assert!(IsWindowVisible(icon).as_bool());

            let dlg_code = |hwnd: HWND, vk: u16| {
                let msg = MSG {
                    hwnd,
                    message: WM_KEYDOWN,
                    wParam: WPARAM(vk as usize),
                    ..Default::default()
                };
                SendMessageW(
                    hwnd,
                    WM_GETDLGCODE,
                    Some(WPARAM(vk as usize)),
                    Some(LPARAM(&raw const msg as isize)),
                )
                .0 as u32
            };
            assert_eq!(dlg_code(icon, VK_RETURN.0), DLGC_WANTMESSAGE);
            assert_eq!(dlg_code(icon, VK_SPACE.0), DLGC_WANTMESSAGE);
            assert_eq!(dlg_code(icon, VK_TAB.0), 0);
            assert_eq!(dlg_code(icon, VK_ESCAPE.0), 0);
            assert_eq!(dlg_code(title, VK_RETURN.0), DLGC_WANTMESSAGE);
            assert_eq!(dlg_code(title, VK_F2.0), DLGC_WANTMESSAGE);
            assert_eq!(dlg_code(title, VK_TAB.0), 0);
            assert_eq!(dlg_code(title, VK_ESCAPE.0), 0);

            // Pressing F2 on the title opens the rename edit; pressing Esc
            // closes it and restores visibility to the title (focus returns to
            // title when edit held focus).
            // Pressing F2 on the title opens the rename edit; pressing Esc
            // closes it and returns keyboard focus to the title.
            SendMessageW(title, WM_KEYDOWN, Some(WPARAM(VK_F2.0 as usize)), None);
            assert_eq!(with_state(window.0, |state| state.renaming), Some(true));
            assert!(IsWindowVisible(edit).as_bool());
            assert!(!IsWindowVisible(title).as_bool());
            assert_eq!(GetFocus(), edit);

            SendMessageW(edit, WM_KEYDOWN, Some(WPARAM(VK_ESCAPE.0 as usize)), None);
            assert_eq!(with_state(window.0, |state| state.renaming), Some(false));
            assert!(!IsWindowVisible(edit).as_bool());
            assert!(IsWindowVisible(title).as_bool());
            assert_eq!(GetFocus(), title);

            // Moving focus to another control closes rename without stealing
            // focus back onto the title.
            SendMessageW(title, WM_KEYDOWN, Some(WPARAM(VK_RETURN.0 as usize)), None);
            assert_eq!(with_state(window.0, |state| state.renaming), Some(true));
            let _ = SetFocus(Some(icon));
            assert_eq!(with_state(window.0, |state| state.renaming), Some(false));
            assert_eq!(GetFocus(), icon);

            // Switching to a non-renamable shared scope removes the title tab
            // stop and hides the icon slot.
            assert!(super::super::update(window.0, &shared_form));
            assert_eq!(GetWindowLongW(title, GWL_STYLE) as u32 & WS_TABSTOP.0, 0);
            assert!(!IsWindowVisible(icon).as_bool());
        }
    }
}
