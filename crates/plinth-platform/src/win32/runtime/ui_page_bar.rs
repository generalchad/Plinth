//! `Ui` methods for the floating desktop page switcher bar (ROADMAP F-12, D40).

use super::*;
use crate::render::PageBar;
use crate::win32::page_bar;

impl Ui {
    /// Shows or refreshes the floating page switcher bar at the bottom center
    /// of its monitor without activating it.
    pub fn show_page_bar(&mut self, bar: PageBar) {
        let existing = with_runtime(|runtime| runtime.page_bar).flatten();
        let hwnd = match existing {
            Some(hwnd) => hwnd,
            None => match page_bar::create() {
                Ok(hwnd) => {
                    with_runtime(|runtime| runtime.page_bar = Some(hwnd));
                    hwnd
                }
                Err(error) => {
                    tracing::warn!(%error, "could not create the page switcher bar");
                    return;
                }
            },
        };
        page_bar::show(hwnd, bar);
    }

    /// Hides the floating page switcher bar.
    pub fn hide_page_bar(&mut self) {
        if let Some(hwnd) = with_runtime(|runtime| runtime.page_bar).flatten() {
            page_bar::hide(hwnd);
        }
    }

    /// Whether the pointer is currently over the visible page switcher bar.
    pub fn is_page_bar_hovered(&self) -> bool {
        with_runtime(|runtime| runtime.page_bar)
            .flatten()
            .is_some_and(page_bar::is_hovered)
    }
}
