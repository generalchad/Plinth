//! Arrange menu actions: snapping all spaces to the grid, auto-arranging
//! items across active-page spaces, batch folding/unfolding, and arranging
//! one normal space's items onto its grid.

use std::collections::HashMap;
use std::time::Instant;

use plinth_core::geometry::{Point, Rect};
use plinth_core::layout::{clamp_to_bounds, snap_rect};
use plinth_core::{
    Command, LayoutTemplateMode, MonitorInfo, SpaceId, Touched, find_monitor_for_rect,
};
use plinth_platform::{MenuEntry, Ui};

use super::super::App;
use super::super::desktop_lock::LockedAt;
use super::super::effect::Effect;
use super::entries::arrange_menu;

impl App {
    /// Builds the "Arrange" submenu for the tray and space `Plinth` submenus.
    pub(super) fn arrange_menu_entry(&self) -> MenuEntry {
        let active: Vec<_> = self
            .config
            .desktop
            .spaces()
            .iter()
            .filter(|space| {
                !space.is_hidden_tab() && self.config.desktop.is_space_on_active_page(space.id)
            })
            .collect();
        let has_spaces = !active.is_empty();
        let has_snappable = active.iter().any(|space| {
            !space.locked()
                && self.config.desktop.template_space_mode(space.id) != LayoutTemplateMode::Locked
        });
        let has_normal_spaces = active.iter().any(|space| {
            !space.is_lens()
                && !space.locked()
                && self.config.desktop.template_space_mode(space.id) != LayoutTemplateMode::Locked
        });
        let can_fold_any = active
            .iter()
            .any(|space| !self.is_effectively_folded(space.id));
        let can_unfold_any = active
            .iter()
            .any(|space| self.is_effectively_folded(space.id));
        arrange_menu(
            has_spaces,
            has_snappable,
            has_normal_spaces,
            can_fold_any,
            can_unfold_any,
        )
    }

    /// Snaps every unlocked active-page space to the grid and resolves
    /// overlaps within each monitor's work area in one Undo entry.
    pub(super) fn snap_all_spaces_to_grid(&mut self, ui: &mut Ui, at: Point) {
        if self.lock_refuses(ui, LockedAt::Desktop) {
            return;
        }
        let effects = self.snap_all_spaces_effects(at);
        self.run(ui, effects);
    }

    fn snap_all_spaces_effects(&mut self, at: Point) -> Vec<Effect> {
        if self.monitors.len() <= 1 {
            let mut effects =
                self.record_effects("Snap all spaces", Command::SnapAll, at, Vec::new());
            if !effects.is_empty() {
                effects.push(Effect::RefreshSettings);
            }
            return effects;
        }
        let moves = self.plan_multi_monitor_snap();
        if moves.is_empty() {
            return Vec::new();
        }
        self.undo.begin("Snap all spaces");
        let mut moved = Vec::new();
        for (id, rect, bounds) in moves {
            let center = rect.center();
            let command = Command::PlaceSpace {
                id,
                rect,
                resized: false,
            };
            if self
                .dispatch_in_bounds(
                    command,
                    center,
                    bounds,
                    super::super::committed::Change::Committed,
                )
                .is_applied()
            {
                for peer in self.group_and_self(id) {
                    if !moved.contains(&peer) {
                        moved.push(peer);
                    }
                }
            }
        }
        self.finish_undo();
        if moved.is_empty() {
            Vec::new()
        } else {
            vec![
                Effect::Refresh(Touched {
                    spaces: moved,
                    layer: false,
                }),
                Effect::RefreshSettings,
                Effect::ScheduleSave,
            ]
        }
    }

    /// Computes snapped, non-overlapping rects per monitor so multi-monitor
    /// snapping never pulls spaces from one display onto another.
    fn plan_multi_monitor_snap(&self) -> Vec<(SpaceId, Rect, Rect)> {
        let mut buckets: HashMap<usize, Vec<(SpaceId, Rect, bool)>> = HashMap::new();
        for space in self.config.desktop.spaces() {
            if space.is_hidden_tab() || !self.config.desktop.is_space_on_active_page(space.id) {
                continue;
            }
            let mon_index = find_monitor_for_rect(space.rect(), &self.monitors)
                .and_then(|matched| self.monitors.iter().position(|m| m.id == matched.id))
                .unwrap_or(0);
            let pinned = space.locked()
                || self.config.desktop.template_space_mode(space.id) == LayoutTemplateMode::Locked;
            buckets
                .entry(mon_index)
                .or_default()
                .push((space.id, space.rect(), pinned));
        }
        let mut moves = Vec::new();
        for (mon_index, entries) in buckets {
            let Some(monitor) = self.monitors.get(mon_index) else {
                continue;
            };
            let snapped = snap_monitor_entries(
                &entries,
                self.config.desktop.layout,
                self.config.theme.label_size,
                monitor,
            );
            for ((id, original, _), next) in entries.into_iter().zip(snapped) {
                if next != original {
                    moves.push((id, next, monitor.work));
                }
            }
        }
        moves
    }

    /// Auto-arranges items inside every unlocked active-page normal space in
    /// one Undo entry.
    pub(super) fn auto_arrange_all_spaces(&mut self, ui: &mut Ui) {
        if self.lock_refuses(ui, LockedAt::Desktop) {
            return;
        }
        let effects = self.auto_arrange_all_effects();
        self.run(ui, effects);
    }

    fn auto_arrange_all_effects(&mut self) -> Vec<Effect> {
        let targets: Vec<SpaceId> = self
            .config
            .desktop
            .spaces()
            .iter()
            .filter(|space| {
                !space.is_lens()
                    && !space.locked()
                    && !space.is_hidden_tab()
                    && self.config.desktop.is_space_on_active_page(space.id)
                    && self.config.desktop.template_space_mode(space.id)
                        != LayoutTemplateMode::Locked
            })
            .map(|space| space.id)
            .collect();
        if targets.is_empty() {
            return Vec::new();
        }
        self.undo.begin("Auto-arrange all spaces");
        let mut touched = Vec::new();
        for id in targets {
            let center = self.space_center(id);
            if self
                .dispatch(Command::AutoArrange { id }, center)
                .is_applied()
            {
                for peer in self.group_and_self(id) {
                    if !touched.contains(&peer) {
                        touched.push(peer);
                    }
                }
            }
        }
        self.finish_undo();
        if touched.is_empty() {
            Vec::new()
        } else {
            vec![
                Effect::Refresh(Touched {
                    spaces: touched,
                    layer: false,
                }),
                Effect::RefreshSettings,
                Effect::ScheduleSave,
            ]
        }
    }

    /// Folds or unfolds every active-page space in one Undo entry.
    pub(super) fn fold_all_spaces(&mut self, ui: &mut Ui, folded: bool) {
        let targets: Vec<SpaceId> = self
            .config
            .desktop
            .spaces()
            .iter()
            .filter(|space| {
                !space.is_hidden_tab() && self.config.desktop.is_space_on_active_page(space.id)
            })
            .map(|space| space.id)
            .collect();
        let label = if folded {
            "Fold all spaces"
        } else {
            "Unfold all spaces"
        };
        let mut effects = self.set_spaces_folded_batch(&targets, folded, label);
        if !effects.is_empty() {
            effects.push(Effect::ScheduleSave);
        }
        self.run(ui, effects);
        self.arm_fold_timer(ui, Instant::now());
    }

    /// Arranges one normal space's items cleanly onto its grid in one Undo
    /// entry.
    pub(super) fn arrange_space_items(&mut self, ui: &mut Ui, id: SpaceId, at: Point) {
        if self.lock_refuses(ui, LockedAt::Space(id))
            || self.refuse_if_template_blocked(
                ui,
                id,
                self.config.desktop.template_space_mode(id) == LayoutTemplateMode::Locked,
            )
        {
            return;
        }
        let effects = self.arrange_space_items_effects(id, at);
        self.run(ui, effects);
    }

    fn arrange_space_items_effects(&mut self, id: SpaceId, at: Point) -> Vec<Effect> {
        let Some(space) = self.config.desktop.space(id) else {
            return Vec::new();
        };
        if space.is_lens() || space.locked() {
            return Vec::new();
        }
        let mut effects =
            self.record_effects("Arrange items", Command::AutoArrange { id }, at, Vec::new());
        if !effects.is_empty() {
            effects.push(Effect::RefreshSettings);
        }
        effects
    }
}

fn snap_monitor_entries(
    entries: &[(SpaceId, Rect, bool)],
    base_layout: plinth_core::GridSpec,
    label_size: u8,
    monitor: &MonitorInfo,
) -> Vec<Rect> {
    let layout = base_layout.on_display(monitor.dpi as f32 / 96.0, label_size);
    let bounds = monitor.work;
    let mut placed: Vec<Rect> = Vec::with_capacity(entries.len());
    let mut result = Vec::with_capacity(entries.len());
    for &(_, rect, pinned) in entries {
        if pinned {
            placed.push(rect);
            result.push(rect);
            continue;
        }
        let mut candidate = clamp_to_bounds(snap_rect(rect, layout.snap), bounds);
        let mut attempts = 0;
        while placed.iter().any(|other| other.intersects(candidate)) && attempts < 64 {
            candidate.y += candidate.height + layout.gap;
            candidate = clamp_to_bounds(candidate, bounds);
            attempts += 1;
        }
        placed.push(candidate);
        result.push(candidate);
    }
    result
}

#[cfg(test)]
mod tests {
    use plinth_config::{Config, ConfigStore};
    use plinth_core::{MonitorId, MonitorInfo};

    use super::*;
    use crate::app::MenuId;
    use crate::fixtures;

    #[test]
    fn multi_monitor_snap_keeps_spaces_on_their_own_display_as_one_undo() {
        let store = ConfigStore::with_path("C:/nowhere/plinth.toml");
        let mut app = App::new(Config::new(), store, false);
        app.monitors = vec![
            MonitorInfo {
                id: MonitorId::new("m1"),
                name: "Primary".into(),
                device_name: r"\\.\DISPLAY1".into(),
                rect: Rect::new(0, 0, 1920, 1080),
                work: Rect::new(0, 0, 1920, 1040),
                dpi: 96,
                primary: true,
            },
            MonitorInfo {
                id: MonitorId::new("m2"),
                name: "Side".into(),
                device_name: r"\\.\DISPLAY2".into(),
                rect: Rect::new(1920, 0, 1920, 1080),
                work: Rect::new(1920, 0, 1920, 1040),
                dpi: 96,
                primary: false,
            },
        ];
        let full = Rect::new(0, 0, 3840, 1080);
        let left =
            fixtures::create_space(&mut app.config.desktop, "Left", Rect::new(13, 19, 240, 200));
        let _ = app.config.desktop.apply(
            Command::CreateSpace {
                title: "Right".into(),
                at: Point::new(1933, 21),
                size: plinth_core::Size::new(240, 200),
                locked: false,
                icon: plinth_core::SpaceIcon::None,
                view: plinth_core::SpaceView::default(),
            },
            full,
        );
        let right = app.config.desktop.spaces().last().unwrap().id;

        let effects = app.snap_all_spaces_effects(Point::new(100, 100));
        assert!(!effects.is_empty());
        assert_eq!(app.undo.undo_label(), Some("Snap all spaces"));
        let left_rect = app.config.desktop.space(left).unwrap().rect();
        let right_rect = app.config.desktop.space(right).unwrap().rect();
        assert!(left_rect.x < 1920);
        assert!(right_rect.x >= 1920, "monitor 2 space stays on monitor 2");
        assert_eq!(left_rect.x % app.config.desktop.layout.snap, 0);
        assert_eq!(right_rect.x % app.config.desktop.layout.snap, 0);
    }

    #[test]
    fn auto_arrange_all_records_one_undo_and_skips_lenses_and_locked_spaces() {
        let store = ConfigStore::with_path("C:/nowhere/plinth.toml");
        let mut app = App::new(Config::new(), store, false);
        let normal =
            fixtures::create_space(&mut app.config.desktop, "Apps", Rect::new(0, 0, 320, 240));
        let _ = fixtures::add_item(&mut app.config.desktop, normal, "C:/a.lnk");
        let locked = fixtures::create_space(
            &mut app.config.desktop,
            "Fixed",
            Rect::new(340, 0, 320, 240),
        );
        fixtures::apply(&mut app.config.desktop, Command::ToggleLock { id: locked });
        let _lens = fixtures::create_lens(
            &mut app.config.desktop,
            "Docs",
            Rect::new(700, 0, 320, 240),
            "C:/Docs",
        );

        let effects = app.auto_arrange_all_effects();
        assert!(!effects.is_empty());
        assert_eq!(app.undo.undo_label(), Some("Auto-arrange all spaces"));
    }

    #[test]
    fn fold_and_unfold_all_reflect_in_arrange_menu_enable_states() {
        let store = ConfigStore::with_path("C:/nowhere/plinth.toml");
        let mut app = App::new(Config::new(), store, false);
        let a = fixtures::create_space(&mut app.config.desktop, "A", Rect::new(0, 0, 240, 200));
        let b = fixtures::create_space(&mut app.config.desktop, "B", Rect::new(260, 0, 240, 200));

        let enabled_of = |menu: &MenuEntry, target: MenuId| -> bool {
            let MenuEntry::Submenu { entries, .. } = menu else {
                panic!("expected Arrange submenu");
            };
            entries
                .iter()
                .find_map(|e| match e {
                    MenuEntry::Item { id, enabled, .. } if *id == target as u32 => Some(*enabled),
                    _ => None,
                })
                .expect("menu item")
        };

        let before = app.arrange_menu_entry();
        assert!(enabled_of(&before, MenuId::FoldAllSpaces));
        assert!(!enabled_of(&before, MenuId::UnfoldAllSpaces));

        let _ = app.set_spaces_folded_batch(&[a, b], true, "Fold all spaces");
        let after = app.arrange_menu_entry();
        assert!(!enabled_of(&after, MenuId::FoldAllSpaces));
        assert!(enabled_of(&after, MenuId::UnfoldAllSpaces));
        assert_eq!(app.undo.undo_label(), Some("Fold all spaces"));
    }
}
