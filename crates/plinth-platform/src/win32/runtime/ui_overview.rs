//! `Ui` methods for the interactive Desktop overview map overlay
//! (ROADMAP F-47, D67).

use super::*;
use crate::render::OverviewPopup;
use crate::win32::overview;

impl Ui {
    /// Shows or refreshes the Desktop overview map overlay without activating it.
    pub fn show_overview(&mut self, popup: OverviewPopup) {
        let existing = with_runtime(|runtime| runtime.overview_popup).flatten();
        let hwnd = match existing {
            Some(hwnd) => hwnd,
            None => match overview::create() {
                Ok(hwnd) => {
                    with_runtime(|runtime| runtime.overview_popup = Some(hwnd));
                    hwnd
                }
                Err(error) => {
                    tracing::warn!(%error, "could not create the overview pop-up");
                    return;
                }
            },
        };
        overview::show(hwnd, popup);
    }

    /// Hides the Desktop overview map overlay.
    pub fn hide_overview(&mut self) {
        if let Some(hwnd) = with_runtime(|runtime| runtime.overview_popup).flatten() {
            overview::hide(hwnd);
        }
    }
}
