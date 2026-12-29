//! `Ui` methods for the Find anything global search pop-up (ROADMAP F-87).

use super::*;
use crate::render::FindPopup;
use crate::win32::find_popup;

impl Ui {
    /// Shows or refreshes the Find anything pop-up without activating it.
    pub fn show_find_popup(&mut self, popup: FindPopup) {
        let existing = with_runtime(|runtime| runtime.find_popup).flatten();
        let hwnd = match existing {
            Some(hwnd) => hwnd,
            None => match find_popup::create() {
                Ok(hwnd) => {
                    with_runtime(|runtime| runtime.find_popup = Some(hwnd));
                    hwnd
                }
                Err(error) => {
                    tracing::warn!(%error, "could not create the find pop-up");
                    return;
                }
            },
        };
        find_popup::show(hwnd, popup);
    }

    /// Hides the Find anything pop-up.
    pub fn hide_find_popup(&mut self) {
        if let Some(hwnd) = with_runtime(|runtime| runtime.find_popup).flatten() {
            find_popup::hide(hwnd);
        }
    }

    /// Whether the Find anything pop-up is visible with the pointer over it.
    pub fn is_find_popup_hovered(&self) -> bool {
        with_runtime(|runtime| runtime.find_popup)
            .flatten()
            .is_some_and(find_popup::is_hovered)
    }
}
