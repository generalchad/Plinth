//! Creates the settings window's controls, with the fonts and scaling they
//! use. `frame.rs` and `place.rs` give them their places.

use super::cards::PageCards;
use super::commands::show_page;
use super::field::unplaced;
use super::header::build_header;
use super::nav::{NavRow, entry_row, nav_rows, rail_list, watch_scope_hover, watch_title_clicks};
use super::update::apply_enabled;
use super::*;
use crate::page_scroll::PageScroll;
use crate::settings_cards::card_plan;
use crate::win32::dialog::{self, ControlSpec};
use crate::win32::rail;
use crate::win32::system::draw_text;
use plinth_core::typography::Role as FontRole;

/// Converts 96-DPI layout units to pixels at `dpi`.
pub(super) fn scaled(value: i32, dpi: u32) -> i32 {
    (value as i64 * dpi as i64 / 96) as i32
}

/// The window's fonts at one DPI. The window's state owns them.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Fonts {
    /// The UI font (Segoe UI 9pt on Windows 11).
    pub(super) body: HFONT,
    /// A larger semibold variant for section headings.
    pub(super) heading: HFONT,
    /// The UI font in semibold, for the rail's group titles.
    pub(super) strong: HFONT,
    /// The symbol font for glyphs such as the scope kinds and the color
    /// field's eyedropper.
    pub(super) glyph: HFONT,
}

impl Fonts {
    pub(super) fn new(dpi: u32) -> Self {
        use crate::win32::system::{font_for, glyph_font};
        Self {
            body: font_for(FontRole::Body, dpi),
            heading: font_for(FontRole::Heading1, dpi),
            strong: font_for(FontRole::Heading3, dpi),
            glyph: glyph_font(dpi),
        }
    }

    /// Frees the fonts, once no control and no device context uses them.
    pub(super) fn delete(self) {
        for font in [self.body, self.heading, self.strong, self.glyph] {
            // SAFETY: the caller owns the fonts and is done with them.
            unsafe {
                let _ = DeleteObject(HGDIOBJ(font.0));
            }
        }
    }
}

pub(super) struct Builder {
    pub(super) dpi: u32,
    pub(super) fonts: Fonts,
}

impl Builder {
    /// For measuring and placing the controls of an open window.
    pub(super) fn of(state: &SettingsState) -> Self {
        Self {
            dpi: state.dpi,
            fonts: state.fonts,
        }
    }

    pub(super) fn s(&self, value: i32) -> i32 {
        scaled(value, self.dpi)
    }

    pub(super) unsafe fn control(&self, parent: HWND, spec: ControlSpec<'_>) -> Option<HWND> {
        // SAFETY: creating a child control of our own window.
        unsafe { dialog::control(self.fonts.body, parent, spec) }
    }

    /// A one-line label, centered on its row's height.
    pub(super) unsafe fn label(&self, parent: HWND, text: &str) -> Option<HWND> {
        let style = SS_NOPREFIX | SS_CENTERIMAGE;
        // SAFETY: see `control`.
        unsafe { self.control(parent, unplaced(WC_STATICW, text, style, 0)) }
    }

    /// `text`'s width on one line, in pixels.
    pub(super) fn text_width(&self, parent: HWND, text: &str) -> i32 {
        let mut bounds = RECT::default();
        // SAFETY: the DC is released below; the font outlives the call.
        unsafe {
            let dc: HDC = GetDC(Some(parent));
            let previous = SelectObject(dc, HGDIOBJ(self.fonts.body.0));
            draw_text(
                dc,
                text,
                &mut bounds,
                DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX,
            );
            SelectObject(dc, previous);
            ReleaseDC(Some(parent), dc);
        }
        bounds.right - bounds.left
    }

    /// `text`'s height wrapped to `width`, in pixels.
    pub(super) fn text_height(&self, parent: HWND, text: &str, width: i32) -> i32 {
        let mut bounds = RECT {
            left: 0,
            top: 0,
            right: width,
            bottom: 0,
        };
        // SAFETY: the DC is released below; the font outlives the call.
        unsafe {
            let dc: HDC = GetDC(Some(parent));
            let previous = SelectObject(dc, HGDIOBJ(self.fonts.body.0));
            draw_text(
                dc,
                text,
                &mut bounds,
                DT_CALCRECT | DT_WORDBREAK | DT_NOPREFIX,
            );
            SelectObject(dc, previous);
            ReleaseDC(Some(parent), dc);
        }
        bounds.bottom - bounds.top
    }
}

/// Creates the settings window's frame controls and materializes only the
/// initial page; every other page builds lazily when first shown
/// (`ensure_page`). Fails, leaving the caller to destroy `hwnd`, if the initial
/// page cannot be created.
pub(super) unsafe fn build(hwnd: HWND, form: &SettingsForm) -> Result<(), PlatformError> {
    // SAFETY: every call creates children of `hwnd`; no state borrow is held
    // while controls are created.
    unsafe {
        let dpi = GetDpiForWindow(hwnd).max(96);
        let builder = Builder {
            dpi,
            fonts: Fonts::new(dpi),
        };
        // The state owns the fonts from here, whether or not this succeeds.
        with_state(hwnd, |state| state.fonts = builder.fonts);

        let mut fields = Vec::new();
        let mut roles = Vec::new();
        for page in &form.pages {
            for (field, placement) in page.fields.iter().zip(card_plan(&page.fields)) {
                fields.push((field.clone(), FieldControls::default()));
                roles.push(placement.role);
            }
        }
        let panes = build_panes(&builder, hwnd, &form.nav);
        let header = build_header(&builder, hwnd, &form.nav, panes.scopes_list);
        let buttons = build_command_bar(&builder, hwnd, form.apply_enabled);

        with_state(hwnd, |state| {
            state.fields = fields;
            state.roles = roles;
            state.cards = vec![PageCards::default(); form.pages.len()];
            state.scrolls = vec![PageScroll::default(); form.pages.len()];
            state.placed = vec![None; form.pages.len()];
            state.pages = vec![None; form.pages.len()];
            state.nav_rows = panes.nav_rows;
            state.scope_rows = form.nav.scopes.clone();
            state.list = panes.list;
            state.scopes_list = panes.scopes_list;
            state.search = panes.search;
            state.header = header;
            state.buttons = buttons;
            state.dpi = dpi;
            state.updating = false;
        });
        let initial = form.nav.page_of(form.nav.selected).unwrap_or(0);
        ensure_page(hwnd, initial)?;
        show_page(hwnd, initial);
        Ok(())
    }
}

/// Ensures page `index`'s container HWND and field controls exist, themed for
/// the window's current dark mode and fonts. Returns `Ok(None)` when `index`
/// is out of range.
pub(super) unsafe fn ensure_page(
    window: HWND,
    index: usize,
) -> Result<Option<HWND>, PlatformError> {
    // SAFETY: state borrows copy out plain values and handles; all Win32
    // creation and theming runs outside the borrow.
    unsafe {
        let Some(data) = with_state(window, |state| {
            if index >= state.pages.len() {
                return None;
            }
            if let Some(existing) = state.pages[index] {
                return Some(Err(existing));
            }
            let first: usize = state.form.pages[..index]
                .iter()
                .map(|page| page.fields.len())
                .sum();
            let len = state.form.pages[index].fields.len();
            let snapshot: Vec<Field> = state.fields[first..first + len]
                .iter()
                .map(|(field, _)| field.clone())
                .collect();
            let prev = std::mem::replace(&mut state.updating, true);
            Some(Ok((
                Builder::of(state),
                state.colors.dark,
                first,
                snapshot,
                prev,
            )))
        })
        .flatten() else {
            return Ok(None);
        };
        let (builder, dark, first, fields_snapshot, prev_updating) = match data {
            Ok(data) => data,
            Err(existing) => return Ok(Some(existing)),
        };

        let instance = HINSTANCE(GetModuleHandleW(None)?.0);
        let page = match create_page(window, instance) {
            Ok(page) => page,
            Err(error) => {
                with_state(window, |state| state.updating = prev_updating);
                return Err(error);
            }
        };
        let mut built = Vec::with_capacity(fields_snapshot.len());
        for (offset, field) in fields_snapshot.iter().enumerate() {
            let controls = builder.field(page, first + offset, field);
            apply_enabled(&controls, field.enabled);
            built.push(controls);
        }
        dark_mode::theme_control(page, dark_mode::ControlTheme::Explorer, dark);
        dark_mode::theme_children(page, dark);

        let installed = with_state(window, |state| {
            state.updating = prev_updating;
            if state.pages.get(index) == Some(&None) && state.fields.len() >= first + built.len() {
                state.pages[index] = Some(page);
                for (offset, controls) in built.into_iter().enumerate() {
                    state.fields[first + offset].1 = controls;
                }
                Ok(Some(page))
            } else {
                Err(state.pages.get(index).copied().flatten())
            }
        })
        .unwrap_or(Err(None));
        match installed {
            Ok(stored) => Ok(stored),
            Err(existing) => {
                let _ = DestroyWindow(page);
                Ok(existing)
            }
        }
    }
}

/// The search box, the scopes, and the categories.
struct Panes {
    list: Option<HWND>,
    scopes_list: Option<HWND>,
    search: Option<nav::Search>,
    nav_rows: Vec<NavRow>,
}

unsafe fn build_panes(builder: &Builder, hwnd: HWND, nav: &SettingsNav) -> Panes {
    // SAFETY: every list is a child of our live window.
    unsafe {
        let search = if nav.search_pages.is_empty() {
            None
        } else {
            nav::Search::create(builder, hwnd)
        };
        let mut scopes_list = None;
        if !nav.scopes.is_empty() {
            scopes_list = rail_list(builder, hwnd, ID_SCOPES);
            if let Some(created) = scopes_list {
                rail::fill(created, nav.scopes.iter().map(|scope| scope.label.as_str()));
                let selected = WPARAM(nav.selected_scope);
                SendMessageW(created, LB_SETCURSEL, Some(selected), None);
                watch_scope_hover(created);
            }
        }
        // A new window opens with every group expanded.
        let nav_rows = nav_rows(nav, &[]);
        let list = rail_list(builder, hwnd, ID_LIST);
        if let Some(created) = list {
            watch_title_clicks(created);
            rail::fill(created, nav_rows.iter().map(NavRow::label));
            if let Some(selected) = entry_row(&nav_rows, nav.selected) {
                SendMessageW(created, LB_SETCURSEL, Some(WPARAM(selected)), None);
            }
        }
        Panes {
            list,
            scopes_list,
            search,
            nav_rows,
        }
    }
}

/// Creates OK, Cancel, and Apply, in that order.
unsafe fn build_command_bar(builder: &Builder, hwnd: HWND, can_apply: bool) -> [Option<HWND>; 3] {
    // SAFETY: every control is a child of our live window.
    unsafe {
        let button = |caption: &str, id: usize, style: i32| {
            let style = style as u32 | WS_TABSTOP.0;
            builder.control(hwnd, unplaced(WC_BUTTONW, caption, style, id))
        };
        let ok = button("OK", ID_OK, BS_DEFPUSHBUTTON);
        let cancel = button("Cancel", ID_CANCEL, BS_PUSHBUTTON);
        let apply = button("Apply", ID_APPLY, BS_PUSHBUTTON);
        if let Some(apply) = apply {
            let _ = EnableWindow(apply, can_apply);
        }
        [ok, cancel, apply]
    }
}

/// Creates one hidden page container for a lazily materialized form page.
unsafe fn create_page(parent: HWND, instance: HINSTANCE) -> Result<HWND, PlatformError> {
    // SAFETY: creating a child window of our own live window.
    let page = unsafe {
        CreateWindowExW(
            WS_EX_CONTROLPARENT,
            PAGE_CLASS,
            w!(""),
            WS_CHILD | WS_CLIPCHILDREN | WS_VSCROLL,
            0,
            0,
            0,
            0,
            Some(parent),
            None,
            Some(instance),
            None,
        )
    };
    Ok(page?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_scales_with_dpi() {
        assert_eq!(scaled(100, 96), 100);
        assert_eq!(scaled(100, 144), 150);
        assert_eq!(scaled(30, 192), 60);
    }
}
