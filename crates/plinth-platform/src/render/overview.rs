//! Visual payload for the interactive Desktop overview map pop-up
//! (ROADMAP F-47, D67).

use plinth_core::theme::Color;
use plinth_core::{OverviewMap, SpaceId};

use super::SpaceStyle;

/// Everything needed to paint and place the Desktop overview map overlay.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OverviewPopup {
    pub map: OverviewMap,
    pub focused: Option<SpaceId>,
    pub desktop_locked: bool,
    pub style: SpaceStyle,
    pub tint: Color,
    pub text: Color,
    pub muted: Color,
    pub accent: Color,
    pub hover: Color,
    pub selected_fill: Color,
    pub border: Color,
}
