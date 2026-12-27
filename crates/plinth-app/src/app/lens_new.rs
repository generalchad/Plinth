//! Tracks newly arrived paths per lens in session state (ROADMAP F-88):
//! unseen items accumulate while a lens is folded, hidden, or masked, show a
//! count on folded titles, and fade out smoothly once seen.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use plinth_core::{Item, SpaceId};
use plinth_platform::Ui;

use crate::storage::same_folder;

use super::{App, Surface, Timer};

/// How long a newly seen dot stays opaque before fading.
pub(super) const HOLD: Duration = Duration::from_millis(2_500);
/// How long a newly seen dot fades from opaque to transparent.
pub(super) const FADE: Duration = Duration::from_millis(1_500);
/// Repaint interval while any dot is actively fading.
pub(super) const FADE_STEP_MS: u32 = 50;
const MIN_TIMER_MS: u32 = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NewItem {
    Unseen,
    Fading { started: Instant },
}

#[derive(Debug)]
struct SpaceNew {
    folder: PathBuf,
    entries: HashMap<PathBuf, NewItem>,
}

/// Session-only tracker for newly arrived items in lenses.
#[derive(Debug, Default)]
pub(super) struct LensNewItems {
    by_space: HashMap<SpaceId, SpaceNew>,
}

impl LensNewItems {
    /// Updates `id` from a completed listing. Returns whether the unseen count
    /// changed so a hidden tab can repaint its group's active title bar.
    pub(super) fn record_listing(
        &mut self,
        id: SpaceId,
        folder: &Path,
        items: &[Item],
        arrived: &[PathBuf],
        viewed: bool,
        now: Instant,
    ) -> bool {
        let state = self.by_space.entry(id).or_insert_with(|| SpaceNew {
            folder: folder.to_path_buf(),
            entries: HashMap::new(),
        });
        let before = unseen_in(&state.entries);
        if !same_folder(&state.folder, folder) {
            state.folder = folder.to_path_buf();
            state.entries.clear();
        }
        if !state.entries.is_empty() {
            let mut present = HashSet::with_capacity(state.entries.len());
            let total = state.entries.len();
            for item in items {
                if state.entries.contains_key(&item.path) {
                    present.insert(item.path.as_path());
                    if present.len() == total {
                        break;
                    }
                }
            }
            state
                .entries
                .retain(|path, _| present.contains(path.as_path()));
        }
        let status = if viewed {
            NewItem::Fading { started: now }
        } else {
            NewItem::Unseen
        };
        for path in arrived {
            state.entries.insert(path.clone(), status);
        }
        let after = unseen_in(&state.entries);
        if state.entries.is_empty() {
            self.by_space.remove(&id);
        }
        after != before
    }

    /// Marks every unseen entry in `id` as fading from `now`.
    pub(super) fn mark_viewed(&mut self, id: SpaceId, now: Instant) -> bool {
        let Some(state) = self.by_space.get_mut(&id) else {
            return false;
        };
        let mut changed = false;
        for entry in state.entries.values_mut() {
            if matches!(entry, NewItem::Unseen) {
                *entry = NewItem::Fading { started: now };
                changed = true;
            }
        }
        changed
    }

    pub(super) fn has_unseen(&self) -> bool {
        self.by_space
            .values()
            .any(|state| state.entries.values().any(|v| matches!(v, NewItem::Unseen)))
    }

    pub(super) fn has_entries(&self, id: SpaceId) -> bool {
        self.by_space
            .get(&id)
            .is_some_and(|state| !state.entries.is_empty())
    }

    pub(super) fn unseen_count(&self, id: SpaceId) -> usize {
        self.by_space
            .get(&id)
            .map_or(0, |state| unseen_in(&state.entries))
    }

    pub(super) fn unseen_spaces(&self) -> Vec<SpaceId> {
        self.by_space
            .iter()
            .filter(|(_, state)| state.entries.values().any(|v| matches!(v, NewItem::Unseen)))
            .map(|(id, _)| *id)
            .collect()
    }

    pub(super) fn dots_for(
        &self,
        id: SpaceId,
        now: Instant,
        animations_play: bool,
    ) -> HashMap<PathBuf, u8> {
        let Some(state) = self.by_space.get(&id) else {
            return HashMap::new();
        };
        state
            .entries
            .iter()
            .filter_map(|(path, item)| {
                let alpha = dot_alpha(*item, now, animations_play);
                (alpha > 0).then(|| (path.clone(), alpha))
            })
            .collect()
    }

    /// Prunes expired dots and returns the lenses that need a repaint.
    pub(super) fn tick(&mut self, now: Instant, animations_play: bool) -> Vec<SpaceId> {
        let mut repaint = Vec::new();
        self.by_space.retain(|id, state| {
            let mut dirty = false;
            state.entries.retain(|_, item| match *item {
                NewItem::Unseen => true,
                NewItem::Fading { started } => {
                    let elapsed = now.saturating_duration_since(started);
                    let limit = if animations_play { HOLD + FADE } else { HOLD };
                    if elapsed >= limit {
                        dirty = true;
                        false
                    } else {
                        if animations_play && elapsed >= HOLD {
                            dirty = true;
                        }
                        true
                    }
                }
            });
            if dirty {
                repaint.push(*id);
            }
            !state.entries.is_empty()
        });
        repaint
    }

    /// Milliseconds until the next timer tick, or `None` when nothing fades.
    pub(super) fn next_tick_ms(&self, now: Instant, animations_play: bool) -> Option<u32> {
        let mut earliest_hold: Option<Duration> = None;
        for state in self.by_space.values() {
            for item in state.entries.values() {
                let NewItem::Fading { started } = *item else {
                    continue;
                };
                let elapsed = now.saturating_duration_since(started);
                if elapsed >= HOLD {
                    return Some(if animations_play {
                        FADE_STEP_MS
                    } else {
                        MIN_TIMER_MS
                    });
                }
                let remaining = HOLD - elapsed;
                earliest_hold = Some(match earliest_hold {
                    Some(current) => current.min(remaining),
                    None => remaining,
                });
            }
        }
        earliest_hold.map(|wait| {
            wait.as_millis()
                .clamp(u128::from(MIN_TIMER_MS), u128::from(u32::MAX)) as u32
        })
    }

    pub(super) fn forget(&mut self, id: SpaceId) {
        self.by_space.remove(&id);
    }

    pub(super) fn retain(&mut self, keep: impl Fn(SpaceId) -> bool) {
        self.by_space.retain(|id, _| keep(*id));
    }
}

fn unseen_in(entries: &HashMap<PathBuf, NewItem>) -> usize {
    entries
        .values()
        .filter(|item| matches!(item, NewItem::Unseen))
        .count()
}

fn dot_alpha(item: NewItem, now: Instant, animations_play: bool) -> u8 {
    match item {
        NewItem::Unseen => 255,
        NewItem::Fading { started } => {
            let elapsed = now.saturating_duration_since(started);
            if elapsed < HOLD {
                return 255;
            }
            if !animations_play {
                return 0;
            }
            let into_fade = elapsed - HOLD;
            if into_fade >= FADE {
                return 0;
            }
            let remaining = 1.0 - into_fade.as_secs_f32() / FADE.as_secs_f32();
            (remaining * 255.0).round().clamp(0.0, 255.0) as u8
        }
    }
}

impl App {
    pub(super) fn lens_is_viewed(&self, id: SpaceId) -> bool {
        if self.startup.is_some() {
            return false;
        }
        let Some(space) = self.config.desktop.space(id).filter(|s| s.is_lens()) else {
            return false;
        };
        self.space_is_shown(space)
            && !self.is_effectively_folded(id)
            && !self.is_masked(Surface::Space(id))
    }

    pub(super) fn folded_new_count(&self, id: SpaceId) -> usize {
        if self.is_effectively_folded(id) {
            self.lens_new.unseen_count(id)
        } else {
            0
        }
    }

    pub(super) fn new_item_dots(&self, id: SpaceId) -> HashMap<PathBuf, u8> {
        if !self.lens_new.has_entries(id) {
            return HashMap::new();
        }
        self.lens_new
            .dots_for(id, Instant::now(), self.animations_play())
    }

    pub(super) fn record_lens_arrivals(
        &mut self,
        ui: &mut Ui,
        id: SpaceId,
        folder: &Path,
        items: &[Item],
        arrived: &[PathBuf],
    ) {
        let now = Instant::now();
        let viewed = self.lens_is_viewed(id);
        let unseen_changed = self
            .lens_new
            .record_listing(id, folder, items, arrived, viewed, now);
        if unseen_changed
            && let Some(space) = self.config.desktop.space(id)
            && space.is_hidden_tab()
            && let Some(active) = space
                .tab()
                .and_then(|tab| self.config.desktop.active_tab(tab.group))
        {
            self.refresh_space(ui, active);
        }
        self.arm_lens_new_timer(ui, now);
    }

    pub(super) fn sync_viewed_lenses(&mut self, ui: &mut Ui) {
        if !self.lens_new.has_unseen() {
            return;
        }
        let now = Instant::now();
        let mut changed = false;
        for id in self.lens_new.unseen_spaces() {
            if self.lens_is_viewed(id) && self.lens_new.mark_viewed(id, now) {
                changed = true;
                self.refresh_space(ui, id);
            }
        }
        if changed {
            self.arm_lens_new_timer(ui, now);
        }
    }

    fn arm_lens_new_timer(&self, ui: &mut Ui, now: Instant) {
        match self.lens_new.next_tick_ms(now, self.animations_play()) {
            Some(ms) => Self::set_timer(ui, Timer::LensNewFade, ms),
            None => Self::clear_timer(ui, Timer::LensNewFade),
        }
    }

    pub(super) fn on_lens_new_tick(&mut self, ui: &mut Ui, now: Instant) {
        for id in self.lens_new.tick(now, self.animations_play()) {
            if let Some(space) = self.config.desktop.space(id)
                && self.space_is_shown(space)
                && !self.is_effectively_folded(id)
            {
                self.refresh_space(ui, id);
            }
        }
        self.arm_lens_new_timer(ui, now);
    }
}

#[cfg(test)]
mod tests {
    use plinth_config::{Config, ConfigStore};
    use plinth_core::{Command, ItemFacts, ItemId, Rect};

    use crate::fixtures;

    use super::*;

    fn item(id: u64, path: &str) -> Item {
        Item::new(ItemId(id), path, ItemFacts::default())
    }

    #[test]
    fn unseen_items_accumulate_prune_and_reset_on_folder_change() {
        let mut tracker = LensNewItems::default();
        let id = SpaceId(1);
        let t0 = Instant::now();
        let folder = Path::new(r"C:\Downloads");
        let a = PathBuf::from(r"C:\Downloads\a.txt");
        let b = PathBuf::from(r"C:\Downloads\b.txt");

        assert!(tracker.record_listing(
            id,
            folder,
            &[item(1, r"C:\Downloads\a.txt")],
            std::slice::from_ref(&a),
            false,
            t0,
        ));
        assert_eq!(tracker.unseen_count(id), 1);

        assert!(tracker.record_listing(
            id,
            folder,
            &[
                item(1, r"C:\Downloads\a.txt"),
                item(2, r"C:\Downloads\b.txt"),
            ],
            std::slice::from_ref(&b),
            false,
            t0,
        ));
        assert_eq!(tracker.unseen_count(id), 2);
        assert!(tracker.has_unseen());
        assert_eq!(tracker.next_tick_ms(t0, true), None);

        // Removing a file drops it from the unseen count immediately.
        assert!(tracker.record_listing(
            id,
            folder,
            &[item(2, r"C:\Downloads\b.txt")],
            &[],
            false,
            t0
        ));
        assert_eq!(tracker.unseen_count(id), 1);

        // Switching folders clears stale entries.
        assert!(tracker.record_listing(id, Path::new(r"C:\Other"), &[], &[], false, t0));
        assert_eq!(tracker.unseen_count(id), 0);
        assert!(!tracker.has_entries(id));
    }

    #[test]
    fn viewed_items_hold_then_fade_and_clear_timer_when_done() {
        let mut tracker = LensNewItems::default();
        let id = SpaceId(1);
        let t0 = Instant::now();
        let folder = Path::new(r"C:\Downloads");
        let a = PathBuf::from(r"C:\Downloads\a.txt");

        tracker.record_listing(
            id,
            folder,
            &[item(1, r"C:\Downloads\a.txt")],
            std::slice::from_ref(&a),
            false,
            t0,
        );
        assert!(tracker.mark_viewed(id, t0));
        assert!(!tracker.mark_viewed(id, t0));
        assert_eq!(tracker.unseen_count(id), 0);
        assert_eq!(tracker.dots_for(id, t0, true).get(&a), Some(&255));
        assert_eq!(
            tracker.next_tick_ms(t0, true),
            Some(HOLD.as_millis() as u32)
        );

        let mid_hold = t0 + Duration::from_millis(1_000);
        assert_eq!(tracker.dots_for(id, mid_hold, true).get(&a), Some(&255));
        assert_eq!(tracker.next_tick_ms(mid_hold, true), Some(1_500));
        assert!(tracker.tick(mid_hold, true).is_empty());

        let mid_fade = t0 + HOLD + Duration::from_millis(750);
        let mid_alpha = *tracker.dots_for(id, mid_fade, true).get(&a).unwrap();
        assert!(mid_alpha > 110 && mid_alpha < 145, "mid_alpha={mid_alpha}");
        assert_eq!(tracker.next_tick_ms(mid_fade, true), Some(FADE_STEP_MS));
        assert_eq!(tracker.tick(mid_fade, true), vec![id]);

        let done = t0 + HOLD + FADE;
        assert!(tracker.dots_for(id, done, true).is_empty());
        assert_eq!(tracker.tick(done, true), vec![id]);
        assert!(!tracker.has_entries(id));
        assert_eq!(tracker.next_tick_ms(done, true), None);
    }

    #[test]
    fn without_animations_dots_clear_in_one_step_after_hold() {
        let mut tracker = LensNewItems::default();
        let id = SpaceId(1);
        let t0 = Instant::now();
        let folder = Path::new(r"C:\Downloads");
        let a = PathBuf::from(r"C:\Downloads\a.txt");

        tracker.record_listing(
            id,
            folder,
            &[item(1, r"C:\Downloads\a.txt")],
            std::slice::from_ref(&a),
            true,
            t0,
        );
        assert_eq!(tracker.dots_for(id, t0, false).get(&a), Some(&255));

        let after_hold = t0 + HOLD;
        assert!(tracker.dots_for(id, after_hold, false).is_empty());
        assert_eq!(tracker.next_tick_ms(after_hold, false), Some(MIN_TIMER_MS));
        assert_eq!(tracker.tick(after_hold, false), vec![id]);
        assert!(!tracker.has_entries(id));
        assert_eq!(tracker.next_tick_ms(after_hold, false), None);
    }

    #[test]
    fn lens_is_viewed_respects_folded_hidden_tab_and_privacy_mask() {
        let store = ConfigStore::with_path("C:/nowhere/plinth.toml");
        let mut app = App::new(Config::new(), store, false);
        let lens = fixtures::create_lens(
            &mut app.config.desktop,
            "Downloads",
            Rect::new(0, 0, 240, 200),
            r"C:\Downloads",
        );
        let other = fixtures::create_space(
            &mut app.config.desktop,
            "Other",
            Rect::new(300, 0, 240, 200),
        );

        assert!(app.lens_is_viewed(lens));
        assert!(!app.lens_is_viewed(other));

        fixtures::apply(
            &mut app.config.desktop,
            Command::SetFolded {
                id: lens,
                folded: true,
            },
        );
        assert!(!app.lens_is_viewed(lens));

        app.fold.temp_unfolded.insert(lens);
        assert!(app.lens_is_viewed(lens));

        fixtures::apply(
            &mut app.config.desktop,
            Command::SetSpacePrivacy { id: lens, on: true },
        );
        assert!(!app.lens_is_viewed(lens));

        fixtures::apply(
            &mut app.config.desktop,
            Command::SetSpacePrivacy {
                id: lens,
                on: false,
            },
        );
        app.hide_mode = super::super::visibility::HideMode::SpacesOnly;
        assert!(!app.lens_is_viewed(lens));

        app.hide_mode = super::super::visibility::HideMode::None;
        fixtures::apply(
            &mut app.config.desktop,
            Command::MergeSpaces {
                source: other,
                target: lens,
                index: 1,
            },
        );
        // `other` is active after merging into `lens`, so `lens` is a hidden tab.
        assert!(!app.lens_is_viewed(lens));
    }
}
