//! Right-drag lasso space and lens creation (ROADMAP F-69, D27).

use std::path::PathBuf;

use plinth_core::geometry::{Point, Rect, Size};
use plinth_core::placement::{DrawnSpaceRule, drawn_space_rect};
use plinth_core::space::{DEFAULT_TITLE_HEIGHT, STATUS_BAR_HEIGHT};
use plinth_core::view::zoomed_icon_cell_width;
use plinth_core::view_layout::{ViewMetrics, fixed_view_cell_width};
use plinth_core::{Command, SpaceId, SpaceView, ViewMode, find_monitor_for_rect};
use plinth_platform::{
    DropAction, ItemMetrics, Ui, drag_threshold, monitor_dpi_at, scale_for, work_area_at,
};

use super::desktop_lock::LockedAt;
use super::drag::Drag;
use super::pointer::right_drag_started;
use super::view::{Cells, LayoutScale};
use super::{App, MenuId, Surface};

impl App {
    /// Computes the fitted rectangle for a space or lens with `view` drawn
    /// between `from` and `to`, using the monitor that best holds the lasso.
    pub(super) fn drawn_rect_for(&self, from: Point, to: Point, view: &SpaceView) -> Rect {
        let normalized = Rect::new(
            from.x.min(to.x),
            from.y.min(to.y),
            (from.x - to.x).abs(),
            (from.y - to.y).abs(),
        );
        let (bounds, dpi) = match find_monitor_for_rect(normalized, &self.monitors) {
            Some(monitor) => (monitor.work, monitor.effective_dpi() as f32 / 96.0),
            None => {
                let center = normalized.center();
                (work_area_at(center), scale_for(monitor_dpi_at(center)))
            }
        };
        let theme = &self.config.theme;
        let full_scale = self.icon_scale(theme) * dpi;
        let item_metrics = match view.icon_px_at(dpi) {
            Some(icon_size) => ItemMetrics {
                icon_size,
                ..ItemMetrics::for_scale(dpi)
            },
            None => ItemMetrics::for_scale(full_scale),
        }
        .on_display(dpi)
        .with_label_font_size(self.item_label_font_size());
        let row = item_metrics.grid_cell_height(theme.label_lines, theme.label_size);
        let (icon, cells) = match fixed_view_cell_width(view.mode, dpi) {
            Some(width) => (dpi, Cells::FixedView(Size::new(width, row))),
            None if view.mode == ViewMode::Icons && view.icon_size.is_some() => {
                let icon_phys = view.icon_px_at(dpi).unwrap_or(1);
                let width = zoomed_icon_cell_width(icon_phys, dpi);
                (dpi, Cells::FixedView(Size::new(width, row)))
            }
            None => (full_scale, Cells::LookColumn(row)),
        };
        let layout = self.base_layout(
            theme,
            self.config.desktop.layout,
            LayoutScale {
                icon,
                title: dpi,
                cells,
            },
        );
        let metrics = ViewMetrics::for_view(view, layout);
        let status_h = if view.status_bar {
            (STATUS_BAR_HEIGHT as f32 * layout.title_height as f32 / DEFAULT_TITLE_HEIGHT as f32)
                .round() as i32
        } else {
            0
        };
        let rule = DrawnSpaceRule {
            bounds,
            snap: layout.snap,
            fit_to_grid: layout.fit_to_grid,
            metrics,
            chrome: layout.title_height + status_h + metrics.header,
            fit_columns: !view.mode.rows_fill_width(),
            min_width: layout.min_space_size().width,
        };
        drawn_space_rect(from, to, rule)
    }

    /// Updates a right-button lasso drag on the taken-over desktop layer.
    pub(super) fn right_lasso_to(&mut self, ui: &mut Ui, surface: Surface, point: Point) -> bool {
        let Some((origin, active)) = self.pointer.right_lasso else {
            return false;
        };
        if surface != Surface::Desktop {
            return false;
        }
        if !active {
            if !right_drag_started(origin, point, drag_threshold()) {
                return true;
            }
            self.pointer.right_lasso = Some((origin, true));
            self.pointer.drag = Drag::Marquee {
                surface: Surface::Desktop,
                origin,
                additive: false,
            };
        }
        self.update_marquee(ui, Surface::Desktop, origin, false, point);
        true
    }

    /// Finishes an active right-button lasso on release and opens the desktop
    /// menu with the lasso entries. Returns false for a plain right click.
    pub(super) fn finish_right_lasso(
        &mut self,
        ui: &mut Ui,
        surface: Surface,
        point: Point,
    ) -> bool {
        let Some((origin, active)) = self.pointer.right_lasso.take() else {
            return false;
        };
        if !active || surface != Surface::Desktop {
            return false;
        }
        self.pointer.drag = Drag::None;
        self.pointer.marquee = None;
        let items = self.selected_desktop_item_paths();
        self.refresh_surface(ui, Surface::Desktop);
        self.show_desktop_menu_with_lasso(ui, point, Some((origin, point, items)));
        true
    }

    /// Paths of the loose desktop items currently selected on the layer.
    fn selected_desktop_item_paths(&self) -> Vec<PathBuf> {
        if self.selection.surface != Some(Surface::Desktop) {
            return Vec::new();
        }
        self.selection
            .items
            .iter()
            .filter_map(|&id| self.config.desktop.layer().item(id))
            .map(|item| item.path.clone())
            .collect()
    }

    /// Opens the lasso menu after a right-drag on Explorer's own desktop
    /// (takeover off, ROADMAP F-69, D27).
    pub(super) fn on_explorer_lasso(
        &mut self,
        ui: &mut Ui,
        from: Point,
        to: Point,
        items: Vec<PathBuf>,
    ) {
        let entries = super::menus::lasso_menu_entries(items.len());
        self.hold_for_menu(ui, true);
        let picked = self.popup_menu(ui, entries, to);
        self.hold_for_menu(ui, false);
        if let Some(choice) = picked {
            self.run_lasso_choice(ui, choice, from, to, items);
        }
    }

    /// Runs a lasso menu choice if `raw` is one of the lasso's entries.
    pub(super) fn run_lasso_choice(
        &mut self,
        ui: &mut Ui,
        raw: u32,
        from: Point,
        to: Point,
        items: Vec<PathBuf>,
    ) -> bool {
        match MenuId::from_id(raw) {
            Some(MenuId::NewSpaceHere) => {
                self.open_drawn_space(ui, from, to);
                true
            }
            Some(MenuId::NewLensHere) => {
                self.open_drawn_lens(ui, from, to);
                true
            }
            Some(MenuId::NewSpaceWithItems) => {
                self.open_drawn_space_with_items(ui, from, to, items);
                true
            }
            _ => false,
        }
    }

    fn open_drawn_space(&mut self, ui: &mut Ui, from: Point, to: Point) -> Option<SpaceId> {
        if self.lock_refuses(ui, LockedAt::Anywhere) {
            return None;
        }
        let id = self.create_drawn_space_only(from, to)?;
        self.finish_new_drawn_space(ui);
        self.app_suggestions.space_made(id);
        self.plan_app_suggestions(ui, id);
        Some(id)
    }

    fn open_drawn_lens(&mut self, ui: &mut Ui, from: Point, to: Point) -> Option<SpaceId> {
        if self.lock_refuses(ui, LockedAt::Anywhere) {
            return None;
        }
        let folder = ui.pick_folder("Choose a folder for the new lens")?;
        if !self.storage.allows_lens(&folder) {
            ui.alert("New lens", &self.storage_refusal());
            return None;
        }
        let view = self.committed_window().new_lens.view.clone();
        let rect = self.drawn_rect_for(from, to, &view);
        let id = self.create_drawn_lens_only(folder, rect)?;
        if !self.spaces_visible() {
            self.set_visible(ui, true);
        }
        self.sync_windows(ui);
        self.pending_new_lenses.insert(id);
        self.sync_watches(ui);
        self.schedule_save(ui);
        Some(id)
    }

    fn open_drawn_space_with_items(
        &mut self,
        ui: &mut Ui,
        from: Point,
        to: Point,
        items: Vec<PathBuf>,
    ) -> Option<SpaceId> {
        if self.lock_refuses(ui, LockedAt::Anywhere) {
            return None;
        }
        let id = self.create_drawn_space_with_paths(from, to, items)?;
        self.finish_new_drawn_space(ui);
        self.refresh_space(ui, id);
        if self.layer_active() {
            self.resync_desktop_layer(ui);
        }
        self.sync_watches(ui);
        self.refresh_tray(ui);
        self.save(ui);
        Some(id)
    }

    fn finish_new_drawn_space(&mut self, ui: &mut Ui) {
        if self.committed_window().new_space_icon == plinth_config::NewSpaceIcon::Automatic {
            self.need_icon_set(ui, plinth_config::default_set());
        }
        if !self.spaces_visible() {
            self.set_visible(ui, true);
        }
        self.sync_windows(ui);
        self.schedule_save(ui);
    }

    /// Creates a space at the drawn rectangle and pins its size in one undo
    /// entry.
    pub(super) fn create_drawn_space_only(&mut self, from: Point, to: Point) -> Option<SpaceId> {
        let view = self.committed_window().new_space_view.clone();
        let rect = self.drawn_rect_for(from, to, &view);
        self.create_drawn_space_at(rect)
    }

    fn create_drawn_space_at(&mut self, rect: Rect) -> Option<SpaceId> {
        self.undo.begin("New space");
        let created = self.create_new_space(rect.origin(), rect.size());
        if let Some(id) = created {
            let _ = self.dispatch(Command::KeepSize { id }, rect.center());
        } else {
            self.undo.cancel();
        }
        self.finish_undo();
        created
    }

    /// Creates a lens at `rect` and pins its size in one undo entry.
    pub(super) fn create_drawn_lens_only(
        &mut self,
        folder: PathBuf,
        rect: Rect,
    ) -> Option<SpaceId> {
        let id = self.config.desktop.next_space_id();
        let command = self.new_lens_command(folder, rect.origin(), rect.size());
        self.undo.begin("New lens");
        let applied = self.dispatch(command, rect.center()).is_applied();
        if applied {
            self.assign_new_space_active_page(id);
            let _ = self.dispatch(Command::KeepSize { id }, rect.center());
        }
        self.finish_undo();
        applied.then_some(id)
    }

    /// Creates a space at the drawn rectangle and adds `paths` using the
    /// normal drop path (ROADMAP D3, D7), all inside a single undo entry.
    pub(super) fn create_drawn_space_with_paths(
        &mut self,
        from: Point,
        to: Point,
        paths: Vec<PathBuf>,
    ) -> Option<SpaceId> {
        let view = self.committed_window().new_space_view.clone();
        let rect = self.drawn_rect_for(from, to, &view);
        let label = match paths.len() {
            0 => "New space".to_owned(),
            1 => "New space with 1 item".to_owned(),
            n => format!("New space with {n} items"),
        };
        self.undo.begin(label);
        let Some(id) = self.create_drawn_space_at(rect) else {
            self.undo.cancel();
            self.finish_undo();
            return None;
        };
        if !paths.is_empty() {
            self.add_to_space(id, rect.center(), paths, DropAction::Move);
        }
        self.finish_undo();
        Some(id)
    }
}

#[cfg(test)]
mod tests {
    use plinth_config::{Config, ConfigStore};
    use plinth_core::ViewMode;

    use super::*;

    fn scratch_app(test: &str) -> (App, PathBuf) {
        let root = std::env::temp_dir().join(format!("plinth-lasso-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let store = ConfigStore::with_path(root.join("plinth.toml"));
        (App::new(Config::new(), store, false), root)
    }

    #[test]
    fn drawn_space_keeps_its_drawn_size_and_undoes_in_one_step() {
        let (mut app, root) = scratch_app("space");
        app.config.desktop.layout.fit_to_grid = false;
        let id = app
            .create_drawn_space_only(Point::new(400, 350), Point::new(100, 100))
            .expect("created");
        let space = app.config.desktop.space(id).unwrap();
        assert!(space.user_sized());
        assert_eq!(space.rect().width, 300);
        assert_eq!(space.rect().height, 250);
        assert_eq!(app.undo.undo_label(), Some("New space"));

        let _ = app.apply_undo();
        assert!(app.config.desktop.space(id).is_none());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn drawn_lens_keeps_its_rect_and_undoes_in_one_step() {
        let (mut app, root) = scratch_app("lens");
        app.config.window.new_lens.view = SpaceView::default().with_mode(ViewMode::Details);
        let folder = root.join("Docs");
        std::fs::create_dir_all(&folder).unwrap();
        let rect = app.drawn_rect_for(
            Point::new(120, 100),
            Point::new(460, 340),
            &app.config.window.new_lens.view.clone(),
        );
        let id = app
            .create_drawn_lens_only(folder.clone(), rect)
            .expect("created");
        let space = app.config.desktop.space(id).unwrap();
        assert!(space.is_lens());
        assert!(space.user_sized());
        assert_eq!(space.rect(), rect);
        assert_eq!(app.undo.undo_label(), Some("New lens"));

        let _ = app.apply_undo();
        assert!(app.config.desktop.space(id).is_none());
        assert!(folder.exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn drawn_space_with_items_moves_shortcuts_and_undoes_atomically() {
        let (mut app, root) = scratch_app("items");
        let desktop = root.join("Desktop");
        std::fs::create_dir_all(&desktop).unwrap();
        let shortcut = desktop.join("App.lnk");
        std::fs::write(&shortcut, "lnk").unwrap();

        let id = app
            .create_drawn_space_with_paths(
                Point::new(80, 80),
                Point::new(380, 280),
                vec![shortcut.clone()],
            )
            .expect("created");
        assert!(!shortcut.exists());
        assert!(app.storage.root().join("App.lnk").exists());
        assert_eq!(app.config.desktop.space(id).unwrap().items().len(), 1);
        assert_eq!(app.undo.undo_label(), Some("New space with 1 item"));

        let _ = app.apply_undo();
        assert!(app.config.desktop.space(id).is_none());
        assert!(shortcut.exists());
        assert!(!app.storage.root().join("App.lnk").exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn drawn_rect_scales_match_explorer_icon_size_by_monitor_dpi() {
        use plinth_core::{MonitorId, MonitorInfo, Preset};
        use plinth_platform::ShellDisplay;

        let (mut app, root) = scratch_app("dpi");
        let work = Rect::new(0, 0, 1920, 1040);
        app.monitors = vec![MonitorInfo {
            id: MonitorId::new("primary"),
            name: "Primary".into(),
            device_name: r"\\.\DISPLAY1".into(),
            rect: Rect::new(0, 0, 1920, 1080),
            work,
            dpi: 144,
            primary: true,
        }];
        app.system.set_shell(ShellDisplay {
            icon_size: Some(48),
            ..ShellDisplay::default()
        });
        let view = SpaceView::default();
        let matched = app.drawn_rect_for(Point::new(100, 100), Point::new(500, 420), &view);

        app.config.theme.preset = Preset::Custom;
        app.config.theme.icon_size = 100;
        let custom = app.drawn_rect_for(Point::new(100, 100), Point::new(500, 420), &view);
        assert_eq!(matched, custom);
        let _ = std::fs::remove_dir_all(&root);
    }
}
