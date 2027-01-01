//! Interactive Desktop overview map session state and handlers
//! (ROADMAP F-47, D67).

use plinth_core::geometry::Rect;
use plinth_core::theme::Backdrop;
use plinth_core::{
    CardinalDir, Command, LayoutTemplateMode, MonitorId, OverviewLayout, OverviewMap, SpaceId,
};
use plinth_platform::{EditKey, MoveDir, OverviewEvent, OverviewPopup, Ui, work_area_at};

use crate::scene::space_style;

use super::committed::Change;
use super::desktop_lock::LockedAt;
use super::{App, Surface, Timer};

const MIN_TINT_ALPHA: u8 = 232;

/// Session-only state for the Desktop overview map overlay.
#[derive(Debug, Default)]
pub(super) struct OverviewState {
    open: bool,
    focused: Option<SpaceId>,
}

impl OverviewState {
    pub(super) fn is_open(&self) -> bool {
        self.open
    }

    fn open_with(&mut self, focused: Option<SpaceId>) {
        self.open = true;
        self.focused = focused;
    }

    fn close(&mut self) {
        self.open = false;
        self.focused = None;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OverviewKeyAction {
    None,
    Redraw,
    Close,
    Jump(SpaceId),
}

impl App {
    /// Builds the current [`OverviewMap`] snapshot from the desktop model and
    /// connected monitor list.
    pub(super) fn overview_map(&self) -> OverviewMap {
        OverviewMap::from_desktop(&self.config.desktop, &self.monitors, |space| {
            self.effective_visible_rect(space)
        })
    }

    /// Builds the themed visual payload pushed to `Ui::show_overview`.
    pub(super) fn build_overview_popup(&self) -> OverviewPopup {
        let mut theme = self.config.theme.clone();
        if theme.backdrop == Backdrop::Clear {
            theme.backdrop = Backdrop::Acrylic;
        }
        let system_dark = self.system.dark();
        let pal = theme.palette_with_accent(system_dark, self.system.accent());
        OverviewPopup {
            map: self.overview_map(),
            focused: self.overview.focused,
            desktop_locked: self.config.desktop.is_locked(),
            style: space_style(&theme, system_dark),
            tint: pal.tint.with_alpha(pal.tint.a.max(MIN_TINT_ALPHA)),
            text: pal.title_text,
            muted: pal.title_text.fade(150),
            accent: pal.check_fill,
            hover: pal.hover_fill,
            selected_fill: pal.selected_fill,
            border: pal.border,
        }
    }

    pub(super) fn toggle_overview(&mut self, ui: &mut Ui) {
        if self.overview.is_open() {
            self.close_overview(ui);
        } else {
            self.open_overview(ui);
        }
    }

    pub(super) fn open_overview(&mut self, ui: &mut Ui) {
        self.unfocus_filter_bar(ui);
        self.close_find_popup(ui);
        if self.edit.is_active() {
            self.finish_rename(ui, true);
        }
        self.refresh_monitors();
        let map = self.overview_map();
        let layout = OverviewLayout::compute(&map);
        let initial = match self.selection.surface {
            Some(Surface::Space(id)) if layout.space(id).is_some() => Some(id),
            _ => layout.step_focus_tab(None, true),
        };
        self.overview.open_with(initial);
        ui.capture_text_input(true);
        self.sync_outside_watch(ui);
        self.push_overview(ui);
    }

    pub(super) fn close_overview(&mut self, ui: &mut Ui) {
        if !self.overview.is_open() {
            return;
        }
        self.overview.close();
        ui.hide_overview();
        let still_editing = self.captures_text_input();
        ui.capture_text_input(still_editing);
        if !still_editing {
            Self::clear_timer(ui, Timer::Caret);
        }
        self.sync_outside_watch(ui);
    }

    pub(super) fn push_overview(&self, ui: &mut Ui) {
        if !self.overview.is_open() {
            return;
        }
        ui.show_overview(self.build_overview_popup());
    }

    fn apply_overview_key_state(&mut self, key: EditKey) -> OverviewKeyAction {
        if !self.overview.is_open() {
            return OverviewKeyAction::None;
        }
        match key {
            EditKey::Cancel | EditKey::Blur => {
                self.overview.close();
                OverviewKeyAction::Close
            }
            EditKey::Commit | EditKey::CommitShift => {
                let target = self.overview.focused;
                self.overview.close();
                match target {
                    Some(id) => OverviewKeyAction::Jump(id),
                    None => OverviewKeyAction::Close,
                }
            }
            EditKey::Tab { reverse } => {
                let layout = OverviewLayout::compute(&self.overview_map());
                let next = layout.step_focus_tab(self.overview.focused, !reverse);
                if next != self.overview.focused {
                    self.overview.focused = next;
                    OverviewKeyAction::Redraw
                } else {
                    OverviewKeyAction::None
                }
            }
            EditKey::MoveUp => self.step_overview_focus_dir(CardinalDir::Up),
            EditKey::MoveDown => self.step_overview_focus_dir(CardinalDir::Down),
            EditKey::Move {
                dir: MoveDir::Left, ..
            } => self.step_overview_focus_dir(CardinalDir::Left),
            EditKey::Move {
                dir: MoveDir::Right,
                ..
            } => self.step_overview_focus_dir(CardinalDir::Right),
            _ => OverviewKeyAction::None,
        }
    }

    fn step_overview_focus_dir(&mut self, dir: CardinalDir) -> OverviewKeyAction {
        let layout = OverviewLayout::compute(&self.overview_map());
        let next = layout.step_focus_dir(self.overview.focused, dir);
        if let Some(id) = next
            && self.overview.focused != Some(id)
        {
            self.overview.focused = Some(id);
            return OverviewKeyAction::Redraw;
        }
        OverviewKeyAction::None
    }

    pub(super) fn on_overview_edit_key(&mut self, ui: &mut Ui, key: EditKey) -> bool {
        if !self.overview.is_open() {
            return false;
        }
        match self.apply_overview_key_state(key) {
            OverviewKeyAction::None => {}
            OverviewKeyAction::Redraw => self.push_overview(ui),
            OverviewKeyAction::Close => self.finish_overview_close(ui),
            OverviewKeyAction::Jump(id) => {
                self.finish_overview_close(ui);
                self.jump_to_space_from_overview(ui, id);
            }
        }
        true
    }

    fn finish_overview_close(&mut self, ui: &mut Ui) {
        ui.hide_overview();
        let still_editing = self.captures_text_input();
        ui.capture_text_input(still_editing);
        if !still_editing {
            Self::clear_timer(ui, Timer::Caret);
        }
        self.sync_outside_watch(ui);
    }

    pub(super) fn on_overview_event(&mut self, ui: &mut Ui, event: OverviewEvent) {
        if !self.overview.is_open() {
            return;
        }
        match event {
            OverviewEvent::ClickSpace(id) => {
                self.close_overview(ui);
                self.jump_to_space_from_overview(ui, id);
            }
            OverviewEvent::ClickPage(page) => {
                self.switch_page(ui, page);
                let layout = OverviewLayout::compute(&self.overview_map());
                if self
                    .overview
                    .focused
                    .is_none_or(|id| layout.space(id).is_none())
                {
                    self.overview.focused = layout.step_focus_tab(None, true);
                }
                self.push_overview(ui);
            }
            OverviewEvent::DragSpace { id, rect, monitor } => {
                if self.lock_refuses(ui, LockedAt::Space(id)) {
                    self.push_overview(ui);
                    return;
                }
                if self.config.desktop.template_space_mode(id) == LayoutTemplateMode::Locked {
                    self.flash_lock_at(ui, LockedAt::Space(id));
                    self.push_overview(ui);
                    return;
                }
                if !self.apply_overview_drag_model(id, rect, monitor) {
                    self.push_overview(ui);
                    return;
                }
                if let Some(space) = self.config.desktop.space(id) {
                    let visible = self.effective_visible_rect(space);
                    ui.set_space_rect(id.0, visible);
                }
                self.restyle_space(ui, id);
                self.sync_groups(ui);
                self.schedule_save(ui);
                self.refresh_settings(ui);
                self.overview.focused = Some(id);
                self.push_overview(ui);
            }
        }
    }

    /// Commits an overview-map space move (including optional monitor
    /// reassignment / unparking) as a single `"Move space"` undo entry.
    pub(super) fn apply_overview_drag_model(
        &mut self,
        id: SpaceId,
        rect: Rect,
        monitor: Option<MonitorId>,
    ) -> bool {
        if self.config.desktop.is_locked()
            || self.config.desktop.template_space_mode(id) == LayoutTemplateMode::Locked
        {
            return false;
        }
        let Some(space) = self.config.desktop.space(id) else {
            return false;
        };
        if space.locked() {
            return false;
        }
        let needs_monitor_change =
            space.parked() || (monitor.is_some() && space.monitor() != monitor.as_ref());
        let target_bounds = monitor
            .as_ref()
            .and_then(|mon_id| self.monitors.iter().find(|m| &m.id == mon_id))
            .map(|m| m.work)
            .unwrap_or_else(|| work_area_at(rect.center()));

        let near = rect.center();
        self.undo.begin("Move space");
        let mut applied = false;
        if needs_monitor_change {
            applied |= self
                .dispatch_in_bounds(
                    Command::SetSpaceMonitor {
                        id,
                        monitor,
                        monitors: self.monitors.clone(),
                    },
                    near,
                    target_bounds,
                    Change::Committed,
                )
                .is_applied();
        }
        applied |= self
            .dispatch_in_bounds(
                Command::PlaceSpace {
                    id,
                    rect,
                    resized: false,
                },
                near,
                target_bounds,
                Change::Committed,
            )
            .is_applied();
        self.finish_undo();
        applied
    }

    /// Reveals `space` (clearing hide states, switching its monitor's page if
    /// needed, selecting its tab if hidden, unfolding if folded), gives the
    /// desktop focus, and applies active keyboard focus to `space`.
    fn jump_to_space_from_overview(&mut self, ui: &mut Ui, space: SpaceId) {
        if self.config.desktop.space(space).is_none() {
            return;
        }
        if self.presenting_hidden {
            self.presenting_hidden = false;
            self.apply_space_visibility(ui, plinth_platform::Way::In);
        }
        if self.is_quick_hidden() {
            self.toggle_quick_hide(ui);
        }
        if !self.spaces_visible() {
            self.set_visible(ui, true);
        }
        if !self.config.desktop.is_space_on_active_page(space)
            && let Some(page) = self.config.desktop.effective_page_of(space)
        {
            self.switch_page(ui, page);
        }
        let is_hidden_tab = self
            .config
            .desktop
            .space(space)
            .is_some_and(plinth_core::Space::is_hidden_tab);
        if is_hidden_tab {
            self.select_tab(ui, space);
        }
        if self.is_effectively_folded(space) {
            self.set_folded_persisted(ui, space, false);
        }
        ui.on_desktop_click();
        self.focus_surface_keyboard(ui, Surface::Space(space));
    }
}

#[cfg(test)]
mod tests {
    use plinth_config::{Config, ConfigStore};
    use plinth_core::{MonitorId, MonitorInfo, Rect};

    use super::*;
    use crate::app::undo::StepOutcome;
    use crate::fixtures::{apply, create_space};

    fn test_app() -> App {
        let store = ConfigStore::with_path("C:/nowhere/plinth.toml");
        let mut app = App::new(Config::new(), store, false);
        app.monitors = vec![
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
                rect: Rect::new(1920, 0, 1920, 1080),
                work: Rect::new(1920, 0, 1920, 1040),
                dpi: 96,
                primary: false,
            },
        ];
        app
    }

    #[test]
    fn overview_keyboard_navigation_tabs_arrows_commits_and_cancels() {
        let mut app = test_app();
        let a = create_space(&mut app.config.desktop, "A", Rect::new(80, 80, 260, 200));
        let b = create_space(&mut app.config.desktop, "B", Rect::new(900, 80, 260, 200));
        let c = create_space(&mut app.config.desktop, "C", Rect::new(80, 600, 260, 200));

        app.overview.open_with(Some(a));
        assert!(app.captures_text_input());

        assert_eq!(
            app.apply_overview_key_state(EditKey::Tab { reverse: false }),
            OverviewKeyAction::Redraw
        );
        assert_eq!(app.overview.focused, Some(b));

        assert_eq!(
            app.apply_overview_key_state(EditKey::Move {
                dir: MoveDir::Left,
                select: false,
            }),
            OverviewKeyAction::Redraw
        );
        assert_eq!(app.overview.focused, Some(a));

        assert_eq!(
            app.apply_overview_key_state(EditKey::MoveDown),
            OverviewKeyAction::Redraw
        );
        assert_eq!(app.overview.focused, Some(c));

        assert_eq!(
            app.apply_overview_key_state(EditKey::Commit),
            OverviewKeyAction::Jump(c)
        );
        assert!(!app.overview.is_open());

        app.overview.open_with(Some(a));
        assert_eq!(
            app.apply_overview_key_state(EditKey::Cancel),
            OverviewKeyAction::Close
        );
        assert!(!app.overview.is_open());
    }

    #[test]
    fn overview_drag_moves_space_across_monitors_in_one_undo_entry() {
        let mut app = test_app();
        let orig = Rect::new(100, 100, 300, 220);
        let id = create_space(&mut app.config.desktop, "Work", orig);
        let monitors = app.monitors.clone();
        app.apply_monitor_topology(&monitors);
        assert_eq!(
            app.config.desktop.space(id).unwrap().monitor(),
            Some(&MonitorId::new("mon-a"))
        );

        let moved = Rect::new(2100, 140, 300, 220);
        assert!(app.apply_overview_drag_model(id, moved, Some(MonitorId::new("mon-b"))));
        let space = app.config.desktop.space(id).unwrap();
        assert_eq!(space.rect(), moved);
        assert_eq!(space.monitor(), Some(&MonitorId::new("mon-b")));
        assert_eq!(app.undo.undo_label(), Some("Move space"));

        // One single Undo restores both original rect and original monitor.
        assert!(matches!(app.apply_undo(), StepOutcome::Applied { .. }));
        let restored = app.config.desktop.space(id).unwrap();
        assert_eq!(restored.rect(), orig);
        assert_eq!(restored.monitor(), Some(&MonitorId::new("mon-a")));
        assert_eq!(app.undo.undo_label(), None);
    }

    #[test]
    fn overview_drag_respects_desktop_lock_and_space_lock() {
        let mut app = test_app();
        let orig = Rect::new(100, 100, 300, 220);
        let id = create_space(&mut app.config.desktop, "Work", orig);

        // Space lock refuses drag.
        apply(&mut app.config.desktop, Command::ToggleLock { id });
        assert!(!app.apply_overview_drag_model(
            id,
            Rect::new(400, 200, 300, 220),
            Some(MonitorId::new("mon-a"))
        ));
        assert_eq!(app.config.desktop.space(id).unwrap().rect(), orig);

        // Unlock space, lock desktop -> refuses drag.
        apply(&mut app.config.desktop, Command::ToggleLock { id });
        apply(
            &mut app.config.desktop,
            Command::SetDesktopLocked { on: true },
        );
        assert!(!app.apply_overview_drag_model(
            id,
            Rect::new(400, 200, 300, 220),
            Some(MonitorId::new("mon-a"))
        ));
        assert_eq!(app.config.desktop.space(id).unwrap().rect(), orig);
    }

    #[test]
    fn overview_popup_reflects_live_page_switch() {
        let mut app = test_app();
        let s1 = create_space(&mut app.config.desktop, "Work", Rect::new(80, 80, 240, 200));
        let s2 = create_space(&mut app.config.desktop, "Play", Rect::new(80, 80, 240, 200));
        let monitors = app.monitors.clone();
        app.apply_monitor_topology(&monitors);
        apply(
            &mut app.config.desktop,
            Command::CreatePage {
                monitor: Some(MonitorId::new("mon-a")),
                name: "Work".into(),
            },
        );
        apply(
            &mut app.config.desktop,
            Command::CreatePage {
                monitor: Some(MonitorId::new("mon-a")),
                name: "Gaming".into(),
            },
        );
        let work_page = app.config.desktop.pages()[0].id;
        let gaming_page = app.config.desktop.pages()[1].id;
        apply(
            &mut app.config.desktop,
            Command::MoveSpaceToPage {
                id: s1,
                page: work_page,
            },
        );
        apply(
            &mut app.config.desktop,
            Command::MoveSpaceToPage {
                id: s2,
                page: gaming_page,
            },
        );

        let before = OverviewLayout::compute(&app.overview_map());
        assert_eq!(before.spaces.len(), 1);
        assert_eq!(before.spaces[0].id, s1);

        let _ = app.switch_page_model(gaming_page);
        let after = OverviewLayout::compute(&app.overview_map());
        assert_eq!(after.spaces.len(), 1);
        assert_eq!(after.spaces[0].id, s2);
    }
}
