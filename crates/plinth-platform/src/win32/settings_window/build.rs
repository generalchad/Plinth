//! Creates the settings window's controls, with the fonts and scaling they
//! use. `frame.rs` and `place.rs` give them their places.

use super::cards::PageCards;
use super::commands::show_page;
use super::field::unplaced;
use super::header::build_header;
use super::nav::{
    NavRow, entry_row, fill_list, nav_rows, rail_list, watch_scope_hover, watch_title_clicks,
};
use super::update::apply_enabled;
use super::*;
use crate::page_scroll::PageScroll;
use crate::settings_cards::card_plan;
use crate::win32::dialog::{self, ControlSpec};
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

/// Creates every control of the settings window. Fails, leaving the caller to
/// destroy `hwnd`, if a page container cannot be created: the navigation and
/// the field diff in `update` index pages and fields by their position in
/// `form`, so a skipped page would shift every page after it.
pub(super) unsafe fn build(hwnd: HWND, form: &SettingsForm) -> Result<(), PlatformError> {
    // SAFETY: every call creates children of `hwnd`; no state borrow is held
    // while controls are created.
    unsafe {
        let instance = HINSTANCE(GetModuleHandleW(None)?.0);
        let dpi = GetDpiForWindow(hwnd).max(96);
        let builder = Builder {
            dpi,
            fonts: Fonts::new(dpi),
        };
        // The state owns the fonts from here, whether or not this succeeds.
        with_state(hwnd, |state| state.fonts = builder.fonts);

        let pages = create_pages(hwnd, instance, form.pages.len())?;
        let mut fields = Vec::new();
        let mut roles = Vec::new();
        for (&container, page) in pages.iter().zip(&form.pages) {
            for (field, placement) in page.fields.iter().zip(card_plan(&page.fields)) {
                let controls = builder.field(container, fields.len(), field);
                apply_enabled(&controls, field.enabled);
                fields.push((field.clone(), controls));
                roles.push(placement.role);
            }
        }
        let panes = build_panes(&builder, hwnd, &form.nav);
        let header = build_header(&builder, hwnd, &form.nav, panes.scopes_list);
        let buttons = build_command_bar(&builder, hwnd, form.apply_enabled);

        with_state(hwnd, |state| {
            state.fields = fields;
            state.roles = roles;
            state.cards = vec![PageCards::default(); pages.len()];
            state.scrolls = vec![PageScroll::default(); pages.len()];
            state.placed = vec![None; pages.len()];
            state.pages = pages.clone();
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
        show_page(
            hwnd,
            &pages,
            form.nav.page_of(form.nav.selected).unwrap_or(0),
        );
        Ok(())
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
                fill_list(created, nav.scopes.iter().map(|scope| scope.label.as_str()));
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
            fill_list(created, nav_rows.iter().map(NavRow::label));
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

/// Creates one hidden page container per form page, in form order.
unsafe fn create_pages(
    parent: HWND,
    instance: HINSTANCE,
    count: usize,
) -> Result<Vec<HWND>, PlatformError> {
    (0..count)
        .map(|_| {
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
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_scales_with_dpi() {
        assert_eq!(scaled(100, 96), 100);
        assert_eq!(scaled(100, 144), 150);
        assert_eq!(scaled(NAV_ROW_HEIGHT, 192), NAV_ROW_HEIGHT * 2);
    }
}
