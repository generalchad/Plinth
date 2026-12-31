//! Creates the controls for each settings field kind. `place.rs` gives them
//! their places, so they are made without any here.

use windows::Win32::UI::WindowsAndMessaging::WM_SETREDRAW;

use crate::win32::dialog::ControlSpec;
use crate::win32::wheel_to_page::pass_wheel_to_page;

use super::build::Builder;
use super::*;

/// Makes a check box's or button's text wrap (BS_MULTILINE, WinUser.h).
/// https://learn.microsoft.com/en-us/windows/win32/controls/button-styles
const BS_MULTILINE: u32 = 0x2000;

/// Pre-allocates memory for combo-box items (WinUser.h).
/// https://learn.microsoft.com/en-us/windows/win32/controls/cb-initstorage
const CB_INITSTORAGE: u32 = 0x0161;

/// Minimum item count where batching redraws and pre-allocating pays off.
const COMBO_BATCH_MIN: usize = 16;

/// Populates `combo` with `options` and selects `selected`, batching redraws
/// and pre-allocating storage for long lists such as installed font families.
pub(super) unsafe fn fill_combo(combo: HWND, options: &[String], selected: usize) {
    let batch = options.len() > COMBO_BATCH_MIN;
    // SAFETY: `combo` is a live combo-box control on this thread.
    unsafe {
        if batch {
            SendMessageW(combo, WM_SETREDRAW, Some(WPARAM(0)), None);
            let utf16_bytes: usize = options
                .iter()
                .map(|option| (option.encode_utf16().count() + 1) * 2)
                .sum();
            SendMessageW(
                combo,
                CB_INITSTORAGE,
                Some(WPARAM(options.len())),
                Some(LPARAM(utf16_bytes as isize)),
            );
        }
        for option in options {
            let text = wide(option);
            let text = LPARAM(text.as_ptr() as isize);
            SendMessageW(combo, CB_ADDSTRING, None, Some(text));
        }
        SendMessageW(combo, CB_SETCURSEL, Some(WPARAM(selected)), None);
        if batch {
            SendMessageW(combo, WM_SETREDRAW, Some(WPARAM(1)), None);
        }
    }
}

impl Builder {
    /// Creates the controls of `field`, the form's field number `index`, in
    /// `page`. Tab moves through them in the order they are made here.
    pub(super) unsafe fn field(&self, page: HWND, index: usize, field: &Field) -> FieldControls {
        let id_main = CONTROL_BASE + index * 4 + PART_MAIN;
        let id_secondary = CONTROL_BASE + index * 4 + PART_SECONDARY;
        let tab = WS_TABSTOP.0;
        let mut controls = FieldControls::default();
        // SAFETY: every control is a child of our page window.
        unsafe {
            let make = |class: PCWSTR, text: &str, style: u32, id: usize| {
                self.control(page, unplaced(class, text, style, id))
            };
            match &field.kind {
                FieldKind::Heading => {
                    controls.label = self.label(page, &field.label);
                    if let Some(label) = controls.label {
                        set_font(label, self.fonts.heading);
                    }
                }
                FieldKind::Note => {
                    controls.label = make(WC_STATICW, &field.label, SS_NOPREFIX, 0);
                }
                FieldKind::Choice { options, selected } => {
                    controls.label = self.label(page, &field.label);
                    let style = CBS_DROPDOWNLIST as u32 | WS_VSCROLL.0 | tab;
                    controls.main = make(WC_COMBOBOXW, "", style, id_main);
                    if let Some(combo) = controls.main {
                        fill_combo(combo, options, *selected);
                    }
                }
                FieldKind::Toggle { on } => {
                    let style = BS_AUTOCHECKBOX as u32 | BS_MULTILINE | tab;
                    controls.main = make(WC_BUTTONW, &field.label, style, id_main);
                    if let Some(check) = controls.main {
                        SendMessageW(check, BM_SETCHECK, Some(WPARAM(*on as usize)), None);
                    }
                }
                FieldKind::Slider {
                    min,
                    max,
                    value,
                    suffix,
                    editable,
                    marks,
                } => {
                    controls.label = self.label(page, &field.label);
                    let ticks = if marks.is_empty() { TBS_NOTICKS } else { 0 };
                    let style = TBS_HORZ | ticks | tab;
                    controls.main = make(TRACKBAR_CLASSW, "", style, id_main);
                    if let Some(slider) = controls.main {
                        pass_wheel_to_page(slider);
                        let send = |message: u32, redraw: usize, value: i32| {
                            let value = LPARAM(value as isize);
                            SendMessageW(slider, message, Some(WPARAM(redraw)), Some(value));
                        };
                        send(TBM_SETRANGEMIN, 0, *min);
                        send(TBM_SETRANGEMAX, 0, *max);
                        for mark in marks {
                            send(TBM_SETTIC, 0, mark.value);
                            let style = SS_NOPREFIX | SS_LEFT;
                            controls
                                .marks
                                .extend(make(WC_STATICW, &mark.label, style, 0));
                        }
                        send(TBM_SETPOS, 1, *value);
                    }
                    if *editable {
                        let style = (ES_RIGHT | ES_NUMBER | ES_AUTOHSCROLL) as u32 | tab;
                        let spec = unplaced(WC_EDITW, "", style, id_secondary);
                        controls.value_edit = self.control(
                            page,
                            ControlSpec {
                                text: &value.to_string(),
                                ex_style: WS_EX_CLIENTEDGE,
                                ..spec
                            },
                        );
                    } else {
                        controls.value_text = self.label(page, &format!("{value}{suffix}"));
                    }
                }
                FieldKind::Color { color } => {
                    controls.label = self.label(page, &field.label);
                    // The swatch is the button: an owner-draw control that
                    // draws the color box and an eyedropper glyph.
                    controls.main = make(WC_BUTTONW, "", BS_OWNERDRAW as u32 | tab, id_main);
                    controls.swatch = controls.main;
                    controls.value_text = self.label(page, &color.to_rgb_hex());
                }
                FieldKind::Text { value, read_only } => {
                    controls.label = self.label(page, &field.label);
                    let read_only = if *read_only { ES_READONLY as u32 } else { 0 };
                    let style = ES_AUTOHSCROLL as u32 | read_only | tab;
                    controls.main = self.control(
                        page,
                        ControlSpec {
                            ex_style: WS_EX_CLIENTEDGE,
                            ..unplaced(WC_EDITW, value, style, id_main)
                        },
                    );
                }
                FieldKind::Button { caption } => {
                    if !field.label.is_empty() {
                        controls.label = self.label(page, &field.label);
                    }
                    controls.main = make(WC_BUTTONW, caption, BS_PUSHBUTTON as u32 | tab, id_main);
                }
                // The preview reads its data from this field in the window's
                // state, found through the control id.
                FieldKind::SpacePreview(_) => {
                    controls.main = make(PREVIEW_CLASS, "", tab, id_main);
                }
            }
        }
        controls
    }
}

/// A control that `place.rs` has yet to give a place.
pub(super) fn unplaced(class: PCWSTR, text: &str, style: u32, id: usize) -> ControlSpec<'_> {
    ControlSpec {
        class,
        text,
        style,
        ex_style: WINDOW_EX_STYLE(0),
        bounds: (0, 0, 0, 0),
        id,
    }
}

/// Makes `control` draw its text in `font`.
pub(super) unsafe fn set_font(control: HWND, font: HFONT) {
    // SAFETY: a live control of ours; the font outlives it.
    unsafe {
        let font = WPARAM(font.0 as usize);
        SendMessageW(control, WM_SETFONT, Some(font), Some(LPARAM(1)));
    }
}
