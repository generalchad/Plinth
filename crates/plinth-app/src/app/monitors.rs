//! Display-topology reconciliation and per-space monitor assignment in `App`
//! (ROADMAP F-19, D38).

use plinth_core::geometry::Rect;
use plinth_core::{Command, MonitorId, MonitorInfo, SpaceId};
use plinth_platform::{Ui, monitor_infos, virtual_desktop_rect};

use super::App;
use super::desktop_lock::LockedAt;

impl App {
    /// Loads the connected monitors once at startup and reconciles saved space
    /// placements before space windows are created.
    pub(super) fn reconcile_monitors_at_startup(&mut self) {
        self.refresh_monitors();
        let snapshot = self.monitors.clone();
        self.apply_monitor_topology(&snapshot);
    }

    /// Re-reads connected monitors from the platform.
    pub(super) fn refresh_monitors(&mut self) {
        self.monitors = monitor_infos();
    }

    /// Applies `Command::ApplyMonitorTopology` directly without touching the
    /// undo stack or overwriting saved home coordinates of parked spaces.
    pub(super) fn apply_monitor_topology(&mut self, monitors: &[MonitorInfo]) -> bool {
        if monitors.is_empty() {
            return false;
        }
        let layout = self.effective_layout();
        self.config
            .desktop
            .apply_with_layout(
                Command::ApplyMonitorTopology {
                    monitors: monitors.to_vec(),
                },
                layout,
                Rect::ZERO,
            )
            .is_applied()
    }

    /// Handles a debounced `Event::DisplayTopologyChanged`: reconciles model
    /// coordinates against the new monitor list, moves windows to their target
    /// monitors, reflows/restyles for new DPIs without polluting undo, and
    /// resizes/re-anchors the takeover desktop layer when active.
    pub(super) fn on_display_topology_changed(&mut self, ui: &mut Ui) {
        self.refresh_monitors();
        let snapshot = self.monitors.clone();
        self.apply_monitor_topology(&snapshot);

        let rects: Vec<(SpaceId, Rect)> = self
            .config
            .desktop
            .spaces()
            .iter()
            .map(|space| (space.id, self.effective_visible_rect(space)))
            .collect();
        for (id, rect) in rects {
            ui.set_space_rect(id.0, rect);
        }

        self.relayout_all(ui);
        self.restyle_all(ui);
        self.sync_groups(ui);
        if self.layer_active() {
            ui.set_desktop_layer_rect(virtual_desktop_rect());
            self.resync_desktop_layer(ui);
            ui.reanchor_desktop();
        }
        self.refresh_settings(ui);
        tracing::info!(
            monitors = self.monitors.len(),
            "reconciled display topology"
        );
    }

    /// Moves space `id` to `target` monitor inside a single `"Move to monitor"`
    /// undo entry.
    pub(super) fn set_space_monitor(
        &mut self,
        ui: &mut Ui,
        id: SpaceId,
        target: Option<MonitorId>,
    ) {
        if self.lock_refuses(ui, LockedAt::Space(id)) {
            return;
        }
        self.refresh_monitors();
        let near = self.space_center(id);
        let (applied, _) = self.record_outcome(
            "Move to monitor",
            Command::SetSpaceMonitor {
                id,
                monitor: target,
                monitors: self.monitors.clone(),
            },
            near,
            Vec::new(),
        );
        if !applied {
            return;
        }
        if let Some(space) = self.config.desktop.space(id) {
            let rect = self.effective_visible_rect(space);
            ui.set_space_rect(id.0, rect);
        }
        self.restyle_space(ui, id);
        self.sync_groups(ui);
        self.save(ui);
        self.refresh_settings(ui);
    }

    /// Maps a menu or Settings monitor index to a connected `MonitorId` and
    /// moves `id` there. Selecting a disconnected sentinel index does nothing.
    pub(super) fn set_space_monitor_choice(&mut self, ui: &mut Ui, id: SpaceId, index: usize) {
        let Some(monitor_id) = self.monitors.get(index).map(|m| m.id.clone()) else {
            return;
        };
        self.set_space_monitor(ui, id, Some(monitor_id));
    }

    /// Helper used by `app.rs` startup when initializing `App::monitors` or
    /// tests that want to move a space without a live `Ui`.
    #[cfg(test)]
    pub(super) fn move_space_for_test(&mut self, id: SpaceId, delta: plinth_core::geometry::Point) {
        let near = self.space_center(id);
        self.undo.begin("Move space");
        let _ = self.dispatch(Command::MoveSpace { id, delta }, near);
        self.finish_undo();
    }
}

#[cfg(test)]
mod tests {
    use plinth_config::{Config, ConfigStore};
    use plinth_core::geometry::Point;
    use plinth_core::{MonitorId, MonitorInfo, Rect};

    use super::*;
    use crate::app::undo::StepOutcome;
    use crate::fixtures;

    fn test_app() -> App {
        let store = ConfigStore::with_path("C:/nowhere/plinth.toml");
        App::new(Config::new(), store, false)
    }

    fn monitors() -> Vec<MonitorInfo> {
        vec![
            MonitorInfo {
                id: MonitorId::new("mon-a"),
                name: "Primary".into(),
                device_name: r"\\.\DISPLAY1".into(),
                rect: Rect::new(0, 0, 1920, 1080),
                work: Rect::new(0, 0, 1920, 1040),
                dpi: 96,
                primary: true,
            },
            MonitorInfo {
                id: MonitorId::new("mon-b"),
                name: "Secondary".into(),
                device_name: r"\\.\DISPLAY2".into(),
                rect: Rect::new(1920, 0, 2560, 1440),
                work: Rect::new(1920, 0, 2560, 1400),
                dpi: 144,
                primary: false,
            },
        ]
    }

    #[test]
    fn topology_disconnect_parks_without_polluting_undo_and_reconnect_restores() {
        let mut app = test_app();
        let list = monitors();
        app.monitors = list.clone();
        let id = fixtures::create_space(
            &mut app.config.desktop,
            "Work",
            Rect::new(100, 100, 300, 200),
        );
        assert!(
            app.config
                .desktop
                .apply(
                    Command::SetSpaceMonitor {
                        id,
                        monitor: Some(list[1].id.clone()),
                        monitors: list.clone(),
                    },
                    Rect::new(0, 0, 4480, 1440),
                )
                .is_applied()
        );
        let saved_home = app.config.desktop.space(id).unwrap().home_rect();
        let saved_rect = app.config.desktop.space(id).unwrap().rect();
        assert_eq!(app.undo.undo_label(), None);

        // Disconnect secondary monitor.
        assert!(app.apply_monitor_topology(std::slice::from_ref(&list[0])));
        assert_eq!(app.undo.undo_label(), None);
        let parked = app.config.desktop.space(id).unwrap();
        assert!(parked.parked());
        assert_eq!(parked.monitor(), Some(&list[1].id));
        assert_eq!(parked.home_rect(), saved_home);

        // Reconnect secondary monitor.
        assert!(app.apply_monitor_topology(&list));
        assert_eq!(app.undo.undo_label(), None);
        let restored = app.config.desktop.space(id).unwrap();
        assert!(!restored.parked());
        assert_eq!(restored.rect(), saved_rect);
        assert_eq!(restored.home_rect(), saved_home);
    }

    #[test]
    fn manual_move_records_updated_home_and_supports_undo_redo() {
        let mut app = test_app();
        let list = monitors();
        app.monitors = list.clone();
        let id = fixtures::create_space(
            &mut app.config.desktop,
            "Work",
            Rect::new(100, 100, 300, 200),
        );
        app.config.desktop.record_missing_homes(&list);
        let initial_home = app.config.desktop.space(id).unwrap().home_rect();

        app.move_space_for_test(id, Point::new(80, 40));
        let moved_home = app.config.desktop.space(id).unwrap().home_rect();
        assert_ne!(moved_home, initial_home);

        assert!(matches!(app.apply_undo(), StepOutcome::Applied { .. }));
        assert_eq!(
            app.config.desktop.space(id).unwrap().home_rect(),
            initial_home
        );

        assert!(matches!(app.apply_redo(), StepOutcome::Applied { .. }));
        assert_eq!(
            app.config.desktop.space(id).unwrap().home_rect(),
            moved_home
        );
    }

    #[test]
    fn set_space_monitor_command_moves_and_undoes_cleanly() {
        let mut app = test_app();
        let list = monitors();
        app.monitors = list.clone();
        let id = fixtures::create_space(
            &mut app.config.desktop,
            "Work",
            Rect::new(100, 100, 300, 200),
        );
        app.config.desktop.record_missing_homes(&list);

        let (applied, _) = app.record_outcome(
            "Move to monitor",
            Command::SetSpaceMonitor {
                id,
                monitor: Some(list[1].id.clone()),
                monitors: list.clone(),
            },
            Point::new(200, 200),
            Vec::new(),
        );
        assert!(applied);
        assert_eq!(
            app.config.desktop.space(id).unwrap().monitor(),
            Some(&list[1].id)
        );

        assert!(matches!(app.apply_undo(), StepOutcome::Applied { .. }));
        assert_eq!(
            app.config.desktop.space(id).unwrap().monitor(),
            Some(&list[0].id)
        );
    }
}
