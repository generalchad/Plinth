//! `App` menus: the tray, space, and item context menus.

mod arrange;
mod entries;
mod new_space;
mod space_menu;

use std::path::PathBuf;

use plinth_core::geometry::Point;
use plinth_core::source::{FolderView, lens_title};
use plinth_core::{Command, GridSpec, ItemId, Palette, SortRule, Space, SpaceId, SpaceLook, Theme};
use plinth_platform::{DropAction, ItemMenuChoice, MenuEntry, Ui, work_area_at};

use super::committed::Change;
use super::desktop_lock::LockedAt;
use super::files::ShortcutSource;
use super::{
    App, MenuId, NewShortcut, SWITCH_PAGE_MENU, SpaceColor, Surface, UNDO_HISTORY_MENU,
    icon_size_preset_px,
};
use entries::{
    TrayToggles, column_choice, desktop_menu_entries, details_header_menu, new_shortcut_choice,
    new_shortcut_entries, tray_menu_entries, undo_menu_entries,
};

pub(super) use entries::{GroupTarget, PageTarget, lasso_menu_entries, tray_pages_menu};
pub(super) use new_space::new_space_command;

pub(super) use entries::menu_item;
#[cfg(test)]
pub(super) use entries::snapshots_menu;

impl App {
    /// Opens the context menu for the focused item, or for the current space
    /// when no item is selected, as the Menu key or Shift+F10 does.
    pub(super) fn open_context_menu(&mut self, ui: &mut Ui) {
        let Some(surface) = self.selection.surface else {
            return;
        };
        let Some(at) = self.menu_anchor() else {
            return;
        };
        match self.selection.items.last().copied() {
            Some(item) => self.show_item_menu(ui, surface, item, at),
            None => self.show_surface_menu(ui, surface, at),
        }
    }

    /// The menu for an empty spot of `surface`.
    pub(super) fn show_surface_menu(&mut self, ui: &mut Ui, surface: Surface, at: Point) {
        match surface {
            Surface::Space(id) => self.show_space_menu(ui, id, at),
            Surface::Desktop => self.show_desktop_menu(ui, at),
        }
    }

    /// Where to anchor a keyboard-opened menu: the center of the focused item's
    /// cell, or the current surface's center when no item is selected.
    pub(super) fn menu_anchor(&self) -> Option<Point> {
        let surface = self.selection.surface?;
        let Some(item) = self.selection.items.last().copied() else {
            return Some(self.surface_window_rect(surface)?.center());
        };
        let entry = self.surface_item(surface, item)?;
        let cell = self.surface_cell(surface, entry);
        Some(Point::new(
            cell.x + cell.width / 2,
            cell.y + cell.height / 2,
        ))
    }

    /// A context-menu appearance edit. It changes one value of the space's own
    /// look, starting from what the space shows now (so a space that followed
    /// All spaces changes only that value), and customizes the space. It commits
    /// at once.
    fn edit_space_look(
        &mut self,
        ui: &mut Ui,
        id: SpaceId,
        at: Point,
        edit: impl Fn(&mut SpaceLook, &Palette),
    ) {
        // Not `commit`: a new look needs a restyle and re-flow, not a repaint.
        if self.change_space_look(id, at, edit) {
            self.space_look_changed(ui, id);
        }
    }

    /// The model half of `edit_space_look`. The committed look is edited from
    /// what is committed, so an open settings window's preview stays out of it.
    fn change_space_look(
        &mut self,
        id: SpaceId,
        at: Point,
        edit: impl Fn(&mut SpaceLook, &Palette),
    ) -> bool {
        let (dark, accent) = (self.system.dark(), self.system.accent());
        let edited = |own: Option<&SpaceLook>, theme: &Theme, layout: GridSpec| {
            let global = || SpaceLook::from_global(theme, &layout);
            let mut look = own.cloned().unwrap_or_else(global);
            let palette = look.theme.palette_with_accent(dark, accent);
            edit(&mut look, &palette);
            look
        };
        let config = &self.config;
        let Some(space) = config.desktop.space(id) else {
            return false;
        };
        let look = edited(space.active_look(), &config.theme, config.desktop.layout);
        let change = match self.settings_ui.session() {
            Some(session) => self.choice(id, |saved| {
                let own = saved.look.as_ref().filter(|_| saved.custom);
                saved.look = Some(edited(own, &session.saved_theme, session.saved_layout));
                saved.custom = true;
            }),
            None => Change::Committed,
        };
        let command = Command::SetSpaceLook {
            id,
            custom: true,
            look: Some(look),
        };
        self.dispatch_as(command, at, change).is_applied()
    }

    fn set_space_tint_opacity(&mut self, ui: &mut Ui, id: SpaceId, percent: u8, at: Point) {
        self.edit_space_look(ui, id, at, |look, _| look.theme.tint_opacity = percent);
    }

    fn set_space_icon_size(&mut self, ui: &mut Ui, id: SpaceId, percent: u8, at: Point) {
        self.choose_space_view(ui, id, at, "Change icon size", |view| {
            view.with_icon_size(Some(icon_size_preset_px(percent)))
        });
    }

    /// Picks a custom tint or text color. Custom colors replace both, so
    /// turning them on keeps the other color as it is shown now.
    fn pick_space_color(&mut self, ui: &mut Ui, id: SpaceId, at: Point, which: SpaceColor) {
        let palette = self.palette_for(id);
        let current = match which {
            SpaceColor::Tint => palette.tint.with_alpha(255),
            SpaceColor::Text => palette.title_text,
        };
        let Some(color) = ui.pick_color(current) else {
            return;
        };
        self.edit_space_look(ui, id, at, |look, palette| {
            let theme = &mut look.theme;
            if !theme.custom_colors {
                theme.custom_colors = true;
                theme.tint = palette.tint.with_alpha(255);
                theme.text = palette.title_text;
            }
            match which {
                SpaceColor::Tint => {
                    theme.tint = color.with_alpha(255);
                    theme.tint_from_wallpaper = false;
                }
                SpaceColor::Text => theme.text = color.with_alpha(255),
            }
        });
    }

    /// The menu's "Follow All spaces": the space follows the shared look again.
    /// Its look is kept, so customizing it later restores it.
    fn follow_all_spaces(&mut self, ui: &mut Ui, id: SpaceId, at: Point) {
        let command = Command::CustomizeSpace {
            id,
            on: false,
            seed: SpaceLook::from_global(&self.config.theme, &self.config.desktop.layout),
        };
        let change = self.choice(id, |saved| saved.custom = false);
        // Not `commit`: a new look needs a restyle and re-flow, not a repaint.
        if self.dispatch_as(command, at, change).is_applied() {
            self.space_look_changed(ui, id);
        }
    }

    /// Shows a space's changed look, there and in an open settings window,
    /// and saves it.
    fn space_look_changed(&mut self, ui: &mut Ui, id: SpaceId) {
        self.restyle_space(ui, id);
        self.reflow_space(ui, id);
        self.schedule_save(ui);
        self.refresh_settings(ui);
    }

    /// Applies a Sort by choice (D17). A normal space sorts once and keeps the
    /// rule; a lens keeps the rule and its worker builds its list again, so the
    /// new order applies now rather than at the next change. `change` says
    /// what the choice means to an open settings window.
    pub(super) fn sort_space(
        &mut self,
        ui: &mut Ui,
        id: SpaceId,
        rule: SortRule,
        at: Point,
        change: Change,
    ) {
        let Some(space) = self.config.desktop.space(id) else {
            return;
        };
        if space.is_lens() {
            let mut view = space.view().clone();
            view.sort = rule;
            if self.set_space_view_as(ui, id, view, at, "Sort lens", change) {
                self.sync_watches(ui);
            }
        } else {
            let effects = self.sort_space_items(id, rule, at, change);
            self.run(ui, effects);
            self.refresh_settings(ui);
        }
    }

    pub(super) fn sort_space_items(
        &mut self,
        id: SpaceId,
        rule: SortRule,
        at: Point,
        change: Change,
    ) -> Vec<super::effect::Effect> {
        if let Some(refused) = self.lock_refusal(LockedAt::Space(id)) {
            return refused;
        }
        let command = Command::SortSpace { id, rule };
        self.record_change("Sort space", command, at, Vec::new(), change)
            .1
    }

    pub(super) fn toggle_space_lock(
        &mut self,
        id: SpaceId,
        at: Point,
    ) -> Vec<super::effect::Effect> {
        if let Some(refused) = self.lock_refusal(LockedAt::Space(id)) {
            return refused;
        }
        let label = match self.config.desktop.space(id) {
            Some(space) if space.locked() => "Unlock space",
            _ => "Lock space",
        };
        self.record_effects(label, Command::ToggleLock { id }, at, Vec::new())
    }

    pub(super) fn toggle_spaces_lock(
        &mut self,
        clicked: SpaceId,
        targets: &[SpaceId],
        at: Point,
    ) -> Vec<super::effect::Effect> {
        if targets.len() <= 1 {
            return self.toggle_space_lock(clicked, at);
        }
        if let Some(refused) = self.lock_refusal(LockedAt::Space(clicked)) {
            return refused;
        }
        let Some(target_locked) = self
            .config
            .desktop
            .space(clicked)
            .map(|space| !space.locked())
        else {
            return Vec::new();
        };
        let label = if target_locked {
            "Lock spaces"
        } else {
            "Unlock spaces"
        };
        self.undo.begin(label);
        let mut toggled = Vec::new();
        for &id in targets {
            let needs_toggle = self
                .config
                .desktop
                .space(id)
                .is_some_and(|space| space.locked() != target_locked);
            if needs_toggle && self.dispatch(Command::ToggleLock { id }, at).is_applied() {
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
                super::effect::Effect::Refresh(plinth_core::Touched {
                    spaces: toggled,
                    layer: false,
                }),
                super::effect::Effect::RefreshSettings,
                super::effect::Effect::ScheduleSave,
            ]
        }
    }

    /// Opens the folder lens `id` shows in Explorer. The menu and the Lens
    /// page share this.
    pub(super) fn open_lens_folder(&mut self, ui: &mut Ui, id: SpaceId) {
        if let Some(folder) = self.lens_folder(id) {
            ui.open_path(&folder);
        }
    }

    /// Asks for a new folder for lens `id` and points the lens at it. A folder
    /// Plinth keeps its own files in is refused with a message, as the
    /// startup guard refuses it.
    pub(super) fn change_lens_folder(&mut self, ui: &mut Ui, id: SpaceId, at: Point) {
        if self.lock_refuses(ui, LockedAt::Space(id))
            || self.refuse_if_template_blocked(ui, id, self.config.desktop.is_template_space(id))
        {
            return;
        }
        let Some((view, current)) = self.config.desktop.space(id).and_then(|space| {
            space
                .folder_view()
                .cloned()
                .map(|view| (view, space.title().to_owned()))
        }) else {
            return;
        };
        let Some(folder) =
            ui.pick_folder(&format!("Choose a folder for \u{201C}{current}\u{201D}"))
        else {
            return;
        };
        if !self.storage.allows_lens(&folder) {
            ui.alert("Change folder", &self.storage_refusal());
            return;
        }
        let same_folder = folder == view.path;
        let browsed = self.is_browsed(id);
        let mut next = view;
        next.path = folder.clone();
        let title = lens_title(&next, &current, &self.profile);
        let (applied, effects) = self.set_lens_folder(id, folder.clone(), title, at);
        self.run(ui, effects);
        if applied {
            self.unavailable_lenses.remove(&id);
            self.onedrive_lenses.remove(&id);
            self.pending_new_lenses.remove(&id);
            if same_folder && browsed {
                // The items are the subfolder's, so Change folder… to the
                // lens's own folder returns home as browsing up does.
                self.show_subfolder(ui, id, folder, PathBuf::new());
            } else {
                // Change folder… always returns to the lens's own folder.
                self.forget_browse(id);
                self.sync_watches(ui);
            }
            self.refresh_settings(ui);
        }
    }

    /// The undo-recording half of Change folder…, without a `Ui`.
    pub(super) fn set_lens_folder(
        &mut self,
        id: SpaceId,
        path: PathBuf,
        title: String,
        at: Point,
    ) -> (bool, Vec<super::effect::Effect>) {
        // The committed title keeps its own mode, which the settings window
        // may be previewing another of.
        let change = self.choice(id, |saved| {
            if let Some(folder) = &mut saved.folder {
                folder.path.clone_from(&path);
                saved.title = lens_title(folder, &saved.title, &self.profile);
            }
        });
        let command = Command::SetLensFolder { id, path, title };
        self.record_change("Change folder", command, at, Vec::new(), change)
    }

    /// Replaces lens `id`'s view as one undo entry and has its worker build its
    /// list again, so the hidden-files choice applies now rather than at the
    /// next change.
    fn set_lens_view(&mut self, ui: &mut Ui, id: SpaceId, view: FolderView, at: Point) {
        let (applied, effects) = self.change_lens_view(id, view, at);
        self.run(ui, effects);
        if applied {
            self.sync_watches(ui);
            self.refresh_settings(ui);
        }
    }

    /// The undo-recording half of a lens view change, without a `Ui`.
    pub(super) fn change_lens_view(
        &mut self,
        id: SpaceId,
        view: FolderView,
        at: Point,
    ) -> (bool, Vec<super::effect::Effect>) {
        self.record_outcome(
            "Change lens view",
            Command::SetLensView { id, view },
            at,
            Vec::new(),
        )
    }

    /// The menu for `item`: Explorer's menu for the items a drag from it
    /// would move, as Explorer shows one for its selection (D53), after
    /// Plinth's own entries, which act on `item` and its space.
    pub(super) fn show_item_menu(
        &mut self,
        ui: &mut Ui,
        surface: Surface,
        item: ItemId,
        at: Point,
    ) {
        let paths = self.operand_paths(item);
        if paths.is_empty() {
            return;
        }
        // Removing an item is Explorer's own Delete in the same menu (to the
        // Recycle Bin, as the Delete key does), and taking one back to the
        // desktop is a drag, so Plinth adds its inline Rename, which
        // Explorer leaves out of a menu without a view to rename in, and Fit
        // to contents for the space that holds it (D23).
        let mut entries = vec![menu_item(MenuId::RenameItem, "Rename")];
        if let Surface::Space(id) = surface {
            let can_fit = self.config.desktop.space(id).is_some_and(Space::can_fit);
            entries.push(menu_item(MenuId::Fit, "Fit to contents").enabled(can_fit));
        }
        self.hold_for_menu(ui, true);
        let choice = self.item_menu(ui, &paths, entries, at);
        self.hold_for_menu(ui, false);
        match choice {
            Some(ItemMenuChoice::App(choice)) => match MenuId::from_id(choice) {
                Some(MenuId::RenameItem) => self.begin_item_rename(ui, surface, item),
                Some(MenuId::Fit) => {
                    if let Surface::Space(id) = surface {
                        self.fit_space_to_contents(ui, id);
                    }
                }
                _ => {}
            },
            Some(ItemMenuChoice::Shell) => {
                for path in &paths {
                    self.icons.invalidate(path);
                }
                match surface {
                    Surface::Space(id) => {
                        self.prune_missing(ui, id);
                        self.refresh_space(ui, id);
                    }
                    Surface::Desktop => self.resync_desktop_layer(ui),
                }
            }
            None => {}
        }
    }

    /// The menu for an empty spot of the desktop layer: Plinth's own
    /// entries, then Explorer's desktop background menu, which takeover would
    /// otherwise leave unreachable under the layer.
    fn show_desktop_menu(&mut self, ui: &mut Ui, at: Point) {
        self.show_desktop_menu_with_lasso(ui, at, None);
    }

    /// Opens the desktop layer's menu, replacing "New space" and "New lens…"
    /// with the lasso entries when `lasso` holds `(from, to, selected_items)`.
    pub(super) fn show_desktop_menu_with_lasso(
        &mut self,
        ui: &mut Ui,
        at: Point,
        lasso: Option<(Point, Point, Vec<PathBuf>)>,
    ) {
        let count = lasso.as_ref().map(|(_, _, items)| items.len());
        let entries = desktop_menu_entries(
            self.undo.undo_label(),
            self.undo.redo_label(),
            self.visibility_entry(),
            count,
        );
        match self.desktop_menu(ui, entries, at) {
            Some(ItemMenuChoice::App(choice)) => {
                if let Some((from, to, items)) = lasso
                    && self.run_lasso_choice(ui, choice, from, to, items)
                {
                    return;
                }
                self.run_common_menu(ui, choice, at);
            }
            Some(ItemMenuChoice::Shell) => {
                self.resync_desktop_layer(ui);
                self.watch_explorer_rename(ui);
            }
            None => {}
        }
    }

    /// Explorer's menu for a Details header: a check per column, which shows
    /// or hides it, and "Size all columns to fit". The menu pumps messages, so
    /// the space is looked up again after it.
    pub(super) fn show_details_header_menu(&mut self, ui: &mut Ui, id: SpaceId, at: Point) {
        let Some(space) = self.config.desktop.space(id) else {
            return;
        };
        let entries = details_header_menu(space.view(), self.is_onedrive_lens(id));
        self.hold_for_menu(ui, true);
        let picked = self.popup_menu(ui, entries, at);
        self.hold_for_menu(ui, false);
        let Some(choice) = picked.and_then(MenuId::from_id) else {
            return;
        };
        if choice == MenuId::SizeColumnsToFit {
            self.size_columns_to_fit(ui, id, at);
            return;
        }
        let Some(column) = column_choice(choice) else {
            return;
        };
        let Some(space) = self.config.desktop.space(id) else {
            return;
        };
        let view = space.view().with_column_toggled(column);
        self.set_space_view_labelled(ui, id, view, at, "Choose columns");
    }

    /// Makes new shortcuts in space `id` the way `kind` says: apps checked in
    /// the installed-apps picker, one described in the "Custom shortcut"
    /// dialog, or the items on the clipboard. Cancelling a dialog adds
    /// nothing. The shortcuts are listed at the end of the space; `at` only
    /// picks the monitor whose work area bounds the space.
    pub(super) fn new_shortcut(&mut self, ui: &mut Ui, id: SpaceId, kind: NewShortcut, at: Point) {
        if self.lock_refuses(ui, LockedAt::Space(id))
            || self.refuse_if_template_blocked(
                ui,
                id,
                self.template_items_refuses(Surface::Space(id)),
            )
        {
            return;
        }
        let Some(title) = self
            .config
            .desktop
            .space(id)
            .map(|space| space.title().to_owned())
        else {
            return;
        };
        let sources: Vec<ShortcutSource> = match kind {
            NewShortcut::Apps => ui
                .pick_apps(&format!("Add apps to \u{201C}{title}\u{201D}"))
                .into_iter()
                .map(ShortcutSource::Shell)
                .collect(),
            NewShortcut::Custom => ui
                .custom_shortcut(&format!("New shortcut in \u{201C}{title}\u{201D}"))
                .map(ShortcutSource::Custom)
                .into_iter()
                .collect(),
            NewShortcut::Paste => ui
                .clipboard_shell_items()
                .into_iter()
                .map(ShortcutSource::Shell)
                .collect(),
        };
        if !sources.is_empty() {
            self.add_shortcuts(ui, id, at, sources);
        }
    }

    /// "Add files…" (F-55): picks files in the standard Open dialog and moves
    /// them into lens `id`'s folder through the drop path (ROADMAP D3).
    /// Cancelling adds nothing.
    pub(super) fn add_files(&mut self, ui: &mut Ui, id: SpaceId, at: Point) {
        if self.lock_refuses(ui, LockedAt::Space(id)) {
            return;
        }
        let Some(title) = self
            .config
            .desktop
            .space(id)
            .map(|space| space.title().to_owned())
        else {
            return;
        };
        let paths = ui.pick_files(&format!("Add files to \u{201C}{title}\u{201D}"), &[]);
        if !paths.is_empty() {
            self.add_dropped(ui, id, at, paths, DropAction::Move);
        }
    }

    /// Shows the "New shortcut" choices at `at` (the settings window's +
    /// tile) and makes the chosen kind of shortcut in space `id`.
    pub(super) fn offer_new_shortcut(&mut self, ui: &mut Ui, id: SpaceId, at: Point) {
        if self.lock_refuses(ui, LockedAt::Space(id))
            || self.refuse_if_template_blocked(
                ui,
                id,
                self.template_items_refuses(Surface::Space(id)),
            )
        {
            return;
        }
        let can_paste = !ui.clipboard_shell_items().is_empty();
        let choice = self
            .popup_menu(ui, new_shortcut_entries(can_paste), at)
            .and_then(MenuId::from_id)
            .and_then(new_shortcut_choice);
        if let Some(kind) = choice {
            let near = self.space_center(id);
            self.new_shortcut(ui, id, kind, near);
        }
    }

    pub(super) fn show_tray_menu(&mut self, ui: &mut Ui, at: Point) {
        self.refresh_monitors();
        let (pages_menu, page_ids) = self.tray_pages_menu_at(at);
        let entries = tray_menu_entries(
            self.undo_entries(),
            self.debug.is_some(),
            TrayToggles {
                visibility: self.visibility_entry(),
                quick_hide: self.quick_hide_entry(),
                peek: self.peek_entry(),
                privacy: self.privacy_entry(),
                lock: self.desktop_lock_entry(),
                pause_takeover: self.pause_takeover_entry(),
            },
            self.arrange_menu_entry(),
            pages_menu,
            self.update.ready_version(),
        );
        let Some(choice) = self.popup_menu(ui, entries, at) else {
            return;
        };
        if let Some(index) = SWITCH_PAGE_MENU.index(choice) {
            if let Some(&page_id) = page_ids.get(index) {
                self.switch_page(ui, page_id);
            }
            return;
        }
        if let Some(choice) = MenuId::from_id(choice) {
            match choice {
                MenuId::Debug => return self.open_debug(ui),
                MenuId::GlobalPrivacy => return self.toggle_global_privacy(ui),
                MenuId::LockDesktop => return self.toggle_desktop_lock(ui),
                MenuId::PauseTakeover => return self.toggle_pause_takeover(ui),
                MenuId::CheckUpdates => return self.start_update_check(ui, true),
                MenuId::InstallUpdate => return self.install_ready_update(ui),
                MenuId::ExportSnapshot => return self.export_snapshot(ui, false),
                MenuId::ExportFullBackup => return self.export_snapshot(ui, true),
                MenuId::RestoreSnapshot => return self.restore_snapshot(ui),
                MenuId::NextDesktopPage => return self.step_page_at(ui, at, 1),
                MenuId::PrevDesktopPage => return self.step_page_at(ui, at, -1),
                MenuId::ShowPageBar => return self.show_page_bar_at(ui, at),
                MenuId::ManagePages => {
                    return self.open_app_settings_page(ui, crate::settings::Page::Pages);
                }
                _ => {}
            }
        }
        self.run_common_menu(ui, choice, work_area_at(at).center());
    }

    pub(super) fn undo_entries(&self) -> [MenuEntry; 2] {
        undo_menu_entries(self.undo.undo_labels(), self.undo.redo_label())
    }

    /// Returns whether this was a shared choice, before a menu tries its own.
    fn run_common_menu(&mut self, ui: &mut Ui, raw: u32, at: Point) -> bool {
        if let Some(index) = UNDO_HISTORY_MENU.index(raw) {
            self.undo_through(ui, index);
            return true;
        }
        let Some(choice) = MenuId::from_id(raw) else {
            return false;
        };
        match choice {
            MenuId::Undo => self.undo(ui),
            MenuId::Redo => self.redo(ui),
            MenuId::NewSpace => {
                self.create_space(ui, at);
            }
            MenuId::NewLens => {
                self.create_lens(ui, at);
            }
            MenuId::NewCollection => self.new_collection(ui, at),
            MenuId::OrganizeDesktop => self.organize_desktop(ui, at),
            MenuId::Settings => self.open_settings(ui),
            MenuId::ToggleVisible => self.set_visible(ui, !self.spaces_visible()),
            MenuId::QuickHide => self.toggle_quick_hide(ui),
            MenuId::Peek => self.toggle_peek(ui),
            MenuId::SnapAllSpaces => self.snap_all_spaces_to_grid(ui, at),
            MenuId::AutoArrangeAll => self.auto_arrange_all_spaces(ui),
            MenuId::FoldAllSpaces => self.fold_all_spaces(ui, true),
            MenuId::UnfoldAllSpaces => self.fold_all_spaces(ui, false),
            MenuId::Overview => self.toggle_overview(ui),
            MenuId::Exit => self.exit(ui),
            _ => return false,
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures;

    use plinth_config::{Config, ConfigStore};
    use plinth_core::Rect;

    #[test]
    fn keyboard_menu_anchor_follows_the_focus() {
        let store = ConfigStore::with_path("C:/nowhere/plinth.toml");
        let mut app = App::new(Config::new(), store, false);
        let id =
            fixtures::create_space(&mut app.config.desktop, "S", Rect::new(100, 100, 240, 200));
        let item = fixtures::add_item(&mut app.config.desktop, id, "C:/missing/a.txt");
        app.selection.surface = Some(Surface::Space(id));

        let (rect, content, position) = {
            let space = app.config.desktop.space(id).unwrap();
            let position = space.item(item).unwrap().position;
            (space.rect(), space.content_rect(), position)
        };
        // The cell the space draws the item in, not the stored base grid.
        let layout = app.layout_for(id);

        app.selection.items.clear();
        assert_eq!(app.menu_anchor(), Some(rect.center()));

        app.selection.items = vec![item];
        assert_eq!(
            app.menu_anchor(),
            Some(Point::new(
                content.x + position.x + layout.cell_width / 2,
                content.y + position.y + layout.cell_height / 2,
            ))
        );
    }

    #[test]
    fn undo_menu_entries_name_the_top_action_and_grey_when_empty() {
        let store = ConfigStore::with_path("C:/nowhere/plinth.toml");
        let mut app = App::new(Config::new(), store, false);
        let id =
            fixtures::create_space(&mut app.config.desktop, "S", Rect::new(100, 100, 240, 200));
        assert_eq!(
            app.undo_entries(),
            [
                menu_item(MenuId::Undo, "Undo").enabled(false),
                menu_item(MenuId::Redo, "Redo").enabled(false),
            ]
        );

        app.commit_title(
            id,
            Command::RenameSpace {
                id,
                title: "Work".to_string(),
            },
        );
        assert_eq!(
            app.undo_entries(),
            [
                menu_item(MenuId::Undo, "Undo Rename space"),
                menu_item(MenuId::Redo, "Redo").enabled(false),
            ]
        );

        app.apply_undo();
        assert_eq!(
            app.undo_entries(),
            [
                menu_item(MenuId::Undo, "Undo").enabled(false),
                menu_item(MenuId::Redo, "Redo Rename space"),
            ]
        );
    }

    #[test]
    fn a_menu_look_edit_changes_only_its_value() {
        use plinth_core::typography::{Font, Role, Typography};

        let store = ConfigStore::with_path("C:/nowhere/plinth.toml");
        let mut app = App::new(Config::new(), store, false);
        let id = fixtures::create_space(&mut app.config.desktop, "Work", Rect::new(0, 0, 240, 200));
        let at = Point::new(10, 10);
        // A theme for one space can bring its own fonts.
        let mut typography = Typography::new();
        typography.set(Role::SpaceTitle, Font::new("Tahoma", 11.0, 700));
        let own = SpaceLook {
            gap: 14,
            title_height: 26,
            typography: Some(typography),
            ..SpaceLook::default()
        };
        let command = Command::SetSpaceLook {
            id,
            custom: true,
            look: Some(own.clone()),
        };
        fixtures::apply(&mut app.config.desktop, command);

        assert!(app.change_space_look(id, at, |look, _| look.theme.tint_opacity = 40));
        let mut expected = own;
        expected.theme.tint_opacity = 40;
        let space = app.config.desktop.space(id).unwrap();
        assert_eq!(space.active_look(), Some(&expected));
    }

    #[test]
    fn icon_size_preset_updates_space_view_without_detaching_look() {
        let store = ConfigStore::with_path("C:/nowhere/plinth.toml");
        let mut app = App::new(Config::new(), store, false);
        let id = fixtures::create_space(&mut app.config.desktop, "Work", Rect::new(0, 0, 240, 200));
        let at = Point::new(10, 10);

        let view = app
            .config
            .desktop
            .space(id)
            .unwrap()
            .view()
            .with_icon_size(Some(icon_size_preset_px(150)));
        let (applied, _) = app.change_view(id, view, at, "Change icon size");
        assert!(applied);
        let space = app.config.desktop.space(id).unwrap();
        assert!(!space.custom(), "SpaceLook stays attached to All spaces");
        assert_eq!(space.view().mode, plinth_core::ViewMode::Icons);
        assert_eq!(space.view().icon_size, Some(72));
    }
}
