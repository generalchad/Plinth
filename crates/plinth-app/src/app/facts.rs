//! Keeping a normal space's items in step with their files. An item's size,
//! dates, and attributes are read when it is added and go stale as its file
//! changes, and a file can be deleted while Plinth is closed. So at
//! startup the icon worker reads every item's file, off this thread, and
//! what it hands back is applied here: fresh facts, and the items whose
//! files are gone. A lens needs none of this: every listing brings its items.

use std::path::{Path, PathBuf};

use plinth_core::{Command, Desktop, ItemFacts, ItemId, SpaceId, Touched};
use plinth_platform::{FactBatch, FolderListing};

use super::App;
use super::effect::Effect;
use crate::storage::ItemStore;

impl App {
    /// Whether any normal space currently lists an item directly inside the
    /// managed storage folder, without touching the disk.
    pub(super) fn has_stored_items(&self) -> bool {
        self.config.desktop.spaces().iter().any(|space| {
            !space.is_lens()
                && space
                    .items()
                    .iter()
                    .any(|item| self.storage.matches_refresh_path(&item.path))
        })
    }

    /// Asks the worker to read every normal space's items again.
    /// `Event::ItemFactsRead` brings each space's batch back.
    pub(super) fn request_item_facts(&mut self) {
        for (space, items) in fact_requests(&self.config.desktop, None) {
            self.icons.read_item_facts(space, items);
        }
    }

    /// Handles a settled watch event for the managed storage folder. Only a
    /// live notification for the store root queues a fact refresh; an
    /// unavailable or refused folder never drops listed items (ROADMAP D3).
    pub(super) fn on_store_listing(&mut self, folder: &Path, listing: FolderListing) {
        for (space, items) in
            store_refresh_requests(&self.config.desktop, &self.storage, folder, &listing)
        {
            self.icons.read_item_facts(space, items);
        }
    }

    /// Takes the batches the worker has finished. `apply_item_facts`, which
    /// runs after every event, applies them.
    pub(super) fn collect_item_facts(&mut self) {
        self.held_facts.extend(self.icons.take_item_facts());
    }

    /// Applies the batches collected so far and returns what the spaces they
    /// changed owe. While an undo entry is open they wait for it to finish:
    /// a change dispatched now would join the user's action, and undoing
    /// that would put the old facts, or a pruned item, back.
    pub(super) fn apply_item_facts(&mut self) -> Vec<Effect> {
        if self.held_facts.is_empty() || self.undo.is_recording() {
            return Vec::new();
        }
        std::mem::take(&mut self.held_facts)
            .into_iter()
            .flat_map(|batch| self.apply_fact_batch(batch))
            .collect()
    }

    /// Drops the items of one batch whose files are gone, then writes the
    /// facts read for the rest as one `RefreshItemFacts`. Any entry whose item
    /// moved, was removed, or now holds a different path is dropped before
    /// `remove_gone` or `RefreshItemFacts` runs.
    fn apply_fact_batch(&mut self, batch: FactBatch) -> Vec<Effect> {
        let FactBatch { space, facts, gone } = batch;
        let Some(CurrentBatch {
            facts: current_facts,
            gone: current_gone,
        }) = filter_current_batch(&self.config.desktop, space, facts, gone)
        else {
            return Vec::new();
        };
        let had_stored = self.has_stored_items();
        let pruned = self.remove_gone(space, &current_gone);
        let read = current_facts.len();
        let at = self.space_center(space);
        let refreshed = self
            .dispatch(
                Command::RefreshItemFacts {
                    space,
                    facts: current_facts,
                },
                at,
            )
            .is_applied();
        tracing::debug!(%space, read, pruned, refreshed, "read a space's items again");
        let mut effects = Vec::new();
        if pruned > 0 || refreshed {
            effects.push(Effect::Refresh(Touched {
                spaces: vec![space],
                layer: false,
            }));
        }
        if pruned > 0 {
            effects.push(Effect::RefreshTray);
            if had_stored && !self.has_stored_items() {
                effects.push(Effect::SyncWatches);
            }
        }
        if !effects.is_empty() {
            effects.push(Effect::ScheduleSave);
        }
        effects
    }
}

struct CurrentBatch {
    facts: Vec<(ItemId, ItemFacts)>,
    gone: Vec<ItemId>,
}

/// Keeps only the entries of a worker batch whose item still lives in `space`
/// at the exact path the worker read, rejecting stale results after a rename,
/// move, or deletion before any removal or fact update runs.
fn filter_current_batch(
    desktop: &Desktop,
    space_id: SpaceId,
    facts: Vec<(ItemId, PathBuf, ItemFacts)>,
    gone: Vec<(ItemId, PathBuf)>,
) -> Option<CurrentBatch> {
    let space = desktop.space(space_id)?;
    if space.is_lens() {
        return None;
    }
    let matches_now = |id: ItemId, path: &Path| {
        space
            .item(id)
            .is_some_and(|item| item.path.as_path() == path)
    };
    let facts = facts
        .into_iter()
        .filter(|(id, path, _)| matches_now(*id, path))
        .map(|(id, _, facts)| (id, facts))
        .collect();
    let gone = gone
        .into_iter()
        .filter(|(id, path)| matches_now(*id, path))
        .map(|(id, _)| id)
        .collect();
    Some(CurrentBatch { facts, gone })
}

/// What a store-watch event asks the fact worker to read. Unavailable, refused,
/// moved, or mismatched-folder notifications queue nothing.
fn store_refresh_requests(
    desktop: &Desktop,
    store: &ItemStore,
    folder: &Path,
    listing: &FolderListing,
) -> Vec<(SpaceId, Vec<(ItemId, PathBuf)>)> {
    if !store.is_store_root(folder) {
        tracing::debug!(
            listed = %folder.display(),
            "dropped a store watch event for another folder"
        );
        return Vec::new();
    }
    match listing {
        FolderListing::Listed(_) => fact_requests(desktop, Some(store)),
        FolderListing::Unavailable(reason) => {
            tracing::debug!(
                ?reason,
                folder = %folder.display(),
                "storage folder is unavailable; keeping stored items"
            );
            Vec::new()
        }
        FolderListing::Refused | FolderListing::Moved { .. } => {
            tracing::debug!(
                folder = %folder.display(),
                ?listing,
                "ignoring non-store listing for managed storage"
            );
            Vec::new()
        }
    }
}

/// Startup includes files listed in place. A store change only concerns
/// items in that folder. A lens gets its facts from its own listing.
fn fact_requests(
    desktop: &Desktop,
    only_store: Option<&ItemStore>,
) -> Vec<(SpaceId, Vec<(ItemId, PathBuf)>)> {
    desktop
        .spaces()
        .iter()
        .filter(|space| !space.is_lens())
        .filter_map(|space| {
            let items: Vec<_> = space
                .items()
                .iter()
                .filter(|item| {
                    only_store.is_none_or(|store| store.matches_refresh_path(&item.path))
                })
                .map(|item| (item.id, item.path.clone()))
                .collect();
            (!items.is_empty()).then_some((space.id, items))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use plinth_config::{Config, ConfigStore};
    use plinth_core::geometry::Point;
    use plinth_core::source::FolderEntry;
    use plinth_core::{CloudStatus, ItemFacts, ItemKind, Rect};

    use crate::app::undo::StepOutcome;
    use crate::fixtures::{add_item, create_lens, create_space, sync_lens};

    use super::*;

    fn test_app() -> App {
        let store = ConfigStore::with_path("C:/nowhere/plinth.toml");
        App::new(Config::new(), store, false)
    }

    fn sized(size: u64) -> ItemFacts {
        ItemFacts {
            size: Some(size),
            ..ItemFacts::default()
        }
    }

    fn size_of(app: &App, item: ItemId) -> Option<u64> {
        app.config.desktop.item(item).and_then(|item| item.size)
    }

    /// A batch that read `facts` and found no file gone.
    fn read(space: SpaceId, facts: Vec<(ItemId, PathBuf, ItemFacts)>) -> FactBatch {
        FactBatch {
            space,
            facts,
            gone: Vec::new(),
        }
    }

    /// A batch that read nothing and found `gone`'s files gone.
    fn gone(space: SpaceId, gone: Vec<(ItemId, PathBuf)>) -> FactBatch {
        FactBatch {
            space,
            facts: Vec::new(),
            gone,
        }
    }

    fn path_of(app: &App, item: ItemId) -> PathBuf {
        app.config.desktop.item(item).unwrap().path.clone()
    }

    fn repaint(space: SpaceId) -> Effect {
        Effect::Refresh(Touched {
            spaces: vec![space],
            layer: false,
        })
    }

    /// A file that exists for a test, removed on drop.
    struct RealFile(PathBuf);

    impl RealFile {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir()
                .join(format!("plinth-facts-test-{name}-{}", std::process::id()));
            std::fs::write(&path, "x").unwrap();
            Self(path)
        }
    }

    impl Drop for RealFile {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    #[test]
    fn a_batch_updates_its_space_and_owes_a_repaint_and_a_save() {
        let mut app = test_app();
        let id = create_space(&mut app.config.desktop, "Work", Rect::new(16, 32, 320, 208));
        let item = add_item(&mut app.config.desktop, id, "C:/missing/a.txt");
        let path = path_of(&app, item);
        app.held_facts.push(read(id, vec![(item, path, sized(42))]));

        let effects = app.apply_item_facts();

        assert_eq!(size_of(&app, item), Some(42));
        assert_eq!(effects, vec![repaint(id), Effect::ScheduleSave]);
        assert!(app.held_facts.is_empty());
        assert_eq!(app.undo.undo_label(), None, "a refresh is not an action");
    }

    #[test]
    fn a_refresh_leaves_undo_available() {
        let mut app = test_app();
        let id = create_space(&mut app.config.desktop, "Work", Rect::new(16, 32, 320, 208));
        let item = add_item(&mut app.config.desktop, id, "C:/missing/a.txt");
        let path = path_of(&app, item);
        app.record_effects(
            "Rename space",
            Command::RenameSpace {
                id,
                title: "Play".into(),
            },
            Point::default(),
            Vec::new(),
        );
        assert_eq!(app.undo.undo_label(), Some("Rename space"));

        app.held_facts.push(read(id, vec![(item, path, sized(42))]));
        assert!(!app.apply_item_facts().is_empty());

        assert_eq!(app.undo.undo_label(), Some("Rename space"));
        assert!(matches!(app.apply_undo(), StepOutcome::Applied { .. }));
        assert_eq!(app.config.desktop.space(id).unwrap().title(), "Work");
        assert!(matches!(app.apply_redo(), StepOutcome::Applied { .. }));
        assert_eq!(app.config.desktop.space(id).unwrap().title(), "Play");
    }

    #[test]
    fn a_batch_waits_for_an_open_undo_entry_and_stays_out_of_it() {
        let mut app = test_app();
        let id = create_space(&mut app.config.desktop, "Work", Rect::new(16, 32, 320, 208));
        let item = add_item(&mut app.config.desktop, id, "C:/missing/a.txt");
        let path = path_of(&app, item);

        // A drag in progress holds an entry open between events.
        app.undo.begin("Move space");
        app.held_facts.push(read(id, vec![(item, path, sized(42))]));
        assert_eq!(app.apply_item_facts(), vec![]);
        assert_eq!(size_of(&app, item), None, "nothing is applied yet");
        assert_eq!(app.held_facts.len(), 1, "and nothing is lost");

        app.undo.finish(&app.config.desktop);
        assert!(!app.apply_item_facts().is_empty());
        assert_eq!(size_of(&app, item), Some(42));
        assert_eq!(app.undo.undo_label(), None, "the drag's entry never saw it");
    }

    #[test]
    fn a_batch_that_changes_nothing_owes_nothing() {
        let mut app = test_app();
        let id = create_space(&mut app.config.desktop, "Work", Rect::new(16, 32, 320, 208));
        let item = add_item(&mut app.config.desktop, id, "C:/missing/a.txt");
        let path = path_of(&app, item);
        let lens = create_lens(
            &mut app.config.desktop,
            "Lens",
            Rect::new(400, 32, 320, 208),
            "C:/missing/folder",
        );
        app.held_facts = vec![
            read(id, vec![(item, path.clone(), ItemFacts::default())]),
            read(lens, vec![(ItemId(900), path.clone(), sized(1))]),
            read(SpaceId(900), vec![(item, path.clone(), sized(1))]),
            gone(id, vec![(ItemId(900), path.clone())]),
            gone(SpaceId(900), vec![(item, path)]),
        ];

        assert_eq!(app.apply_item_facts(), vec![]);
        assert!(app.held_facts.is_empty());
        assert_eq!(size_of(&app, item), None);
        assert!(app.config.desktop.item(item).is_some());
    }

    #[test]
    fn an_item_whose_file_is_gone_is_dropped_and_the_rest_refreshed() {
        let mut app = test_app();
        let id = create_space(&mut app.config.desktop, "Work", Rect::new(16, 32, 320, 208));
        let kept_file = RealFile::new("kept");
        let kept = add_item(&mut app.config.desktop, id, &kept_file.0.to_string_lossy());
        // `C:\` answers and holds no such folder, so this file is gone.
        let deleted = add_item(&mut app.config.desktop, id, "C:/missing/a.txt");
        app.held_facts.push(FactBatch {
            space: id,
            facts: vec![(kept, path_of(&app, kept), sized(42))],
            gone: vec![(deleted, path_of(&app, deleted))],
        });

        let effects = app.apply_item_facts();

        assert!(app.config.desktop.item(deleted).is_none());
        assert_eq!(size_of(&app, kept), Some(42));
        assert_eq!(
            effects,
            vec![repaint(id), Effect::RefreshTray, Effect::ScheduleSave]
        );
    }

    #[test]
    fn an_item_is_kept_when_its_file_is_there_or_cannot_be_reached_now() {
        let mut app = test_app();
        let id = create_space(&mut app.config.desktop, "Work", Rect::new(16, 32, 320, 208));
        // Renamed since the worker read its old path, or back since.
        let there_file = RealFile::new("there");
        let there = add_item(&mut app.config.desktop, id, &there_file.0.to_string_lossy());
        // No drive or share answers for a path without one.
        let out_of_reach = add_item(&mut app.config.desktop, id, "no-root/a.txt");
        app.held_facts.push(gone(
            id,
            vec![
                (there, path_of(&app, there)),
                (out_of_reach, path_of(&app, out_of_reach)),
            ],
        ));

        assert_eq!(app.apply_item_facts(), vec![]);
        assert!(app.config.desktop.item(there).is_some());
        assert!(app.config.desktop.item(out_of_reach).is_some());
    }

    #[test]
    fn stale_paths_are_rejected_before_removal_or_refresh() {
        let mut app = test_app();
        let id = create_space(&mut app.config.desktop, "Work", Rect::new(16, 32, 320, 208));
        // Even when the current path is missing on disk, a stale batch from an
        // earlier path must not remove or update the renamed item.
        let renamed = add_item(&mut app.config.desktop, id, "C:/missing/new-name.lnk");
        app.held_facts.push(FactBatch {
            space: id,
            facts: vec![(renamed, PathBuf::from("C:/missing/old-name.lnk"), sized(99))],
            gone: vec![(renamed, PathBuf::from("C:/missing/old-name.lnk"))],
        });

        assert_eq!(app.apply_item_facts(), vec![]);
        assert!(app.config.desktop.item(renamed).is_some());
        assert_eq!(size_of(&app, renamed), None);
    }

    #[test]
    fn store_watch_refreshes_only_on_a_listed_store_root() {
        let store = ItemStore::new("C:/missing/storage");
        let mut desktop = Desktop::default();
        let work = create_space(&mut desktop, "Work", Rect::new(16, 32, 320, 208));
        let stored = add_item(&mut desktop, work, "C:/missing/storage/a.lnk");
        add_item(&mut desktop, work, "C:/outside/b.lnk");

        assert_eq!(
            store_refresh_requests(
                &desktop,
                &store,
                Path::new("C:/missing/storage"),
                &FolderListing::Listed(Default::default()),
            ),
            [(
                work,
                vec![(stored, PathBuf::from("C:/missing/storage/a.lnk"))]
            )]
        );
        for listing in [
            FolderListing::Unavailable(plinth_core::UnavailableReason::Missing),
            FolderListing::Unavailable(plinth_core::UnavailableReason::Network),
            FolderListing::Refused,
            FolderListing::Moved {
                to: PathBuf::from("C:/missing/elsewhere"),
            },
        ] {
            assert!(
                store_refresh_requests(&desktop, &store, Path::new("C:/missing/storage"), &listing)
                    .is_empty(),
                "{listing:?} must not trigger a refresh or removal"
            );
        }
        assert!(
            store_refresh_requests(
                &desktop,
                &store,
                Path::new("C:/missing/other"),
                &FolderListing::Listed(Default::default()),
            )
            .is_empty()
        );
    }

    #[test]
    fn every_normal_space_with_items_is_asked_for_and_no_lens() {
        let mut desktop = Desktop::default();
        let work = create_space(&mut desktop, "Work", Rect::new(16, 32, 320, 208));
        let first = add_item(&mut desktop, work, "C:/missing/a.txt");
        let second = add_item(&mut desktop, work, "C:/missing/b.txt");
        create_space(&mut desktop, "Empty", Rect::new(400, 32, 320, 208));
        create_lens(
            &mut desktop,
            "Lens",
            Rect::new(800, 32, 320, 208),
            "C:/missing/folder",
        );

        assert_eq!(
            fact_requests(&desktop, None),
            [(
                work,
                vec![
                    (first, PathBuf::from("C:/missing/a.txt")),
                    (second, PathBuf::from("C:/missing/b.txt"))
                ]
            )]
        );
    }

    #[test]
    fn a_store_refresh_keeps_only_listed_direct_children_in_their_own_spaces() {
        let store = ItemStore::new("C:/missing/storage");
        let mut desktop = Desktop::default();
        let rect = Rect::new(16, 32, 320, 208);
        let work = create_space(&mut desktop, "Work", rect);
        let first = add_item(&mut desktop, work, "C:/missing/storage/a.lnk");
        let external = add_item(&mut desktop, work, "C:/missing/storage.old/b.lnk");
        let second = add_item(&mut desktop, work, r"c:\MISSING\Storage\legacy.txt");
        let home = create_space(&mut desktop, "Home", rect);
        let third = add_item(&mut desktop, home, "C:/missing/storage/c.url");
        let other = create_space(&mut desktop, "Other", rect);
        let nested = add_item(&mut desktop, other, "C:/missing/storage/sub/d.lnk");
        create_space(&mut desktop, "Empty", rect);

        // Even a synthetic listing with a matching parent belongs to the lens.
        let lens = create_lens(&mut desktop, "Lens", rect, "C:/missing/storage");
        sync_lens(
            &mut desktop,
            lens,
            vec![FolderEntry {
                path: "C:/missing/storage/e.lnk".into(),
                label: String::new(),
                kind: ItemKind::Shortcut,
                size: None,
                modified: None,
                created: None,
                hidden: false,
                cloud_status: CloudStatus::None,
            }],
        );
        assert_eq!(desktop.space(lens).unwrap().items().len(), 1);

        let entry = |id| (id, desktop.item(id).unwrap().path.clone());
        assert_eq!(
            fact_requests(&desktop, Some(&store)),
            [
                (work, vec![entry(first), entry(second)]),
                (home, vec![entry(third)]),
            ]
        );
        assert_eq!(
            fact_requests(&desktop, None),
            [
                (work, vec![entry(first), entry(external), entry(second)]),
                (home, vec![entry(third)]),
                (other, vec![entry(nested)]),
            ]
        );
    }
}
