//! Pure desktop-layout and managed-store snapshot types, diffing, and
//! validation (ROADMAP F-20, D39).
//!
//! A snapshot captures the layout (grid and spaces, without lens items,
//! desktop-layer cache, or desktop lock) alongside a metadata-only manifest
//! of files expected in Plinth's managed storage directory. Binary file
//! contents are never copied. All untrusted inputs are capped and clamped on
//! load, and validation reports missing or changed stored files without ever
//! deleting or overwriting user files.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::desktop::Desktop;
use crate::geometry::Rect;
use crate::id::{ItemId, SpaceId};
use crate::layout::{GridSpec, TITLE_HEIGHT_RANGE};
use crate::page::Page;
use crate::source::SpaceSource;
use crate::space::Space;

/// Maximum number of spaces retained when loading an untrusted layout snapshot.
pub const MAX_SNAPSHOT_SPACES: usize = 256;

/// Maximum number of items retained per space when loading an untrusted snapshot.
pub const MAX_SNAPSHOT_ITEMS_PER_SPACE: usize = 2_000;

/// Maximum number of manifest entries retained when loading an untrusted snapshot.
pub const MAX_MANIFEST_ENTRIES: usize = 10_000;

/// Maximum length of a stored file name in characters.
pub const MAX_ENTRY_NAME_CHARS: usize = 260;

/// Maximum length of an automatic-snapshot reason string in characters.
pub const MAX_REASON_CHARS: usize = 100;

/// The spaces and global grid of a desktop layout, without transient session
/// state (loose desktop-layer cache, desktop lock, or lens items). Shared by
/// snapshots (`F-20`) and future layout templates (`F-84`).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct LayoutSnapshot {
    pub layout: GridSpec,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pages: Vec<Page>,
    pub spaces: Vec<Space>,
}

impl LayoutSnapshot {
    /// Captures `desktop`'s grid, pages, and spaces (stripping live lens items).
    pub fn from_desktop(desktop: &Desktop) -> Self {
        Self {
            layout: desktop.layout,
            pages: desktop.pages().to_vec(),
            spaces: desktop.spaces().iter().map(Space::undo_snapshot).collect(),
        }
    }

    /// Clamps and sanitizes an untrusted layout snapshot: caps counts, drops
    /// zero or duplicate ids, clears lens items, clamps looks/views/tabs/rects,
    /// and repairs tab groups.
    pub fn clamped(self) -> Self {
        let mut seen_spaces = HashSet::new();
        let mut seen_items = HashSet::new();
        let mut desktop = Desktop::new();
        desktop.layout = self.layout.clamped();
        for mut space in self.spaces {
            if desktop.spaces.len() >= MAX_SNAPSHOT_SPACES {
                break;
            }
            if space.id.0 == 0 || !seen_spaces.insert(space.id) {
                continue;
            }
            space.rect = clamp_space_rect(space.rect);
            space.title_height = space
                .title_height
                .clamp(TITLE_HEIGHT_RANGE.0, TITLE_HEIGHT_RANGE.1);
            if space.is_lens() {
                space.items.clear();
            } else {
                space
                    .items
                    .retain(|item| item.id.0 != 0 && seen_items.insert(item.id));
                space.items.truncate(MAX_SNAPSHOT_ITEMS_PER_SPACE);
            }
            desktop.spaces.push(space);
        }
        desktop.clamp_looks();
        desktop.clamp_space_views();
        desktop.clamp_space_tabs();
        desktop.clamp_monitors();
        desktop.pages = self.pages;
        desktop.repair_pages();
        desktop.repair_tab_groups();
        desktop.clamp_lens_views();
        desktop.clear_lens_items();
        Self {
            layout: desktop.layout,
            pages: desktop.pages,
            spaces: desktop.spaces,
        }
    }

    /// Rewrites lens folder paths and normal-space item paths in place,
    /// keeping `Space`'s internals encapsulated inside `plinth-core`.
    ///
    /// - `map_lens_path(space_id, path)` returns `Some(new_path)` to update
    ///   the lens root, or `None` to remove that lens from the snapshot.
    /// - `map_item_path(space_id, path)` returns `Some(new_path)` to update
    ///   an item's path, or `None` to omit that item from its space.
    ///
    /// Tab groups are repaired afterwards in case a dropped lens belonged to
    /// one.
    pub fn rewrite_paths(
        &mut self,
        mut map_lens_path: impl FnMut(SpaceId, &Path) -> Option<PathBuf>,
        mut map_item_path: impl FnMut(SpaceId, &Path) -> Option<PathBuf>,
    ) {
        let mut kept_spaces = Vec::with_capacity(self.spaces.len());
        let mut dropped_any_space = false;
        for mut space in std::mem::take(&mut self.spaces) {
            let space_id = space.id;
            match &mut space.source {
                SpaceSource::Folder(view) => match map_lens_path(space_id, &view.path) {
                    Some(new_path) => {
                        view.path = new_path;
                        space.items.clear();
                        kept_spaces.push(space);
                    }
                    None => {
                        dropped_any_space = true;
                    }
                },
                SpaceSource::Items => {
                    let mut kept_items = Vec::with_capacity(space.items.len());
                    for mut item in space.items.drain(..) {
                        if let Some(new_path) = map_item_path(space_id, &item.path) {
                            item.path = new_path;
                            kept_items.push(item);
                        }
                    }
                    space.items = kept_items;
                    kept_spaces.push(space);
                }
            }
        }
        if dropped_any_space {
            let mut desktop = Desktop::new();
            desktop.spaces = kept_spaces;
            desktop.repair_tab_groups();
            self.spaces = desktop.spaces;
        } else {
            self.spaces = kept_spaces;
        }
    }

    /// Compares `self` (before) against `other` (after) by `SpaceId`.
    pub fn diff(&self, other: &Self) -> LayoutDiff {
        let before: HashMap<SpaceId, &Space> =
            self.spaces.iter().map(|space| (space.id, space)).collect();
        let after: HashMap<SpaceId, &Space> =
            other.spaces.iter().map(|space| (space.id, space)).collect();
        let added = other
            .spaces
            .iter()
            .filter(|space| !before.contains_key(&space.id))
            .map(|space| space.id)
            .collect();
        let removed = self
            .spaces
            .iter()
            .filter(|space| !after.contains_key(&space.id))
            .map(|space| space.id)
            .collect();
        let changed = self
            .spaces
            .iter()
            .filter(|space| after.get(&space.id).is_some_and(|next| *next != *space))
            .map(|space| space.id)
            .collect();
        LayoutDiff {
            grid_changed: self.layout != other.layout,
            pages_changed: self.pages != other.pages,
            added,
            removed,
            changed,
        }
    }
    /// Prepares a non-destructive restore payload for `Command::RestoreSpaces`.
    ///
    /// Current spaces absent from the snapshot are marked for removal (`None`).
    /// Restored non-lens items receive fresh ids starting at
    /// `desktop.next_item_id()` so they never collide with the loose desktop
    /// layer or existing session ids. Items whose expected managed-store file
    /// is listed in `validation.missing` are omitted and counted; present
    /// stored items are rewritten to `store_root.join(file_name)`; external
    /// paths stay untouched. Tab-group membership on restored spaces is
    /// preserved.
    pub fn prepare_restore(
        &self,
        desktop: &Desktop,
        manifest: &StoreManifest,
        validation: &ManifestValidation,
        store_root: &Path,
        stored_name: impl Fn(&Path) -> Option<String>,
    ) -> PreparedRestore {
        let missing_keys: HashSet<String> = validation
            .missing
            .iter()
            .map(|name| file_name_key(name))
            .collect();
        let mut manifest_by_item: HashMap<ItemId, &str> = HashMap::new();
        for entry in &manifest.entries {
            if !is_safe_store_file_name(&entry.file_name) {
                continue;
            }
            for &item_id in &entry.items {
                manifest_by_item
                    .entry(item_id)
                    .or_insert(entry.file_name.as_str());
            }
        }

        let mut seen_spaces = HashSet::new();
        let mut valid_spaces = Vec::new();
        for (index, space) in self.spaces.iter().enumerate() {
            if space.id.0 == 0 || !seen_spaces.insert(space.id) {
                continue;
            }
            valid_spaces.push((index, space));
        }

        let mut spaces: Vec<(SpaceId, Option<(usize, Space)>)> = desktop
            .spaces()
            .iter()
            .filter(|space| !seen_spaces.contains(&space.id))
            .map(|space| (space.id, None))
            .collect();

        let mut next_item = desktop.next_item_id().0;
        let mut affected_spaces = Vec::new();
        let mut omitted_items = 0;

        for (index, space) in valid_spaces {
            let mut cloned = space.undo_snapshot();
            if !cloned.is_lens() {
                let mut kept = Vec::with_capacity(cloned.items.len());
                let mut omitted_here = false;
                for mut item in cloned.items.drain(..) {
                    let store_file = manifest_by_item
                        .get(&item.id)
                        .map(|name| (*name).to_owned())
                        .or_else(|| stored_name(&item.path));
                    if let Some(name) = store_file {
                        if missing_keys.contains(&file_name_key(&name)) {
                            omitted_here = true;
                            omitted_items += 1;
                            continue;
                        }
                        if is_safe_store_file_name(&name) {
                            item.path = store_root.join(&name);
                        }
                    }
                    item.id = ItemId(next_item);
                    next_item += 1;
                    kept.push(item);
                }
                cloned.items = kept;
                if omitted_here {
                    affected_spaces.push(cloned.id);
                }
            }
            spaces.push((cloned.id, Some((index, cloned))));
        }

        PreparedRestore {
            spaces,
            affected_spaces,
            omitted_items,
        }
    }
}

/// Output of [`LayoutSnapshot::prepare_restore`], ready to pass to
/// `Command::RestoreSpaces`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreparedRestore {
    pub spaces: Vec<(SpaceId, Option<(usize, Space)>)>,
    /// Spaces that had one or more items omitted because their stored file was
    /// missing, so callers can reflow them inside the same undo entry.
    pub affected_spaces: Vec<SpaceId>,
    /// Total number of items omitted across all restored spaces.
    pub omitted_items: usize,
}

/// Differences between two [`LayoutSnapshot`]s (`before.diff(after)`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LayoutDiff {
    pub grid_changed: bool,
    pub pages_changed: bool,
    pub added: Vec<SpaceId>,
    pub removed: Vec<SpaceId>,
    pub changed: Vec<SpaceId>,
}

impl LayoutDiff {
    pub fn is_empty(&self) -> bool {
        !self.grid_changed
            && !self.pages_changed
            && self.added.is_empty()
            && self.removed.is_empty()
            && self.changed.is_empty()
    }
}

/// One file expected directly inside Plinth's managed storage directory.
/// Records metadata only — never file contents.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct StoreManifestEntry {
    /// Direct file name inside the managed store root (never a path with
    /// separators, drive prefixes, or `..`).
    pub file_name: String,
    /// Item ids in the snapshot's spaces that reference this stored file.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<ItemId>,
    /// File size in bytes when captured, if known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
    /// Last modification timestamp (Unix seconds) when captured, if known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub modified: Option<u64>,
}

/// Manifest of files expected in Plinth's managed storage directory.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct StoreManifest {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub entries: Vec<StoreManifestEntry>,
}

/// Metadata observed on disk for a file currently in the managed storage
/// directory, passed into [`validate_manifest`] without doing IO in `core`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PresentStoreFile {
    pub file_name: String,
    pub size: Option<u64>,
    pub modified: Option<u64>,
}

/// What changed for a single file name present in both manifests.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManifestEntryChange {
    pub file_name: String,
    pub before: StoreManifestEntry,
    pub after: StoreManifestEntry,
}

/// Differences between two [`StoreManifest`]s (`before.diff(after)`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ManifestDiff {
    pub added: Vec<StoreManifestEntry>,
    pub removed: Vec<StoreManifestEntry>,
    pub changed: Vec<ManifestEntryChange>,
}

impl ManifestDiff {
    pub fn is_empty(&self) -> bool {
        self.added.is_empty() && self.removed.is_empty() && self.changed.is_empty()
    }
}

/// Outcome of validating a snapshot's manifest against the files currently
/// present in the managed store and the snapshot's own spaces.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ManifestValidation {
    /// Expected stored files present on disk with matching recorded metadata.
    pub present: Vec<String>,
    /// Expected stored files missing from disk (restore reports these).
    pub missing: Vec<String>,
    /// Expected stored files present on disk whose size or mtime changed.
    pub changed: Vec<String>,
    /// Files present on disk that are not referenced by this snapshot (always
    /// left untouched on restore).
    pub extra_on_disk: Vec<String>,
    /// Manifest entries whose `items` reference no item in the snapshot layout.
    pub orphaned_entries: Vec<String>,
}

impl ManifestValidation {
    /// True when every file the snapshot expects is present on disk (even if
    /// modified or accompanied by extra files).
    pub fn is_complete(&self) -> bool {
        self.missing.is_empty()
    }
}

impl StoreManifest {
    /// Builds a manifest from `spaces` by asking `stored_name` for the direct
    /// file name of any item path that lives in the managed store.
    pub fn from_spaces(spaces: &[Space], stored_name: impl Fn(&Path) -> Option<String>) -> Self {
        let mut by_key: HashMap<String, StoreManifestEntry> = HashMap::new();
        for space in spaces {
            if space.is_lens() {
                continue;
            }
            for item in space.items() {
                let Some(file_name) = stored_name(&item.path) else {
                    continue;
                };
                if !is_safe_store_file_name(&file_name) {
                    continue;
                }
                let key = file_name_key(&file_name);
                let entry = by_key.entry(key).or_insert_with(|| StoreManifestEntry {
                    file_name,
                    items: Vec::new(),
                    size: item.size,
                    modified: item.modified,
                });
                if !entry.items.contains(&item.id) {
                    entry.items.push(item.id);
                }
                if entry.size.is_none() {
                    entry.size = item.size;
                }
                if entry.modified.is_none() {
                    entry.modified = item.modified;
                }
            }
        }
        let mut entries: Vec<StoreManifestEntry> = by_key.into_values().collect();
        sort_entries(&mut entries);
        Self { entries }
    }

    /// Sanitizes an untrusted manifest: drops unsafe or path-traversal file
    /// names, deduplicates entries ignoring case, drops zero/duplicate item
    /// ids, caps entry count, and sorts deterministically.
    pub fn clamped(self) -> Self {
        let mut by_key: HashMap<String, StoreManifestEntry> = HashMap::new();
        for mut entry in self.entries {
            if by_key.len() >= MAX_MANIFEST_ENTRIES {
                break;
            }
            if !is_safe_store_file_name(&entry.file_name) {
                continue;
            }
            dedup_item_ids(&mut entry.items);
            let key = file_name_key(&entry.file_name);
            match by_key.get_mut(&key) {
                Some(existing) => {
                    for id in entry.items {
                        if !existing.items.contains(&id) {
                            existing.items.push(id);
                        }
                    }
                }
                None => {
                    by_key.insert(key, entry);
                }
            }
        }
        let mut entries: Vec<StoreManifestEntry> = by_key.into_values().collect();
        sort_entries(&mut entries);
        Self { entries }
    }

    /// Compares `self` (before) against `other` (after) by case-folded file name.
    pub fn diff(&self, other: &Self) -> ManifestDiff {
        let before: HashMap<String, &StoreManifestEntry> = self
            .entries
            .iter()
            .map(|entry| (file_name_key(&entry.file_name), entry))
            .collect();
        let after: HashMap<String, &StoreManifestEntry> = other
            .entries
            .iter()
            .map(|entry| (file_name_key(&entry.file_name), entry))
            .collect();

        let mut added: Vec<StoreManifestEntry> = other
            .entries
            .iter()
            .filter(|entry| !before.contains_key(&file_name_key(&entry.file_name)))
            .cloned()
            .collect();
        let mut removed: Vec<StoreManifestEntry> = self
            .entries
            .iter()
            .filter(|entry| !after.contains_key(&file_name_key(&entry.file_name)))
            .cloned()
            .collect();
        let mut changed: Vec<ManifestEntryChange> = self
            .entries
            .iter()
            .filter_map(|old| {
                let new = *after.get(&file_name_key(&old.file_name))?;
                let differs =
                    old.size != new.size || old.modified != new.modified || old.items != new.items;
                differs.then(|| ManifestEntryChange {
                    file_name: new.file_name.clone(),
                    before: old.clone(),
                    after: new.clone(),
                })
            })
            .collect();

        sort_entries(&mut added);
        sort_entries(&mut removed);
        changed.sort_by(|a, b| {
            file_name_key(&a.file_name)
                .cmp(&file_name_key(&b.file_name))
                .then_with(|| a.file_name.cmp(&b.file_name))
        });

        ManifestDiff {
            added,
            removed,
            changed,
        }
    }
}

/// Validates `manifest` against `layout` and the files currently present in
/// the managed store (`present_files`). Pure: callers read the store directory
/// and supply `present_files`.
pub fn validate_manifest(
    layout: &LayoutSnapshot,
    manifest: &StoreManifest,
    present_files: &[PresentStoreFile],
) -> ManifestValidation {
    let layout_items: HashSet<ItemId> = layout
        .spaces
        .iter()
        .filter(|space| !space.is_lens())
        .flat_map(|space| space.items().iter().map(|item| item.id))
        .collect();
    let on_disk: HashMap<String, &PresentStoreFile> = present_files
        .iter()
        .filter(|file| is_safe_store_file_name(&file.file_name))
        .map(|file| (file_name_key(&file.file_name), file))
        .collect();
    let expected: HashSet<String> = manifest
        .entries
        .iter()
        .map(|entry| file_name_key(&entry.file_name))
        .collect();

    let mut validation = ManifestValidation::default();
    for entry in &manifest.entries {
        if !entry.items.is_empty() && entry.items.iter().all(|id| !layout_items.contains(id)) {
            validation.orphaned_entries.push(entry.file_name.clone());
        }
        match on_disk.get(&file_name_key(&entry.file_name)) {
            None => validation.missing.push(entry.file_name.clone()),
            Some(disk) => {
                let size_changed = entry.size.is_some() && entry.size != disk.size;
                let modified_changed = entry.modified.is_some() && entry.modified != disk.modified;
                if size_changed || modified_changed {
                    validation.changed.push(entry.file_name.clone());
                } else {
                    validation.present.push(entry.file_name.clone());
                }
            }
        }
    }
    for file in present_files {
        if is_safe_store_file_name(&file.file_name)
            && !expected.contains(&file_name_key(&file.file_name))
        {
            validation.extra_on_disk.push(file.file_name.clone());
        }
    }
    sort_names(&mut validation.present);
    sort_names(&mut validation.missing);
    sort_names(&mut validation.changed);
    sort_names(&mut validation.extra_on_disk);
    sort_names(&mut validation.orphaned_entries);
    validation
}

/// Whether `name` is a safe single file name directly inside the managed store
/// directory (no separators, drive letters, NUL bytes, or `.` / `..`).
pub fn is_safe_store_file_name(name: &str) -> bool {
    let trimmed = name.trim();
    !trimmed.is_empty()
        && trimmed == name
        && name != "."
        && name != ".."
        && name.chars().count() <= MAX_ENTRY_NAME_CHARS
        && !name
            .chars()
            .any(|c| matches!(c, '/' | '\\' | ':' | '\0') || c.is_control())
}

fn clamp_space_rect(rect: Rect) -> Rect {
    Rect::new(rect.x, rect.y, rect.width.max(1), rect.height.max(1))
}

fn dedup_item_ids(ids: &mut Vec<ItemId>) {
    let mut seen = HashSet::new();
    ids.retain(|id| id.0 != 0 && seen.insert(*id));
    ids.sort_by_key(|id| id.0);
}

fn file_name_key(name: &str) -> String {
    name.to_lowercase()
}

fn sort_entries(entries: &mut [StoreManifestEntry]) {
    entries.sort_by(|a, b| {
        file_name_key(&a.file_name)
            .cmp(&file_name_key(&b.file_name))
            .then_with(|| a.file_name.cmp(&b.file_name))
    });
}

fn sort_names(names: &mut [String]) {
    names.sort_by(|a, b| {
        file_name_key(a)
            .cmp(&file_name_key(b))
            .then_with(|| a.cmp(b))
    });
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use crate::command::Command;
    use crate::geometry::{Point, Size};
    use crate::icon::SpaceIcon;
    use crate::item::ItemFacts;
    use crate::source::FolderView;
    use crate::view::SpaceView;

    use super::*;

    const BOUNDS: Rect = Rect::new(0, 0, 1920, 1040);

    fn desktop_with_items() -> Desktop {
        let mut desktop = Desktop::new();
        let create = Command::CreateSpace {
            title: "Work".to_owned(),
            at: Point::new(10, 20),
            size: Size::new(320, 200),
            locked: false,
            icon: SpaceIcon::None,
            view: SpaceView::default(),
        };
        assert!(desktop.apply(create, BOUNDS).is_applied());
        let space = desktop.spaces()[0].id;
        assert!(
            desktop
                .apply(
                    Command::AddItem {
                        space,
                        path: PathBuf::from("C:/store/App.lnk"),
                        facts: ItemFacts {
                            size: Some(512),
                            modified: Some(1_700_000_000),
                            ..ItemFacts::default()
                        },
                    },
                    BOUNDS,
                )
                .is_applied()
        );
        assert!(
            desktop
                .apply(
                    Command::AddItem {
                        space,
                        path: PathBuf::from("C:/outside/Notes.txt"),
                        facts: ItemFacts::default(),
                    },
                    BOUNDS,
                )
                .is_applied()
        );
        assert!(
            desktop
                .apply(
                    Command::CreateLens {
                        title: "Downloads".to_owned(),
                        at: Point::new(350, 20),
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
        desktop
    }

    fn store_name(path: &Path) -> Option<String> {
        let parent = path.parent()?.to_string_lossy();
        if parent.eq_ignore_ascii_case("C:/store") || parent.eq_ignore_ascii_case(r"C:\store") {
            Some(path.file_name()?.to_string_lossy().into_owned())
        } else {
            None
        }
    }

    #[test]
    fn snapshot_captures_layout_and_stored_manifest_without_external_or_lens_items() {
        let desktop = desktop_with_items();
        let layout = LayoutSnapshot::from_desktop(&desktop);
        let manifest = StoreManifest::from_spaces(&layout.spaces, store_name);

        assert_eq!(layout.spaces.len(), 2);
        assert!(layout.spaces[1].items().is_empty());
        assert_eq!(manifest.entries.len(), 1);
        assert_eq!(manifest.entries[0].file_name, "App.lnk");
        assert_eq!(manifest.entries[0].size, Some(512));
        assert_eq!(manifest.entries[0].modified, Some(1_700_000_000));
        assert_eq!(manifest.entries[0].items, [layout.spaces[0].items()[0].id]);
    }

    #[test]
    fn unsafe_store_file_names_are_rejected_by_clamping() {
        for bad in [
            "",
            " ",
            " lead.lnk",
            "trail.lnk ",
            ".",
            "..",
            "../evil.lnk",
            r"sub\evil.lnk",
            "sub/evil.lnk",
            "C:evil.lnk",
            "bad\0name.lnk",
            "bad\nname.lnk",
            &"a".repeat(MAX_ENTRY_NAME_CHARS + 1),
        ] {
            assert!(!is_safe_store_file_name(bad), "should reject {bad:?}");
        }
        assert!(is_safe_store_file_name("Report (2).lnk"));

        let manifest = StoreManifest {
            entries: vec![
                StoreManifestEntry {
                    file_name: "../escape.lnk".into(),
                    items: vec![ItemId(1)],
                    size: None,
                    modified: None,
                },
                StoreManifestEntry {
                    file_name: "App.lnk".into(),
                    items: vec![ItemId(0), ItemId(2), ItemId(2)],
                    size: Some(10),
                    modified: None,
                },
                StoreManifestEntry {
                    file_name: "app.lnk".into(),
                    items: vec![ItemId(3)],
                    size: Some(20),
                    modified: None,
                },
            ],
        }
        .clamped();

        assert_eq!(manifest.entries.len(), 1);
        assert_eq!(manifest.entries[0].file_name, "App.lnk");
        assert_eq!(manifest.entries[0].items, [ItemId(2), ItemId(3)]);
    }

    #[test]
    fn manifest_diff_reports_added_removed_and_changed_entries() {
        let before = StoreManifest {
            entries: vec![
                StoreManifestEntry {
                    file_name: "Alpha.lnk".into(),
                    items: vec![ItemId(1)],
                    size: Some(10),
                    modified: Some(1),
                },
                StoreManifestEntry {
                    file_name: "Beta.lnk".into(),
                    items: vec![ItemId(2)],
                    size: Some(20),
                    modified: Some(2),
                },
                StoreManifestEntry {
                    file_name: "Same.lnk".into(),
                    items: vec![ItemId(3)],
                    size: Some(30),
                    modified: Some(3),
                },
            ],
        };
        let after = StoreManifest {
            entries: vec![
                StoreManifestEntry {
                    file_name: "alpha.lnk".into(),
                    items: vec![ItemId(1)],
                    size: Some(99),
                    modified: Some(5),
                },
                StoreManifestEntry {
                    file_name: "Gamma.lnk".into(),
                    items: vec![ItemId(4)],
                    size: Some(40),
                    modified: Some(4),
                },
                StoreManifestEntry {
                    file_name: "Same.lnk".into(),
                    items: vec![ItemId(3)],
                    size: Some(30),
                    modified: Some(3),
                },
            ],
        };

        let diff = before.diff(&after);
        assert!(!diff.is_empty());
        assert_eq!(diff.added.len(), 1);
        assert_eq!(diff.added[0].file_name, "Gamma.lnk");
        assert_eq!(diff.removed.len(), 1);
        assert_eq!(diff.removed[0].file_name, "Beta.lnk");
        assert_eq!(diff.changed.len(), 1);
        assert_eq!(diff.changed[0].file_name, "alpha.lnk");
        assert_eq!(diff.changed[0].before.size, Some(10));
        assert_eq!(diff.changed[0].after.size, Some(99));
        assert!(before.diff(&before).is_empty());
    }

    #[test]
    fn validate_manifest_classifies_present_missing_changed_extra_and_orphans() {
        let desktop = desktop_with_items();
        let layout = LayoutSnapshot::from_desktop(&desktop);
        let item_id = layout.spaces[0].items()[0].id;
        let manifest = StoreManifest {
            entries: vec![
                StoreManifestEntry {
                    file_name: "App.lnk".into(),
                    items: vec![item_id],
                    size: Some(512),
                    modified: Some(1_700_000_000),
                },
                StoreManifestEntry {
                    file_name: "Changed.lnk".into(),
                    items: vec![item_id],
                    size: Some(100),
                    modified: Some(10),
                },
                StoreManifestEntry {
                    file_name: "Missing.lnk".into(),
                    items: vec![ItemId(999)],
                    size: Some(50),
                    modified: None,
                },
            ],
        };
        let on_disk = vec![
            PresentStoreFile {
                file_name: "app.lnk".into(),
                size: Some(512),
                modified: Some(1_700_000_000),
            },
            PresentStoreFile {
                file_name: "Changed.lnk".into(),
                size: Some(200),
                modified: Some(10),
            },
            PresentStoreFile {
                file_name: "Extra.lnk".into(),
                size: Some(12),
                modified: Some(1),
            },
        ];

        let report = validate_manifest(&layout, &manifest, &on_disk);
        assert!(!report.is_complete());
        assert_eq!(report.present, ["App.lnk"]);
        assert_eq!(report.changed, ["Changed.lnk"]);
        assert_eq!(report.missing, ["Missing.lnk"]);
        assert_eq!(report.extra_on_disk, ["Extra.lnk"]);
        assert_eq!(report.orphaned_entries, ["Missing.lnk"]);
    }

    #[test]
    fn layout_clamping_drops_zero_and_duplicate_ids_and_caps_spaces() {
        let mut spaces = vec![
            Space::new(SpaceId(0), "Invalid", Rect::new(0, 0, 100, 100)),
            Space::new(SpaceId(1), "First", Rect::new(0, 0, -10, 0)),
            Space::new(SpaceId(1), "Duplicate", Rect::new(0, 0, 200, 200)),
        ];
        for id in 2..=(MAX_SNAPSHOT_SPACES as u64 + 10) {
            spaces.push(Space::new(
                SpaceId(id),
                format!("S{id}"),
                Rect::new(0, 0, 100, 100),
            ));
        }
        let clamped = LayoutSnapshot {
            layout: GridSpec::default(),
            pages: Vec::new(),
            spaces,
        }
        .clamped();
        assert_eq!(clamped.spaces.len(), MAX_SNAPSHOT_SPACES);
        assert_eq!(clamped.spaces[0].id, SpaceId(1));
        assert_eq!(clamped.spaces[0].title(), "First");
        assert_eq!(clamped.spaces[0].rect().width, 1);
        assert_eq!(clamped.spaces[0].rect().height, 1);
    }

    #[test]
    fn layout_snapshot_captures_repairs_and_diffs_pages() {
        let mut desktop = desktop_with_items();
        let before = LayoutSnapshot::from_desktop(&desktop);
        assert!(
            desktop
                .apply(
                    Command::CreatePage {
                        monitor: None,
                        name: "Work".into(),
                    },
                    BOUNDS,
                )
                .is_applied()
        );
        let after = LayoutSnapshot::from_desktop(&desktop);
        let diff = before.diff(&after);
        assert!(diff.pages_changed);
        assert!(!diff.is_empty());

        let mut dirty = after.clone();
        dirty.pages.push(Page {
            id: crate::id::PageId(0),
            name: "Zero".into(),
            monitor: None,
            active: true,
        });
        let repaired = dirty.clamped();
        assert_eq!(repaired.pages.len(), 1);
        assert_eq!(repaired.pages[0].name, "Work");
        assert!(repaired.pages[0].active);
    }

    #[test]
    fn layout_diff_tracks_added_removed_and_changed_spaces() {
        let before = LayoutSnapshot::from_desktop(&desktop_with_items());
        let mut after_desktop = desktop_with_items();
        let first_id = after_desktop.spaces()[0].id;
        let second_id = after_desktop.spaces()[1].id;
        assert!(
            after_desktop
                .apply(
                    Command::RenameSpace {
                        id: first_id,
                        title: "Renamed".into(),
                    },
                    BOUNDS,
                )
                .is_applied()
        );
        assert!(
            after_desktop
                .apply(Command::DeleteSpace { id: second_id }, BOUNDS)
                .is_applied()
        );
        assert!(
            after_desktop
                .apply(
                    Command::CreateSpace {
                        title: "Added".into(),
                        at: Point::new(0, 0),
                        size: Size::new(200, 120),
                        locked: false,
                        icon: SpaceIcon::None,
                        view: SpaceView::default(),
                    },
                    BOUNDS,
                )
                .is_applied()
        );
        let added_id = after_desktop.spaces().last().unwrap().id;
        let after = LayoutSnapshot::from_desktop(&after_desktop);

        let diff = before.diff(&after);
        assert!(!diff.is_empty());
        assert!(!diff.grid_changed);
        assert_eq!(diff.changed, [first_id]);
        assert_eq!(diff.removed, [second_id]);
        assert_eq!(diff.added, [added_id]);
        assert!(before.diff(&before).is_empty());
    }

    #[test]
    fn prepare_restore_remaps_ids_to_avoid_layer_collisions() {
        use crate::item::Item;

        let desktop = desktop_with_items();
        let layout = LayoutSnapshot::from_desktop(&desktop);
        let manifest = StoreManifest::from_spaces(&layout.spaces, store_name);
        let validation = validate_manifest(
            &layout,
            &manifest,
            &[PresentStoreFile {
                file_name: "App.lnk".into(),
                size: Some(512),
                modified: Some(1_700_000_000),
            }],
        );

        let mut target = Desktop::new();
        assert!(
            target
                .apply(
                    Command::SyncDesktop {
                        items: vec![Item::new(
                            ItemId(0),
                            PathBuf::from("C:/outside/Loose.txt"),
                            ItemFacts::default(),
                        )],
                    },
                    BOUNDS,
                )
                .is_applied()
        );
        let layer_item = target.layer().items()[0].id;
        assert_eq!(layer_item, layout.spaces[0].items()[0].id);

        let prepared = layout.prepare_restore(
            &target,
            &manifest,
            &validation,
            Path::new("C:/new-store"),
            store_name,
        );
        assert_eq!(prepared.omitted_items, 0);
        assert!(prepared.affected_spaces.is_empty());
        // Restored items must receive fresh ids above the layer item.
        let restored_ids: Vec<ItemId> = prepared
            .spaces
            .iter()
            .filter_map(|(_, state)| state.as_ref())
            .flat_map(|(_, space)| space.items().iter().map(|item| item.id))
            .collect();
        assert!(!restored_ids.is_empty());
        assert!(restored_ids.iter().all(|id| *id != layer_item));
        assert!(
            target
                .apply(
                    Command::RestoreSpaces {
                        spaces: prepared.spaces,
                    },
                    BOUNDS,
                )
                .is_applied()
        );
        assert!(target.layer().item(layer_item).is_some());
    }

    #[test]
    fn prepare_restore_omits_missing_rewrites_store_and_preserves_tabs() {
        use crate::id::GroupId;
        use crate::tabs::TabMembership;

        let mut desktop = desktop_with_items();
        let space_a = desktop.spaces()[0].id;
        let space_b = desktop.spaces()[1].id;
        let tab = Some(TabMembership {
            group: GroupId(7),
            order: 0,
            active: true,
        });
        desktop.space_mut(space_a).unwrap().tab = tab;
        let layout = LayoutSnapshot::from_desktop(&desktop);
        let manifest = StoreManifest::from_spaces(&layout.spaces, store_name);
        // Report App.lnk as missing.
        let validation = validate_manifest(&layout, &manifest, &[]);
        assert_eq!(validation.missing, ["App.lnk"]);

        // Add an extra space on current desktop that the snapshot does not have.
        assert!(
            desktop
                .apply(
                    Command::CreateSpace {
                        title: "Extra".into(),
                        at: Point::new(0, 0),
                        size: Size::new(200, 120),
                        locked: false,
                        icon: SpaceIcon::None,
                        view: SpaceView::default(),
                    },
                    BOUNDS,
                )
                .is_applied()
        );
        let extra_id = desktop.spaces().last().unwrap().id;

        let prepared = layout.prepare_restore(
            &desktop,
            &manifest,
            &validation,
            Path::new("C:/new-store"),
            store_name,
        );
        assert_eq!(prepared.omitted_items, 1);
        assert_eq!(prepared.affected_spaces, [space_a]);
        assert!(
            prepared
                .spaces
                .iter()
                .any(|(id, state)| *id == extra_id && state.is_none())
        );

        let restored_a = prepared
            .spaces
            .iter()
            .find_map(|(id, state)| (*id == space_a).then_some(state.as_ref()?.1.clone()))
            .unwrap();
        assert_eq!(restored_a.tab, tab);
        assert_eq!(restored_a.items().len(), 1);
        assert_eq!(
            restored_a.items()[0].path,
            PathBuf::from("C:/outside/Notes.txt")
        );

        assert!(
            desktop
                .apply(
                    Command::RestoreSpaces {
                        spaces: prepared.spaces,
                    },
                    BOUNDS,
                )
                .is_applied()
        );
        assert!(desktop.space(extra_id).is_none());
        assert!(desktop.space(space_a).is_some());
        assert!(desktop.space(space_b).is_some());
    }

    #[test]
    fn prepare_restore_empty_snapshot_removes_all_spaces() {
        let mut desktop = desktop_with_items();
        let empty = LayoutSnapshot::default();
        let prepared = empty.prepare_restore(
            &desktop,
            &StoreManifest::default(),
            &ManifestValidation::default(),
            Path::new("C:/store"),
            store_name,
        );
        assert_eq!(prepared.spaces.len(), 2);
        assert!(prepared.spaces.iter().all(|(_, state)| state.is_none()));
        assert!(
            desktop
                .apply(
                    Command::RestoreSpaces {
                        spaces: prepared.spaces,
                    },
                    BOUNDS,
                )
                .is_applied()
        );
        assert!(desktop.spaces().is_empty());
    }
}
