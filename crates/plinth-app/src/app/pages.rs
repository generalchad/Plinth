//! `App` named desktop pages per monitor and space pinning (ROADMAP F-12,
//! D40): switching, stepping, creating, renaming, deleting, moving spaces
//! between pages, pinning spaces across all pages, and handling Settings page
//! management buttons.

use plinth_core::geometry::Point;
use plinth_core::{
    Command, DEFAULT_PAGE_NAME, MonitorId, PageId, SpaceId, Touched, clamp_page_name,
    find_monitor_for_rect,
};
use plinth_platform::{MenuEntry, Ui};

use super::desktop_lock::LockedAt;
use super::effect::Effect;
use super::menus::{PageTarget, tray_pages_menu};
use super::{App, Surface};
use crate::settings::PageButton;

impl App {
    /// Resolves the monitor whose rect contains `at`, falling back to the
    /// primary monitor, the first connected monitor, or `None`.
    pub(super) fn monitor_for_point(&self, at: Point) -> Option<MonitorId> {
        self.monitors
            .iter()
            .find(|monitor| monitor.rect.contains(at))
            .or_else(|| self.monitors.iter().find(|monitor| monitor.primary))
            .or_else(|| self.monitors.first())
            .map(|monitor| monitor.id.clone())
    }

    /// Resolves the monitor bucket for space `id`: its saved home monitor, or
    /// the connected monitor containing its rect when unset.
    pub(super) fn monitor_for_space(&self, id: SpaceId) -> Option<MonitorId> {
        let space = self.config.desktop.space(id)?;
        space.monitor().cloned().or_else(|| {
            find_monitor_for_rect(space.rect(), &self.monitors).map(|monitor| monitor.id.clone())
        })
    }

    /// Backfills missing space monitor homes when monitor info is available so
    /// newly created pages and space assignments stay aligned.
    pub(super) fn ensure_space_monitors(&mut self) {
        if !self.monitors.is_empty() && self.config.desktop.has_missing_space_homes() {
            self.config.desktop.record_missing_homes(&self.monitors);
        }
    }

    /// Switches to desktop page `id` without recording an undo entry. Switching
    /// pages is navigation and stays allowed while the desktop is locked.
    pub(super) fn switch_page_model(&mut self, id: PageId) -> Vec<Effect> {
        self.switch_page_model_with_direction(id, None)
    }

    pub(super) fn switch_page_model_with_direction(
        &mut self,
        id: PageId,
        direction_hint: Option<i32>,
    ) -> Vec<Effect> {
        let Some(monitor) = self
            .config
            .desktop
            .page(id)
            .map(|page| page.monitor.clone())
        else {
            return Vec::new();
        };
        let pages = self.config.desktop.pages_for_monitor(monitor.as_ref());
        let prev_index = pages.iter().position(|page| page.active);
        let target_index = pages.iter().position(|page| page.id == id);
        if prev_index.is_some() && prev_index == target_index {
            return Vec::new();
        }
        let multi_page = pages.len() > 1;
        let direction = direction_hint.unwrap_or(match (prev_index, target_index) {
            (Some(prev), Some(next)) if next < prev => -1,
            _ => 1,
        });
        let outcome = self.dispatch(Command::SwitchPage { id }, Point::default());
        if !outcome.is_applied() {
            return Vec::new();
        }
        self.prune_selection_for_active_pages();
        let mut effects = vec![
            Effect::SwapPage { direction },
            Effect::RefreshSettings,
            Effect::ScheduleSave,
        ];
        if multi_page {
            effects.push(Effect::ShowPageBar(monitor));
            effects.push(Effect::SetTimer(
                super::Timer::PageBar,
                super::page_gestures::PAGE_BAR_MS,
            ));
        }
        effects
    }

    /// `switch_page_model`, carried out against `ui`.
    pub(super) fn switch_page(&mut self, ui: &mut Ui, id: PageId) {
        let effects = self.switch_page_model(id);
        self.run(ui, effects);
    }

    /// Steps `delta` pages forward or backward on `monitor`, wrapping around.
    pub(super) fn step_page_model(
        &mut self,
        monitor: Option<&MonitorId>,
        delta: i32,
    ) -> Vec<Effect> {
        let Some(next) = self.config.desktop.adjacent_page_for(monitor, delta) else {
            return Vec::new();
        };
        self.switch_page_model_with_direction(next, Some(delta))
    }

    /// Shows the floating page switcher bar for the monitor at `at`.
    pub(super) fn show_page_bar_at(&mut self, ui: &mut Ui, at: Point) {
        self.refresh_monitors();
        let monitor = self.monitor_for_point(at);
        if self.build_page_bar(monitor.as_ref()).is_some() {
            self.run(
                ui,
                vec![
                    Effect::ShowPageBar(monitor),
                    Effect::SetTimer(super::Timer::PageBar, super::page_gestures::PAGE_BAR_MS),
                ],
            );
        }
    }

    /// Steps pages on the monitor containing `at`.
    pub(super) fn step_page_at(&mut self, ui: &mut Ui, at: Point, delta: i32) {
        self.refresh_monitors();
        let monitor = self.monitor_for_point(at);
        let effects = self.step_page_model(monitor.as_ref(), delta);
        self.run(ui, effects);
    }

    /// Creates a page named `name` on `monitor` in one undo entry. When a
    /// monitor has no pages yet and the first requested name is not
    /// [`DEFAULT_PAGE_NAME`], seeds `"Default"` first so existing spaces stay
    /// grouped there instead of being stranded unnamed.
    pub(super) fn create_page_model(
        &mut self,
        monitor: Option<MonitorId>,
        name: String,
    ) -> (Option<PageId>, Vec<Effect>) {
        if let Some(refused) = self.lock_refusal(LockedAt::Anywhere) {
            return (None, refused);
        }
        let Some(clamped) = clamp_page_name(&name) else {
            return (None, Vec::new());
        };
        self.ensure_space_monitors();
        let seed_default = self
            .config
            .desktop
            .pages_for_monitor(monitor.as_ref())
            .is_empty()
            && !clamped.eq_ignore_ascii_case(DEFAULT_PAGE_NAME);
        self.undo.begin("Create page");
        if seed_default {
            let seeded = self.dispatch(
                Command::CreatePage {
                    monitor: monitor.clone(),
                    name: DEFAULT_PAGE_NAME.to_owned(),
                },
                Point::default(),
            );
            if !seeded.is_applied() {
                self.undo.cancel();
                return (None, Vec::new());
            }
        }
        let new_id = self.config.desktop.next_page_id();
        let applied = self
            .dispatch(
                Command::CreatePage {
                    monitor,
                    name: clamped,
                },
                Point::default(),
            )
            .is_applied();
        if !applied {
            self.undo.cancel();
            return (None, Vec::new());
        }
        self.finish_undo();
        (
            Some(new_id),
            vec![
                Effect::SyncGroups,
                Effect::RefreshSettings,
                Effect::ScheduleSave,
            ],
        )
    }

    /// `create_page_model`, carried out against `ui`.
    pub(super) fn create_page(
        &mut self,
        ui: &mut Ui,
        monitor: Option<MonitorId>,
        name: String,
    ) -> Option<PageId> {
        let (created, effects) = self.create_page_model(monitor, name);
        self.run(ui, effects);
        created
    }

    /// Renames page `id` to `name` in one undo entry.
    pub(super) fn rename_page_model(&mut self, id: PageId, name: String) -> Vec<Effect> {
        if let Some(refused) = self.lock_refusal(LockedAt::Anywhere) {
            return refused;
        }
        let Some(clamped) = clamp_page_name(&name) else {
            return Vec::new();
        };
        let Some(current) = self.config.desktop.page(id).map(|page| page.name.as_str()) else {
            return Vec::new();
        };
        if current == clamped {
            return Vec::new();
        }
        let (applied, _) = self.record_outcome(
            "Rename page",
            Command::RenamePage { id, name: clamped },
            Point::default(),
            Vec::new(),
        );
        if !applied {
            return Vec::new();
        }
        vec![Effect::RefreshSettings, Effect::ScheduleSave]
    }

    /// `rename_page_model`, carried out against `ui`.
    pub(super) fn rename_page(&mut self, ui: &mut Ui, id: PageId, name: String) {
        let effects = self.rename_page_model(id, name);
        self.run(ui, effects);
    }

    /// Deletes page `id` in one undo entry. Deleting the active page switches
    /// to a neighboring page on the same monitor and reassigns its spaces.
    pub(super) fn delete_page_model(&mut self, id: PageId) -> Vec<Effect> {
        if let Some(refused) = self.lock_refusal(LockedAt::Anywhere) {
            return refused;
        }
        let (applied, _) = self.record_outcome(
            "Delete page",
            Command::DeletePage { id },
            Point::default(),
            Vec::new(),
        );
        if !applied {
            return Vec::new();
        }
        self.prune_selection_for_active_pages();
        vec![
            Effect::SyncGroups,
            Effect::RefreshSettings,
            Effect::ScheduleSave,
        ]
    }

    /// `delete_page_model`, carried out against `ui`.
    pub(super) fn delete_page(&mut self, ui: &mut Ui, id: PageId) {
        let effects = self.delete_page_model(id);
        self.run(ui, effects);
    }

    /// The page submenu targets for space `id`: every page on its monitor, in
    /// order, marking its effective page.
    pub(super) fn space_page_targets(&self, id: SpaceId) -> Vec<(PageId, PageTarget)> {
        let monitor = self.monitor_for_space(id);
        let effective = self.config.desktop.effective_page_of(id);
        self.config
            .desktop
            .pages_for_monitor(monitor.as_ref())
            .into_iter()
            .map(|page| {
                (
                    page.id,
                    PageTarget {
                        name: page.name.clone(),
                        current: Some(page.id) == effective,
                    },
                )
            })
            .collect()
    }

    /// Moves space `id` to desktop page `page` in one undo entry.
    pub(super) fn move_space_to_page_model(&mut self, id: SpaceId, page: PageId) -> Vec<Effect> {
        if let Some(refused) = self.lock_refusal(LockedAt::Space(id)) {
            return refused;
        }
        self.ensure_space_monitors();
        let at = self.space_center(id);
        let (applied, mut effects) = self.record_outcome(
            "Move to page",
            Command::MoveSpaceToPage { id, page },
            at,
            vec![Effect::SyncGroups, Effect::RefreshSettings],
        );
        if applied {
            self.prune_selection_for_active_pages();
            effects.retain(|effect| !matches!(effect, Effect::Refresh(_)));
        }
        effects
    }

    /// Maps a menu or Settings page index for space `id` to a `PageId` and
    /// moves `id` there.
    pub(super) fn set_space_page_choice(&mut self, ui: &mut Ui, id: SpaceId, index: usize) {
        let Some((page, _)) = self.space_page_targets(id).into_iter().nth(index) else {
            return;
        };
        let effects = self.move_space_to_page_model(id, page);
        self.run(ui, effects);
    }

    /// Toggles whether space `id` is pinned across all pages of its monitor in
    /// one undo entry.
    pub(super) fn toggle_space_pinned(&mut self, id: SpaceId, at: Point) -> Vec<Effect> {
        if let Some(refused) = self.lock_refusal(LockedAt::Space(id)) {
            return refused;
        }
        let Some(target_pinned) = self.config.desktop.space(id).map(|space| !space.pinned()) else {
            return Vec::new();
        };
        let label = if target_pinned {
            "Pin to all pages"
        } else {
            "Unpin from all pages"
        };
        let change = self.choice(id, |saved| saved.pinned = target_pinned);
        let (applied, _) = self.record_change(
            label,
            Command::SetSpacePinned {
                id,
                pinned: target_pinned,
            },
            at,
            Vec::new(),
            change,
        );
        if !applied {
            return Vec::new();
        }
        vec![
            Effect::SyncGroups,
            Effect::Refresh(Touched {
                spaces: self.group_and_self(id),
                layer: false,
            }),
            Effect::RefreshSettings,
            Effect::ScheduleSave,
        ]
    }

    /// Toggles pinning for `clicked` or all selected `targets` in one undo
    /// entry.
    pub(super) fn toggle_spaces_pinned(
        &mut self,
        clicked: SpaceId,
        targets: &[SpaceId],
        at: Point,
    ) -> Vec<Effect> {
        if targets.len() <= 1 {
            return self.toggle_space_pinned(clicked, at);
        }
        if let Some(refused) = self.lock_refusal(LockedAt::Space(clicked)) {
            return refused;
        }
        let Some(target_pinned) = self
            .config
            .desktop
            .space(clicked)
            .map(|space| !space.pinned())
        else {
            return Vec::new();
        };
        let label = if target_pinned {
            "Pin spaces to all pages"
        } else {
            "Unpin spaces from all pages"
        };
        self.undo.begin(label);
        let mut toggled = Vec::new();
        for &id in targets {
            let needs_change = self
                .config
                .desktop
                .space(id)
                .is_some_and(|space| space.pinned() != target_pinned);
            if !needs_change {
                continue;
            }
            let change = self.choice(id, |saved| saved.pinned = target_pinned);
            if self
                .dispatch_as(
                    Command::SetSpacePinned {
                        id,
                        pinned: target_pinned,
                    },
                    at,
                    change,
                )
                .is_applied()
            {
                for peer in self.group_and_self(id) {
                    if !toggled.contains(&peer) {
                        toggled.push(peer);
                    }
                }
            }
        }
        self.finish_undo();
        if toggled.is_empty() {
            Vec::new()
        } else {
            vec![
                Effect::SyncGroups,
                Effect::Refresh(Touched {
                    spaces: toggled,
                    layer: false,
                }),
                Effect::RefreshSettings,
                Effect::ScheduleSave,
            ]
        }
    }

    /// Builds the tray's "Pages" submenu and matching page-id table for the
    /// monitor at `at`.
    pub(super) fn tray_pages_menu_at(&self, at: Point) -> (MenuEntry, Vec<PageId>) {
        let current = self.monitor_for_point(at);
        tray_pages_menu(&self.config.desktop, &self.monitors, current.as_ref())
    }

    /// Handles Add / Rename / Switch / Delete buttons on Settings → Pages.
    pub(super) fn on_page_settings_button(&mut self, ui: &mut Ui, button: PageButton) {
        let Some((monitor, selected, name)) = self
            .settings_ui
            .session()
            .map(|session| session.page_editor_target(&self.config, &self.monitors))
        else {
            return;
        };
        match button {
            PageButton::Save => {
                if let Some(id) = selected {
                    self.rename_page(ui, id, name);
                } else if let Some(new_id) = self.create_page(ui, monitor, name)
                    && let Some(session) = self.settings_ui.session_mut()
                {
                    session.select_page_editor(&self.config, new_id);
                }
            }
            PageButton::Switch => {
                if let Some(id) = selected {
                    self.switch_page(ui, id);
                }
            }
            PageButton::Delete => {
                if let Some(id) = selected {
                    self.delete_page(ui, id);
                    if self.config.desktop.page(id).is_none()
                        && let Some(session) = self.settings_ui.session_mut()
                    {
                        session.clear_page_editor();
                    }
                }
            }
        }
        self.refresh_settings(ui);
    }

    /// Drops selections belonging to spaces hidden by an inactive page.
    fn prune_selection_for_active_pages(&mut self) {
        let hidden_selected: Vec<SpaceId> = self
            .selection
            .spaces
            .iter()
            .copied()
            .filter(|id| !self.config.desktop.is_space_on_active_page(*id))
            .collect();
        for id in hidden_selected {
            self.selection.forget_space(id);
        }
        if let Some(Surface::Space(id)) = self.selection.surface
            && !self.config.desktop.is_space_on_active_page(id)
        {
            self.selection.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use plinth_config::{Config, ConfigStore};
    use plinth_core::MonitorInfo;
    use plinth_core::geometry::{Rect, Size};

    use super::*;
    use crate::app::tab_groups::{TabChange, tab_changes};
    use crate::app::undo::StepOutcome;
    use crate::fixtures;
    use crate::settings::Session;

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
                rect: Rect::new(1920, 0, 1920, 1080),
                work: Rect::new(1920, 0, 1920, 1040),
                dpi: 96,
                primary: false,
            },
        ]
    }

    fn space_on_monitor(app: &mut App, title: &str, rect: Rect, monitor: &MonitorId) -> SpaceId {
        let id = fixtures::create_space(&mut app.config.desktop, title, rect);
        assert!(
            app.config
                .desktop
                .apply(
                    Command::SetSpaceMonitor {
                        id,
                        monitor: Some(monitor.clone()),
                        monitors: app.monitors.clone(),
                    },
                    Rect::new(0, 0, 3840, 1080),
                )
                .is_applied()
        );
        id
    }

    #[test]
    fn switching_pages_is_per_monitor_wraps_and_updates_visibility() {
        let mut app = test_app();
        app.monitors = monitors();
        let mon_a = app.monitors[0].id.clone();
        let mon_b = app.monitors[1].id.clone();
        let a1 = space_on_monitor(&mut app, "A1", Rect::new(100, 100, 240, 160), &mon_a);
        let a2 = space_on_monitor(&mut app, "A2", Rect::new(400, 100, 240, 160), &mon_a);
        let b1 = space_on_monitor(&mut app, "B1", Rect::new(2020, 100, 240, 160), &mon_b);

        let (gaming_id, effects) = app.create_page_model(Some(mon_a.clone()), "Gaming".into());
        assert!(!effects.is_empty());
        let gaming = gaming_id.unwrap();
        let default_a = app.config.desktop.pages_for_monitor(Some(&mon_a))[0].id;
        assert_eq!(app.config.desktop.pages_for_monitor(Some(&mon_a)).len(), 2);
        assert_eq!(
            app.config.desktop.pages_for_monitor(Some(&mon_a))[0].name,
            DEFAULT_PAGE_NAME
        );
        assert_eq!(
            app.config.desktop.active_page_for(Some(&mon_a)),
            Some(default_a)
        );

        // Move the second space to Gaming.
        assert!(!app.move_space_to_page_model(a2, gaming).is_empty());
        assert!(app.space_is_shown(app.config.desktop.space(a1).unwrap()));
        assert!(!app.space_is_shown(app.config.desktop.space(a2).unwrap()));
        assert!(app.space_is_shown(app.config.desktop.space(b1).unwrap()));
        assert_eq!(
            tab_changes(&app.config.desktop, &Default::default()),
            vec![TabChange::Hide(a2)]
        );

        // Switch monitor A to Gaming via step_page_model; monitor B is untouched.
        let step_effects = app.step_page_model(Some(&mon_a), 1);
        assert!(step_effects.contains(&Effect::SwapPage { direction: 1 }));
        assert!(step_effects.contains(&Effect::ShowPageBar(Some(mon_a.clone()))));
        assert_eq!(
            app.config.desktop.active_page_for(Some(&mon_a)),
            Some(gaming)
        );
        assert!(!app.space_is_shown(app.config.desktop.space(a1).unwrap()));
        assert!(app.space_is_shown(app.config.desktop.space(a2).unwrap()));
        assert!(app.space_is_shown(app.config.desktop.space(b1).unwrap()));

        // Stepping forward wraps back to Default; stepping backward wraps to Gaming.
        assert!(!app.step_page_model(Some(&mon_a), 1).is_empty());
        assert_eq!(
            app.config.desktop.active_page_for(Some(&mon_a)),
            Some(default_a)
        );
        assert!(!app.step_page_model(Some(&mon_a), -1).is_empty());
        assert_eq!(
            app.config.desktop.active_page_for(Some(&mon_a)),
            Some(gaming)
        );
    }

    #[test]
    fn pinned_space_stays_visible_across_pages_and_undoes_and_cancels() {
        let mut app = test_app();
        app.monitors = monitors();
        let mon_a = app.monitors[0].id.clone();
        let a1 = space_on_monitor(&mut app, "Pinned", Rect::new(100, 100, 240, 160), &mon_a);
        let a2 = space_on_monitor(&mut app, "Other", Rect::new(400, 100, 240, 160), &mon_a);
        let (gaming, _) = app.create_page_model(Some(mon_a.clone()), "Gaming".into());
        let gaming = gaming.unwrap();

        assert!(!app.toggle_space_pinned(a1, Point::new(120, 120)).is_empty());
        assert!(app.config.desktop.space(a1).unwrap().pinned());
        assert!(!app.switch_page_model(gaming).is_empty());
        assert!(app.space_is_shown(app.config.desktop.space(a1).unwrap()));
        assert!(!app.space_is_shown(app.config.desktop.space(a2).unwrap()));
        assert_eq!(
            tab_changes(&app.config.desktop, &Default::default()),
            vec![TabChange::Hide(a2)]
        );

        // Undo unpins even after switching pages.
        assert!(matches!(app.apply_undo(), StepOutcome::Applied { .. }));
        assert!(!app.config.desktop.space(a1).unwrap().pinned());
        assert!(!app.space_is_shown(app.config.desktop.space(a1).unwrap()));
        assert!(matches!(app.apply_redo(), StepOutcome::Applied { .. }));
        assert!(app.config.desktop.space(a1).unwrap().pinned());
        assert!(app.space_is_shown(app.config.desktop.space(a1).unwrap()));

        // Settings Cancel restores pinned flag and emits SyncGroups.
        app.settings_ui
            .set_windowless(Some(Session::new(&app.config)));
        assert!(
            app.dispatch_preview(
                Command::SetSpacePinned {
                    id: a1,
                    pinned: false,
                },
                Point::new(120, 120)
            )
            .is_applied()
        );
        let revert_effects = app.revert_settings().unwrap();
        assert!(revert_effects.contains(&Effect::SyncGroups));
        assert!(app.config.desktop.space(a1).unwrap().pinned());
    }

    #[test]
    fn new_space_joins_active_page_even_when_locked_and_space_rects_filters_inactive() {
        let mut app = test_app();
        app.monitors = monitors();
        let mon_a = app.monitors[0].id.clone();
        let a1 = space_on_monitor(&mut app, "Work", Rect::new(100, 100, 240, 160), &mon_a);
        let (gaming, _) = app.create_page_model(Some(mon_a.clone()), "Gaming".into());
        let gaming = gaming.unwrap();
        assert!(!app.switch_page_model(gaming).is_empty());

        app.config.window.new_space_locked = true;
        let created = app
            .create_new_space(Point::new(100, 100), Size::new(260, 180))
            .unwrap();
        let space = app.config.desktop.space(created).unwrap();
        assert_eq!(space.page(), Some(gaming));
        assert!(space.locked());
        assert!(!app.space_is_shown(app.config.desktop.space(a1).unwrap()));
        assert!(app.space_is_shown(space));

        // Undo removes the created space in one step.
        assert_eq!(app.undo.undo_label(), Some("New space"));
        assert!(matches!(app.apply_undo(), StepOutcome::Applied { .. }));
        assert!(app.config.desktop.space(created).is_none());
    }

    #[test]
    fn create_rename_and_delete_active_page_undo_and_redo_cleanly() {
        let mut app = test_app();
        app.monitors = monitors();
        let mon_a = app.monitors[0].id.clone();
        let a1 = space_on_monitor(&mut app, "A1", Rect::new(100, 100, 240, 160), &mon_a);
        let a2 = space_on_monitor(&mut app, "A2", Rect::new(400, 100, 240, 160), &mon_a);

        // First named page seeds Default + Gaming in one undo step.
        let (gaming, _) = app.create_page_model(Some(mon_a.clone()), "Gaming".into());
        let gaming = gaming.unwrap();
        assert_eq!(app.undo.undo_label(), Some("Create page"));
        assert_eq!(app.config.desktop.pages_for_monitor(Some(&mon_a)).len(), 2);

        // Undo/redo create page.
        assert!(matches!(app.apply_undo(), StepOutcome::Applied { .. }));
        assert!(app.config.desktop.pages().is_empty());
        assert!(matches!(app.apply_redo(), StepOutcome::Applied { .. }));
        assert_eq!(app.config.desktop.pages_for_monitor(Some(&mon_a)).len(), 2);

        // Rename Gaming -> Play and undo/redo.
        assert!(!app.rename_page_model(gaming, "Play".into()).is_empty());
        assert_eq!(app.config.desktop.page(gaming).unwrap().name, "Play");
        assert!(matches!(app.apply_undo(), StepOutcome::Applied { .. }));
        assert_eq!(app.config.desktop.page(gaming).unwrap().name, "Gaming");
        assert!(matches!(app.apply_redo(), StepOutcome::Applied { .. }));
        assert_eq!(app.config.desktop.page(gaming).unwrap().name, "Play");

        // Move the second space to Play, switch to Play, and delete the active page.
        assert!(!app.move_space_to_page_model(a2, gaming).is_empty());
        assert!(!app.switch_page_model(gaming).is_empty());
        let default_a = app.config.desktop.pages_for_monitor(Some(&mon_a))[0].id;
        assert!(!app.delete_page_model(gaming).is_empty());
        assert_eq!(app.undo.undo_label(), Some("Delete page"));
        assert_eq!(app.config.desktop.pages_for_monitor(Some(&mon_a)).len(), 1);
        assert_eq!(
            app.config.desktop.active_page_for(Some(&mon_a)),
            Some(default_a)
        );
        assert_eq!(
            app.config.desktop.space(a2).unwrap().page(),
            Some(default_a)
        );
        assert!(app.space_is_shown(app.config.desktop.space(a1).unwrap()));
        assert!(app.space_is_shown(app.config.desktop.space(a2).unwrap()));

        // Deleting the last remaining page is rejected.
        assert!(app.delete_page_model(default_a).is_empty());
        assert_eq!(app.config.desktop.pages_for_monitor(Some(&mon_a)).len(), 1);

        // Undo restores Play, its active flag, and the second space's assignment to Play.
        assert!(matches!(app.apply_undo(), StepOutcome::Applied { .. }));
        assert_eq!(app.config.desktop.pages_for_monitor(Some(&mon_a)).len(), 2);
        assert_eq!(
            app.config.desktop.active_page_for(Some(&mon_a)),
            Some(gaming)
        );
        assert_eq!(app.config.desktop.space(a2).unwrap().page(), Some(gaming));
        assert!(!app.space_is_shown(app.config.desktop.space(a1).unwrap()));
        assert!(app.space_is_shown(app.config.desktop.space(a2).unwrap()));

        // Redo deletes Play again.
        assert!(matches!(app.apply_redo(), StepOutcome::Applied { .. }));
        assert_eq!(app.config.desktop.pages_for_monitor(Some(&mon_a)).len(), 1);
        assert_eq!(
            app.config.desktop.active_page_for(Some(&mon_a)),
            Some(default_a)
        );
        assert_eq!(
            app.config.desktop.space(a2).unwrap().page(),
            Some(default_a)
        );
    }

    #[test]
    fn desktop_lock_refuses_page_mutations_but_allows_switching() {
        let mut app = test_app();
        app.monitors = monitors();
        let mon_a = app.monitors[0].id.clone();
        let a1 = space_on_monitor(&mut app, "A1", Rect::new(100, 100, 240, 160), &mon_a);
        let (gaming, _) = app.create_page_model(Some(mon_a.clone()), "Gaming".into());
        let gaming = gaming.unwrap();
        let default_a = app.config.desktop.pages_for_monitor(Some(&mon_a))[0].id;

        fixtures::apply(
            &mut app.config.desktop,
            Command::SetDesktopLocked { on: true },
        );

        assert!(matches!(
            app.create_page_model(Some(mon_a.clone()), "Media".into())
                .1
                .as_slice(),
            [Effect::FlashLock(_)]
        ));
        assert!(matches!(
            app.rename_page_model(gaming, "New".into()).as_slice(),
            [Effect::FlashLock(_)]
        ));
        assert!(matches!(
            app.delete_page_model(gaming).as_slice(),
            [Effect::FlashLock(_)]
        ));
        assert!(matches!(
            app.move_space_to_page_model(a1, gaming).as_slice(),
            [Effect::FlashLock(_)]
        ));
        assert!(matches!(
            app.toggle_space_pinned(a1, Point::new(120, 120)).as_slice(),
            [Effect::FlashLock(_)]
        ));

        // Switching and stepping stay allowed when locked.
        assert!(
            app.switch_page_model(gaming)
                .contains(&Effect::SwapPage { direction: 1 })
        );
        assert_eq!(
            app.config.desktop.active_page_for(Some(&mon_a)),
            Some(gaming)
        );
        assert!(
            app.step_page_model(Some(&mon_a), 1)
                .contains(&Effect::SwapPage { direction: 1 })
        );
        assert_eq!(
            app.config.desktop.active_page_for(Some(&mon_a)),
            Some(default_a)
        );
    }
}
