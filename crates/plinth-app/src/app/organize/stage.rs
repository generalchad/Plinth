//! The desktop as a review window pictures it, before the change under
//! review (ROADMAP D54).

use plinth_core::SpaceId;
use plinth_core::geometry::{Point, Rect};
use plinth_core::review::{DesktopScene, ReviewLayout, ReviewStage};
use plinth_platform::{enumerate_desktop_items, monitor_dpi_at, scale_for, work_area_at};

use crate::app::App;

impl App {
    /// The desktop now, with new spaces going to the monitor at `at`, and
    /// without the space the review fills, which it draws itself.
    pub(in crate::app) fn review_stage(&self, at: Point, fills: Option<SpaceId>) -> ReviewStage {
        let spaces = self.config.desktop.spaces().iter();
        let spaces = spaces
            .filter(|space| !space.is_hidden_tab() && Some(space.id) != fills)
            .map(|space| (self.effective_visible_rect(space), space.title().to_owned()))
            .collect();
        // The layer's own entries may be old, or empty without takeover.
        let entries = enumerate_desktop_items().unwrap_or_else(|error| {
            tracing::warn!(%error, "the preview shows no desktop icons");
            Vec::new()
        });
        let cell = self.layer_layout().cell();
        let icons = entries
            .into_iter()
            .filter_map(|entry| Some((Rect::from_point_size(entry.position?, cell), entry.path)))
            .collect();
        ReviewStage {
            scene: DesktopScene {
                monitors: self.monitors.iter().map(|monitor| monitor.rect).collect(),
                work: work_area_at(at),
                scale: scale_for(monitor_dpi_at(at)),
                spaces,
                icons,
            },
            layout: ReviewLayout::default(),
        }
    }
}
