//! Pure menu entry list builders and choice mappers over plain data.

use plinth_core::source::FolderView;
use plinth_core::{
    Column, Desktop, GroupBy, MonitorId, MonitorInfo, PageId, SortKey, SortRule, Space, SpaceView,
    Theme, ViewMode, find_monitor_for_rect,
};
use plinth_platform::MenuEntry;

use super::super::{
    ADD_TO_GROUP_MENU, COLUMN_MENU_IDS, FILTER_PRESETS, GROUP_MENU_IDS, ICON_SIZE_PRESETS,
    MONITOR_MENU, MOVE_TO_PAGE_MENU, MenuId, NEW_SHORTCUT_ENTRIES, NewShortcut, OPACITY_PRESETS,
    SORT_MENU_IDS, SWITCH_PAGE_MENU, TAB_PAGE_MENU, UNDO_HISTORY_MENU, VIEW_PRESETS,
    icon_size_preset_px,
};
use crate::settings::{DETAILS_COLUMNS, GROUP_NONE, SORT_KEYS, VIEW_MODES, sort_keys};

/// A menu entry for one of the app's menu ids.
pub(in crate::app) fn menu_item(id: MenuId, label: impl Into<String>) -> MenuEntry {
    MenuEntry::item(id as u32, label)
}

/// The "Appearance" submenu for a space drawn with `theme`: tint-opacity
/// presets, custom tint and text colors, and a way back to the global
/// appearance. Every edit customizes the space.
pub(super) fn space_appearance_menu(space: &Space, theme: &Theme) -> MenuEntry {
    let mut entries: Vec<MenuEntry> = OPACITY_PRESETS
        .iter()
        .map(|(id, label, value)| menu_item(*id, *label).checked(theme.tint_opacity == *value))
        .collect();
    entries.push(MenuEntry::Separator);
    let custom_tint = theme.custom_colors && !theme.tint_from_wallpaper;
    entries.push(menu_item(MenuId::SpaceTint, "Custom tint\u{2026}").checked(custom_tint));
    entries.push(menu_item(MenuId::SpaceText, "Custom text\u{2026}").checked(theme.custom_colors));
    entries.push(menu_item(MenuId::ResetAppearance, "Follow All spaces").enabled(space.custom()));
    MenuEntry::submenu("Appearance", entries)
}

/// The "New shortcut" submenu (F-53, F-54), from `NEW_SHORTCUT_ENTRIES`.
/// `can_paste` enables "Paste shortcut" when the clipboard holds shell items.
pub(super) fn new_shortcut_menu(can_paste: bool) -> MenuEntry {
    MenuEntry::submenu("New shortcut", new_shortcut_entries(can_paste))
}

/// The New shortcut choices themselves, for the submenu and the settings
/// window's + tile.
pub(super) fn new_shortcut_entries(can_paste: bool) -> Vec<MenuEntry> {
    let mut entries = Vec::with_capacity(NEW_SHORTCUT_ENTRIES.len() + 1);
    for (id, label, kind) in NEW_SHORTCUT_ENTRIES {
        if kind == NewShortcut::Paste {
            entries.push(MenuEntry::Separator);
        }
        let enabled = kind != NewShortcut::Paste || can_paste;
        entries.push(menu_item(id, label).enabled(enabled));
    }
    entries
}

/// What a "New shortcut" menu id makes, if it is one.
pub(super) fn new_shortcut_choice(choice: MenuId) -> Option<NewShortcut> {
    NEW_SHORTCUT_ENTRIES
        .iter()
        .find(|(id, ..)| *id == choice)
        .map(|(.., kind)| *kind)
}

/// The "View" submenu: one radio item per icon view, checking the space's
/// current mode, then the icon size, and the compact, status bar,
/// file-extension, and thumbnail checks.
/// The extension and thumbnail entries check what the space shows now, which
/// `Automatic` decides with Explorer's own option.
pub(super) fn space_view_menu(
    space: &Space,
    shows_extensions: bool,
    shows_thumbnails: bool,
) -> MenuEntry {
    let mut entries: Vec<MenuEntry> = VIEW_PRESETS
        .iter()
        .map(|(id, mode)| {
            let label = VIEW_MODES
                .iter()
                .find(|(row, ..)| row == mode)
                .map_or("", |(_, label, _)| *label);
            menu_item(*id, label).checked(space.view().mode == *mode)
        })
        .collect();
    let icon_sizes = ICON_SIZE_PRESETS
        .iter()
        .map(|(id, label, value)| {
            let checked = space.view().mode == ViewMode::Icons
                && space.view().icon_size == Some(icon_size_preset_px(*value));
            menu_item(*id, *label).checked(checked)
        })
        .collect();
    entries.extend([
        MenuEntry::Separator,
        MenuEntry::submenu("Icon size", icon_sizes),
        menu_item(MenuId::CompactView, "Compact view").checked(space.view().compact),
        menu_item(MenuId::StatusBar, "Status bar").checked(space.view().status_bar),
        menu_item(MenuId::FileExtensions, "File name extensions").checked(shows_extensions),
        menu_item(MenuId::FileThumbnails, "File thumbnails").checked(shows_thumbnails),
    ]);
    MenuEntry::submenu("View", entries)
}

/// The "Tabs" submenu: Show tabs toggle, Previous/Next page navigation, and
/// a checked list of up to `TAB_PAGE_MENU`'s limit of pages while enabled,
/// then the tab group entries for `targets`.
pub(super) fn space_tabs_menu(
    space: &Space,
    labels: &[String],
    current_page: usize,
    targets: &[GroupTarget],
) -> MenuEntry {
    let enabled = space.tabs().enabled;
    let mut entries = vec![menu_item(MenuId::TabsToggle, "Show tabs").checked(enabled)];
    if enabled {
        let total = labels.len().max(1);
        entries.push(MenuEntry::Separator);
        entries.push(menu_item(MenuId::TabsPrevPage, "Previous page").enabled(current_page > 0));
        entries
            .push(menu_item(MenuId::TabsNextPage, "Next page").enabled(current_page + 1 < total));
        if !labels.is_empty() {
            entries.push(MenuEntry::Separator);
            for (index, label) in labels.iter().enumerate() {
                let Some(id) = TAB_PAGE_MENU.id(index) else {
                    break;
                };
                let text = if label.chars().all(|ch| ch.is_ascii_digit()) {
                    format!("Page {label}")
                } else {
                    label.clone()
                };
                entries.push(MenuEntry::item(id, text).checked(index == current_page));
            }
        }
    }
    entries.push(MenuEntry::Separator);
    entries.extend(tab_group_entries(space, targets));
    MenuEntry::submenu("Tabs", entries)
}

/// A space that another can join as a tab, for "Add to group".
pub(in crate::app) struct GroupTarget {
    pub(in crate::app) title: String,
    /// A locked space takes no tabs.
    pub(in crate::app) enabled: bool,
}

/// The tab group entries of `space`'s menu: "Add to group" with one entry
/// per `targets` (up to `ADD_TO_GROUP_MENU`'s limit), and "Detach tab" for a
/// tab of a group. A locked space can do neither.
fn tab_group_entries(space: &Space, targets: &[GroupTarget]) -> Vec<MenuEntry> {
    let unlocked = !space.locked();
    let joinable: Vec<MenuEntry> = targets
        .iter()
        .enumerate()
        .map_while(|(index, target)| {
            let id = ADD_TO_GROUP_MENU.id(index)?;
            // A `&` in a menu label marks its access key; `&&` shows one.
            let label = target.title.replace('&', "&&");
            Some(MenuEntry::item(id, label).enabled(target.enabled))
        })
        .collect();
    let can_join = unlocked && !joinable.is_empty();
    let mut entries = vec![MenuEntry::submenu("Add to group", joinable).enabled(can_join)];
    if space.tab().is_some() {
        entries.push(menu_item(MenuId::DetachTab, "Detach tab").enabled(unlocked));
    }
    entries
}

/// The Details header's menu: a check per column, on for the ones `view` shows,
/// followed by "Size all columns to fit". Name is always shown, so its entry is
/// on and grey (D18, D25).
pub(super) fn details_header_menu(view: &SpaceView, is_onedrive: bool) -> Vec<MenuEntry> {
    let mut entries: Vec<MenuEntry> = COLUMN_MENU_IDS
        .iter()
        .filter(|(_, column)| is_onedrive || *column != Column::Status)
        .map(|(id, column)| {
            let label = DETAILS_COLUMNS
                .iter()
                .find(|row| row.id == *column)
                .map_or("", |row| row.label);
            let shown = view.columns.iter().any(|spec| spec.id == *column);
            menu_item(*id, label)
                .checked(shown)
                .enabled(*column != Column::Name)
        })
        .collect();
    entries.push(MenuEntry::Separator);
    entries.push(menu_item(
        MenuId::SizeColumnsToFit,
        "Size all columns to fit",
    ));
    entries
}

/// The column a Details header menu choice names, or `None` for any other id.
pub(super) fn column_choice(choice: MenuId) -> Option<Column> {
    COLUMN_MENU_IDS
        .iter()
        .find(|(id, _)| *id == choice)
        .map(|(_, column)| *column)
}

/// The "Sort by" submenu (D17): Explorer's keys as radio items, the
/// direction, then Folders first and Keep sorted. Normal spaces also offer
/// "Arrange items" onto their grid; lenses offer their hidden-files toggle.
/// `Status` is offered only on OneDrive lenses.
pub(super) fn space_sort_menu(
    view: &SpaceView,
    lens: Option<&FolderView>,
    is_onedrive: bool,
    locked: bool,
) -> MenuEntry {
    let rule = view.sort;
    let keys = sort_keys(is_onedrive);
    let mut entries: Vec<MenuEntry> = SORT_MENU_IDS
        .iter()
        .filter(|(_, key)| is_onedrive || *key != SortKey::Status)
        .map(|(id, key)| {
            let label = keys
                .iter()
                .find(|(row, _)| row == key)
                .map_or("", |(_, label)| *label);
            menu_item(*id, label).checked(rule.key == *key)
        })
        .collect();
    entries.extend([
        MenuEntry::Separator,
        menu_item(MenuId::SortAscending, "Ascending").checked(!rule.descending),
        menu_item(MenuId::SortDescending, "Descending").checked(rule.descending),
        MenuEntry::Separator,
        menu_item(MenuId::FoldersFirst, "Folders first").checked(rule.folders_first),
        menu_item(MenuId::KeepSorted, "Keep sorted")
            .checked(lens.is_some() || view.keep_sorted)
            .enabled(lens.is_none()),
    ]);
    if let Some(view) = lens {
        entries.push(menu_item(MenuId::ShowHidden, "Show hidden files").checked(view.show_hidden));
    } else {
        entries.extend([
            MenuEntry::Separator,
            menu_item(MenuId::ArrangeSpace, "Arrange items").enabled(!locked),
        ]);
    }
    MenuEntry::submenu("Sort by", entries)
}

/// The "Group by" submenu, as Explorer's: (None), the keys, then the direction,
/// which means nothing until a key is chosen. `Status` is offered only on
/// OneDrive lenses.
pub(super) fn space_group_menu(view: &SpaceView, is_onedrive: bool) -> MenuEntry {
    let group = view.group;
    let mut entries = vec![menu_item(MenuId::GroupNone, GROUP_NONE).checked(group.is_none())];
    entries.extend(
        GROUP_MENU_IDS
            .iter()
            .filter(|(_, key)| is_onedrive || *key != SortKey::Status)
            .map(|(id, key)| {
                let label = SORT_KEYS
                    .iter()
                    .find(|(row, _)| row == key)
                    .map_or("", |(_, label)| *label);
                menu_item(*id, label).checked(group.is_some_and(|group| group.key == *key))
            }),
    );
    entries.extend([
        MenuEntry::Separator,
        menu_item(MenuId::GroupAscending, "Ascending")
            .checked(group.is_some_and(|group| !group.descending))
            .enabled(group.is_some()),
        menu_item(MenuId::GroupDescending, "Descending")
            .checked(group.is_some_and(|group| group.descending))
            .enabled(group.is_some()),
    ]);
    MenuEntry::submenu("Group by", entries)
}

/// The view a Group by choice leaves, or `None` when `choice` is not one. A key
/// keeps the direction, and a direction needs a key.
pub(super) fn group_after(view: &SpaceView, choice: MenuId) -> Option<SpaceView> {
    let with_group = |group| SpaceView {
        group,
        ..view.clone()
    };
    if let Some((_, key)) = GROUP_MENU_IDS.iter().find(|(id, _)| *id == choice) {
        let descending = view.group.is_some_and(|group| group.descending);
        return Some(with_group(Some(GroupBy {
            key: *key,
            descending,
        })));
    }
    let direction = |descending| {
        view.group.map(|group| {
            with_group(Some(GroupBy {
                descending,
                ..group
            }))
        })
    };
    match choice {
        MenuId::GroupNone => Some(with_group(None)),
        MenuId::GroupAscending => direction(false),
        MenuId::GroupDescending => direction(true),
        _ => None,
    }
}

/// The view a View ▸ choice leaves, or `None` when `choice` is not a view.
pub(super) fn view_after(view: &SpaceView, choice: MenuId) -> Option<SpaceView> {
    VIEW_PRESETS
        .iter()
        .find(|(preset, _)| *preset == choice)
        .map(|(_, mode)| view.with_mode(*mode))
}

/// The view a Keep sorted choice leaves, or `None` when it is not that
/// choice. A lens is always kept sorted, so its entry is greyed and changes
/// nothing (D17).
pub(super) fn keep_sorted_after(view: &SpaceView, choice: MenuId, lens: bool) -> Option<SpaceView> {
    if choice != MenuId::KeepSorted || lens {
        return None;
    }
    Some(SpaceView {
        keep_sorted: !view.keep_sorted,
        ..view.clone()
    })
}

/// The rule a Sort by choice leaves, or `None` when `choice` is not a Sort by
/// entry. A key keeps the direction and folders-first, a direction keeps the
/// key, and Folders first toggles.
pub(super) fn sort_rule_after(rule: SortRule, choice: MenuId) -> Option<SortRule> {
    if let Some((_, key)) = SORT_MENU_IDS.iter().find(|(id, _)| *id == choice) {
        return Some(SortRule { key: *key, ..rule });
    }
    match choice {
        MenuId::SortAscending => Some(SortRule {
            descending: false,
            ..rule
        }),
        MenuId::SortDescending => Some(SortRule {
            descending: true,
            ..rule
        }),
        MenuId::FoldersFirst => Some(SortRule {
            folders_first: !rule.folders_first,
            ..rule
        }),
        _ => None,
    }
}

/// "New space" and "New lens…", in that order, for every menu that creates
/// spaces: the space menu, the tray, and the desktop layer's menu.
fn new_entries() -> [MenuEntry; 2] {
    [
        menu_item(MenuId::NewSpace, "New space"),
        menu_item(MenuId::NewLens, "New lens\u{2026}"),
    ]
}

/// "New collection…" and "Organize desktop…", in that order, for the menus
/// about the whole desktop: the tray and the desktop layer's menu.
fn desktop_entries() -> [MenuEntry; 2] {
    [
        menu_item(MenuId::NewCollection, "New collection\u{2026}"),
        menu_item(MenuId::OrganizeDesktop, "Organize desktop\u{2026}"),
    ]
}

/// A lens's own entries in its space menu. When browsed into a subfolder,
/// "Go to lens folder" sits first so the user can return in one step (F-75).
pub(super) fn lens_folder_entries(browsed: bool) -> Vec<MenuEntry> {
    let mut entries = Vec::with_capacity(3);
    if browsed {
        entries.push(menu_item(MenuId::GoToLensFolder, "Go to lens folder"));
    }
    entries.extend([
        menu_item(MenuId::OpenFolder, "Open folder"),
        menu_item(MenuId::ChangeFolder, "Change folder\u{2026}"),
    ]);
    entries
}

/// A lens's "New filter tab" submenu: the presets, then "Custom…". Grey on
/// a locked lens, which takes no tabs.
pub(super) fn filter_tab_menu(enabled: bool) -> MenuEntry {
    let mut entries: Vec<MenuEntry> = FILTER_PRESETS
        .iter()
        .map(|&(id, title, _)| menu_item(id, title))
        .collect();
    entries.extend([
        MenuEntry::Separator,
        menu_item(MenuId::FilterTabCustom, "Custom\u{2026}"),
    ]);
    MenuEntry::submenu("New filter tab", entries).enabled(enabled)
}

/// A space's "Privacy" submenu (D34): its own Privacy mode, and keeping it
/// out of screen captures.
pub(super) fn privacy_menu(space: &Space) -> MenuEntry {
    MenuEntry::submenu(
        "Privacy",
        vec![
            menu_item(MenuId::PrivacyMode, "Privacy mode").checked(space.privacy()),
            menu_item(MenuId::HideFromCapture, "Hide from screen capture")
                .checked(space.exclude_capture()),
        ],
    )
}

/// The tray's update entry: install a downloaded update, or check.
pub(super) fn update_menu_entry(ready_version: Option<&str>) -> MenuEntry {
    match ready_version {
        Some(version) => menu_item(
            MenuId::InstallUpdate,
            format!("Restart to update to {version}"),
        ),
        None => menu_item(MenuId::CheckUpdates, "Check for updates\u{2026}")
            .enabled(plinth_update::is_configured()),
    }
}

/// The desktop offers only the top action. The tray and spaces offer the
/// whole history, keeping one-click Undo when there is just one choice.
pub(super) fn undo_menu_entries<'a>(
    mut undo: impl ExactSizeIterator<Item = &'a str>,
    redo: Option<&str>,
) -> [MenuEntry; 2] {
    let undo_entry = if undo.len() > 1 {
        let entries = undo
            .enumerate()
            .map_while(|(index, label)| {
                let id = UNDO_HISTORY_MENU.id(index)?;
                Some(MenuEntry::item(id, format!("{}. {label}", index + 1)))
            })
            .collect();
        MenuEntry::submenu("Undo", entries)
    } else if let Some(label) = undo.next() {
        menu_item(MenuId::Undo, format!("Undo {label}"))
    } else {
        menu_item(MenuId::Undo, "Undo").enabled(false)
    };
    let redo_entry = match redo {
        Some(label) => menu_item(MenuId::Redo, format!("Redo {label}")),
        None => menu_item(MenuId::Redo, "Redo").enabled(false),
    };
    [undo_entry, redo_entry]
}

/// The tray's switches, in the order the menu lists them.
pub(super) struct TrayToggles {
    pub(super) visibility: MenuEntry,
    pub(super) quick_hide: MenuEntry,
    pub(super) peek: MenuEntry,
    pub(super) privacy: MenuEntry,
    pub(super) lock: MenuEntry,
    pub(super) pause_takeover: MenuEntry,
}

/// The "Arrange" submenu for the tray and space `Plinth` submenus (M3).
pub(super) fn arrange_menu(
    has_spaces: bool,
    has_snappable: bool,
    has_normal_spaces: bool,
    can_fold_any: bool,
    can_unfold_any: bool,
) -> MenuEntry {
    MenuEntry::submenu(
        "Arrange",
        vec![
            menu_item(MenuId::SnapAllSpaces, "Snap all spaces to grid").enabled(has_snappable),
            menu_item(MenuId::AutoArrangeAll, "Auto-arrange all spaces").enabled(has_normal_spaces),
            MenuEntry::Separator,
            menu_item(MenuId::FoldAllSpaces, "Fold all spaces").enabled(can_fold_any),
            menu_item(MenuId::UnfoldAllSpaces, "Unfold all spaces").enabled(can_unfold_any),
        ],
    )
    .enabled(has_spaces)
}

/// One entry of a space's "Page" submenu (ROADMAP F-12, D40).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::app) struct PageTarget {
    pub(in crate::app) name: String,
    pub(in crate::app) current: bool,
}

/// A space's "Position" submenu (D59): what keeps it where it is, the monitor
/// and desktop page it is on, pinning across pages, and whether Quick-hide
/// leaves it showing.
pub(super) fn space_position_menu(
    space: &Space,
    monitors: &[MonitorInfo],
    pages: &[PageTarget],
    batch: Option<usize>,
) -> MenuEntry {
    let lock_label = match batch {
        Some(n) if space.locked() => format!("Unlock {n} spaces"),
        Some(n) => format!("Lock {n} spaces"),
        None => "Lock position".to_owned(),
    };
    let pin_label = match batch {
        Some(n) if space.pinned() => format!("Unpin {n} spaces from all pages"),
        Some(n) => format!("Pin {n} spaces to all pages"),
        None => "Pin to all pages".to_owned(),
    };
    MenuEntry::submenu(
        "Position",
        vec![
            menu_item(MenuId::Lock, lock_label).checked(space.locked()),
            space_monitor_menu(space, monitors),
            space_page_menu(space, pages),
            menu_item(MenuId::PinToAllPages, pin_label).checked(space.pinned()),
            menu_item(MenuId::NeverHide, "Keep visible in Quick-hide").checked(space.never_hide()),
        ],
    )
}

/// The "Page" submenu for assigning a space to a desktop page on its monitor
/// (ROADMAP F-12, D40).
fn space_page_menu(space: &Space, pages: &[PageTarget]) -> MenuEntry {
    let entries = if pages.is_empty() {
        vec![
            MenuEntry::item(
                MOVE_TO_PAGE_MENU.id(0).unwrap(),
                plinth_core::DEFAULT_PAGE_NAME,
            )
            .checked(true)
            .enabled(false),
        ]
    } else {
        pages
            .iter()
            .enumerate()
            .filter_map(|(index, target)| {
                let id = MOVE_TO_PAGE_MENU.id(index)?;
                Some(MenuEntry::item(id, target.name.clone()).checked(target.current))
            })
            .collect()
    };
    MenuEntry::submenu("Page", entries).enabled(!space.locked() && pages.len() > 1)
}

/// The tray's "Pages" submenu (ROADMAP F-12, D40) together with the ordered
/// [`PageId`]s matching [`SWITCH_PAGE_MENU`] indices.
pub(in crate::app) fn tray_pages_menu(
    desktop: &Desktop,
    monitors: &[MonitorInfo],
    current_monitor: Option<&MonitorId>,
) -> (MenuEntry, Vec<PageId>) {
    let mut buckets: Vec<(Option<MonitorId>, String)> = Vec::new();
    for (index, monitor) in monitors.iter().enumerate() {
        if !desktop.pages_for_monitor(Some(&monitor.id)).is_empty() {
            buckets.push((Some(monitor.id.clone()), monitor.display_label(index)));
        }
    }
    for page in desktop.pages() {
        if !buckets.iter().any(|(mon, _)| mon == &page.monitor) {
            let label = match page.monitor {
                Some(_) => "Disconnected monitor".to_owned(),
                None => "Default".to_owned(),
            };
            buckets.push((page.monitor.clone(), label));
        }
    }

    let show_monitor_prefix = buckets.len() > 1;
    let mut entries = Vec::new();
    let mut page_ids = Vec::new();
    for (monitor, monitor_label) in &buckets {
        for page in desktop.pages_for_monitor(monitor.as_ref()) {
            let Some(id) = SWITCH_PAGE_MENU.id(page_ids.len()) else {
                break;
            };
            let label = if show_monitor_prefix {
                format!("{monitor_label} \u{2014} {}", page.name)
            } else {
                page.name.clone()
            };
            entries.push(MenuEntry::item(id, label).checked(page.active));
            page_ids.push(page.id);
        }
    }
    if !entries.is_empty() {
        entries.push(MenuEntry::Separator);
    }
    let has_multi_page_on_current = desktop.pages_for_monitor(current_monitor).len() > 1;
    entries.extend([
        menu_item(MenuId::NextDesktopPage, "Next page").enabled(has_multi_page_on_current),
        menu_item(MenuId::PrevDesktopPage, "Previous page").enabled(has_multi_page_on_current),
        menu_item(MenuId::ShowPageBar, "Show page switcher").enabled(has_multi_page_on_current),
        MenuEntry::Separator,
        menu_item(MenuId::ManagePages, "Manage pages\u{2026}"),
    ]);
    (MenuEntry::submenu("Pages", entries), page_ids)
}

/// The space menu's "Plinth" submenu (D59): the entries about the whole app
/// rather than the space. `visibility` hides or shows every space.
pub(super) fn plinth_menu(visibility: MenuEntry, arrange: MenuEntry) -> MenuEntry {
    let mut entries = Vec::from(new_entries());
    entries.extend([
        MenuEntry::Separator,
        arrange,
        menu_item(MenuId::Overview, "Desktop overview\u{2026}"),
        menu_item(MenuId::Settings, "Settings\u{2026}"),
        visibility,
        menu_item(MenuId::Exit, "Exit Plinth"),
    ]);
    MenuEntry::submenu("Plinth", entries)
}

/// The "Monitor" submenu for assigning a space to a display (ROADMAP F-19,
/// D38). Shows a disabled checked sentinel when the saved home monitor is
/// currently disconnected.
fn space_monitor_menu(space: &Space, monitors: &[MonitorInfo]) -> MenuEntry {
    let active_id = space
        .monitor()
        .or_else(|| find_monitor_for_rect(space.rect(), monitors).map(|m| &m.id));
    let mut entries = Vec::with_capacity(monitors.len() + 1);
    for (index, monitor) in monitors.iter().enumerate() {
        let Some(id) = MONITOR_MENU.id(index) else {
            break;
        };
        entries.push(
            MenuEntry::item(id, monitor.display_label(index))
                .checked(active_id == Some(&monitor.id)),
        );
    }
    let home_missing = space
        .monitor()
        .is_some_and(|saved| !monitors.iter().any(|monitor| monitor.id == *saved));
    if home_missing && let Some(id) = MONITOR_MENU.id(monitors.len()) {
        entries.push(MenuEntry::Separator);
        entries.push(
            MenuEntry::item(id, "Disconnected monitor")
                .checked(true)
                .enabled(false),
        );
    }
    MenuEntry::submenu("Monitor", entries).enabled(!space.locked() && !monitors.is_empty())
}

/// The tray's "Snapshots" submenu (F-20, D39): export layout snapshot,
/// export full backup (layout + settings), and restore snapshot.
pub(in crate::app) fn snapshots_menu() -> MenuEntry {
    MenuEntry::submenu(
        "Snapshots",
        vec![
            menu_item(MenuId::ExportSnapshot, "Export snapshot\u{2026}"),
            menu_item(MenuId::ExportFullBackup, "Export full backup\u{2026}"),
            MenuEntry::Separator,
            menu_item(MenuId::RestoreSnapshot, "Restore snapshot\u{2026}"),
        ],
    )
}

/// Entries shown at the top of a desktop lasso's menu (ROADMAP D27).
pub(in crate::app) fn lasso_menu_entries(item_count: usize) -> Vec<MenuEntry> {
    let mut entries = vec![
        menu_item(MenuId::NewSpaceHere, "New space here"),
        menu_item(MenuId::NewLensHere, "New lens here\u{2026}"),
    ];
    if item_count > 0 {
        let label = if item_count == 1 {
            "New space with this item".to_owned()
        } else {
            format!("New space with these {item_count} items")
        };
        entries.push(menu_item(MenuId::NewSpaceWithItems, label));
    }
    entries
}

/// Plinth's part of the desktop layer's menu, above Explorer's. Undo and Redo
/// show only with something to do, since Explorer's part may list its own
/// Undo (D59). When `lasso_items` is `Some`, the lasso's entries replace
/// "New space" and "New lens…" at the top (ROADMAP D27).
pub(super) fn desktop_menu_entries(
    undo: Option<&str>,
    redo: Option<&str>,
    visibility: MenuEntry,
    lasso_items: Option<usize>,
) -> Vec<MenuEntry> {
    let actions = undo_menu_entries(undo.into_iter(), redo);
    let usable = |entry: &MenuEntry| matches!(entry, MenuEntry::Item { enabled: true, .. });
    let mut entries = Vec::new();
    if let Some(count) = lasso_items {
        entries.extend(lasso_menu_entries(count));
        entries.push(MenuEntry::Separator);
    }
    let undo_redo: Vec<MenuEntry> = actions.into_iter().filter(usable).collect();
    if !undo_redo.is_empty() {
        entries.extend(undo_redo);
        entries.push(MenuEntry::Separator);
    }
    if lasso_items.is_none() {
        entries.extend(new_entries());
    }
    entries.extend(desktop_entries());
    entries.extend([
        menu_item(MenuId::Settings, "Plinth settings\u{2026}"),
        visibility,
    ]);
    entries
}

/// The tray popup menu entries.
pub(super) fn tray_menu_entries(
    undo: [MenuEntry; 2],
    has_debug: bool,
    toggles: TrayToggles,
    arrange: MenuEntry,
    pages: MenuEntry,
    ready_version: Option<&str>,
) -> Vec<MenuEntry> {
    let [undo_entry, redo_entry] = undo;
    let mut entries = vec![
        undo_entry,
        redo_entry,
        MenuEntry::Separator,
        menu_item(MenuId::Settings, "Settings\u{2026}"),
    ];
    if has_debug {
        entries.push(menu_item(MenuId::Debug, "Debug\u{2026}"));
    }
    entries.extend([
        toggles.visibility,
        toggles.quick_hide,
        toggles.peek,
        toggles.privacy,
        toggles.lock,
        toggles.pause_takeover,
    ]);
    entries.extend(new_entries());
    entries.extend(desktop_entries());
    entries.push(arrange);
    entries.push(snapshots_menu());
    entries.push(pages);
    entries.push(menu_item(MenuId::Overview, "Desktop overview\u{2026}"));
    entries.extend([
        MenuEntry::Separator,
        update_menu_entry(ready_version),
        MenuEntry::Separator,
        menu_item(MenuId::Exit, "Exit Plinth"),
    ]);
    entries
}

/// The view a lens's menu `choice` leaves it with, or `None` when the choice
/// does not change its folder view.
pub(super) fn lens_view_after(view: &FolderView, choice: MenuId) -> Option<FolderView> {
    let mut next = view.clone();
    match choice {
        MenuId::ShowHidden => next.show_hidden = !view.show_hidden,
        _ => return None,
    }
    Some(next)
}

#[cfg(test)]
mod tests {
    use plinth_core::{Rect, SortKey};

    use super::*;

    #[test]
    fn space_monitor_menu_marks_active_and_disconnected_home() {
        use plinth_core::{Command, Desktop, MonitorId};

        let monitors = [
            MonitorInfo {
                id: MonitorId::new("m1"),
                name: "Primary".into(),
                device_name: r"\\.\DISPLAY1".into(),
                rect: Rect::new(0, 0, 1920, 1080),
                work: Rect::new(0, 0, 1920, 1040),
                dpi: 96,
                primary: true,
            },
            MonitorInfo {
                id: MonitorId::new("m2"),
                name: "Side".into(),
                device_name: r"\\.\DISPLAY2".into(),
                rect: Rect::new(1920, 0, 1920, 1080),
                work: Rect::new(1920, 0, 1920, 1040),
                dpi: 144,
                primary: false,
            },
        ];
        let mut desktop = Desktop::new();
        let id = crate::fixtures::create_space(&mut desktop, "Work", Rect::new(100, 100, 240, 160));
        let MenuEntry::Submenu {
            label,
            enabled,
            entries,
        } = space_monitor_menu(desktop.space(id).unwrap(), &monitors)
        else {
            panic!("expected submenu");
        };
        assert_eq!(label, "Monitor");
        assert!(enabled);
        assert_eq!(entries.len(), 2);

        let _ = desktop.apply(
            Command::SetSpaceMonitor {
                id,
                monitor: Some(MonitorId::new("m2")),
                monitors: monitors.to_vec(),
            },
            Rect::new(0, 0, 3840, 1080),
        );
        let MenuEntry::Submenu { entries, .. } =
            space_monitor_menu(desktop.space(id).unwrap(), &monitors[..1])
        else {
            panic!("expected submenu");
        };
        assert!(entries.iter().any(|entry| matches!(
            entry,
            MenuEntry::Item { label, checked: true, enabled: false, .. }
                if label == "Disconnected monitor"
        )));
    }

    #[test]
    fn snapshots_submenu_holds_export_full_backup_and_restore() {
        let MenuEntry::Submenu { label, entries, .. } = snapshots_menu() else {
            panic!("expected a submenu");
        };
        assert_eq!(label, "Snapshots");
        let ids: Vec<Option<MenuId>> = entries
            .iter()
            .filter_map(|entry| match entry {
                MenuEntry::Item { id, .. } => Some(MenuId::from_id(*id)),
                _ => None,
            })
            .collect();
        assert_eq!(
            ids,
            [
                Some(MenuId::ExportSnapshot),
                Some(MenuId::ExportFullBackup),
                Some(MenuId::RestoreSnapshot),
            ]
        );
    }

    #[test]
    fn the_new_shortcut_menu_maps_each_entry_back() {
        let MenuEntry::Submenu { label, entries, .. } = new_shortcut_menu(false) else {
            panic!("expected a submenu");
        };
        assert_eq!(label, "New shortcut");
        let ids: Vec<Option<MenuId>> = entries
            .iter()
            .filter_map(|entry| match entry {
                MenuEntry::Item { id, .. } => Some(MenuId::from_id(*id)),
                _ => None,
            })
            .collect();
        assert_eq!(
            ids,
            [
                Some(MenuId::NewShortcutApps),
                Some(MenuId::NewShortcutCustom),
                Some(MenuId::PasteShortcut)
            ]
        );
        assert_eq!(
            new_shortcut_choice(MenuId::NewShortcutApps),
            Some(NewShortcut::Apps)
        );
        assert_eq!(
            new_shortcut_choice(MenuId::NewShortcutCustom),
            Some(NewShortcut::Custom)
        );
        assert_eq!(
            new_shortcut_choice(MenuId::PasteShortcut),
            Some(NewShortcut::Paste)
        );
        assert_eq!(new_shortcut_choice(MenuId::Fold), None);
    }

    /// The ids and check marks of `entries`' items, in order.
    fn item_checks(entries: &[MenuEntry]) -> Vec<(Option<MenuId>, bool)> {
        entries
            .iter()
            .filter_map(|entry| match entry {
                MenuEntry::Item { id, checked, .. } => Some((MenuId::from_id(*id), *checked)),
                _ => None,
            })
            .collect()
    }

    fn sort_entries(
        view: &SpaceView,
        lens: Option<&FolderView>,
        is_onedrive: bool,
    ) -> Vec<MenuEntry> {
        match space_sort_menu(view, lens, is_onedrive, false) {
            MenuEntry::Submenu { entries, .. } => entries,
            _ => panic!("expected a submenu"),
        }
    }

    fn view_entries(space: &Space, shows_extensions: bool) -> Vec<MenuEntry> {
        match space_view_menu(space, shows_extensions, false) {
            MenuEntry::Submenu { entries, .. } => entries,
            _ => panic!("expected a submenu"),
        }
    }

    fn view_entries_with(
        space: &Space,
        shows_extensions: bool,
        shows_thumbnails: bool,
    ) -> Vec<MenuEntry> {
        match space_view_menu(space, shows_extensions, shows_thumbnails) {
            MenuEntry::Submenu { entries, .. } => entries,
            _ => panic!("expected a submenu"),
        }
    }

    #[test]
    fn the_view_menu_checks_the_space_mode_and_uses_the_table_labels() {
        use crate::fixtures::{apply, create_space};
        use plinth_core::{Command, Desktop, ViewMode};

        let mut desktop = Desktop::new();
        let id = create_space(&mut desktop, "A", Rect::new(0, 0, 100, 100));
        apply(
            &mut desktop,
            Command::SetSpaceView {
                id,
                view: SpaceView::default().with_mode(ViewMode::LargeIcons),
            },
        );
        let entries = view_entries(desktop.space(id).unwrap(), false);
        let checks = item_checks(&entries);
        assert_eq!(
            checks.len(),
            VIEW_PRESETS.len() + 4,
            "the views and the four checks"
        );
        assert_eq!(
            checks.iter().filter(|(_, checked)| *checked).count(),
            1,
            "one radio entry is checked"
        );
        assert_eq!(
            checks
                .iter()
                .find(|(_, checked)| *checked)
                .and_then(|(id, _)| *id),
            Some(MenuId::ViewLargeIcons)
        );
        let labels: Vec<&str> = entries
            .iter()
            .filter_map(|entry| match entry {
                MenuEntry::Item { label, .. } => Some(label.as_str()),
                _ => None,
            })
            .collect();
        let mut expected: Vec<&str> = VIEW_MODES.iter().map(|(_, label, _)| *label).collect();
        expected.push("Compact view");
        expected.push("Status bar");
        expected.push("File name extensions");
        expected.push("File thumbnails");
        assert_eq!(labels, expected);
    }

    #[test]
    fn the_view_menu_thumbnail_check_follows_what_the_space_shows() {
        use crate::fixtures::create_space;
        use plinth_core::Desktop;

        let mut desktop = Desktop::new();
        let id = create_space(&mut desktop, "A", Rect::new(0, 0, 100, 100));
        let space = desktop.space(id).unwrap();
        for (shows, checked) in [(true, true), (false, false)] {
            let entries = view_entries_with(space, false, shows);
            assert_eq!(
                item_checks(&entries)
                    .into_iter()
                    .find(|(id, _)| *id == Some(MenuId::FileThumbnails))
                    .map(|(_, checked)| checked),
                Some(checked),
                "the check follows what the space shows now ({shows})"
            );
        }
    }

    #[test]
    fn the_view_menu_extension_check_follows_what_the_space_shows() {
        use crate::fixtures::create_space;
        use plinth_core::Desktop;

        let mut desktop = Desktop::new();
        let id = create_space(&mut desktop, "A", Rect::new(0, 0, 100, 100));
        let space = desktop.space(id).unwrap();
        for (shows, checked) in [(true, true), (false, false)] {
            let entries = view_entries(space, shows);
            assert_eq!(
                item_checks(&entries)
                    .into_iter()
                    .find(|(id, _)| *id == Some(MenuId::FileExtensions))
                    .map(|(_, checked)| checked),
                Some(checked),
                "the check follows what the space shows now ({shows})"
            );
        }
    }

    #[test]
    fn every_view_has_one_menu_preset_and_one_mode_row() {
        assert_eq!(VIEW_PRESETS.len(), VIEW_MODES.len());
        for (mode, ..) in VIEW_MODES {
            assert_eq!(
                VIEW_PRESETS
                    .iter()
                    .filter(|(_, preset)| *preset == mode)
                    .count(),
                1,
                "{mode:?}"
            );
        }
        for (_, mode) in VIEW_PRESETS {
            assert_eq!(
                VIEW_MODES.iter().filter(|(row, ..)| *row == mode).count(),
                1,
                "{mode:?}"
            );
        }
    }

    #[test]
    fn the_sort_menu_checks_the_rule_and_uses_explorer_order_and_words() {
        let rule = SortRule {
            key: SortKey::Modified,
            descending: true,
            folders_first: true,
        };
        let entries = sort_entries(
            &SpaceView {
                sort: rule,
                ..SpaceView::default()
            },
            None,
            false,
        );
        let labels: Vec<&str> = entries
            .iter()
            .filter_map(|entry| match entry {
                MenuEntry::Item { label, .. } => Some(label.as_str()),
                _ => None,
            })
            .collect();
        let mut expected: Vec<&str> = crate::settings::sort_keys(false)
            .iter()
            .map(|(_, label)| *label)
            .collect();
        expected.extend([
            "Ascending",
            "Descending",
            "Folders first",
            "Keep sorted",
            "Arrange items",
        ]);
        assert_eq!(labels, expected);

        let checked = |entries: &[MenuEntry]| -> Vec<MenuId> {
            item_checks(entries)
                .into_iter()
                .filter(|(_, checked)| *checked)
                .filter_map(|(id, _)| id)
                .collect()
        };
        assert_eq!(
            checked(&entries),
            [
                MenuId::SortByModified,
                MenuId::SortDescending,
                MenuId::FoldersFirst
            ]
        );
        assert_eq!(
            checked(&sort_entries(&SpaceView::default(), None, false)),
            [MenuId::SortByName, MenuId::SortAscending]
        );
    }

    #[test]
    fn a_lens_sort_menu_also_offers_show_hidden() {
        let view = FolderView {
            show_hidden: true,
            ..FolderView::default()
        };
        let checks = item_checks(&sort_entries(&SpaceView::default(), Some(&view), false));
        assert!(checks.contains(&(Some(MenuId::ShowHidden), true)));
        let normal = item_checks(&sort_entries(&SpaceView::default(), None, false));
        assert!(
            !normal.iter().any(|(id, _)| *id == Some(MenuId::ShowHidden)),
            "a normal space has no hidden-files choice"
        );
    }

    /// Whether the item with `id` is enabled in `entries`.
    fn item_enabled(entries: &[MenuEntry], id: MenuId) -> Option<bool> {
        entries.iter().find_map(|entry| match entry {
            MenuEntry::Item {
                id: row, enabled, ..
            } if MenuId::from_id(*row) == Some(id) => Some(*enabled),
            _ => None,
        })
    }

    #[test]
    fn the_keep_sorted_entry_follows_the_view_and_greys_on_a_lens() {
        let kept = SpaceView {
            keep_sorted: true,
            ..SpaceView::default()
        };
        let checks = item_checks(&sort_entries(&kept, None, false));
        assert!(checks.contains(&(Some(MenuId::KeepSorted), true)));
        let normal = sort_entries(&SpaceView::default(), None, false);
        assert_eq!(item_enabled(&normal, MenuId::KeepSorted), Some(true));
        assert!(item_checks(&normal).contains(&(Some(MenuId::KeepSorted), false)));

        let lens = sort_entries(&kept, Some(&FolderView::default()), false);
        assert_eq!(item_enabled(&lens, MenuId::KeepSorted), Some(false));
        assert!(
            item_checks(&lens).contains(&(Some(MenuId::KeepSorted), true)),
            "a lens is always kept sorted"
        );
    }

    #[test]
    fn a_view_choice_keeps_the_sort_rule_and_the_status_bar() {
        let view = SpaceView {
            sort: SortRule {
                key: SortKey::Modified,
                descending: true,
                folders_first: false,
            },
            keep_sorted: false,
            status_bar: true,
            ..SpaceView::default()
        };
        let next = view_after(&view, MenuId::ViewDetails).unwrap();
        assert_eq!(next.mode, plinth_core::ViewMode::Details);
        assert_eq!(next.sort, view.sort);
        assert!(!next.keep_sorted);
        assert!(next.status_bar);
        assert_eq!(view_after(&view, MenuId::KeepSorted), None);
    }

    #[test]
    fn the_group_menu_checks_the_current_grouping() {
        let entries = |view: &SpaceView| match space_group_menu(view, false) {
            MenuEntry::Submenu { entries, .. } => entries,
            _ => panic!("expected a submenu"),
        };
        let view = SpaceView::default();
        let checked = |entries: &[MenuEntry]| -> Vec<MenuId> {
            item_checks(entries)
                .into_iter()
                .filter(|(_, checked)| *checked)
                .filter_map(|(id, _)| id)
                .collect()
        };
        assert_eq!(checked(&entries(&view)), [MenuId::GroupNone]);
        assert_eq!(
            item_enabled(&entries(&view), MenuId::GroupAscending),
            Some(false),
            "no direction without a key"
        );

        let grouped = group_after(&view, MenuId::GroupBySize).unwrap();
        assert_eq!(
            checked(&entries(&grouped)),
            [MenuId::GroupBySize, MenuId::GroupAscending]
        );
        assert_eq!(
            item_enabled(&entries(&grouped), MenuId::GroupDescending),
            Some(true)
        );
    }

    #[test]
    fn a_group_choice_keeps_the_rest_of_the_view() {
        use plinth_core::SortKey;

        let view = SpaceView {
            status_bar: true,
            ..SpaceView::default()
        };
        assert_eq!(group_after(&view, MenuId::Fold), None);
        assert_eq!(
            group_after(&view, MenuId::GroupDescending),
            None,
            "a direction needs a key"
        );
        let by_size = group_after(&view, MenuId::GroupBySize).unwrap();
        assert!(by_size.status_bar);
        let down = group_after(&by_size, MenuId::GroupDescending).unwrap();
        assert_eq!(
            down.group,
            Some(GroupBy {
                key: SortKey::Size,
                descending: true
            })
        );
        let by_name = group_after(&down, MenuId::GroupByName).unwrap();
        assert_eq!(
            by_name.group,
            Some(GroupBy {
                key: SortKey::Name,
                descending: true
            }),
            "a key keeps the direction"
        );
        assert_eq!(
            group_after(&by_name, MenuId::GroupNone).unwrap().group,
            None
        );
    }

    #[test]
    fn every_sort_key_can_group() {
        for (key, _) in SORT_KEYS {
            assert!(GROUP_MENU_IDS.iter().any(|(_, row)| *row == key), "{key:?}");
        }
    }

    #[test]
    fn the_header_menu_checks_the_columns_shown_and_greys_name() {
        let view = SpaceView::default();
        let entries = details_header_menu(&view, false);
        assert_eq!(
            item_checks(&entries),
            [
                (Some(MenuId::ColumnName), true),
                (Some(MenuId::ColumnModified), true),
                (Some(MenuId::ColumnKind), true),
                (Some(MenuId::ColumnSize), true),
                (Some(MenuId::ColumnCreated), false),
                (Some(MenuId::SizeColumnsToFit), false),
            ]
        );
        assert_eq!(item_enabled(&entries, MenuId::ColumnName), Some(false));
        assert_eq!(item_enabled(&entries, MenuId::ColumnSize), Some(true));
        assert_eq!(item_enabled(&entries, MenuId::SizeColumnsToFit), Some(true));
        assert_eq!(entries[COLUMN_MENU_IDS.len() - 1], MenuEntry::Separator);

        let shown = view.with_column_toggled(Column::Created);
        let hidden = shown.with_column_toggled(Column::Size);
        assert_eq!(
            item_checks(&details_header_menu(&hidden, false)),
            [
                (Some(MenuId::ColumnName), true),
                (Some(MenuId::ColumnModified), true),
                (Some(MenuId::ColumnKind), true),
                (Some(MenuId::ColumnSize), false),
                (Some(MenuId::ColumnCreated), true),
                (Some(MenuId::SizeColumnsToFit), false),
            ]
        );

        let onedrive = details_header_menu(&view.with_column_after_name(Column::Status), true);
        assert_eq!(
            item_checks(&onedrive),
            [
                (Some(MenuId::ColumnName), true),
                (Some(MenuId::ColumnStatus), true),
                (Some(MenuId::ColumnModified), true),
                (Some(MenuId::ColumnKind), true),
                (Some(MenuId::ColumnSize), true),
                (Some(MenuId::ColumnCreated), false),
                (Some(MenuId::SizeColumnsToFit), false),
            ]
        );
        assert_eq!(onedrive[COLUMN_MENU_IDS.len()], MenuEntry::Separator);

        let sort_od = item_checks(&sort_entries(&SpaceView::default(), None, true));
        assert!(sort_od.contains(&(Some(MenuId::SortByStatus), false)));
        let sort_plain = item_checks(&sort_entries(&SpaceView::default(), None, false));
        assert!(
            !sort_plain
                .iter()
                .any(|(id, _)| *id == Some(MenuId::SortByStatus))
        );

        let group_od = match space_group_menu(&SpaceView::default(), true) {
            MenuEntry::Submenu { entries, .. } => item_checks(&entries),
            _ => panic!("expected a submenu"),
        };
        assert!(group_od.contains(&(Some(MenuId::GroupByStatus), false)));
        let group_plain = match space_group_menu(&SpaceView::default(), false) {
            MenuEntry::Submenu { entries, .. } => item_checks(&entries),
            _ => panic!("expected a submenu"),
        };
        assert!(
            !group_plain
                .iter()
                .any(|(id, _)| *id == Some(MenuId::GroupByStatus))
        );
    }

    #[test]
    fn a_header_menu_choice_names_its_column() {
        assert_eq!(column_choice(MenuId::ColumnSize), Some(Column::Size));
        assert_eq!(column_choice(MenuId::ColumnCreated), Some(Column::Created));
        assert_eq!(column_choice(MenuId::Fold), None);
    }

    #[test]
    fn every_column_has_a_header_menu_entry() {
        for column in Column::ALL {
            assert!(
                COLUMN_MENU_IDS.iter().any(|(_, row)| *row == column),
                "{column:?}"
            );
        }
    }

    #[test]
    fn keep_sorted_toggles_a_normal_space_only() {
        let view = SpaceView::default();
        let on = keep_sorted_after(&view, MenuId::KeepSorted, false).unwrap();
        assert!(on.keep_sorted);
        assert_eq!(on.sort, view.sort, "the rule is kept");
        let off = keep_sorted_after(&on, MenuId::KeepSorted, false).unwrap();
        assert!(!off.keep_sorted);
        assert_eq!(keep_sorted_after(&view, MenuId::KeepSorted, true), None);
        assert_eq!(keep_sorted_after(&view, MenuId::FoldersFirst, false), None);
    }

    #[test]
    fn every_sort_key_has_one_menu_entry() {
        assert_eq!(SORT_KEYS.len(), SORT_MENU_IDS.len());
        let menu_keys: Vec<SortKey> = SORT_MENU_IDS.iter().map(|(_, key)| *key).collect();
        let table_keys: Vec<SortKey> = SORT_KEYS.iter().map(|(key, _)| *key).collect();
        assert_eq!(menu_keys, table_keys, "the menu follows SORT_KEYS order");
        for (key, _) in SORT_KEYS {
            assert_eq!(
                SORT_MENU_IDS.iter().filter(|(_, row)| *row == key).count(),
                1,
                "{key:?}"
            );
        }
        for (_, key) in SORT_MENU_IDS {
            assert_eq!(
                SORT_KEYS.iter().filter(|(row, _)| *row == key).count(),
                1,
                "{key:?}"
            );
        }
    }

    #[test]
    fn a_sort_choice_changes_only_its_part_of_the_rule() {
        let rule = SortRule {
            key: SortKey::Size,
            descending: true,
            folders_first: true,
        };
        assert_eq!(
            sort_rule_after(rule, MenuId::SortByName),
            Some(SortRule {
                key: SortKey::Name,
                ..rule
            })
        );
        let ascending = sort_rule_after(rule, MenuId::SortAscending).unwrap();
        assert_eq!(
            (ascending.key, ascending.descending),
            (SortKey::Size, false)
        );
        assert!(ascending.folders_first, "the direction keeps folders first");
        let descending = sort_rule_after(rule, MenuId::SortDescending).unwrap();
        assert!(descending.descending);
        let folders = sort_rule_after(rule, MenuId::FoldersFirst).unwrap();
        assert!(!folders.folders_first);
        assert_eq!((folders.key, folders.descending), (SortKey::Size, true));
        assert_eq!(sort_rule_after(rule, MenuId::Fold), None);
    }

    #[test]
    fn a_lenss_hidden_choice_changes_only_the_hidden_flag() {
        let view = FolderView {
            path: "C:/Users/me/Downloads".into(),
            ..FolderView::default()
        };
        let hidden = lens_view_after(&view, MenuId::ShowHidden).unwrap();
        assert!(hidden.show_hidden);
        assert_eq!(hidden.path, view.path);
        assert_eq!(lens_view_after(&view, MenuId::FoldersFirst), None);
        assert_eq!(lens_view_after(&view, MenuId::SortByName), None);
    }

    #[test]
    fn new_lens_follows_new_space() {
        let ids: Vec<Option<MenuId>> = item_checks(&new_entries())
            .into_iter()
            .map(|(id, _)| id)
            .collect();
        assert_eq!(ids, [Some(MenuId::NewSpace), Some(MenuId::NewLens)]);
    }

    #[test]
    fn a_lens_menu_offers_its_folder() {
        let ids: Vec<Option<MenuId>> = item_checks(&lens_folder_entries(false))
            .into_iter()
            .map(|(id, _)| id)
            .collect();
        assert_eq!(ids, [Some(MenuId::OpenFolder), Some(MenuId::ChangeFolder)]);

        let browsed = lens_folder_entries(true);
        let browsed_ids: Vec<Option<MenuId>> = item_checks(&browsed)
            .into_iter()
            .map(|(id, _)| id)
            .collect();
        assert_eq!(
            browsed_ids,
            [
                Some(MenuId::GoToLensFolder),
                Some(MenuId::OpenFolder),
                Some(MenuId::ChangeFolder),
            ]
        );
        assert_eq!(
            browsed[0],
            menu_item(MenuId::GoToLensFolder, "Go to lens folder")
        );
    }

    #[test]
    fn paste_shortcut_follows_a_separator_and_the_clipboard() {
        let empty = new_shortcut_entries(false);
        assert_eq!(empty[2], MenuEntry::Separator);
        assert_eq!(
            empty[3],
            menu_item(MenuId::PasteShortcut, "Paste shortcut").enabled(false)
        );
        let filled = new_shortcut_entries(true);
        assert_eq!(
            filled[3],
            menu_item(MenuId::PasteShortcut, "Paste shortcut").enabled(true)
        );
    }

    #[test]
    fn view_icon_size_checks_the_per_space_view_override() {
        use crate::fixtures::{apply, create_space};
        use plinth_core::{Command, Desktop};

        let mut desktop = Desktop::new();
        let id = create_space(&mut desktop, "Work", Rect::new(0, 0, 100, 100));
        let icon_size_checks = |space: &Space| {
            let MenuEntry::Submenu { entries, .. } = view_entries(space, false)
                .into_iter()
                .find(|entry| matches!(entry, MenuEntry::Submenu { label, .. } if label == "Icon size"))
                .expect("Icon size submenu")
            else {
                unreachable!();
            };
            item_checks(&entries)
        };

        assert!(
            icon_size_checks(desktop.space(id).unwrap())
                .into_iter()
                .all(|(_, checked)| !checked),
            "inheriting All spaces checks no fixed preset"
        );

        apply(
            &mut desktop,
            Command::SetSpaceView {
                id,
                view: SpaceView::default().with_icon_size(Some(icon_size_preset_px(150))),
            },
        );
        assert_eq!(
            icon_size_checks(desktop.space(id).unwrap()),
            [
                (Some(MenuId::IconSizeSmall), false),
                (Some(MenuId::IconSizeMedium), false),
                (Some(MenuId::IconSizeLarge), true),
                (Some(MenuId::IconSizeXLarge), false),
            ]
        );
    }

    #[test]
    fn tabs_submenu_lists_toggle_and_page_navigation_only_when_enabled() {
        use crate::fixtures::{apply, create_space};
        use plinth_core::{Command, Desktop, TabSettings};

        let mut desktop = Desktop::new();
        let id = create_space(&mut desktop, "Work", Rect::new(0, 0, 200, 200));

        let MenuEntry::Submenu { entries, .. } =
            space_tabs_menu(desktop.space(id).unwrap(), &[], 0, &[])
        else {
            panic!("expected submenu");
        };
        assert_eq!(item_checks(&entries), [(Some(MenuId::TabsToggle), false)]);

        apply(
            &mut desktop,
            Command::SetSpaceTabs {
                id,
                tabs: TabSettings {
                    enabled: true,
                    ..TabSettings::default()
                },
            },
        );
        let labels = vec!["1".into(), "2".into(), "3".into()];
        let MenuEntry::Submenu { entries, .. } =
            space_tabs_menu(desktop.space(id).unwrap(), &labels, 1, &[])
        else {
            panic!("expected submenu");
        };
        let checks = item_checks(&entries);
        assert_eq!(checks[0], (Some(MenuId::TabsToggle), true));
        assert_eq!(checks[1], (Some(MenuId::TabsPrevPage), false));
        assert_eq!(checks[2], (Some(MenuId::TabsNextPage), false));
        assert_eq!(checks[3], (None, false));
        assert_eq!(checks[4], (None, true));
        assert_eq!(checks[5], (None, false));
    }

    #[test]
    fn group_entries_offer_other_spaces_and_detach_only_a_tab() {
        use crate::fixtures::{apply, create_space};
        use plinth_core::{Command, Desktop};

        let mut desktop = Desktop::new();
        let a = create_space(&mut desktop, "A & B", Rect::new(0, 0, 200, 200));
        let b = create_space(&mut desktop, "Other", Rect::new(300, 0, 200, 200));
        let targets = [
            GroupTarget {
                title: "A & B".to_owned(),
                enabled: true,
            },
            GroupTarget {
                title: "Locked".to_owned(),
                enabled: false,
            },
        ];
        let lone = tab_group_entries(desktop.space(b).unwrap(), &targets);
        let [
            MenuEntry::Submenu {
                entries, enabled, ..
            },
        ] = lone.as_slice()
        else {
            panic!("a lone space has no Detach tab: {lone:?}");
        };
        assert!(enabled);
        let labels: Vec<(u32, &str, bool)> = entries
            .iter()
            .filter_map(|entry| match entry {
                MenuEntry::Item {
                    id, label, enabled, ..
                } => Some((*id, label.as_str(), *enabled)),
                _ => None,
            })
            .collect();
        assert_eq!(
            labels,
            [
                (ADD_TO_GROUP_MENU.id(0).unwrap(), "A && B", true),
                (ADD_TO_GROUP_MENU.id(1).unwrap(), "Locked", false),
            ]
        );

        apply(
            &mut desktop,
            Command::MergeSpaces {
                source: b,
                target: a,
                index: 1,
            },
        );
        let grouped = tab_group_entries(desktop.space(b).unwrap(), &[]);
        assert!(
            matches!(&grouped[0], MenuEntry::Submenu { enabled: false, .. }),
            "nothing to join"
        );
        assert_eq!(
            item_checks(&grouped[1..]),
            [(Some(MenuId::DetachTab), false)]
        );

        apply(&mut desktop, Command::ToggleLock { id: b });
        let locked = tab_group_entries(desktop.space(b).unwrap(), &targets);
        assert!(matches!(
            &locked[0],
            MenuEntry::Submenu { enabled: false, .. }
        ));
        assert!(matches!(&locked[1], MenuEntry::Item { enabled: false, .. }));
    }

    #[test]
    fn the_filter_tab_menu_lists_every_preset_then_custom() {
        let MenuEntry::Submenu {
            entries, enabled, ..
        } = filter_tab_menu(true)
        else {
            panic!("expected a submenu");
        };
        assert!(enabled);
        let ids: Vec<Option<MenuId>> = item_checks(&entries)
            .into_iter()
            .map(|(id, _)| id)
            .collect();
        let mut expected: Vec<Option<MenuId>> =
            FILTER_PRESETS.iter().map(|&(id, ..)| Some(id)).collect();
        expected.push(Some(MenuId::FilterTabCustom));
        assert_eq!(ids, expected);
        assert!(matches!(
            filter_tab_menu(false),
            MenuEntry::Submenu { enabled: false, .. }
        ));
    }

    #[test]
    fn the_privacy_menu_checks_the_space_s_own_switches() {
        use crate::fixtures::{apply, create_space};
        use plinth_core::{Command, Desktop};

        let mut desktop = Desktop::new();
        let id = create_space(&mut desktop, "A", Rect::new(0, 0, 100, 100));
        apply(
            &mut desktop,
            Command::SetSpaceExcludeCapture { id, on: true },
        );
        let MenuEntry::Submenu { label, entries, .. } = privacy_menu(desktop.space(id).unwrap())
        else {
            panic!("expected a submenu");
        };
        assert_eq!(label, "Privacy");
        assert_eq!(
            item_checks(&entries),
            [
                (Some(MenuId::PrivacyMode), false),
                (Some(MenuId::HideFromCapture), true),
            ]
        );
    }

    fn tray_toggles(lock_on: bool) -> TrayToggles {
        TrayToggles {
            visibility: menu_item(MenuId::ToggleVisible, "Hide spaces"),
            quick_hide: menu_item(MenuId::QuickHide, "Quick-hide").checked(true),
            peek: menu_item(MenuId::Peek, "Peek spaces"),
            privacy: menu_item(MenuId::GlobalPrivacy, "Privacy mode"),
            lock: menu_item(MenuId::LockDesktop, "Lock desktop").checked(lock_on),
            pause_takeover: menu_item(MenuId::PauseTakeover, "Pause desktop takeover"),
        }
    }

    #[test]
    fn the_desktop_menu_lists_undo_and_redo_only_with_something_to_do() {
        let entries = |undo, redo| {
            desktop_menu_entries(
                undo,
                redo,
                menu_item(MenuId::ToggleVisible, "Hide spaces"),
                None,
            )
        };
        let plain = entries(None, None);
        assert_eq!(plain[0], menu_item(MenuId::NewSpace, "New space"));
        let undo = menu_item(MenuId::Undo, "Undo Organize desktop");
        let redo = menu_item(MenuId::Redo, "Redo Rename space");
        let below = |first: &[MenuEntry]| [first, &[MenuEntry::Separator], &plain].concat();
        assert_eq!(
            entries(Some("Organize desktop"), None),
            below(std::slice::from_ref(&undo))
        );
        assert_eq!(
            entries(None, Some("Rename space")),
            below(std::slice::from_ref(&redo))
        );
        assert_eq!(
            entries(Some("Organize desktop"), Some("Rename space")),
            below(&[undo, redo])
        );
    }

    #[test]
    fn the_desktop_menu_replaces_new_entries_with_lasso_entries() {
        let hide = || menu_item(MenuId::ToggleVisible, "Hide spaces");
        let empty = desktop_menu_entries(None, None, hide(), Some(0));
        assert_eq!(
            &empty[..3],
            &[
                menu_item(MenuId::NewSpaceHere, "New space here"),
                menu_item(MenuId::NewLensHere, "New lens here\u{2026}"),
                MenuEntry::Separator,
            ]
        );
        assert!(!empty.iter().any(|e| matches!(
            e,
            MenuEntry::Item { id, .. }
                if *id == MenuId::NewSpace as u32 || *id == MenuId::NewLens as u32
        )));

        let one = desktop_menu_entries(None, None, hide(), Some(1));
        assert_eq!(
            one[2],
            menu_item(MenuId::NewSpaceWithItems, "New space with this item")
        );

        let three = desktop_menu_entries(Some("Move item"), None, hide(), Some(3));
        assert_eq!(
            three[2],
            menu_item(MenuId::NewSpaceWithItems, "New space with these 3 items")
        );
        assert_eq!(three[3], MenuEntry::Separator);
        assert_eq!(three[4], menu_item(MenuId::Undo, "Undo Move item"));
    }

    #[test]
    fn tray_undo_history_numbers_duplicate_labels_and_keeps_redo_direct() {
        let history = ["Rename space", "Move space", "Rename space"];
        let entries = tray_menu_entries(
            undo_menu_entries(history.into_iter(), Some("Fold space")),
            false,
            tray_toggles(false),
            arrange_menu(true, true, true, true, false),
            tray_pages_menu(&Desktop::new(), &[], None).0,
            None,
        );
        assert_eq!(
            entries[0],
            MenuEntry::submenu(
                "Undo",
                vec![
                    MenuEntry::item(UNDO_HISTORY_MENU.id(0).unwrap(), "1. Rename space"),
                    MenuEntry::item(UNDO_HISTORY_MENU.id(1).unwrap(), "2. Move space"),
                    MenuEntry::item(UNDO_HISTORY_MENU.id(2).unwrap(), "3. Rename space"),
                ]
            )
        );
        assert_eq!(entries[1], menu_item(MenuId::Redo, "Redo Fold space"));
    }

    #[test]
    fn tray_menu_places_quick_hide_beside_visibility() {
        let entries = tray_menu_entries(
            undo_menu_entries(std::iter::empty(), None),
            false,
            tray_toggles(false),
            arrange_menu(true, true, true, true, false),
            tray_pages_menu(&Desktop::new(), &[], None).0,
            None,
        );
        let checks = item_checks(&entries);
        let toggle_at = checks
            .iter()
            .position(|(id, _)| *id == Some(MenuId::ToggleVisible))
            .unwrap();
        assert_eq!(checks[toggle_at + 1], (Some(MenuId::QuickHide), true));
    }

    #[test]
    fn tray_menu_lists_the_desktop_lock_after_privacy_mode_with_its_check() {
        for on in [false, true] {
            let entries = tray_menu_entries(
                undo_menu_entries(std::iter::empty(), None),
                false,
                tray_toggles(on),
                arrange_menu(true, true, true, true, false),
                tray_pages_menu(&Desktop::new(), &[], None).0,
                None,
            );
            let checks = item_checks(&entries);
            let privacy_at = checks
                .iter()
                .position(|(id, _)| *id == Some(MenuId::GlobalPrivacy))
                .unwrap();
            assert_eq!(checks[privacy_at + 1], (Some(MenuId::LockDesktop), on));
            assert_eq!(checks[privacy_at + 2], (Some(MenuId::PauseTakeover), false));
        }
    }

    #[test]
    fn space_position_menu_lists_pages_and_pin_toggle() {
        use plinth_core::{Command, Desktop, MonitorId};

        let monitors = [MonitorInfo {
            id: MonitorId::new("m1"),
            name: "Primary".into(),
            device_name: r"\\.\DISPLAY1".into(),
            rect: Rect::new(0, 0, 1920, 1080),
            work: Rect::new(0, 0, 1920, 1040),
            dpi: 96,
            primary: true,
        }];
        let mut desktop = Desktop::new();
        let id = crate::fixtures::create_space(&mut desktop, "Work", Rect::new(100, 100, 240, 160));
        let _ = desktop.apply(
            Command::SetSpacePinned { id, pinned: true },
            Rect::new(0, 0, 1920, 1080),
        );
        let targets = [
            PageTarget {
                name: "Default".into(),
                current: false,
            },
            PageTarget {
                name: "Gaming".into(),
                current: true,
            },
        ];
        let MenuEntry::Submenu { entries, .. } =
            space_position_menu(desktop.space(id).unwrap(), &monitors, &targets, None)
        else {
            panic!("expected Position submenu");
        };
        let page_submenu = entries
            .iter()
            .find_map(|entry| match entry {
                MenuEntry::Submenu {
                    label,
                    enabled,
                    entries,
                } if label == "Page" => Some((*enabled, entries)),
                _ => None,
            })
            .expect("Page submenu");
        assert!(page_submenu.0);
        assert_eq!(page_submenu.1.len(), 2);
        assert!(matches!(
            &page_submenu.1[1],
            MenuEntry::Item { id, label, checked: true, .. }
                if *id == MOVE_TO_PAGE_MENU.id(1).unwrap() && label == "Gaming"
        ));
        assert!(entries.iter().any(|entry| matches!(
            entry,
            MenuEntry::Item { id, checked: true, .. } if *id == MenuId::PinToAllPages as u32
        )));
    }

    #[test]
    fn tray_pages_menu_orders_ids_and_enables_step_only_with_multiple_pages() {
        use plinth_core::{Command, Desktop, MonitorId};

        let monitors = [
            MonitorInfo {
                id: MonitorId::new("m1"),
                name: "Primary".into(),
                device_name: r"\\.\DISPLAY1".into(),
                rect: Rect::new(0, 0, 1920, 1080),
                work: Rect::new(0, 0, 1920, 1040),
                dpi: 96,
                primary: true,
            },
            MonitorInfo {
                id: MonitorId::new("m2"),
                name: "Side".into(),
                device_name: r"\\.\DISPLAY2".into(),
                rect: Rect::new(1920, 0, 1920, 1080),
                work: Rect::new(1920, 0, 1920, 1040),
                dpi: 96,
                primary: false,
            },
        ];
        let mut desktop = Desktop::new();
        let (empty_menu, empty_ids) = tray_pages_menu(&desktop, &monitors, Some(&monitors[0].id));
        assert!(empty_ids.is_empty());
        let MenuEntry::Submenu { entries, .. } = empty_menu else {
            panic!("expected Pages submenu");
        };
        assert!(entries.iter().any(|entry| matches!(
            entry,
            MenuEntry::Item { id, enabled: false, .. } if *id == MenuId::NextDesktopPage as u32
        )));
        assert!(entries.iter().any(|entry| matches!(
            entry,
            MenuEntry::Item { id, enabled: true, .. } if *id == MenuId::ManagePages as u32
        )));

        let bounds = Rect::new(0, 0, 3840, 1080);
        for (mon, name) in [
            (&monitors[0].id, "Work"),
            (&monitors[0].id, "Gaming"),
            (&monitors[1].id, "Media"),
        ] {
            let _ = desktop.apply(
                Command::CreatePage {
                    monitor: Some(mon.clone()),
                    name: name.into(),
                },
                bounds,
            );
        }
        let (menu, ids) = tray_pages_menu(&desktop, &monitors, Some(&monitors[0].id));
        assert_eq!(ids, vec![PageId(1), PageId(2), PageId(3)]);
        let MenuEntry::Submenu { entries, .. } = menu else {
            panic!("expected Pages submenu");
        };
        assert!(entries.iter().any(|entry| matches!(
            entry,
            MenuEntry::Item { id, label, checked: true, .. }
                if *id == SWITCH_PAGE_MENU.id(0).unwrap() && label.contains("Work")
        )));
        assert!(entries.iter().any(|entry| matches!(
            entry,
            MenuEntry::Item { id, enabled: true, .. } if *id == MenuId::NextDesktopPage as u32
        )));
        assert!(entries.iter().any(|entry| matches!(
            entry,
            MenuEntry::Item { id, enabled: true, .. } if *id == MenuId::PrevDesktopPage as u32
        )));
    }
}
