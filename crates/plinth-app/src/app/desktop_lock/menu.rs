//! What the desktop lock greys in Plinth's own menus (D57): which entries
//! arrange, one pass that greys them in a finished entry list, and the three
//! ways to show a menu, which every menu goes through so none can forget it.

use std::path::PathBuf;

use plinth_core::geometry::Point;
use plinth_core::{LayoutTemplateMode, SpaceId};
use plinth_platform::{ItemMenuChoice, MenuEntry, Ui};

use crate::app::{
    ADD_TO_GROUP_MENU, App, MONITOR_MENU, MOVE_TO_PAGE_MENU, MenuId, UNDO_HISTORY_MENU,
};

/// Whether choosing `id` rearranges spaces, lenses, or their items, which the
/// lock refuses. Exhaustive with no wildcard, so a new entry must say which
/// it is; the entries left allowed only open, show, or change how things
/// look.
fn arranges(id: MenuId) -> bool {
    match id {
        // A space's position and size.
        MenuId::Lock | MenuId::Fit | MenuId::SnapAllSpaces | MenuId::AutoArrangeAll => true,
        // Making, naming, and removing spaces, lenses, and items.
        MenuId::NewSpace
        | MenuId::NewLens
        | MenuId::NewSpaceHere
        | MenuId::NewLensHere
        | MenuId::NewSpaceWithItems
        | MenuId::NewCollection
        | MenuId::Delete
        | MenuId::Rename
        | MenuId::RenameItem
        | MenuId::NewShortcutApps
        | MenuId::NewShortcutCustom
        | MenuId::PasteShortcut
        | MenuId::AddFiles
        | MenuId::OrganizeDesktop
        | MenuId::ChangeFolder => true,
        MenuId::Undo | MenuId::Redo => true,
        // The order of items.
        MenuId::FoldersFirst
        | MenuId::KeepSorted
        | MenuId::SortByName
        | MenuId::SortByModified
        | MenuId::SortByKind
        | MenuId::SortBySize
        | MenuId::SortByCreated
        | MenuId::SortByStatus
        | MenuId::SortAscending
        | MenuId::SortDescending
        | MenuId::ArrangeSpace => true,
        MenuId::GroupNone
        | MenuId::GroupByName
        | MenuId::GroupByModified
        | MenuId::GroupByKind
        | MenuId::GroupBySize
        | MenuId::GroupByCreated
        | MenuId::GroupByStatus
        | MenuId::GroupAscending
        | MenuId::GroupDescending => true,
        // Tabs that join, leave, or make a space.
        MenuId::DetachTab
        | MenuId::FilterTabPictures
        | MenuId::FilterTabDocuments
        | MenuId::FilterTabVideos
        | MenuId::FilterTabMusic
        | MenuId::FilterTabArchives
        | MenuId::FilterTabInstallers
        | MenuId::FilterTabCustom
        | MenuId::RestoreSnapshot
        | MenuId::PinToAllPages => true,
        // Opening, showing, and looks: allowed.
        MenuId::Fold
        | MenuId::PinUnfolded
        | MenuId::FoldAllSpaces
        | MenuId::UnfoldAllSpaces
        | MenuId::PauseTakeover
        | MenuId::Settings
        | MenuId::SpaceSettings
        | MenuId::ToggleVisible
        | MenuId::QuickHide
        | MenuId::NeverHide
        | MenuId::Peek
        | MenuId::Exit
        | MenuId::CheckUpdates
        | MenuId::InstallUpdate
        | MenuId::Debug
        | MenuId::LockDesktop
        | MenuId::OpenFolder
        | MenuId::GoToLensFolder
        | MenuId::FilterItems
        | MenuId::ShowHidden
        | MenuId::ExportSnapshot
        | MenuId::ExportFullBackup => false,
        MenuId::Opacity100
        | MenuId::Opacity80
        | MenuId::Opacity60
        | MenuId::Opacity40
        | MenuId::Opacity20
        | MenuId::SpaceTint
        | MenuId::SpaceText
        | MenuId::ResetAppearance => false,
        MenuId::IconSizeSmall
        | MenuId::IconSizeMedium
        | MenuId::IconSizeLarge
        | MenuId::IconSizeXLarge
        | MenuId::ViewIcons
        | MenuId::ViewExtraLargeIcons
        | MenuId::ViewLargeIcons
        | MenuId::ViewMediumIcons
        | MenuId::ViewSmallIcons
        | MenuId::ViewList
        | MenuId::ViewDetails
        | MenuId::ViewTiles
        | MenuId::ViewContent
        | MenuId::StatusBar
        | MenuId::FileExtensions
        | MenuId::FileThumbnails
        | MenuId::CompactView => false,
        MenuId::ColumnName
        | MenuId::ColumnModified
        | MenuId::ColumnKind
        | MenuId::ColumnSize
        | MenuId::ColumnCreated
        | MenuId::ColumnStatus
        | MenuId::SizeColumnsToFit => false,
        MenuId::TabsToggle | MenuId::TabsPrevPage | MenuId::TabsNextPage => false,
        MenuId::NextDesktopPage
        | MenuId::PrevDesktopPage
        | MenuId::ManagePages
        | MenuId::ShowPageBar
        | MenuId::Overview => false,
        MenuId::PrivacyMode | MenuId::HideFromCapture | MenuId::GlobalPrivacy => false,
    }
}

/// Whether the lock greys the entry with raw `id`. An id the app does not
/// know is left alone: the lock never takes away what it cannot name. The
/// tab-page range switches pages, which stays allowed. Undo can move spaces
/// and files, whichever history entry was chosen.
fn blocks(id: u32) -> bool {
    let arranging = [
        ADD_TO_GROUP_MENU,
        MONITOR_MENU,
        UNDO_HISTORY_MENU,
        MOVE_TO_PAGE_MENU,
    ];
    if arranging.iter().any(|range| range.index(id).is_some()) {
        return true;
    }
    MenuId::from_id(id).is_some_and(arranges)
}

/// Greys what the lock refuses in `entries`, a finished menu. It only ever
/// disables: an entry already greyed stays greyed, and a check mark stays.
/// A submenu whose every entry ends up greyed is greyed too, but one with an
/// entry still usable (a lens's Sort by holds Show hidden files) stays open.
fn grey_blocked(entries: &mut [MenuEntry]) {
    for entry in entries {
        match entry {
            MenuEntry::Separator => {}
            MenuEntry::Item { id, enabled, .. } => {
                if blocks(*id) {
                    *enabled = false;
                }
            }
            MenuEntry::Submenu {
                entries, enabled, ..
            } => {
                grey_blocked(entries);
                if all_greyed(entries) {
                    *enabled = false;
                }
            }
        }
    }
}

/// Greys menu entries disabled by workplace policy (ROADMAP F-83, D48).
fn grey_policy_blocked(
    entries: &mut [MenuEntry],
    settings_disabled: bool,
    updates_disabled: bool,
    spaces_policy_locked: bool,
) {
    for entry in entries {
        match entry {
            MenuEntry::Separator => {}
            MenuEntry::Item { id, enabled, .. } => {
                let blocked = match MenuId::from_id(*id) {
                    Some(MenuId::Settings | MenuId::SpaceSettings | MenuId::ManagePages) => {
                        settings_disabled
                    }
                    Some(MenuId::CheckUpdates | MenuId::InstallUpdate) => updates_disabled,
                    Some(MenuId::LockDesktop) => spaces_policy_locked,
                    _ => false,
                };
                if blocked {
                    *enabled = false;
                }
            }
            MenuEntry::Submenu {
                entries, enabled, ..
            } => {
                grey_policy_blocked(
                    entries,
                    settings_disabled,
                    updates_disabled,
                    spaces_policy_locked,
                );
                if all_greyed(entries) {
                    *enabled = false;
                }
            }
        }
    }
}

/// Greys space-menu entries refused by a workplace layout template's mode
/// (`Locked` or `Flexible`, ROADMAP F-84, D48).
fn grey_template_blocked(entries: &mut [MenuEntry], mode: LayoutTemplateMode, is_lens: bool) {
    if mode == LayoutTemplateMode::Unlocked {
        return;
    }
    for entry in entries {
        match entry {
            MenuEntry::Separator => {}
            MenuEntry::Item { id, enabled, .. } => {
                let raw = *id;
                let blocked_range = mode == LayoutTemplateMode::Locked
                    && [ADD_TO_GROUP_MENU, MONITOR_MENU, MOVE_TO_PAGE_MENU]
                        .iter()
                        .any(|range| range.index(raw).is_some());
                let blocked_item = MenuId::from_id(raw).is_some_and(|menu_id| match mode {
                    LayoutTemplateMode::Unlocked => false,
                    LayoutTemplateMode::Flexible => match menu_id {
                        MenuId::Delete | MenuId::ChangeFolder => true,
                        MenuId::NewShortcutApps
                        | MenuId::NewShortcutCustom
                        | MenuId::PasteShortcut
                        | MenuId::RenameItem => !is_lens,
                        _ => false,
                    },
                    LayoutTemplateMode::Locked => match menu_id {
                        MenuId::Delete
                        | MenuId::Rename
                        | MenuId::Lock
                        | MenuId::Fit
                        | MenuId::ChangeFolder
                        | MenuId::DetachTab
                        | MenuId::PinToAllPages
                        | MenuId::FoldersFirst
                        | MenuId::KeepSorted
                        | MenuId::SortByName
                        | MenuId::SortByModified
                        | MenuId::SortByKind
                        | MenuId::SortBySize
                        | MenuId::SortByCreated
                        | MenuId::SortByStatus
                        | MenuId::SortAscending
                        | MenuId::SortDescending
                        | MenuId::ArrangeSpace
                        | MenuId::GroupNone
                        | MenuId::GroupByName
                        | MenuId::GroupByModified
                        | MenuId::GroupByKind
                        | MenuId::GroupBySize
                        | MenuId::GroupByCreated
                        | MenuId::GroupByStatus
                        | MenuId::GroupAscending
                        | MenuId::GroupDescending => true,
                        MenuId::NewShortcutApps
                        | MenuId::NewShortcutCustom
                        | MenuId::PasteShortcut
                        | MenuId::RenameItem => !is_lens,
                        _ => false,
                    },
                });
                if blocked_range || blocked_item {
                    *enabled = false;
                }
            }
            MenuEntry::Submenu {
                entries, enabled, ..
            } => {
                grey_template_blocked(entries, mode, is_lens);
                if all_greyed(entries) {
                    *enabled = false;
                }
            }
        }
    }
}

/// Whether `entries` hold something to pick and nothing of it is usable.
fn all_greyed(entries: &[MenuEntry]) -> bool {
    let mut pickable = entries
        .iter()
        .filter(|entry| !matches!(entry, MenuEntry::Separator))
        .peekable();
    pickable.peek().is_some()
        && pickable.all(|entry| match entry {
            MenuEntry::Item { enabled, .. } | MenuEntry::Submenu { enabled, .. } => !enabled,
            MenuEntry::Separator => true,
        })
}

impl App {
    /// `grey_blocked` while the desktop is locked, plus policy-disabled menu
    /// entries (`DisableSettings`, `CheckForUpdates = 0`, `LockSpaces`).
    fn grey_for_lock(&self, entries: &mut [MenuEntry]) {
        if self.config.desktop.is_locked() {
            grey_blocked(entries);
        }
        if !self.policy.is_empty() || self.config.desktop.is_policy_locked() {
            grey_policy_blocked(
                entries,
                self.policy.settings_disabled(),
                self.policy.check_for_updates == Some(false),
                self.config.desktop.is_policy_locked(),
            );
        }
    }

    /// Applies per-space template-mode greying to a space menu before it opens.
    pub(in crate::app) fn grey_space_menu_for_template(
        &self,
        id: SpaceId,
        entries: &mut [MenuEntry],
    ) {
        let mode = self.config.desktop.template_space_mode(id);
        if mode == LayoutTemplateMode::Unlocked {
            return;
        }
        let is_lens = self
            .config
            .desktop
            .space(id)
            .is_some_and(plinth_core::Space::is_lens);
        grey_template_blocked(entries, mode, is_lens);
    }

    /// Shows `entries` as a popup menu and returns the chosen id. Every plain
    /// menu is shown through this, so the lock greys it.
    pub(in crate::app) fn popup_menu(
        &self,
        ui: &mut Ui,
        mut entries: Vec<MenuEntry>,
        at: Point,
    ) -> Option<u32> {
        self.grey_for_lock(&mut entries);
        ui.popup_menu(&entries, at)
    }

    /// Shows `entries` and Explorer's menu for `paths`. The lock greys both
    /// Plinth's entries and Explorer's that arrange. It cannot turn on under
    /// the open menu: the hotkey's event waits until this handler returns
    /// (`runtime::dispatch`), so the state the menu opened with holds.
    pub(in crate::app) fn item_menu(
        &self,
        ui: &mut Ui,
        paths: &[PathBuf],
        mut entries: Vec<MenuEntry>,
        at: Point,
    ) -> Option<ItemMenuChoice> {
        self.grey_for_lock(&mut entries);
        ui.item_menu(paths, &entries, at, self.config.desktop.is_locked())
    }

    /// Shows `entries` and Explorer's desktop menu, as `item_menu` does.
    pub(in crate::app) fn desktop_menu(
        &self,
        ui: &mut Ui,
        mut entries: Vec<MenuEntry>,
        at: Point,
    ) -> Option<ItemMenuChoice> {
        self.grey_for_lock(&mut entries);
        ui.desktop_menu(&entries, at, self.config.desktop.is_locked())
    }
}

#[cfg(test)]
mod tests {
    use plinth_config::{Config, ConfigStore};
    use plinth_core::geometry::Rect;

    use crate::app::{TAB_PAGE_MENU, menus::menu_item};
    use crate::fixtures;

    use super::*;

    fn item(id: MenuId) -> MenuEntry {
        menu_item(id, "x")
    }

    fn enabled(entry: &MenuEntry) -> bool {
        match entry {
            MenuEntry::Item { enabled, .. } | MenuEntry::Submenu { enabled, .. } => *enabled,
            MenuEntry::Separator => panic!("a separator has no state"),
        }
    }

    fn greyed(mut entries: Vec<MenuEntry>) -> Vec<MenuEntry> {
        grey_blocked(&mut entries);
        entries
    }

    #[test]
    fn every_menu_entry_is_classified_and_the_spot_list_holds() {
        use MenuId::*;
        let blocked = [
            Lock,
            NewSpace,
            NewLens,
            NewSpaceHere,
            NewLensHere,
            NewSpaceWithItems,
            Delete,
            Fit,
            Rename,
            RenameItem,
            NewShortcutApps,
            NewShortcutCustom,
            PasteShortcut,
            AddFiles,
            Undo,
            Redo,
            ChangeFolder,
            FoldersFirst,
            SortByName,
            SortByModified,
            SortByKind,
            SortBySize,
            SortByCreated,
            SortByStatus,
            SortAscending,
            SortDescending,
            KeepSorted,
            GroupNone,
            GroupByName,
            GroupByModified,
            GroupByKind,
            GroupBySize,
            GroupByCreated,
            GroupByStatus,
            GroupAscending,
            GroupDescending,
            DetachTab,
            FilterTabPictures,
            FilterTabDocuments,
            FilterTabVideos,
            FilterTabMusic,
            FilterTabArchives,
            FilterTabInstallers,
            FilterTabCustom,
            RestoreSnapshot,
            OrganizeDesktop,
            NewCollection,
            PinToAllPages,
            SnapAllSpaces,
            AutoArrangeAll,
            ArrangeSpace,
        ];
        for id in MenuId::ALL {
            assert_eq!(arranges(id), blocked.contains(&id), "{id:?}");
        }
        for id in [
            Fold,
            PinUnfolded,
            FoldAllSpaces,
            UnfoldAllSpaces,
            PauseTakeover,
            Overview,
            Settings,
            SpaceSettings,
            ToggleVisible,
            QuickHide,
            NeverHide,
            Peek,
            Exit,
            LockDesktop,
            ExportSnapshot,
            ExportFullBackup,
            OpenFolder,
            GoToLensFolder,
            FilterItems,
            ShowHidden,
            ViewDetails,
            StatusBar,
            ColumnName,
            SizeColumnsToFit,
            TabsToggle,
            TabsPrevPage,
            TabsNextPage,
            IconSizeLarge,
            Opacity60,
            SpaceTint,
            PrivacyMode,
            GlobalPrivacy,
            CheckUpdates,
            InstallUpdate,
            Debug,
        ] {
            assert!(!arranges(id), "{id:?} stays allowed");
        }
    }

    #[test]
    fn id_ranges_and_strangers_are_told_apart() {
        let group = ADD_TO_GROUP_MENU.id(3).unwrap();
        let page = TAB_PAGE_MENU.id(3).unwrap();
        assert!(blocks(group), "merging into a group arranges");
        assert!(
            blocks(MONITOR_MENU.id(0).unwrap()),
            "moving to a monitor arranges"
        );
        assert!(!blocks(page), "switching a tab's page does not");
        for stranger in [0, 9, 12345, u32::MAX] {
            assert!(!blocks(stranger), "{stranger} is left as it is");
        }
        assert!(blocks(MenuId::Delete as u32));
        assert!(!blocks(MenuId::LockDesktop as u32));
    }

    #[test]
    fn the_lock_greys_the_whole_undo_history_in_a_space_menu() {
        let store = ConfigStore::with_path("C:/nowhere/plinth.toml");
        let mut app = App::new(Config::new(), store, false);
        let id = fixtures::create_space(&mut app.config.desktop, "A", Rect::new(0, 0, 240, 200));
        app.toggle_space_lock(id, Point::new(50, 50));
        app.commit_title(
            id,
            plinth_core::Command::RenameSpace {
                id,
                title: "B".into(),
            },
        );

        let entries = app.space_menu_entries(id, false).unwrap();
        assert_eq!(
            entries[0],
            MenuEntry::submenu(
                "Undo",
                vec![
                    MenuEntry::item(UNDO_HISTORY_MENU.id(0).unwrap(), "1. Rename space"),
                    MenuEntry::item(UNDO_HISTORY_MENU.id(1).unwrap(), "2. Lock space"),
                ]
            )
        );
        let locked = greyed(entries);
        assert!(!enabled(&locked[0]));
        let MenuEntry::Submenu { entries, .. } = &locked[0] else {
            panic!("expected Undo submenu");
        };
        assert!(entries.iter().all(|entry| !enabled(entry)));
    }

    #[test]
    fn snapshots_submenu_stays_open_while_locked_with_restore_greyed() {
        let entries = greyed(vec![crate::app::menus::snapshots_menu()]);
        let MenuEntry::Submenu {
            enabled: submenu_enabled,
            entries: children,
            ..
        } = &entries[0]
        else {
            panic!("expected Snapshots submenu");
        };
        assert!(
            *submenu_enabled,
            "Snapshots submenu stays open while locked"
        );
        let item_state = |target: MenuId| {
            children
                .iter()
                .find_map(|entry| match entry {
                    MenuEntry::Item { id, enabled, .. } if MenuId::from_id(*id) == Some(target) => {
                        Some(*enabled)
                    }
                    _ => None,
                })
                .expect("menu entry present")
        };
        assert!(item_state(MenuId::ExportSnapshot));
        assert!(item_state(MenuId::ExportFullBackup));
        assert!(!item_state(MenuId::RestoreSnapshot));
    }

    #[test]
    fn the_space_menu_s_position_and_plinth_stay_open_while_locked() {
        let store = ConfigStore::with_path("C:/nowhere/plinth.toml");
        let mut app = App::new(Config::new(), store, false);
        let id = fixtures::create_space(&mut app.config.desktop, "A", Rect::new(0, 0, 240, 200));
        let entries = greyed(app.space_menu_entries(id, false).unwrap());
        for name in ["Position", "Plinth"] {
            assert!(
                entries.iter().any(|entry| matches!(
                    entry, MenuEntry::Submenu { label, enabled: true, .. } if label == name
                )),
                "{name} holds entries the lock allows"
            );
        }
    }

    #[test]
    fn a_blocked_entry_is_greyed_and_keeps_its_check() {
        let entries = greyed(vec![
            item(MenuId::KeepSorted).checked(true),
            item(MenuId::Settings),
            MenuEntry::Separator,
            item(MenuId::LockDesktop).checked(true),
        ]);
        assert_eq!(
            entries[0],
            item(MenuId::KeepSorted).checked(true).enabled(false)
        );
        assert_eq!(entries[1], item(MenuId::Settings));
        assert_eq!(entries[2], MenuEntry::Separator);
        assert_eq!(
            entries[3],
            item(MenuId::LockDesktop).checked(true),
            "the switch itself stays usable"
        );
    }

    #[test]
    fn the_pass_never_enables_anything() {
        let before = vec![
            item(MenuId::Settings).enabled(false),
            item(MenuId::Delete).enabled(false),
            MenuEntry::submenu("Gone", vec![item(MenuId::ViewList).enabled(false)]).enabled(false),
        ];
        let after = greyed(before.clone());
        assert_eq!(after, before);
        assert!(after.iter().all(|entry| !enabled(entry)));
    }

    #[test]
    fn a_submenu_of_blocked_entries_is_greyed_and_a_mixed_one_stays_open() {
        let sort = |with_hidden: bool| {
            let mut entries = vec![
                item(MenuId::SortByName),
                item(MenuId::SortBySize),
                MenuEntry::Separator,
                item(MenuId::SortAscending),
                item(MenuId::KeepSorted),
            ];
            if with_hidden {
                entries.push(item(MenuId::ShowHidden));
            }
            MenuEntry::submenu("Sort by", entries)
        };
        let all = greyed(vec![sort(false)]);
        assert!(!enabled(&all[0]), "nothing in it is usable");
        let mixed = greyed(vec![sort(true)]);
        assert!(enabled(&mixed[0]), "Show hidden files stays usable");
        let MenuEntry::Submenu { entries, .. } = &mixed[0] else {
            panic!("still a submenu");
        };
        let states: Vec<bool> = entries
            .iter()
            .filter(|entry| !matches!(entry, MenuEntry::Separator))
            .map(enabled)
            .collect();
        assert_eq!(states, [false, false, false, false, true]);
    }

    #[test]
    fn nested_submenus_grey_from_the_inside_out() {
        let inner = MenuEntry::submenu("Group by", vec![item(MenuId::GroupByName)]);
        let outer = MenuEntry::submenu("Arrange", vec![inner, MenuEntry::Separator]);
        let open = MenuEntry::submenu(
            "View",
            vec![
                MenuEntry::submenu("Group by", vec![item(MenuId::GroupByKind)]),
                item(MenuId::ViewList),
            ],
        );
        let entries = greyed(vec![outer, open]);
        assert!(!enabled(&entries[0]), "its only entry is a greyed submenu");
        assert!(enabled(&entries[1]), "View keeps List");
        let MenuEntry::Submenu { entries: kept, .. } = &entries[1] else {
            panic!("still a submenu");
        };
        assert!(!enabled(&kept[0]) && enabled(&kept[1]));
    }

    #[test]
    fn workplace_policy_greys_settings_updates_and_desktop_lock() {
        let mut entries = vec![
            item(MenuId::Settings),
            item(MenuId::SpaceSettings),
            item(MenuId::ManagePages),
            item(MenuId::CheckUpdates),
            item(MenuId::InstallUpdate),
            item(MenuId::LockDesktop),
            item(MenuId::Exit),
        ];
        grey_policy_blocked(&mut entries, true, true, true);
        for (index, entry) in entries.iter().enumerate().take(6) {
            assert!(!enabled(entry), "entry {index} must be greyed");
        }
        assert!(enabled(&entries[6]), "Exit stays enabled");
    }

    #[test]
    fn an_empty_submenu_and_one_of_separators_are_left_alone() {
        let entries = greyed(vec![
            MenuEntry::submenu("Empty", Vec::new()),
            MenuEntry::submenu("Lines", vec![MenuEntry::Separator]),
        ]);
        assert!(entries.iter().all(enabled));
    }

    #[test]
    fn add_to_group_is_greyed_and_tab_pages_are_not() {
        let entries = greyed(vec![
            MenuEntry::item(ADD_TO_GROUP_MENU.id(0).unwrap(), "Other"),
            MenuEntry::item(TAB_PAGE_MENU.id(0).unwrap(), "Page 1").checked(true),
            MenuEntry::item(777, "Unknown"),
        ]);
        assert!(!enabled(&entries[0]));
        assert!(enabled(&entries[1]));
        assert!(enabled(&entries[2]));
    }

    #[test]
    fn page_mutation_entries_are_greyed_while_navigation_stays_enabled() {
        use crate::app::SWITCH_PAGE_MENU;
        let entries = greyed(vec![
            item(MenuId::PinToAllPages),
            MenuEntry::item(MOVE_TO_PAGE_MENU.id(0).unwrap(), "Work"),
            item(MenuId::NextDesktopPage),
            item(MenuId::PrevDesktopPage),
            item(MenuId::ManagePages),
            MenuEntry::item(SWITCH_PAGE_MENU.id(0).unwrap(), "Work").checked(true),
        ]);
        assert!(!enabled(&entries[0]));
        assert!(!enabled(&entries[1]));
        assert!(enabled(&entries[2]));
        assert!(enabled(&entries[3]));
        assert!(enabled(&entries[4]));
        assert!(enabled(&entries[5]));
    }

    #[test]
    fn menus_are_greyed_only_while_the_desktop_is_locked() {
        let store = ConfigStore::with_path("C:/nowhere/plinth.toml");
        let mut app = App::new(Config::new(), store, false);
        fixtures::create_space(&mut app.config.desktop, "Work", Rect::new(0, 0, 240, 180));
        let entries = || vec![item(MenuId::Delete), item(MenuId::Settings)];

        let mut open = entries();
        app.grey_for_lock(&mut open);
        assert_eq!(open, entries(), "unlocked menus are as before");

        fixtures::apply(
            &mut app.config.desktop,
            plinth_core::Command::SetDesktopLocked { on: true },
        );
        let mut locked = entries();
        app.grey_for_lock(&mut locked);
        assert_eq!(locked[0], item(MenuId::Delete).enabled(false));
        assert_eq!(locked[1], item(MenuId::Settings));
    }

    #[test]
    fn every_scene_carries_whether_the_desktop_takes_drops() {
        let store = ConfigStore::with_path("C:/nowhere/plinth.toml");
        let mut app = App::new(Config::new(), store, false);
        let id = fixtures::create_space(&mut app.config.desktop, "Work", Rect::new(0, 0, 240, 180));
        let surfaces = [crate::app::Surface::Space(id), crate::app::Surface::Desktop];
        assert!(surfaces.iter().all(|&s| !app.view_for(s).desktop_locked));
        fixtures::apply(
            &mut app.config.desktop,
            plinth_core::Command::SetDesktopLocked { on: true },
        );
        assert!(surfaces.iter().all(|&s| app.view_for(s).desktop_locked));
    }

    #[test]
    fn template_modes_grey_blocked_space_menu_entries_by_mode() {
        let mut locked = vec![
            item(MenuId::Delete),
            item(MenuId::Rename),
            item(MenuId::Lock),
            item(MenuId::ChangeFolder),
            item(MenuId::NewShortcutApps),
            item(MenuId::Fold),
        ];
        grey_template_blocked(&mut locked, LayoutTemplateMode::Locked, false);
        assert!(!enabled(&locked[0]), "Locked greys Delete");
        assert!(!enabled(&locked[1]), "Locked greys Rename");
        assert!(!enabled(&locked[2]), "Locked greys Lock");
        assert!(!enabled(&locked[3]), "Locked greys ChangeFolder");
        assert!(
            !enabled(&locked[4]),
            "Locked greys NewShortcut on normal space"
        );
        assert!(enabled(&locked[5]), "Locked keeps Fold enabled");

        let mut flexible_space = vec![
            item(MenuId::Delete),
            item(MenuId::Rename),
            item(MenuId::Lock),
            item(MenuId::ChangeFolder),
            item(MenuId::NewShortcutApps),
            item(MenuId::Fold),
        ];
        grey_template_blocked(&mut flexible_space, LayoutTemplateMode::Flexible, false);
        assert!(!enabled(&flexible_space[0]), "Flexible greys Delete");
        assert!(enabled(&flexible_space[1]), "Flexible allows Rename");
        assert!(enabled(&flexible_space[2]), "Flexible allows Lock");
        assert!(!enabled(&flexible_space[3]), "Flexible greys ChangeFolder");
        assert!(
            !enabled(&flexible_space[4]),
            "Flexible greys NewShortcut on normal template space"
        );
        assert!(enabled(&flexible_space[5]));

        let mut flexible_lens = vec![
            item(MenuId::Delete),
            item(MenuId::ChangeFolder),
            item(MenuId::NewShortcutApps),
        ];
        grey_template_blocked(&mut flexible_lens, LayoutTemplateMode::Flexible, true);
        assert!(!enabled(&flexible_lens[0]));
        assert!(!enabled(&flexible_lens[1]));
        assert!(
            enabled(&flexible_lens[2]),
            "lenses keep folder-level shortcut action enabled"
        );
    }
}
