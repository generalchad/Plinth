//! The settings session: Cancel snapshots, staged hotkey text, and what
//! a revert needs to reflow or restyle.

use std::collections::{BTreeMap, HashMap, HashSet};

use plinth_core::typography::Typography;
use plinth_core::{Glyph, Rect, SpaceSettings};

use super::backup::Restore;
use super::tables::HOTKEY_BINDINGS;
use super::*;

/// Where a self-sizing space was before a preview, and where that put it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Resized {
    pub id: SpaceId,
    pub before: Rect,
    pub after: Rect,
}

/// A space's committed settings and normal-space item order, which Cancel
/// restores.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpaceSnapshot {
    pub id: SpaceId,
    pub settings: SpaceSettings,
    pub item_order: Vec<(plinth_core::ItemId, plinth_core::Point)>,
}

impl SpaceSnapshot {
    pub fn of(space: &Space) -> Self {
        Self {
            id: space.id,
            settings: space.settings(),
            item_order: space.item_order(),
        }
    }

    /// The commands that put every one of the space's settings back, plus a
    /// normal space's item order when it does not keep sorted.
    pub fn restore(&self) -> Vec<Command> {
        let id = self.id;
        let saved = self.settings.clone();
        let restore_order = !saved.view.keep_sorted && !self.item_order.is_empty();
        let mut commands = vec![
            Command::SetSpaceLook {
                id,
                custom: saved.custom,
                look: saved.look,
            },
            Command::SetSpaceView {
                id,
                view: saved.view,
            },
        ];
        if restore_order {
            commands.push(Command::RestoreItemOrder {
                id,
                order: self.item_order.clone(),
            });
        }
        commands.extend([
            Command::SetSpaceTabs {
                id,
                tabs: saved.tabs,
            },
            Command::SetSpaceAnimations {
                id,
                animations: saved.animations,
            },
            Command::SetSpaceFold {
                id,
                fold: saved.fold,
            },
        ]);
        if let Some(view) = saved.folder {
            let title = view.title;
            commands.push(Command::SetLensView { id, view });
            commands.push(Command::SetLensTitle {
                id,
                title,
                text: saved.title,
            });
        } else {
            commands.push(Command::SetSpaceFilter {
                id,
                filter: saved.filter,
            });
        }
        commands.extend([
            Command::SetSpacePrivacy {
                id,
                on: saved.privacy,
            },
            Command::SetSpaceExcludeCapture {
                id,
                on: saved.exclude_capture,
            },
            Command::SetSpaceNeverHide {
                id,
                on: saved.never_hide,
            },
            Command::SetSpacePinned {
                id,
                pinned: saved.pinned,
            },
        ]);
        commands
    }

    #[cfg(test)]
    pub fn put_back(&self, desktop: &mut plinth_core::Desktop) {
        for command in self.restore() {
            crate::fixtures::apply(desktop, command);
        }
    }
}

/// Edits in progress while the settings window is open. Plinth's and All
/// spaces' edits are applied to the live config immediately for preview, and
/// space edits are dispatched at once; `saved_*` is what Cancel restores.
#[derive(Debug, Clone, PartialEq)]
pub struct Session {
    pub saved_theme: Theme,
    pub saved_window: WindowSettings,
    pub saved_layout: GridSpec,
    pub saved_typography: Typography,
    /// The binding text as typed, per `HOTKEY_BINDINGS`, committed on Apply.
    pub hotkey_texts: [String; HOTKEY_BINDINGS.len()],
    pub hotkey_errors: [Option<String>; HOTKEY_BINDINGS.len()],
    /// A lens filter field's text as typed, by space and field id, so the
    /// form shows it back unchanged; the lens holds the parsed list.
    pub filter_texts: HashMap<(SpaceId, u32), String>,
    pub(super) rule_editor: rules::Editor,
    pub(super) page_editor: desktop_pages::PageEditor,
    /// The theme files found in the themes folder when the window opened,
    /// for the theme page's list.
    pub themes: Vec<ThemeFile>,
    /// Active workplace policies governing Settings rows (ROADMAP F-83, D48).
    pub policy: plinth_config::Policy,
    /// Loaded `.plinth-effect.toml` packs from the effects folder, for the
    /// Animations page's Effect dropdowns.
    pub effects: Vec<plinth_config::EffectPack>,
    /// Every installed font family, sorted, read when the window opened, for
    /// the Fonts page's family lists.
    pub fonts: Vec<String>,
    /// Each space's icon, as its title bar shows it, filled in before every
    /// form is built; a space whose icon or set is not ready has none.
    pub glyphs: BTreeMap<SpaceId, Glyph>,
    /// Pre-rendered pictures for unavailable lenses (missing folder or
    /// disconnected network location), shown in the scopes pane and header.
    pub lens_icons: BTreeMap<SpaceId, plinth_platform::Icon>,
    /// Lenses whose folder lies under a OneDrive root, synced before each form
    /// build so `Status` appears in Sort by / Group by and `Show sync status`
    /// is enabled on the Folder page only for them.
    pub onedrive_lenses: HashSet<SpaceId>,
    /// Privacy mode for every space, the app's session-only switch (D34),
    /// synced before each form build for All spaces → Privacy.
    pub global_privacy: bool,
    /// Connected displays synced before each form build (F-19, D38).
    pub monitors: Vec<plinth_core::MonitorInfo>,
    pub dirty: bool,
    /// The scope being edited.
    pub scope: Scope,
    /// The kind of the selected scope, so its page list is known without
    /// looking the space up again.
    pub scope_kind: ScopeKind,
    /// The selected page.
    pub page: Page,
    /// Every space's committed settings, which Cancel restores and a save
    /// during a preview writes: as the window opened or was last applied,
    /// with the edits made outside it since.
    pub saved_spaces: Vec<SpaceSnapshot>,
    /// Self-sizing spaces a preview resized or pinned. Cancel puts back those
    /// nobody has moved or resized since.
    pub resized: Vec<Resized>,
    /// The color picker's recent colors as the window opened with them, kept
    /// once an import or reset replaces them, which Cancel then puts back.
    /// A color picked by hand stays in the list after Cancel.
    pub saved_recent_colors: Option<Vec<Color>>,
    /// The settings backup or reset staged since the window opened or was
    /// last applied, if any.
    pub restore: Option<Restore>,
}

/// Every binding's saved text, in `HOTKEY_BINDINGS` order.
fn saved_hotkey_texts(window: &WindowSettings) -> [String; HOTKEY_BINDINGS.len()] {
    std::array::from_fn(|slot| HOTKEY_BINDINGS[slot].text(window).to_string())
}

impl Session {
    /// The theme entry at `choice` in the theme page's list, where 0 is the
    /// prompt.
    pub fn theme_file(&self, choice: usize) -> Option<&ThemeFile> {
        choice
            .checked_sub(1)
            .and_then(|index| self.themes.get(index))
    }

    /// The look of the theme at `choice` in the theme page's list, where 0 is
    /// the prompt.
    pub fn theme_look(&self, choice: usize) -> Option<SpaceLook> {
        self.theme_file(choice).map(|theme| theme.look.clone())
    }

    pub fn new(config: &Config) -> Self {
        Self {
            saved_theme: config.theme.clone(),
            saved_window: config.window.clone(),
            saved_layout: config.desktop.layout,
            saved_typography: config.typography.clone(),
            hotkey_texts: saved_hotkey_texts(&config.window),
            hotkey_errors: Default::default(),
            filter_texts: HashMap::new(),
            rule_editor: Default::default(),
            page_editor: Default::default(),
            themes: Vec::new(),
            policy: plinth_config::Policy::default(),
            effects: Vec::new(),
            fonts: Vec::new(),
            glyphs: BTreeMap::new(),
            lens_icons: BTreeMap::new(),
            onedrive_lenses: HashSet::new(),
            global_privacy: false,
            monitors: Vec::new(),
            dirty: false,
            scope: Scope::AllSpaces,
            scope_kind: ScopeKind::AllSpaces,
            page: Page::Theme,
            saved_spaces: snapshot_spaces(config),
            resized: Vec::new(),
            saved_recent_colors: None,
            restore: None,
        }
    }

    pub fn page_editor_target(
        &self,
        config: &Config,
        monitors: &[plinth_core::MonitorInfo],
    ) -> (
        Option<plinth_core::MonitorId>,
        Option<plinth_core::PageId>,
        String,
    ) {
        self.page_editor.target(config, monitors)
    }

    pub fn select_page_editor(&mut self, config: &Config, id: plinth_core::PageId) {
        self.page_editor.select_page(config, id);
    }

    pub fn clear_page_editor(&mut self) {
        self.page_editor.clear_selection();
    }

    /// Marks the current config as the new baseline after a successful save.
    pub fn commit(&mut self, config: &Config) {
        self.saved_theme = config.theme.clone();
        self.saved_window = config.window.clone();
        self.saved_layout = config.desktop.layout;
        self.saved_typography = config.typography.clone();
        self.saved_spaces = snapshot_spaces(config);
        self.resized.clear();
        self.hotkey_texts = saved_hotkey_texts(&config.window);
        self.hotkey_errors = Default::default();
        self.saved_recent_colors = None;
        self.restore = None;
        self.dirty = false;
    }

    /// Restores the global settings. Spaces are restored by the app, through
    /// the commands from `SpaceSnapshot::restore`.
    pub fn revert(&self, config: &mut Config) {
        config.theme = self.saved_theme.clone();
        config.window = self.saved_window.clone();
        config.desktop.layout = self.saved_layout;
        config.typography = self.saved_typography.clone();
        if let Some(colors) = &self.saved_recent_colors {
            config.recent_colors = colors.clone();
        }
    }

    /// Swaps the global settings and each space's own settings and normal-space
    /// item order between `config` (the live preview) and `self` (the committed
    /// baseline) in place, without copying `Desktop`'s items. Calling it twice
    /// restores both sides identically.
    pub fn swap_committed(&mut self, config: &mut Config) {
        for saved in &mut self.saved_spaces {
            let Some(space) = config.desktop.space(saved.id) else {
                continue;
            };
            let live = space.settings();
            if live != saved.settings {
                let settings = Box::new(std::mem::replace(&mut saved.settings, live));
                let swap = Command::SetSpaceSettings {
                    id: saved.id,
                    settings,
                };
                config.desktop.apply(swap, Rect::default());
            }
            if !saved.item_order.is_empty() {
                let live_order = config
                    .desktop
                    .space(saved.id)
                    .map(Space::item_order)
                    .unwrap_or_default();
                if !live_order.is_empty() && live_order != saved.item_order {
                    let order = std::mem::replace(&mut saved.item_order, live_order);
                    config.desktop.apply(
                        Command::RestoreItemOrder {
                            id: saved.id,
                            order,
                        },
                        Rect::default(),
                    );
                }
            }
        }
        std::mem::swap(&mut self.saved_theme, &mut config.theme);
        std::mem::swap(&mut self.saved_window, &mut config.window);
        std::mem::swap(&mut self.saved_layout, &mut config.desktop.layout);
        std::mem::swap(&mut self.saved_typography, &mut config.typography);
        if let Some(colors) = self.saved_recent_colors.as_mut() {
            std::mem::swap(colors, &mut config.recent_colors);
        }
    }

    /// Space `id`'s committed snapshot.
    pub fn saved_snapshot(&self, id: SpaceId) -> Option<&SpaceSnapshot> {
        self.saved_spaces.iter().find(|saved| saved.id == id)
    }

    /// Space `id`'s committed settings. A space made since the window opened
    /// has none until it is previewed: what it shows is committed.
    pub fn saved(&self, id: SpaceId) -> Option<&SpaceSettings> {
        self.saved_snapshot(id).map(|saved| &saved.settings)
    }

    fn saved_mut(&mut self, id: SpaceId) -> Option<&mut SpaceSettings> {
        self.saved_spaces
            .iter_mut()
            .find(|saved| saved.id == id)
            .map(|saved| &mut saved.settings)
    }

    /// Notes that a preview took the self-sizing space `id` from `before` to
    /// `after`. A space the user moved or resized between two previews starts
    /// again from there.
    pub fn note_resized(&mut self, id: SpaceId, before: Rect, after: Rect) {
        match self.resized.iter_mut().find(|known| known.id == id) {
            Some(known) if known.after == before => known.after = after,
            Some(known) => *known = Resized { id, before, after },
            None => self.resized.push(Resized { id, before, after }),
        }
    }

    /// Keeps `settings` and `item_order` as space `id`'s committed ones unless
    /// it has some: what a space made since the window opened held before its
    /// first preview.
    pub fn note_saved(
        &mut self,
        id: SpaceId,
        settings: SpaceSettings,
        item_order: Vec<(plinth_core::ItemId, plinth_core::Point)>,
    ) {
        if self.saved(id).is_none() {
            self.saved_spaces.push(SpaceSnapshot {
                id,
                settings,
                item_order,
            });
        }
    }

    /// Takes an edit made outside the window into space `id`'s committed
    /// settings: the options that changed between `before` and `after`, and
    /// no preview beside them (D47).
    pub fn commit_changes(&mut self, id: SpaceId, before: &SpaceSettings, after: &SpaceSettings) {
        if let Some(saved) = self.saved_mut(id) {
            saved.take_changes(before, after);
        }
    }

    /// Makes `settings` space `id`'s committed ones, if it has any.
    pub fn replace_saved(&mut self, id: SpaceId, settings: SpaceSettings) {
        if let Some(saved) = self.saved_mut(id) {
            *saved = settings;
        }
    }

    /// Makes `item_order` space `id`'s committed item order, if it has a
    /// snapshot.
    pub fn replace_item_order(
        &mut self,
        id: SpaceId,
        item_order: Vec<(plinth_core::ItemId, plinth_core::Point)>,
    ) {
        if let Some(saved) = self.saved_spaces.iter_mut().find(|saved| saved.id == id) {
            saved.item_order = item_order;
        }
    }

    /// Switches to `scope` of `kind`. A page the new scope does not list (a
    /// page of Plinth's for a space, a lens's for a normal space) moves
    /// to the first one it lists.
    pub fn select_scope(&mut self, scope: Scope, kind: ScopeKind) {
        self.scope = scope;
        self.scope_kind = kind;
        let listed = listed_pages(kind);
        if !listed.contains(&self.page) {
            self.page = listed.first().copied().unwrap_or(Page::Theme);
        }
    }

    /// Selects `page`, when the scope lists it.
    pub fn select_page(&mut self, page: Page) {
        if listed_pages(self.scope_kind).contains(&page) {
            self.page = page;
        }
    }

    /// Selects the `entry`-th page the categories pane lists for the scope.
    pub fn select_entry(&mut self, entry: usize) {
        if let Some(page) = listed_pages(self.scope_kind).get(entry) {
            self.page = *page;
        }
    }

    /// Forgets a space that no longer exists: its Cancel snapshot is dropped,
    /// and if it was the selected scope, selection moves to All spaces. Called
    /// after a space is deleted from the window, so Cancel cannot resurrect it.
    pub fn forget_space(&mut self, id: SpaceId) {
        if self.scope == Scope::Space(id) {
            self.select_scope(Scope::AllSpaces, ScopeKind::AllSpaces);
        }
        self.onedrive_lenses.remove(&id);
        self.saved_spaces.retain(|snapshot| snapshot.id != id);
    }

    /// Reconciles `scope`, `scope_kind`, and `page` with `config` so a space
    /// deleted or replaced outside `settle` (such as a snapshot restore or
    /// template reconcile) can never leave `session.scope_kind` disagreeing
    /// with the scopes pane or `build_form`.
    pub fn reconcile(&mut self, config: &Config) {
        let target_scope = match self.scope {
            Scope::Space(id) if config.desktop.space(id).is_none() => Scope::AllSpaces,
            other => other,
        };
        let target_kind = target_scope.kind(config);
        if target_scope != self.scope
            || target_kind != self.scope_kind
            || !listed_pages(target_kind).contains(&self.page)
        {
            self.select_scope(target_scope, target_kind);
        }
    }
}

fn snapshot_spaces(config: &Config) -> Vec<SpaceSnapshot> {
    config
        .desktop
        .spaces()
        .iter()
        .map(SpaceSnapshot::of)
        .collect()
}

/// Whether reverting to `saved` needs the spaces re-flowed rather than just
/// restyled: the grid, the icon size that scales it, or Explorer matching,
/// which imports the desktop's own icon size and item spacing.
pub fn needs_relayout(saved: &Session, config: &Config) -> bool {
    saved.saved_layout != config.desktop.layout
        || saved.saved_theme.icon_size != config.theme.icon_size
        || saved.saved_theme.preset != config.theme.preset
        || saved.saved_theme.title_bar_visibility != config.theme.title_bar_visibility
}

/// Whether reverting to `saved` needs the spaces restyled: their theme, or
/// what Privacy mode hides in them. `ui_mode` is excluded: it only affects
/// Plinth's own chrome (the settings window and menus), which the app
/// updates separately, so a change to it alone must not repaint the spaces.
pub fn needs_restyle(saved: &Session, config: &Config) -> bool {
    let mut saved_theme = saved.saved_theme.clone();
    saved_theme.ui_mode = config.theme.ui_mode;
    saved_theme != config.theme
        || saved.saved_window.privacy != config.window.privacy
        || saved.saved_window.new_space_fold != config.window.new_space_fold
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{apply, create_lens, create_space};
    use plinth_core::Rect;

    fn setup() -> (Config, Session) {
        let config = Config::new();
        let session = Session::new(&config);
        (config, session)
    }

    #[test]
    fn cancel_puts_the_fonts_back_and_apply_keeps_them() {
        use plinth_core::typography::{Font, Role};

        let (mut config, mut session) = setup();
        config
            .typography
            .set(Role::SpaceTitle, Font::new("Arial", 18.0, 700));
        let edited = config.typography.clone();
        session.revert(&mut config);
        assert_eq!(config.typography, Typography::default(), "Cancel");

        config.typography = edited.clone();
        session.commit(&config);
        session.revert(&mut config);
        assert_eq!(config.typography, edited, "Cancel after Apply");
    }

    fn config_with_space(title: &str) -> (Config, SpaceId) {
        let mut config = Config::new();
        let id = create_space(&mut config.desktop, title, Rect::new(0, 0, 200, 200));
        (config, id)
    }

    #[test]
    fn reconcile_falls_back_to_all_spaces_when_scoped_lens_disappears() {
        let mut config = Config::new();
        let lens = create_lens(
            &mut config.desktop,
            "Downloads",
            Rect::new(0, 0, 240, 180),
            r"C:\Downloads",
        );
        let mut session = Session::new(&config);
        session.select_scope(Scope::Space(lens), ScopeKind::Lens);
        session.select_page(Page::Folder);
        assert_eq!(session.scope, Scope::Space(lens));
        assert_eq!(session.scope_kind, ScopeKind::Lens);
        assert_eq!(session.page, Page::Folder);

        // Simulate the lens disappearing without `forget_space` (for example a
        // full desktop replacement from snapshot/template restore).
        config.desktop = plinth_core::Desktop::new();
        session.reconcile(&config);
        assert_eq!(session.scope, Scope::AllSpaces);
        assert_eq!(session.scope_kind, ScopeKind::AllSpaces);
        assert_eq!(session.page, Page::Theme);
        assert!(listed_pages(session.scope_kind).contains(&session.page));
    }

    #[test]
    fn needs_relayout_tracks_grid_affecting_settings() {
        let (config, session) = setup();
        assert!(!needs_relayout(&session, &config));

        let mut preset = config.clone();
        preset.theme.preset = Preset::Custom;
        assert!(needs_relayout(&session, &preset));

        let mut icon_size = config.clone();
        icon_size.theme.icon_size = icon_size.theme.icon_size.wrapping_add(10);
        assert!(needs_relayout(&session, &icon_size));

        let mut gap = config.clone();
        gap.desktop.layout.gap = gap.desktop.layout.gap.wrapping_add(1);
        assert!(needs_relayout(&session, &gap));

        let mut visibility = config.clone();
        visibility.theme.title_bar_visibility = plinth_core::TitleBarVisibility::Hidden;
        assert!(needs_relayout(&session, &visibility));

        let mut restyled = config.clone();
        restyled.theme.tint_opacity = restyled.theme.tint_opacity.wrapping_add(1);
        assert!(!needs_relayout(&session, &restyled));
    }

    #[test]
    fn needs_restyle_ignores_ui_mode() {
        let (config, session) = setup();

        let mut ui_mode = config.clone();
        ui_mode.theme.ui_mode = ThemeMode::Dark;
        assert!(
            !needs_restyle(&session, &ui_mode),
            "a chrome-only change must not repaint the spaces"
        );

        let mut restyled = config.clone();
        restyled.theme.tint_opacity = restyled.theme.tint_opacity.wrapping_add(1);
        assert!(needs_restyle(&session, &restyled));
    }

    #[test]
    fn needs_restyle_when_privacy_mode_would_hide_something_else() {
        let (config, session) = setup();
        let mut titles = config.clone();
        titles.window.privacy.hide_titles = true;
        assert!(needs_restyle(&session, &titles), "the titles mask again");
    }

    #[test]
    fn cancel_restores_the_saved_grid() {
        let (mut config, mut session) = setup();
        apply_field(
            &mut config,
            &mut session,
            field::GRID_GAP,
            FieldValue::Slider(0),
            true,
        );
        assert_ne!(config.desktop.layout, Config::new().desktop.layout);
        session.revert(&mut config);
        assert_eq!(config.desktop.layout, Config::new().desktop.layout);
    }

    #[test]
    fn a_resized_space_is_remembered_from_before_its_first_preview() {
        let (config, id) = config_with_space("Work");
        let mut session = Session::new(&config);
        let [first, second, third, dragged] =
            [150, 200, 250, 600].map(|width| Rect::new(0, 0, width, 150));
        session.note_resized(id, first, second);
        session.note_resized(id, second, third);
        let resized = |before, after| [Resized { id, before, after }];
        assert_eq!(session.resized, resized(first, third));
        session.note_resized(id, dragged, second);
        assert_eq!(session.resized, resized(dragged, second));
        session.commit(&config);
        assert!(session.resized.is_empty(), "Apply keeps the sizes");
    }

    #[test]
    fn snapshots_restore_and_follow_menu_changes() {
        let (mut config, id) = config_with_space("Work");
        let mut session = Session::new(&config);
        let before = config.desktop.space(id).unwrap().settings();
        apply(
            &mut config.desktop,
            Command::SetSpaceLook {
                id,
                custom: true,
                look: Some(SpaceLook::default()),
            },
        );
        session.commit_changes(id, &before, &config.desktop.space(id).unwrap().settings());
        assert!(session.saved(id).unwrap().custom);
        assert_eq!(session.saved_spaces.len(), 1);

        apply(
            &mut config.desktop,
            Command::SetSpaceLook {
                id,
                custom: false,
                look: None,
            },
        );
        session.saved_spaces[0].put_back(&mut config.desktop);
        let space = config.desktop.space(id).unwrap();
        assert!(space.custom(), "Cancel keeps the menu's change");
    }

    #[test]
    fn a_snapshot_restores_the_view() {
        let (mut config, id) = config_with_space("Work");
        let session = Session::new(&config);
        let snapshot = session.saved_spaces[0].clone();
        assert_eq!(snapshot.settings.view, SpaceView::default());
        let view = SpaceView {
            mode: ViewMode::LargeIcons,
            status_bar: true,
            ..SpaceView::default()
        };
        apply(
            &mut config.desktop,
            Command::SetSpaceView {
                id,
                view: view.clone(),
            },
        );
        assert_eq!(*config.desktop.space(id).unwrap().view(), view);
        snapshot.put_back(&mut config.desktop);
        assert_eq!(
            *config.desktop.space(id).unwrap().view(),
            SpaceView::default()
        );
    }

    #[test]
    fn a_lens_snapshot_restores_its_view() {
        let mut config = Config::new();
        let lens = create_lens(
            &mut config.desktop,
            "Downloads",
            Rect::new(0, 0, 200, 200),
            "C:/Temp/lens-test",
        );
        let session = Session::new(&config);
        let snapshot = session
            .saved_spaces
            .iter()
            .find(|snapshot| snapshot.id == lens)
            .unwrap()
            .clone();
        let mut view = snapshot.settings.folder.clone().unwrap();
        assert!(!view.show_hidden);
        view.show_hidden = true;
        apply(&mut config.desktop, Command::SetLensView { id: lens, view });
        assert!(
            config
                .desktop
                .space(lens)
                .unwrap()
                .folder_view()
                .unwrap()
                .show_hidden
        );

        snapshot.put_back(&mut config.desktop);
        assert!(
            !config
                .desktop
                .space(lens)
                .unwrap()
                .folder_view()
                .unwrap()
                .show_hidden
        );
    }

    #[test]
    fn a_lens_snapshot_restores_its_title() {
        let mut config = Config::new();
        let lens = create_lens(
            &mut config.desktop,
            "Downloads",
            Rect::new(0, 0, 200, 200),
            "C:/Temp/lens-test",
        );
        let session = Session::new(&config);
        let snapshot = session
            .saved_spaces
            .iter()
            .find(|snapshot| snapshot.id == lens)
            .unwrap()
            .clone();
        assert_eq!(snapshot.settings.title, "Downloads");

        apply(
            &mut config.desktop,
            Command::SetLensTitle {
                id: lens,
                title: LensTitle::Custom,
                text: "Mine".into(),
            },
        );
        assert_eq!(config.desktop.space(lens).unwrap().title(), "Mine");

        snapshot.put_back(&mut config.desktop);
        let space = config.desktop.space(lens).unwrap();
        assert_eq!(space.title(), "Downloads");
        assert_eq!(space.folder_view().unwrap().title, LensTitle::FolderName);
    }

    #[test]
    fn forgetting_a_deleted_space_moves_to_all_spaces() {
        let (config, id) = config_with_space("Work");
        let mut session = Session::new(&config);
        session.select_scope(Scope::Space(id), ScopeKind::Space);
        assert_eq!(session.saved_spaces.len(), 1);
        session.forget_space(id);
        assert_eq!(session.scope, Scope::AllSpaces);
        assert_eq!(session.page, Page::Theme, "View is a space's");
        assert!(session.saved_spaces.is_empty());
    }

    #[test]
    fn a_page_is_selected_only_where_the_scope_lists_it() {
        let (mut config, mut session) = setup();
        let lens = create_lens(
            &mut config.desktop,
            "Lens",
            Rect::new(0, 0, 200, 200),
            r"C:\Temp",
        );
        let space = create_space(&mut config.desktop, "Space", Rect::new(300, 0, 200, 200));
        let scope = Scope::Space(space);
        session.select_scope(scope, scope.kind(&config));
        let before = session.page;
        session.select_page(Page::Folder);
        assert_eq!(session.page, before, "a normal space has no Folder page");
        let scope = Scope::Space(lens);
        session.select_scope(scope, scope.kind(&config));
        session.select_page(Page::Folder);
        assert_eq!(session.page, Page::Folder);
    }

    #[test]
    fn swap_committed_swaps_committed_fields_and_round_trips() {
        use plinth_core::Backdrop;
        use plinth_core::typography::{Font, Role};

        let (mut config, space_id) = config_with_space("Work");
        config.recent_colors = vec![Color::rgb(1, 1, 1)];
        let original_spaces = config.desktop.spaces().to_vec();
        let original_config = config.clone();

        let mut session = Session::new(&config);
        config.theme.backdrop = Backdrop::Solid;
        config.window.take_over_desktop = !original_config.window.take_over_desktop;
        config.desktop.layout.gap = 20;
        config
            .typography
            .set(Role::SpaceTitle, Font::new("Arial", 18.0, 700));
        config.recent_colors = vec![Color::rgb(2, 2, 2)];

        let preview_theme = config.theme.clone();
        let preview_window = config.window.clone();
        let preview_layout = config.desktop.layout;
        let preview_typography = config.typography.clone();

        // With `saved_recent_colors` unset (manual color pick), recent_colors
        // stays untouched on `config`.
        session.swap_committed(&mut config);
        assert_eq!(config.theme, original_config.theme);
        assert_eq!(config.window, original_config.window);
        assert_eq!(config.desktop.layout, original_config.desktop.layout);
        assert_eq!(config.typography, original_config.typography);
        assert_eq!(config.recent_colors, [Color::rgb(2, 2, 2)]);
        assert_eq!(config.desktop.spaces(), original_spaces.as_slice());
        assert_eq!(session.saved_theme, preview_theme);
        assert_eq!(session.saved_window, preview_window);
        assert_eq!(session.saved_layout, preview_layout);
        assert_eq!(session.saved_typography, preview_typography);

        session.swap_committed(&mut config);
        assert_eq!(config.theme, preview_theme);
        assert_eq!(config.window, preview_window);
        assert_eq!(config.desktop.layout, preview_layout);
        assert_eq!(config.typography, preview_typography);
        assert_eq!(session.saved_theme, original_config.theme);
        assert_eq!(session.saved_window, original_config.window);

        // With `saved_recent_colors` set (staged import/reset), recent_colors
        // swaps too.
        session.saved_recent_colors = Some(vec![Color::rgb(1, 1, 1)]);
        config.recent_colors = vec![Color::rgb(9, 9, 9)];
        session.swap_committed(&mut config);
        assert_eq!(config.recent_colors, [Color::rgb(1, 1, 1)]);
        assert_eq!(
            session.saved_recent_colors.as_deref(),
            Some(&[Color::rgb(9, 9, 9)][..])
        );
        session.swap_committed(&mut config);
        assert_eq!(config.recent_colors, [Color::rgb(9, 9, 9)]);
        assert_eq!(config.desktop.space(space_id).unwrap().title(), "Work");
    }
}
