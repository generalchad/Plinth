//! The reference snapshot packs must keep loading.
//!
//! A shared pack file must keep loading forever: once a format is shared, a
//! renamed field breaks other people's files. Never edit or delete a
//! reference file; add a new one when the format changes.

use std::path::PathBuf;

use plinth_config::{
    AUTO_FILE_PREFIX, AUTO_RETENTION_LIMIT, ConfigStore, NEW_SPACE_SIZE_RANGE, NewSpaceIcon,
    PackKind, SnapshotFile, prune_automatic, snapshot,
};
use plinth_core::layout::{
    CELL_SIZE_RANGE, COLUMNS_RANGE, GAP_RANGE, SNAP_RANGE, TITLE_HEIGHT_RANGE,
};
use plinth_core::theme::{ICON_SIZE_RANGE, TINT_OPACITY_RANGE, corner};
use plinth_core::{
    Backdrop, ItemId, LayoutDiff, MAX_ENTRY_NAME_CHARS, MAX_MANIFEST_ENTRIES, MAX_REASON_CHARS,
    MAX_SNAPSHOT_ITEMS_PER_SPACE, MAX_SNAPSHOT_SPACES, ManifestDiff, ManifestEntryChange,
    PresentStoreFile, SpaceId, StoreManifest, StoreManifestEntry, is_safe_store_file_name,
    validate_manifest,
};

fn reference(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/packs/snapshots")
        .join(name)
}

#[test]
fn minimal_loads_as_the_defaults() {
    let loaded = SnapshotFile::load(&reference("minimal.plinth-snapshot.toml")).unwrap();
    let mut expected = SnapshotFile::default();
    expected.header.format = snapshot::FORMAT;
    expected.header.name = "Minimal".to_owned();
    assert_eq!(loaded, expected);
}

#[test]
fn hostile_loads_clamped_and_sanitized() {
    let loaded = SnapshotFile::load(&reference("hostile.plinth-snapshot.toml")).unwrap();
    assert_eq!(loaded.header.name.chars().count(), 100);
    assert!(loaded.automatic);
    assert_eq!(
        loaded.reason.as_deref().unwrap().chars().count(),
        MAX_REASON_CHARS
    );

    let grid = loaded.layout.layout;
    assert_eq!(grid.cell_width, CELL_SIZE_RANGE.1);
    assert_eq!(grid.cell_height, CELL_SIZE_RANGE.0);
    assert_eq!(grid.title_height, TITLE_HEIGHT_RANGE.0);
    assert_eq!(grid.columns, COLUMNS_RANGE.1);
    assert_eq!(grid.gap, GAP_RANGE.1);
    assert_eq!(grid.padding, GAP_RANGE.0);
    assert_eq!(grid.snap, SNAP_RANGE.1);

    // Zero id and duplicate SpaceId(1) were dropped; lens items were stripped.
    assert_eq!(loaded.layout.spaces.len(), 2);
    let first = &loaded.layout.spaces[0];
    assert_eq!(first.id, SpaceId(1));
    assert_eq!(first.rect().width, 1);
    assert_eq!(first.rect().height, 1);
    assert_eq!(first.title_height, TITLE_HEIGHT_RANGE.1);
    assert_eq!(first.items().len(), 1);
    assert_eq!(first.items()[0].id, ItemId(10));

    let lens = &loaded.layout.spaces[1];
    assert_eq!(lens.id, SpaceId(2));
    assert!(lens.is_lens());
    assert!(lens.items().is_empty());

    // Traversal/path entries were dropped; case-variant entries merged without ItemId(0).
    assert_eq!(loaded.manifest.entries.len(), 1);
    let entry = &loaded.manifest.entries[0];
    assert_eq!(entry.file_name, "App.lnk");
    assert_eq!(entry.items, [ItemId(10), ItemId(11)]);
    assert!(is_safe_store_file_name(&entry.file_name));

    // Embedded settings backup is also clamped and stripped of machine state.
    let settings = loaded.settings.as_ref().unwrap();
    assert_eq!(settings.theme.backdrop, Backdrop::default());
    assert_eq!(settings.theme.corner_radius, corner::MAX);
    assert_eq!(settings.theme.tint_opacity, TINT_OPACITY_RANGE.1);
    assert_eq!(settings.theme.icon_size, ICON_SIZE_RANGE.0);
    assert_eq!(settings.window.new_space_width, NEW_SPACE_SIZE_RANGE.0);
    assert_eq!(settings.window.new_space_height, NEW_SPACE_SIZE_RANGE.1);
    assert_eq!(settings.window.new_space_icon, NewSpaceIcon::default());
    assert_eq!(settings.window.last_update_check, None);
    assert_eq!(settings.window.skipped_version, None);
}

#[test]
fn a_newer_format_still_loads() {
    let loaded = SnapshotFile::load(&reference("newer.plinth-snapshot.toml")).unwrap();
    assert_eq!(loaded.header.format, 99);
    assert_eq!(loaded.header.name, "Future snapshot");
    assert_eq!(loaded.created_at, 1_750_000_000);
    assert_eq!(loaded.layout.layout.gap, 8);
    assert_eq!(loaded.layout.spaces.len(), 1);
    assert_eq!(loaded.manifest.entries.len(), 1);
    assert_eq!(loaded.manifest.entries[0].file_name, "App.lnk");
}

#[test]
fn a_wrong_type_is_an_error_and_does_not_panic() {
    let result = SnapshotFile::load(&reference("wrong-type.plinth-snapshot.toml"));
    assert!(result.is_err());
}

#[test]
fn store_pack_dir_lists_and_prunes_snapshots() {
    let dir = tempfile::tempdir().unwrap();
    let store = ConfigStore::with_path(dir.path().join("config.toml"));
    let snapshots_dir = store.ensure_pack_dir(PackKind::Snapshot).unwrap();
    assert_eq!(snapshots_dir, store.pack_dir(PackKind::Snapshot));

    let manual_path = PackKind::Snapshot.with_extension(&snapshots_dir.join("Baseline"));
    let mut manual = SnapshotFile::default();
    manual.header.name = "Baseline".to_owned();
    manual.save(&manual_path).unwrap();

    for step in 0..(AUTO_RETENTION_LIMIT + 3) {
        let mut auto = SnapshotFile::default();
        auto.header.name = format!("Auto {step}");
        auto.reason = Some("Bulk move".to_owned());
        let saved = auto
            .save_automatic(&snapshots_dir, 1_750_000_000_000 + step as u128)
            .unwrap();
        let file_name = saved.file_name().unwrap().to_str().unwrap();
        assert!(file_name.starts_with(AUTO_FILE_PREFIX));
    }

    let listed = SnapshotFile::list(&snapshots_dir);
    assert_eq!(listed.len(), AUTO_RETENTION_LIMIT + 1);

    // Explicitly pruning to a smaller limit removes only automatic snapshots.
    let removed = prune_automatic(&snapshots_dir, 3).unwrap();
    assert_eq!(removed.len(), AUTO_RETENTION_LIMIT - 3);
    assert!(manual_path.is_file());
    assert_eq!(SnapshotFile::list(&snapshots_dir).len(), 4);
}

#[test]
fn diff_validation_and_safety_limits_hold() {
    let before = SnapshotFile::load(&reference("minimal.plinth-snapshot.toml")).unwrap();
    let after = SnapshotFile::load(&reference("newer.plinth-snapshot.toml")).unwrap();

    let layout_diff: LayoutDiff = before.layout.diff(&after.layout);
    assert!(!layout_diff.is_empty());
    assert!(layout_diff.grid_changed);
    assert_eq!(layout_diff.added, [SpaceId(1)]);

    let manifest_diff: ManifestDiff = before.manifest.diff(&after.manifest);
    assert!(!manifest_diff.is_empty());
    assert_eq!(manifest_diff.added.len(), 1);

    let modified_manifest = StoreManifest {
        entries: vec![StoreManifestEntry {
            file_name: "App.lnk".to_owned(),
            items: vec![ItemId(7)],
            size: Some(1024),
            modified: None,
        }],
    };
    let change_diff = after.manifest.diff(&modified_manifest);
    let change: &ManifestEntryChange = &change_diff.changed[0];
    assert_eq!(change.before.size, Some(512));
    assert_eq!(change.after.size, Some(1024));

    let validation = validate_manifest(
        &after.layout,
        &after.manifest,
        &[PresentStoreFile {
            file_name: "App.lnk".to_owned(),
            size: Some(512),
            modified: None,
        }],
    );
    assert!(validation.is_complete());
    assert_eq!(validation.present, ["App.lnk"]);

    assert!(after.layout.spaces.len() <= MAX_SNAPSHOT_SPACES);
    assert!(after.layout.spaces[0].items().len() <= MAX_SNAPSHOT_ITEMS_PER_SPACE);
    assert!(after.manifest.entries.len() <= MAX_MANIFEST_ENTRIES);
    assert!(after.manifest.entries[0].file_name.chars().count() <= MAX_ENTRY_NAME_CHARS);
}
