//! Pending settings-preview refreshes coalesced behind `Timer::Preview`.

use plinth_core::SpaceId;

/// The space refreshes a settings preview still owes: a restyle re-applies a
/// window style and repaints, a re-flow re-positions items. All spaces' edits
/// owe them for every space, a space's own edits only for that space.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(super) struct Preview {
    pub(super) restyle_all: bool,
    pub(super) relayout_all: bool,
    pub(super) restyle: Vec<SpaceId>,
    pub(super) relayout: Vec<SpaceId>,
}

impl Preview {
    pub(super) fn restyle_all() -> Self {
        Self {
            restyle_all: true,
            ..Self::default()
        }
    }

    pub(super) fn relayout_all() -> Self {
        Self {
            relayout_all: true,
            ..Self::default()
        }
    }

    pub(super) fn look_all() -> Self {
        Self {
            restyle_all: true,
            relayout_all: true,
            ..Self::default()
        }
    }

    pub(super) fn look(id: SpaceId) -> Self {
        Self {
            restyle: vec![id],
            relayout: vec![id],
            ..Self::default()
        }
    }

    pub(super) fn restyle(id: SpaceId) -> Self {
        Self {
            restyle: vec![id],
            ..Self::default()
        }
    }

    pub(super) fn relayout(id: SpaceId) -> Self {
        Self {
            relayout: vec![id],
            ..Self::default()
        }
    }

    pub(super) fn is_pending(&self) -> bool {
        self.restyle_all
            || self.relayout_all
            || !self.restyle.is_empty()
            || !self.relayout.is_empty()
    }

    pub(super) fn merge(&mut self, other: Preview) {
        self.restyle_all |= other.restyle_all;
        self.relayout_all |= other.relayout_all;
        for id in other.restyle {
            if !self.restyle.contains(&id) {
                self.restyle.push(id);
            }
        }
        for id in other.relayout {
            if !self.relayout.contains(&id) {
                self.relayout.push(id);
            }
        }
    }
}
