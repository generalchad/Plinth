//! Layout and managed-store snapshots in `App` (ROADMAP F-20, D39):
//! exporting manual snapshots and full backups (layout + store manifest +
//! settings), restoring snapshots non-destructively inside a single undo
//! entry, and creating rolling automatic safety snapshots before bulk
//! operations (keeping the newest 10).

use std::collections::HashSet;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use plinth_config::{ConfigError, PackKind, SettingsBackup, SnapshotFile};
use plinth_core::{Command, LayoutDiff, ManifestValidation, SpaceId};
use plinth_platform::{IconUser, Ui};

use crate::settings::{self, Restore};

use super::App;
use super::Surface;
use super::committed::Change;
use super::desktop_lock::LockedAt;
use super::drag::Drag;
use super::space_icons::SpaceIcons;

const SNAPSHOT_SAVE_FILTER: &[(&str, &str)] = &[("Plinth snapshot", "*.plinth-snapshot.toml")];
const SNAPSHOT_OPEN_FILTER: &[(&str, &str)] = &[(
    "Plinth snapshot",
    "*.plinth-snapshot.toml;*.deskspace-snapshot.toml",
)];
const MAX_REPORTED_MISSING: usize = 10;

/// Summary of a completed layout restore.
#[derive(Debug, Clone, PartialEq, Eq)]
struct RestoredLayout {
    omitted_items: usize,
    removed_spaces: usize,
    restored_spaces: usize,
}

fn now_unix_millis() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis())
}

fn now_unix_secs() -> u64 {
    (now_unix_millis() / 1_000) as u64
}

fn missing_keys(validation: &ManifestValidation) -> HashSet<String> {
    validation
        .missing
        .iter()
        .map(|name| name.to_lowercase())
        .collect()
}

/// Builds the confirmation message shown before restoring a snapshot.
fn restore_confirmation_text(
    name: &str,
    diff: &LayoutDiff,
    validation: &ManifestValidation,
    has_settings: bool,
) -> String {
    let mut lines = vec![format!("Restore layout snapshot \u{201C}{name}\u{201D}?")];
    let mut summary = Vec::new();
    if !diff.added.is_empty() {
        summary.push(format!("{} added", diff.added.len()));
    }
    if !diff.changed.is_empty() {
        summary.push(format!("{} changed", diff.changed.len()));
    }
    if !diff.removed.is_empty() {
        summary.push(format!("{} removed", diff.removed.len()));
    }
    if diff.grid_changed {
        summary.push("grid updated".to_owned());
    }
    if diff.pages_changed {
        summary.push("pages updated".to_owned());
    }
    if summary.is_empty() {
        lines.push("No layout differences from the current desktop.".to_owned());
    } else {
        lines.push(format!("Spaces: {}.", summary.join(", ")));
    }
    if has_settings {
        lines.push(
            "This full backup also includes Plinth settings; they will be applied or staged if Settings is open."
                .to_owned(),
        );
    }
    if !validation.missing.is_empty() {
        lines.push(missing_items_report(&validation.missing));
    }
    lines.push(
        "No user files are deleted or overwritten. Plinth saves an automatic safety snapshot first."
            .to_owned(),
    );
    lines.join("\n\n")
}

/// Formats up to `MAX_REPORTED_MISSING` missing stored file names.
fn missing_items_report(missing: &[String]) -> String {
    let shown: Vec<String> = missing
        .iter()
        .take(MAX_REPORTED_MISSING)
        .map(|name| format!("\u{2022} {name}"))
        .collect();
    let mut text = format!(
        "{} stored {} missing and will be omitted from restored spaces:\n{}",
        missing.len(),
        if missing.len() == 1 {
            "file is"
        } else {
            "files are"
        },
        shown.join("\n")
    );
    if missing.len() > MAX_REPORTED_MISSING {
        text.push_str(&format!(
            "\n\u{2022} \u{2026}and {} more",
            missing.len() - MAX_REPORTED_MISSING
        ));
    }
    text
}

impl App {
    /// Captures the committed desktop layout and managed-store manifest
    /// without including live Settings previews. When `full_backup` is true,
    /// attaches the current settings (including in-progress Settings edits
    /// when the window is open, matching `export_settings`).
    pub(super) fn capture_snapshot(&mut self, name: &str, full_backup: bool) -> SnapshotFile {
        let storage = self.storage.clone();
        let created_at = now_unix_secs();
        let snapshot = self.with_committed_config(|_, config| {
            SnapshotFile::new(name, &config.desktop, created_at, |path| {
                storage.stored_file_name(path)
            })
        });
        if !full_backup {
            return snapshot;
        }
        let mut with_settings = snapshot;
        with_settings.settings = Some(match self.settings_ui.session_mut() {
            Some(session) => settings::backup_to_export(&self.config, session, name),
            None => SettingsBackup::new(name, &self.config),
        });
        with_settings
    }

    /// Saves an automatic safety snapshot into the snapshots folder with
    /// rolling retention (`AUTO_RETENTION_LIMIT` newest kept).
    pub(super) fn take_automatic_snapshot(&mut self, reason: &str) -> Result<PathBuf, ConfigError> {
        let dir = self.store.ensure_pack_dir(PackKind::Snapshot)?;
        let mut snapshot = self.capture_snapshot(reason, false);
        snapshot.reason = Some(reason.to_owned());
        let path = snapshot.save_automatic(&dir, now_unix_millis())?;
        tracing::info!(
            path = %path.display(),
            reason,
            "saved automatic safety snapshot"
        );
        Ok(path)
    }

    /// Prompts for a save location and writes a layout snapshot (or full
    /// backup when `full_backup` is true).
    pub(super) fn export_snapshot(&mut self, ui: &mut Ui, full_backup: bool) {
        let dir = self.pack_dialog_dir(PackKind::Snapshot);
        let (title, default_name) = if full_backup {
            ("Export full backup", "backup.plinth-snapshot.toml")
        } else {
            ("Export snapshot", "snapshot.plinth-snapshot.toml")
        };
        let Some(chosen) =
            ui.pick_save_path(title, default_name, SNAPSHOT_SAVE_FILTER, dir.as_deref())
        else {
            return;
        };
        let path = PackKind::Snapshot.with_extension(&chosen);
        if path != chosen
            && path.exists()
            && !ui.confirm(
                "Replace snapshot file",
                &format!("{} already exists.\n\nReplace it?", path.display()),
            )
        {
            return;
        }
        let name = PackKind::Snapshot.name_from_path(&path);
        let snapshot = self.capture_snapshot(&name, full_backup);
        match snapshot.save(&path) {
            Ok(()) => tracing::info!(path = %path.display(), full_backup, "exported snapshot"),
            Err(error) => ui.alert("Plinth could not export the snapshot", &error.to_string()),
        }
    }

    /// Prompts for a snapshot file, validates it against the managed store,
    /// confirms with the user, saves an automatic safety snapshot, restores
    /// the layout inside a single undo entry, and applies or stages any
    /// embedded settings backup.
    pub(super) fn restore_snapshot(&mut self, ui: &mut Ui) {
        if self.lock_refuses(ui, LockedAt::Anywhere) {
            return;
        }
        let dir = self.pack_dialog_dir(PackKind::Snapshot);
        let Some(path) = ui.pick_file("Restore snapshot", SNAPSHOT_OPEN_FILTER, dir.as_deref())
        else {
            return;
        };
        let snapshot = match SnapshotFile::load(&path) {
            Ok(snapshot) => snapshot,
            Err(error) => {
                ui.alert("Plinth could not load the snapshot", &error.to_string());
                return;
            }
        };
        // Dialogs pump messages; re-check the desktop lock.
        if self.lock_refuses(ui, LockedAt::Anywhere) {
            return;
        }
        let current = self.capture_snapshot("", false);
        let diff = current.layout.diff(&snapshot.layout);
        let initial_validation = snapshot.validate_store_dir(self.storage.root());
        let question = restore_confirmation_text(
            &snapshot.header.name,
            &diff,
            &initial_validation,
            snapshot.settings.is_some(),
        );
        if !ui.confirm("Restore snapshot", &question) {
            return;
        }
        // Confirmation pumps messages; re-check the desktop lock.
        if self.lock_refuses(ui, LockedAt::Anywhere) {
            return;
        }
        if let Err(error) = self.take_automatic_snapshot("restore snapshot") {
            tracing::warn!(%error, "could not save automatic snapshot before restore");
        }
        self.cancel_snapshot_transient_ui(ui);
        // Re-validate after confirmation and the safety snapshot so the
        // applied layout matches what is on disk right now.
        let validation = snapshot.validate_store_dir(self.storage.root());
        let missing_changed = missing_keys(&initial_validation) != missing_keys(&validation);
        let restored = match self.apply_snapshot_layout(&snapshot, &validation) {
            Ok(restored) => restored,
            Err(message) => {
                ui.alert("Plinth could not restore the snapshot", message);
                return;
            }
        };
        let mut saved = false;
        if let Some(settings_backup) = snapshot.settings.as_ref() {
            if self.settings_ui.is_open() {
                self.stage_settings(ui, settings_backup, Restore::Import);
            } else {
                // Apply before saving so `back_up_store` captures the
                // pre-restore configuration file on disk.
                saved = self.apply_settings_backup_without_window(ui, settings_backup);
            }
        }
        if !saved {
            self.save(ui);
        }
        self.sync_windows(ui);
        self.restyle_all(ui);
        self.sync_quick_hide_visibility(ui);
        self.arm_fold_timer(ui, std::time::Instant::now());
        self.sync_watches(ui);
        self.request_item_facts();
        for spec in SpaceIcons::sets_in_use(self.config.desktop.spaces()) {
            self.need_icon_set(ui, spec);
        }
        self.refresh_tray(ui);
        self.refresh_settings(ui);
        tracing::info!(
            path = %path.display(),
            removed_spaces = restored.removed_spaces,
            restored_spaces = restored.restored_spaces,
            omitted_items = restored.omitted_items,
            "restored snapshot"
        );
        if missing_changed && !validation.missing.is_empty() {
            ui.alert(
                "Some stored files changed during restore",
                &missing_items_report(&validation.missing),
            );
        }
    }

    fn cancel_snapshot_transient_ui(&mut self, ui: &mut Ui) {
        self.cancel_edit(ui);
        self.pointer.drag = Drag::None;
        self.selection.clear();
    }

    /// Applies `snapshot`'s layout inside a single `"Restore snapshot"` undo
    /// entry, reflowing only spaces that had missing stored items omitted so
    /// the undo entry stays consistent.
    fn apply_snapshot_layout(
        &mut self,
        snapshot: &SnapshotFile,
        validation: &ManifestValidation,
    ) -> Result<RestoredLayout, &'static str> {
        if self.config.desktop.is_locked() {
            return Err("The desktop is locked.");
        }
        let storage = self.storage.clone();
        let prepared = snapshot.layout.prepare_restore(
            &self.config.desktop,
            &snapshot.manifest,
            validation,
            storage.root(),
            |path| storage.stored_file_name(path),
        );
        let removed_spaces: Vec<SpaceId> = prepared
            .spaces
            .iter()
            .filter_map(|(id, state)| state.is_none().then_some(*id))
            .collect();
        let restored_spaces = prepared
            .spaces
            .iter()
            .filter(|(_, state)| state.is_some())
            .count();

        self.undo.begin("Restore snapshot");
        let outcome = self.dispatch_as(
            Command::RestoreSpaces {
                spaces: prepared.spaces,
            },
            plinth_core::geometry::Point::new(0, 0),
            Change::Restored,
        );
        if !outcome.is_applied() {
            self.undo.cancel();
            return Err("The snapshot layout could not be applied to the desktop.");
        }
        let _ = self.dispatch_as(
            Command::RestorePages {
                pages: snapshot.layout.pages.clone(),
            },
            plinth_core::geometry::Point::new(0, 0),
            Change::Restored,
        );
        self.config.desktop.layout = snapshot.layout.layout;
        if snapshot.settings.is_none()
            && let Some(session) = self.settings_ui.session_mut()
        {
            session.saved_layout = snapshot.layout.layout;
        }
        for &id in &prepared.affected_spaces {
            let near = self.space_center(id);
            let _ = self.dispatch_as(Command::Reflow { id }, near, Change::Committed);
        }
        self.finish_undo();

        for &id in &removed_spaces {
            if self.selection.surface == Some(Surface::Space(id)) {
                self.selection.clear();
            }
            if self.zoom_target == Some(Surface::Space(id)) {
                self.zoom_target = None;
            }
            self.pointer.clear_hover_on(Surface::Space(id));
            self.view_cache.forget(id);
            self.filter.remove(id);
            self.icons.forget_user(IconUser::Space(id.0));
            self.desktop_lock.forget(id);
        }
        Ok(RestoredLayout {
            omitted_items: prepared.omitted_items,
            removed_spaces: removed_spaces.len(),
            restored_spaces,
        })
    }

    /// Applies an embedded settings backup while the Settings window is closed,
    /// keeping Start with Windows and Take over the desktop as saved (D50).
    fn apply_settings_backup_without_window(
        &mut self,
        ui: &mut Ui,
        backup: &SettingsBackup,
    ) -> bool {
        self.apply_without_window(ui, |app, ui| {
            if let Some(session) = app.settings_ui.session_mut() {
                settings::stage_script_import(&mut app.config, session, backup);
            }
            app.run(ui, vec![super::effect::Effect::SyncUiLook]);
        })
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use plinth_config::{AUTO_RETENTION_LIMIT, Config, ConfigStore};
    use plinth_core::{Backdrop, Command, Rect, SpaceId};

    use super::*;
    use crate::app::settings_session::FakeApplyHost;
    use crate::fixtures;
    use crate::settings::Session;

    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir()
                .join(format!("plinth-snapshot-app-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn test_app(root: &Path) -> App {
        let store = ConfigStore::with_path(root.join("plinth.toml"));
        App::new(Config::new(), store, false)
    }

    #[test]
    fn capture_snapshot_excludes_open_settings_space_previews() {
        let scratch = Scratch::new("capture-isolation");
        let mut app = test_app(&scratch.0);
        let id = fixtures::create_space(&mut app.config.desktop, "Work", Rect::new(0, 0, 240, 160));
        let committed_layout = app.config.desktop.layout;
        let session = Session::new(&app.config);
        app.config.theme.backdrop = Backdrop::Solid;
        app.config.desktop.layout.gap = committed_layout.gap + 10;
        app.settings_ui.set_windowless(Some(session));

        let snap = app.capture_snapshot("Safe", false);
        assert_eq!(snap.layout.spaces.len(), 1);
        assert_eq!(snap.layout.spaces[0].id, id);
        assert_eq!(snap.layout.layout, committed_layout);
        assert!(snap.settings.is_none());

        let full = app.capture_snapshot("Full", true);
        assert_eq!(
            full.settings.as_ref().unwrap().theme.backdrop,
            Backdrop::Solid
        );
    }

    #[test]
    fn automatic_snapshots_keep_the_newest_ten() {
        let scratch = Scratch::new("auto-retention");
        let mut app = test_app(&scratch.0);
        for i in 0..13 {
            let path = app
                .take_automatic_snapshot(&format!("op {i}"))
                .expect("save auto snapshot");
            assert!(path.exists());
        }
        let dir = app.store.pack_dir(PackKind::Snapshot);
        let remaining = SnapshotFile::list(&dir);
        assert_eq!(remaining.len(), AUTO_RETENTION_LIMIT);
    }

    #[test]
    fn apply_snapshot_layout_supports_undo_and_redo() {
        let scratch = Scratch::new("undo-redo");
        let mut app = test_app(&scratch.0);
        let a = fixtures::create_space(&mut app.config.desktop, "Alpha", Rect::new(0, 0, 240, 160));
        let snap = app.capture_snapshot("Before", false);

        // Mutate desktop by creating a second space.
        let b =
            fixtures::create_space(&mut app.config.desktop, "Beta", Rect::new(300, 0, 240, 160));
        assert_eq!(app.config.desktop.spaces().len(), 2);

        let validation = snap.validate_store_dir(app.storage.root());
        let restored = app.apply_snapshot_layout(&snap, &validation).unwrap();
        assert_eq!(restored.removed_spaces, 1);
        assert_eq!(restored.restored_spaces, 1);
        assert_eq!(app.config.desktop.spaces().len(), 1);
        assert!(app.config.desktop.space(a).is_some());
        assert!(app.config.desktop.space(b).is_none());
        assert_eq!(app.undo.undo_label(), Some("Restore snapshot"));

        // Undo brings Beta back.
        assert!(matches!(
            app.apply_undo(),
            crate::app::undo::StepOutcome::Applied { .. }
        ));
        assert_eq!(app.config.desktop.spaces().len(), 2);
        assert!(app.config.desktop.space(b).is_some());

        // Redo restores the snapshot again.
        assert!(matches!(
            app.apply_redo(),
            crate::app::undo::StepOutcome::Applied { .. }
        ));
        assert_eq!(app.config.desktop.spaces().len(), 1);
        assert!(app.config.desktop.space(b).is_none());
    }

    #[test]
    fn restore_omits_missing_store_files_without_touching_disk() {
        let scratch = Scratch::new("missing-store");
        let store_dir = scratch.0.join("storage");
        std::fs::create_dir_all(&store_dir).unwrap();
        let present = store_dir.join("present.txt");
        let missing = store_dir.join("gone.txt");
        let extra = store_dir.join("extra.txt");
        std::fs::write(&present, "keep").unwrap();
        std::fs::write(&missing, "soon gone").unwrap();
        std::fs::write(&extra, "untouched").unwrap();

        let mut app = test_app(&scratch.0);
        app.storage = crate::storage::ItemStore::new(&store_dir);
        let id =
            fixtures::create_space(&mut app.config.desktop, "Files", Rect::new(0, 0, 300, 200));
        fixtures::add_item(&mut app.config.desktop, id, present.to_str().unwrap());
        fixtures::add_item(&mut app.config.desktop, id, missing.to_str().unwrap());
        let snap = app.capture_snapshot("Files", false);
        assert_eq!(snap.manifest.entries.len(), 2);

        // Remove `gone.txt` on disk before restore.
        std::fs::remove_file(&missing).unwrap();
        let validation = snap.validate_store_dir(app.storage.root());
        assert_eq!(validation.missing, ["gone.txt"]);

        let restored = app.apply_snapshot_layout(&snap, &validation).unwrap();
        assert_eq!(restored.omitted_items, 1);
        assert_eq!(app.config.desktop.space(id).unwrap().items().len(), 1);
        assert_eq!(std::fs::read_to_string(&present).unwrap(), "keep");
        assert_eq!(std::fs::read_to_string(&extra).unwrap(), "untouched");
    }

    #[test]
    fn restore_remaps_items_above_desktop_layer_ids() {
        let scratch = Scratch::new("layer-remap");
        let mut app = test_app(&scratch.0);
        let id = fixtures::create_space(&mut app.config.desktop, "Work", Rect::new(0, 0, 240, 160));
        fixtures::add_item(&mut app.config.desktop, id, "C:/outside/doc.txt");
        assert!(
            app.config
                .desktop
                .apply(
                    Command::SyncDesktop {
                        items: vec![plinth_core::Item::new(
                            plinth_core::ItemId(0),
                            PathBuf::from("C:/outside/loose.txt"),
                            plinth_core::ItemFacts::default(),
                        )],
                    },
                    Rect::new(0, 0, 1920, 1080),
                )
                .is_applied()
        );
        let layer_item = app.config.desktop.layer().items()[0].id;
        let snap = app.capture_snapshot("Layer", false);

        let validation = snap.validate_store_dir(app.storage.root());
        let restored = app.apply_snapshot_layout(&snap, &validation).unwrap();
        assert_eq!(restored.restored_spaces, 1);
        let restored_item = app.config.desktop.space(id).unwrap().items()[0].id;
        assert_ne!(restored_item, layer_item);
        assert!(app.config.desktop.layer().item(layer_item).is_some());
    }

    #[test]
    fn restore_confirmation_lists_diffs_settings_and_missing_files() {
        let diff = LayoutDiff {
            grid_changed: true,
            pages_changed: false,
            added: vec![SpaceId(1)],
            removed: vec![SpaceId(2), SpaceId(3)],
            changed: vec![SpaceId(4)],
        };
        let validation = ManifestValidation {
            missing: (0..12).map(|i| format!("file-{i}.lnk")).collect(),
            ..ManifestValidation::default()
        };
        let text = restore_confirmation_text("Office", &diff, &validation, true);
        assert!(text.contains("Office"));
        assert!(text.contains("1 added"));
        assert!(text.contains("1 changed"));
        assert!(text.contains("2 removed"));
        assert!(text.contains("grid updated"));
        assert!(text.contains("full backup"));
        assert!(text.contains("12 stored files are missing"));
        assert!(text.contains("and 2 more"));
    }

    #[test]
    fn full_backup_without_window_keeps_system_settings() {
        let scratch = Scratch::new("full-backup-windowless");
        let mut app = test_app(&scratch.0);
        app.config.window.start_with_windows = false;
        app.config.window.take_over_desktop = false;

        let mut source = Config::new();
        source.theme.backdrop = Backdrop::Solid;
        source.window.start_with_windows = true;
        source.window.take_over_desktop = true;
        let backup = SettingsBackup::new("Imported", &source);

        let mut host = FakeApplyHost::default();
        let applied = app.apply_without_window_with(
            &mut host,
            |app, _| {
                if let Some(session) = app.settings_ui.session_mut() {
                    settings::stage_script_import(&mut app.config, session, &backup);
                }
            },
            |_, _| Ok(()),
            |_, _| Ok(()),
            |_, _, _| {},
            |_, _| {},
        );
        assert!(applied);
        assert_eq!(app.config.theme.backdrop, Backdrop::Solid);
        assert!(!app.config.window.start_with_windows);
        assert!(!app.config.window.take_over_desktop);
        assert!(host.confirms.is_empty());
    }

    #[test]
    fn open_settings_session_reverts_cleanly_after_snapshot_settings_stage() {
        let scratch = Scratch::new("open-settings-revert");
        let mut app = test_app(&scratch.0);
        app.config.theme.backdrop = Backdrop::Acrylic;
        let session = Session::new(&app.config);
        app.settings_ui.set_windowless(Some(session));

        let mut other = Config::new();
        other.theme.backdrop = Backdrop::Solid;
        let backup = SettingsBackup::new("Solid", &other);
        if let Some(session) = app.settings_ui.session_mut() {
            settings::stage_backup(&mut app.config, session, &backup, Restore::Import);
        }
        assert_eq!(app.config.theme.backdrop, Backdrop::Solid);

        let _ = app.revert_settings();
        assert_eq!(app.config.theme.backdrop, Backdrop::Acrylic);
    }

    #[test]
    fn locked_desktop_refuses_restore_spaces_command() {
        let scratch = Scratch::new("locked-refusal");
        let mut app = test_app(&scratch.0);
        let id = fixtures::create_space(&mut app.config.desktop, "A", Rect::new(0, 0, 240, 160));
        let empty = SnapshotFile::new("Empty", &plinth_core::Desktop::new(), 0, |_| None);
        assert!(
            app.config
                .desktop
                .apply(
                    Command::SetDesktopLocked { on: true },
                    Rect::new(0, 0, 1920, 1080)
                )
                .is_applied()
        );
        assert!(app.config.desktop.is_locked());
        let validation = empty.validate_store_dir(app.storage.root());
        assert!(app.apply_snapshot_layout(&empty, &validation).is_err());
        assert!(app.config.desktop.space(id).is_some());
    }

    #[test]
    fn snapshot_restore_undo_and_redo_preserve_desktop_pages() {
        let scratch = Scratch::new("pages-round-trip");
        let mut app = test_app(&scratch.0);
        let mon = plinth_core::MonitorId::new("mon-a");
        let bounds = Rect::new(0, 0, 1920, 1080);
        for name in ["Work", "Gaming"] {
            assert!(
                app.config
                    .desktop
                    .apply(
                        Command::CreatePage {
                            monitor: Some(mon.clone()),
                            name: name.into(),
                        },
                        bounds
                    )
                    .is_applied()
            );
        }
        let gaming = app.config.desktop.pages()[1].id;
        assert!(
            app.config
                .desktop
                .apply(Command::SwitchPage { id: gaming }, bounds)
                .is_applied()
        );
        let snapshot = app.capture_snapshot("WithPages", false);
        assert_eq!(snapshot.layout.pages.len(), 2);

        // Mutate pages after capture: rename and add a third.
        assert!(
            app.config
                .desktop
                .apply(
                    Command::CreatePage {
                        monitor: Some(mon.clone()),
                        name: "Media".into(),
                    },
                    bounds
                )
                .is_applied()
        );
        assert!(
            app.config
                .desktop
                .apply(
                    Command::RenamePage {
                        id: gaming,
                        name: "Play".into(),
                    },
                    bounds
                )
                .is_applied()
        );
        assert_eq!(app.config.desktop.pages().len(), 3);

        // Restore snapshot, then undo and redo.
        let validation = snapshot.validate_store_dir(app.storage.root());
        assert!(app.apply_snapshot_layout(&snapshot, &validation).is_ok());
        assert_eq!(app.config.desktop.pages().len(), 2);
        assert_eq!(app.config.desktop.page(gaming).unwrap().name, "Gaming");
        assert_eq!(app.config.desktop.active_page_for(Some(&mon)), Some(gaming));

        assert!(matches!(
            app.apply_undo(),
            crate::app::undo::StepOutcome::Applied { .. }
        ));
        assert_eq!(app.config.desktop.pages().len(), 3);
        assert_eq!(app.config.desktop.page(gaming).unwrap().name, "Play");

        assert!(matches!(
            app.apply_redo(),
            crate::app::undo::StepOutcome::Applied { .. }
        ));
        assert_eq!(app.config.desktop.pages().len(), 2);
        assert_eq!(app.config.desktop.page(gaming).unwrap().name, "Gaming");
        assert_eq!(app.config.desktop.active_page_for(Some(&mon)), Some(gaming));
    }
}
