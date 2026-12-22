//! Layout and managed-store snapshots (ROADMAP F-20, D39): `.plinth-snapshot.toml`
//! pack files holding a full desktop layout (`LayoutSnapshot`) plus a
//! metadata-only manifest of managed-store entries (`StoreManifest`), with no
//! binary file copies and optional embedded [`SettingsBackup`] for a combined
//! "Full backup".
//!
//! Automatic snapshots created before bulk operations follow rolling retention
//! ([`AUTO_RETENTION_LIMIT`], keeping the newest 10 automatic snapshots without
//! ever removing manual snapshots).

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use plinth_core::{
    Desktop, LayoutSnapshot, MAX_REASON_CHARS, ManifestValidation, PresentStoreFile, StoreManifest,
    validate_manifest,
};
use serde::{Deserialize, Serialize};

use crate::error::ConfigError;
use crate::pack::{self, Listed, PackHeader, PackKind};
use crate::schema::Config;
use crate::settings_backup::SettingsBackup;

/// The snapshot pack format this build writes.
pub const FORMAT: u32 = 1;

/// How many automatic snapshots rolling retention keeps in the snapshots
/// folder (ROADMAP D39).
pub const AUTO_RETENTION_LIMIT: usize = 10;

/// File-name prefix that marks an automatic snapshot eligible for rolling
/// retention. Manual snapshots never start with this prefix unless named so,
/// and `prune_automatic` touches only snapshot files starting with it.
pub const AUTO_FILE_PREFIX: &str = "auto-";

/// A layout and managed-store snapshot pack (`.plinth-snapshot.toml`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SnapshotFile {
    #[serde(flatten)]
    pub header: PackHeader,
    /// Unix timestamp (seconds) when the snapshot was captured.
    pub created_at: u64,
    /// True when created automatically before a bulk operation.
    #[serde(skip_serializing_if = "is_false")]
    pub automatic: bool,
    /// Short label for the bulk operation that triggered an automatic snapshot.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// The spaces and global grid (without lens items or desktop lock).
    pub layout: LayoutSnapshot,
    /// Metadata-only manifest of files expected in the managed store.
    pub manifest: StoreManifest,
    /// Optional settings backup for a combined "Full backup" (ROADMAP D39).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub settings: Option<SettingsBackup>,
}

impl Default for SnapshotFile {
    fn default() -> Self {
        Self {
            header: PackHeader {
                format: FORMAT,
                name: String::new(),
                author: None,
            },
            created_at: 0,
            automatic: false,
            reason: None,
            layout: LayoutSnapshot::default(),
            manifest: StoreManifest::default(),
            settings: None,
        }
    }
}

impl SnapshotFile {
    /// Captures `desktop`'s layout and managed-store manifest using
    /// `stored_name` to identify items belonging to the managed store.
    pub fn new(
        name: impl Into<String>,
        desktop: &Desktop,
        created_at: u64,
        stored_name: impl Fn(&Path) -> Option<String>,
    ) -> Self {
        let layout = LayoutSnapshot::from_desktop(desktop);
        let manifest = StoreManifest::from_spaces(&layout.spaces, stored_name);
        Self {
            header: PackHeader {
                format: FORMAT,
                name: name.into(),
                author: None,
            },
            created_at,
            automatic: false,
            reason: None,
            layout,
            manifest,
            settings: None,
        }
    }

    /// Attaches a [`SettingsBackup`] to form a combined "Full backup"
    /// (settings + layout + store manifest, ROADMAP D39).
    pub fn with_settings(mut self, config: &Config) -> Self {
        self.settings = Some(SettingsBackup::new(self.header.name.clone(), config));
        self
    }

    /// Reads, validates, and clamps the snapshot pack at `path`. Files over
    /// `PackKind::Snapshot.max_bytes()` are refused before parsing.
    pub fn load(path: &Path) -> Result<Self, ConfigError> {
        let snapshot: Self = pack::parse(path, PackKind::Snapshot)?;
        snapshot.header.warn_if_newer(path, FORMAT);
        Ok(snapshot.clamped())
    }

    /// Writes the snapshot atomically at `path`, creating parent folders.
    pub fn save(&self, path: &Path) -> Result<(), ConfigError> {
        pack::save(self, path, PackKind::Snapshot)
    }

    /// Lists snapshot files directly in `dir`, sorted by name.
    pub fn list(dir: &Path) -> Vec<Listed> {
        pack::list(dir, PackKind::Snapshot)
    }

    /// Saves an automatic snapshot into `dir` under a chronologically sortable
    /// `auto-<timestamp_ms>` filename, then enforces rolling retention of the
    /// newest [`AUTO_RETENTION_LIMIT`] automatic snapshots. Never overwrites
    /// an existing snapshot file or deletes manual snapshots.
    pub fn save_automatic(&self, dir: &Path, timestamp_ms: u128) -> Result<PathBuf, ConfigError> {
        let mut copy = self.clone();
        copy.automatic = true;
        copy = copy.clamped();
        let path = unique_auto_path(dir, timestamp_ms, copy.reason.as_deref());
        copy.save(&path)?;
        let _ = prune_automatic(dir, AUTO_RETENTION_LIMIT)?;
        Ok(path)
    }

    /// Validates this snapshot's store manifest against the direct file
    /// entries currently present in `store_dir`. A missing store directory is
    /// treated as empty (reporting every expected entry as missing without
    /// failing or modifying any files).
    pub fn validate_store_dir(&self, store_dir: &Path) -> ManifestValidation {
        let present = read_present_store_files(store_dir);
        validate_manifest(&self.layout, &self.manifest, &present)
    }

    fn clamped(self) -> Self {
        Self {
            header: self.header.clamped(),
            created_at: self.created_at,
            automatic: self.automatic,
            reason: self
                .reason
                .map(|reason| {
                    reason
                        .trim()
                        .chars()
                        .take(MAX_REASON_CHARS)
                        .collect::<String>()
                })
                .filter(|reason| !reason.is_empty()),
            layout: self.layout.clamped(),
            manifest: self.manifest.clamped(),
            settings: self.settings.map(SettingsBackup::clamped),
        }
    }
}

/// Removes the oldest automatic snapshots (`auto-*.plinth-snapshot.toml`) in
/// `dir` beyond `keep`, returning the paths that were deleted. Manual
/// snapshots and unrelated files are never touched.
pub fn prune_automatic(dir: &Path, keep: usize) -> Result<Vec<PathBuf>, ConfigError> {
    if !dir.is_dir() {
        return Ok(Vec::new());
    }
    let entries = std::fs::read_dir(dir).map_err(|source| ConfigError::io(dir, source))?;
    let mut autos: Vec<(String, PathBuf)> = entries
        .filter_map(|entry| {
            let path = entry.ok()?.path();
            if !PackKind::Snapshot.names(&path) {
                return None;
            }
            let name = path.file_name().and_then(OsStr::to_str)?;
            if !name
                .get(..AUTO_FILE_PREFIX.len())
                .is_some_and(|prefix| prefix.eq_ignore_ascii_case(AUTO_FILE_PREFIX))
            {
                return None;
            }
            Some((name.to_ascii_lowercase(), path))
        })
        .collect();
    // Sort newest first by zero-padded timestamp filename.
    autos.sort_by(|a, b| b.0.cmp(&a.0));
    let mut removed = Vec::new();
    for (_, path) in autos.into_iter().skip(keep) {
        std::fs::remove_file(&path).map_err(|source| ConfigError::io(&path, source))?;
        removed.push(path);
    }
    Ok(removed)
}

fn read_present_store_files(store_dir: &Path) -> Vec<PresentStoreFile> {
    let Ok(entries) = std::fs::read_dir(store_dir) else {
        return Vec::new();
    };
    entries
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let meta = entry.metadata().ok()?;
            if !meta.is_file() {
                return None;
            }
            let file_name = entry.file_name().to_str()?.to_owned();
            let modified = meta
                .modified()
                .ok()
                .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                .map(|elapsed| elapsed.as_secs());
            Some(PresentStoreFile {
                file_name,
                size: Some(meta.len()),
                modified,
            })
        })
        .collect()
}

fn unique_auto_path(dir: &Path, timestamp_ms: u128, reason: Option<&str>) -> PathBuf {
    let slug = reason.map(sanitize_slug).filter(|slug| !slug.is_empty());
    let base = match slug {
        Some(slug) => format!("{AUTO_FILE_PREFIX}{timestamp_ms:016}-{slug}"),
        None => format!("{AUTO_FILE_PREFIX}{timestamp_ms:016}"),
    };
    let ext = PackKind::Snapshot.extension();
    let first = dir.join(format!("{base}{ext}"));
    if !first.exists() {
        return first;
    }
    for suffix in 2u32.. {
        let candidate = dir.join(format!("{base}-{suffix}{ext}"));
        if !candidate.exists() {
            return candidate;
        }
    }
    unreachable!("an unused automatic snapshot name exists")
}

fn sanitize_slug(reason: &str) -> String {
    let mut slug = String::new();
    let mut last_dash = false;
    for ch in reason.chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
            last_dash = false;
        } else if !last_dash && !slug.is_empty() {
            slug.push('-');
            last_dash = true;
        }
        if slug.len() >= 32 {
            break;
        }
    }
    slug.trim_end_matches('-').to_owned()
}

fn is_false(value: &bool) -> bool {
    !*value
}

#[cfg(test)]
mod tests {
    use plinth_core::{
        Backdrop, Command, FolderView, ItemFacts, Point, Rect, Size, SpaceIcon, SpaceView,
    };

    use super::*;

    const BOUNDS: Rect = Rect::new(0, 0, 1920, 1040);

    fn sample_config(store_dir: &Path) -> Config {
        let mut config = Config::new();
        config.theme.backdrop = Backdrop::Solid;
        config.desktop.layout.gap = 6;
        let create = Command::CreateSpace {
            title: "Work".to_owned(),
            at: Point::new(16, 24),
            size: Size::new(320, 200),
            locked: false,
            icon: SpaceIcon::None,
            view: SpaceView::default(),
        };
        assert!(config.desktop.apply(create, BOUNDS).is_applied());
        let space = config.desktop.spaces()[0].id;
        assert!(
            config
                .desktop
                .apply(
                    Command::AddItem {
                        space,
                        path: store_dir.join("App.lnk"),
                        facts: ItemFacts {
                            size: Some(256),
                            modified: Some(1_700_000_000),
                            ..ItemFacts::default()
                        },
                    },
                    BOUNDS,
                )
                .is_applied()
        );
        assert!(
            config
                .desktop
                .apply(
                    Command::CreateLens {
                        title: "Downloads".to_owned(),
                        at: Point::new(360, 24),
                        size: Size::new(320, 200),
                        folder: FolderView {
                            path: PathBuf::from("C:/Users/me/Downloads"),
                            ..FolderView::default()
                        },
                        locked: false,
                        view: SpaceView::default(),
                    },
                    BOUNDS,
                )
                .is_applied()
        );
        config
    }

    fn store_name_in<'a>(store_dir: &'a Path) -> impl Fn(&Path) -> Option<String> + 'a {
        move |path: &Path| {
            let parent = path.parent()?;
            if parent == store_dir {
                Some(path.file_name()?.to_string_lossy().into_owned())
            } else {
                None
            }
        }
    }

    #[test]
    fn save_then_load_round_trips_layout_manifest_and_full_backup_settings() {
        let dir = tempfile::tempdir().unwrap();
        let store_dir = dir.path().join("storage");
        let config = sample_config(&store_dir);

        let mut snapshot = SnapshotFile::new(
            "Before cleanup",
            &config.desktop,
            1_734_900_000,
            store_name_in(&store_dir),
        )
        .with_settings(&config);
        snapshot.header.author = Some("me".to_owned());
        snapshot.reason = Some("cleanup".to_owned());

        let path = PackKind::Snapshot.with_extension(&dir.path().join("before-cleanup"));
        snapshot.save(&path).unwrap();

        let text = std::fs::read_to_string(&path).unwrap();
        assert!(
            text.starts_with("format = 1\nname = \"Before cleanup\"\n"),
            "pack header comes first:\n{text}"
        );

        let loaded = SnapshotFile::load(&path).unwrap();
        assert_eq!(loaded, snapshot);
        assert_eq!(loaded.layout.spaces.len(), 2);
        assert_eq!(loaded.manifest.entries.len(), 1);
        assert_eq!(loaded.manifest.entries[0].file_name, "App.lnk");
        assert!(loaded.settings.is_some());
    }

    #[test]
    fn rolling_retention_keeps_last_ten_automatic_snapshots_and_leaves_manual_ones() {
        let dir = tempfile::tempdir().unwrap();
        let snapshots_dir = dir.path().join(PackKind::Snapshot.folder());
        let manual = PackKind::Snapshot.with_extension(&snapshots_dir.join("manual-keep"));
        SnapshotFile::default().save(&manual).unwrap();
        std::fs::write(snapshots_dir.join("notes.txt"), "keep").unwrap();

        let mut saved = Vec::new();
        for index in 0..12u128 {
            let mut snap = SnapshotFile::default();
            snap.header.name = format!("Auto {index}");
            snap.reason = Some("Run rules!".to_owned());
            let path = snap
                .save_automatic(&snapshots_dir, 1_700_000_000_000 + index)
                .unwrap();
            saved.push(path);
        }

        // Oldest two automatic snapshots were pruned; newest 10 remain.
        assert!(!saved[0].exists());
        assert!(!saved[1].exists());
        for path in &saved[2..] {
            assert!(path.is_file(), "expected {} to stay", path.display());
        }
        assert!(manual.is_file(), "manual snapshots are never pruned");
        assert!(snapshots_dir.join("notes.txt").is_file());

        // Same-millisecond collision writes a distinct file and still keeps 10.
        let collided = SnapshotFile {
            reason: Some("Run rules!".to_owned()),
            ..Default::default()
        };
        let extra = collided
            .save_automatic(&snapshots_dir, 1_700_000_000_011)
            .unwrap();
        assert!(extra.is_file());
        assert!(saved[11].is_file());
        assert!(!saved[2].exists());
    }

    #[test]
    fn validate_store_dir_reports_present_changed_missing_and_extra_files() {
        let dir = tempfile::tempdir().unwrap();
        let store_dir = dir.path().join("storage");
        std::fs::create_dir_all(&store_dir).unwrap();

        let kept = store_dir.join("Kept.lnk");
        std::fs::write(&kept, "hello").unwrap();
        let kept_meta = std::fs::metadata(&kept).unwrap();
        let kept_mod = kept_meta
            .modified()
            .unwrap()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();

        let edited = store_dir.join("Edited.lnk");
        std::fs::write(&edited, "longer-content").unwrap();
        std::fs::write(store_dir.join("Extra.lnk"), "extra").unwrap();

        let mut desktop = Desktop::new();
        let create = Command::CreateSpace {
            title: "Work".to_owned(),
            at: Point::ZERO,
            size: Size::new(200, 120),
            locked: false,
            icon: SpaceIcon::None,
            view: SpaceView::default(),
        };
        assert!(desktop.apply(create, BOUNDS).is_applied());
        let space = desktop.spaces()[0].id;
        for (name, size, modified) in [
            ("Kept.lnk", kept_meta.len(), kept_mod),
            ("Edited.lnk", 1, kept_mod),
            ("Missing.lnk", 42, kept_mod),
        ] {
            assert!(
                desktop
                    .apply(
                        Command::AddItem {
                            space,
                            path: store_dir.join(name),
                            facts: ItemFacts {
                                size: Some(size),
                                modified: Some(modified),
                                ..ItemFacts::default()
                            },
                        },
                        BOUNDS,
                    )
                    .is_applied()
            );
        }

        let snapshot = SnapshotFile::new("Check", &desktop, 1, store_name_in(&store_dir));
        let validation = snapshot.validate_store_dir(&store_dir);

        assert!(!validation.is_complete());
        assert_eq!(validation.present, ["Kept.lnk"]);
        assert_eq!(validation.changed, ["Edited.lnk"]);
        assert_eq!(validation.missing, ["Missing.lnk"]);
        assert_eq!(validation.extra_on_disk, ["Extra.lnk"]);
        assert!(validation.orphaned_entries.is_empty());
    }

    #[test]
    fn an_oversized_snapshot_file_is_refused_before_parsing() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("huge.plinth-snapshot.toml");
        let limit = PackKind::Snapshot.max_bytes();
        let padding = " ".repeat(limit as usize);
        std::fs::write(&path, format!("name = \"Huge\"\n{padding}")).unwrap();
        match SnapshotFile::load(&path).unwrap_err() {
            ConfigError::TooLarge { limit: refused, .. } => assert_eq!(refused, limit),
            other => panic!("expected TooLarge, got {other:?}"),
        }
    }

    #[test]
    fn a_wrong_type_fails_the_load_and_names_snapshot() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("broken.plinth-snapshot.toml");
        std::fs::write(&path, "created_at = \"yesterday\"\n").unwrap();
        let message = SnapshotFile::load(&path).unwrap_err().to_string();
        assert!(
            message.starts_with("snapshot file ") && message.contains("is not usable"),
            "{message}"
        );
    }
}
