use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use plinth_config::{Config, ConfigStore, Policy};
use plinth_core::geometry::Point;
use plinth_core::{AppIcon, Command, ItemId, SpaceId, UnavailableReason};
use plinth_platform::{
    ClipboardAction, Event, EventHandler, FactBatch, IconCache, IconUser, SelectionKey, TrayEvent,
    Ui, Verb, WatchKey, ZoomAction, cursor_pos, profile_directory,
};

use crate::settings::{self, HotkeyAction};
use crate::storage::ItemStore;
use effect::Effect;
#[cfg(test)]
use files::delete_consequence;
use files::delete_needs_confirmation;

mod animation;
mod clipboard;
mod collections;
mod columns;
mod committed;
mod debug;
mod desktop_lock;
mod drag;
mod drag_spaces;
mod effect;
mod facts;
mod files;
mod filter;
mod filter_tabs;
mod find;
mod fold;
mod fonts;
mod hit;
mod hotkeys;
mod ids;
mod info_tip;
mod lasso;
mod layout_templates;
mod lens;
mod lens_breadcrumbs;
mod lens_new;
mod menus;
mod monitors;
mod nav;
mod organize;
mod overview;
mod page_gestures;
mod pages;
mod persist;
mod pointer;
mod policy;
mod preview;
mod privacy;
mod rename;
mod restack_notice;
mod rules;
mod seasonal;
mod selection;
mod settings_backup;
mod settings_session;
mod shared_cleanup;
mod snap;
mod snapshots;
mod space_icons;
mod startup;
mod tab_drag;
mod tab_groups;
mod tabs;
mod title_icon;
mod undo;
mod update;
mod verbs;
mod view;
mod visibility;
mod wheel;
mod zoom;

use animation::AnimationTweak;
pub(crate) use debug::DebugTools;
use hotkeys::Hotkeys;
pub(crate) use ids::*;
use layout_templates::LayoutTemplateState;
pub(crate) use layout_templates::collect_known_folders;
use pointer::PointerState;
pub(crate) use policy::load_policy;
use preview::Preview;
use rename::EditState;
use selection::Selection;
use settings_session::SettingsUi;
use space_icons::SpaceIcons;
use undo::UndoStack;
use update::UpdateState;
pub(crate) use view::{LayerState, SystemLook, ViewCache};

/// How long keys do nothing after the desktop lock's shortcut, while the user
/// lets go of it. Windows' default delay before a held key repeats.
const LOCK_KEY_PAUSE_MS: u64 = 500;
/// Width of the band along a space's edges that starts a resize.
const RESIZE_BORDER: i32 = 6;
/// `WHEEL_DELTA`: one notch of a standard mouse wheel.
/// https://learn.microsoft.com/en-us/windows/win32/inputdev/wm-mousewheel
const WHEEL_DELTA: i32 = 120;
/// Icon-size percent changed by one Ctrl+wheel notch.
const ICON_SIZE_WHEEL_STEP: i32 = 10;
/// Wake ids passed to `Ui::waker` by the worker threads: the update check
/// result, the download result, an icon set that finished loading, and a
/// background UNC layout template refresh.
const UPDATE_WAKE: usize = 0;
const ICONS_WAKE: usize = 1;
const TEMPLATE_WAKE: usize = 2;

/// The event id the platform gives the chrome-less desktop layer window
/// (`Ui::create_desktop_layer`). Real spaces get ids from `Desktop::next_space_id`
/// starting at 1, so 0 is free to mean the loose-desktop surface.
const DESKTOP_LAYER_ID: SpaceId = SpaceId(0);

/// Where item interaction happens: a space's window, or the desktop layer that
/// holds the loose desktop items (ROADMAP D7). Hit-testing, selection, hover,
/// drag, and drop go through this so one item path serves both.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Surface {
    Space(SpaceId),
    Desktop,
}

impl Surface {
    /// The surface an event id belongs to: 0 is the desktop layer, anything
    /// else a real space.
    fn of(id: SpaceId) -> Self {
        if id == DESKTOP_LAYER_ID {
            Self::Desktop
        } else {
            Self::Space(id)
        }
    }
}

/// Which per-space color an inline color picker edits.
#[derive(Debug, Clone, Copy)]
enum SpaceColor {
    Tint,
    Text,
}

/// A key that scrolls the current space.
#[derive(Debug, Clone, Copy)]
enum ScrollKey {
    Home,
    End,
    PageUp,
    PageDown,
}

/// Coalesces configuration writes: every change marks it dirty, and one save
/// pays for all of them once the user pauses.
#[derive(Debug, Default)]
struct Autosave {
    dirty: bool,
    /// A failed save was already reported, so the next failure stays quiet
    /// until a save succeeds again.
    reported_failure: bool,
}

impl Autosave {
    fn mark(&mut self) {
        self.dirty = true;
    }

    /// Reports whether a save is due, clearing the flag.
    fn take(&mut self) -> bool {
        std::mem::take(&mut self.dirty)
    }
}

pub struct App {
    config: Config,
    /// Active workplace policies read from `SOFTWARE\Policies\Plinth`
    /// (ROADMAP F-83, D48). Overlaid at runtime without writing to
    /// `plinth.toml`.
    policy: Policy,
    /// Session-only workplace layout template runtime state (ROADMAP F-84, D48).
    layout_templates: LayoutTemplateState,
    /// Summary of the most recent shared-device cleanup run for Diagnostics (F-85).
    last_shared_cleanup: Option<String>,
    /// The user's profile folder, read once at startup; empty if it could not
    /// be resolved.
    profile: PathBuf,
    pub(crate) store: ConfigStore,
    pub(crate) storage: ItemStore,
    icons: IconCache,
    startup: Option<animation::StartupReveal>,
    /// Item facts the icon worker read again, waiting to be applied
    /// (`app/facts.rs`). Session-only.
    held_facts: Vec<FactBatch>,
    /// What Windows reports: dark mode, the accent, Explorer's display.
    system: SystemLook,
    /// The item selection: the current surface, its items, the Shift anchor,
    /// the keyboard focus, and the cut and check-box marks.
    selection: Selection,
    /// The transient pointer state: the in-progress drag, the hover, the
    /// rubber-band rectangle, and the drag image.
    pointer: PointerState,
    /// The in-progress inline rename, of a space title or an item label.
    edit: EditState,
    /// Session-only per-space inline filter bars (`app/filter.rs`, D33).
    filter: filter::FilterBarState,
    find: find::FindState,
    overview: overview::OverviewState,
    /// Session-only fold runtime state (`app/fold.rs`, D36).
    fold: fold::FoldRuntime,
    /// Session-only Privacy mode state (`app/privacy.rs`, D34).
    privacy: privacy::PrivacyRuntime,
    /// Session-only lock glyph flashes on the titles (`app/desktop_lock.rs`,
    /// D57).
    desktop_lock: desktop_lock::DesktopLockRuntime,
    /// Target surface of the active zoom pop-up, so its buttons act on the
    /// space or desktop being zoomed (D52).
    zoom_target: Option<Surface>,
    /// Pending configuration write, debounced by `Timer::Autosave`.
    autosave: Autosave,
    /// Per-space view state that is not persisted: scroll and icon factor.
    view_cache: ViewCache,
    pending_fits: std::collections::VecDeque<columns::LensFit>,
    /// Lens folders the watch worker could not read, with why (their spaces
    /// draw a placeholder and a reason-specific icon). Session-only.
    unavailable_lenses: HashMap<SpaceId, UnavailableReason>,
    /// The subfolder each browsed lens shows. Session-only.
    browsed: HashMap<SpaceId, lens::Browsed>,
    /// Listed folders whose last list came from them, and whether they held
    /// anything before the lens's filters. Session-only.
    listed: HashMap<SpaceId, (PathBuf, bool)>,
    /// Newly arrived items per lens for fading dots and folded counts. Session-only.
    lens_new: lens_new::LensNewItems,
    /// Lenses whose folder currently lies under a OneDrive root. Session-only.
    onedrive_lenses: HashSet<SpaceId>,
    /// Newly created lenses waiting for their first listing to reveal whether
    /// they live under OneDrive so `Column::Status` can be added once.
    pending_new_lenses: HashSet<SpaceId>,
    app_suggestions: collections::AppSuggestions,
    /// The message each space shows on its notice bar until `Timer::Notice`
    /// clears it. Session-only.
    notices: HashMap<SpaceId, String>,
    rules: rules::DesktopRules,
    /// Whether the tray notification that re-stacking paused has been shown
    /// this session. Session-only.
    restack_notice_shown: bool,
    /// Current hide mode for spaces and loose desktop icons (`app/visibility.rs`).
    hide_mode: visibility::HideMode,
    /// Temporary Peek overlay session state (`app/visibility.rs`, D32).
    peek: visibility::PeekState,
    /// Session-only: hidden automatically while presenting (ROADMAP F-89).
    presenting_hidden: bool,
    /// Session-only idle auto-hide timer state (`app/visibility.rs`, F-11).
    auto_hide: visibility::AutoHideState,
    /// Session-only page switcher bar and gesture state (ROADMAP F-12, D40).
    page_gestures: page_gestures::PageGestureState,
    /// The registered global hotkeys, indexed by `hotkey_id`'s index.
    hotkeys: Hotkeys,
    settings_ui: SettingsUi,
    /// The verbs this launch asked for that no running instance took, so
    /// this process does them once its spaces exist. `Started` consumes them.
    pub(crate) verbs_on_start: Vec<Verb>,
    /// Whether this launch showed welcome, so Plinth may offer once to
    /// organize the desktop (ROADMAP D54). The offer clears it.
    pub(crate) welcomed: bool,
    /// The desktop layer's flags and the shell entries it draws.
    pub(crate) layer: LayerState,
    /// Whether the per-user registry entries are Plinth's to write. False
    /// under `--config`, so a scratch run leaves the installed build's desktop
    /// menu entries and Run value alone.
    pub(crate) shell_entries: bool,
    /// Update checking and installation state (`app/update.rs`).
    update: UpdateState,
    /// The title icons' sets and glyphs (`app/space_icons.rs`).
    space_icons: SpaceIcons,
    /// The debug window's state, only with `--debug` (`app/debug/`).
    pub(crate) debug: Option<DebugTools>,
    /// Slow motion and ignoring Windows' animation switch, set only from the
    /// debug window; the default changes nothing.
    animation_tweak: AnimationTweak,
    /// Loaded `.plinth-effect.toml` packs from the `effects` folder (D12).
    effect_packs: Vec<plinth_config::EffectPack>,
    /// Session-only undo and redo stacks (ROADMAP D11).
    undo: UndoStack,
    /// The type scale last handed to the platform (`app/fonts.rs`).
    fonts: fonts::Fonts,
    /// Active seasonal application icon (`app/seasonal.rs`).
    pub(crate) app_icon: AppIcon,
    /// Last enumerated monitor list (`app/monitors.rs`, ROADMAP F-19, D38).
    monitors: Vec<plinth_core::MonitorInfo>,
}

impl App {
    /// Inline rename and a focused filter share the keyboard and caret timer.
    /// The tray tooltip reflecting the current desktop spaces.
    pub(crate) fn current_tray_tooltip(&self) -> String {
        tray_tooltip(&self.config.desktop)
    }

    fn captures_text_input(&self) -> bool {
        self.edit.is_active()
            || self.filter.is_focused()
            || self.find.is_open()
            || self.overview.is_open()
    }

    pub fn new(config: Config, store: ConfigStore, hidden: bool) -> Self {
        let profile = profile_directory().unwrap_or_else(|error| {
            tracing::warn!(%error, "could not resolve the user's profile folder");
            PathBuf::new()
        });
        let effect_packs =
            plinth_config::EffectFile::list(&store.pack_dir(plinth_config::PackKind::Effect));
        Self {
            config,
            policy: Policy::default(),
            layout_templates: LayoutTemplateState::default(),
            last_shared_cleanup: None,
            profile,
            storage: ItemStore::new(store.storage_dir()),
            store,
            icons: IconCache::new(),
            held_facts: Vec::new(),
            startup: None,
            system: SystemLook::read(),
            // Read for real in `Started`, once OLE is initialized.
            selection: Selection::default(),
            pointer: PointerState::default(),
            edit: EditState::default(),
            filter: filter::FilterBarState::default(),
            find: find::FindState::default(),
            overview: overview::OverviewState::default(),
            fold: fold::FoldRuntime::default(),
            privacy: privacy::PrivacyRuntime::default(),
            desktop_lock: desktop_lock::DesktopLockRuntime::default(),
            zoom_target: None,
            autosave: Autosave::default(),
            view_cache: ViewCache::default(),
            pending_fits: Default::default(),
            unavailable_lenses: HashMap::new(),
            browsed: HashMap::new(),
            listed: HashMap::new(),
            lens_new: lens_new::LensNewItems::default(),
            onedrive_lenses: HashSet::new(),
            pending_new_lenses: HashSet::new(),
            app_suggestions: Default::default(),
            notices: HashMap::new(),
            rules: rules::DesktopRules::default(),
            restack_notice_shown: false,
            hide_mode: if hidden {
                visibility::HideMode::SpacesOnly
            } else {
                visibility::HideMode::None
            },
            peek: visibility::PeekState::default(),
            presenting_hidden: false,
            auto_hide: visibility::AutoHideState::default(),
            page_gestures: page_gestures::PageGestureState::default(),
            hotkeys: Hotkeys::default(),
            settings_ui: SettingsUi::default(),
            verbs_on_start: Vec::new(),
            welcomed: false,
            layer: LayerState::default(),
            shell_entries: false,
            update: UpdateState::default(),
            space_icons: SpaceIcons::default(),
            debug: None,
            animation_tweak: AnimationTweak::default(),
            effect_packs,
            undo: UndoStack::default(),
            fonts: fonts::Fonts::default(),
            app_icon: AppIcon::Default,
            monitors: Vec::new(),
        }
    }

    /// Handles Alt+Enter: shows shell Properties for what the item menu on
    /// the focused (last-selected) item acts on, merged for several, or
    /// Plinth Settings when no item is selected.
    fn show_properties(&mut self, ui: &mut Ui) {
        let paths = self
            .selection
            .items
            .last()
            .map(|item| self.operand_paths(*item))
            .unwrap_or_default();
        if paths.is_empty() {
            self.open_settings(ui);
        } else {
            let owner = self.selection.surface.map(|surface| match surface {
                Surface::Space(id) => id.0,
                Surface::Desktop => DESKTOP_LAYER_ID.0,
            });
            ui.show_properties(owner, &paths);
        }
    }

    /// Handles a watched selection key (see `SelectionKey`).
    fn on_selection_key(&mut self, ui: &mut Ui, key: SelectionKey) {
        match key {
            SelectionKey::Open => self.open_selected_item(ui),
            SelectionKey::Clear => {
                if !self.cancel_title_drag(ui)
                    && !self.cancel_column_gesture(ui)
                    && !self.dismiss_peek(ui, visibility::PeekDismiss::Escape)
                    && !self.escape_current_filter(ui)
                {
                    self.escape_selection(ui);
                }
            }
            SelectionKey::PermanentDelete => self.delete_selected_items(ui, true),
            SelectionKey::Refresh => self.refresh_spaces(ui),
            SelectionKey::Menu => self.open_context_menu(ui),
            SelectionKey::Home => self.scroll_current_space(ui, ScrollKey::Home),
            SelectionKey::End => self.scroll_current_space(ui, ScrollKey::End),
            SelectionKey::PageUp => self.scroll_current_space(ui, ScrollKey::PageUp),
            SelectionKey::PageDown => self.scroll_current_space(ui, ScrollKey::PageDown),
            SelectionKey::ZoomIn => self.zoom_key(ui, ZoomAction::In),
            SelectionKey::ZoomOut => self.zoom_key(ui, ZoomAction::Out),
            SelectionKey::ZoomReset => self.zoom_key(ui, ZoomAction::Reset),
            SelectionKey::Undo => self.undo(ui),
            SelectionKey::Redo => self.redo(ui),
            SelectionKey::Find => self.open_current_filter_bar(ui),
            SelectionKey::Peek => self.toggle_peek(ui),
            SelectionKey::View(digit) => self.set_view_by_digit(ui, digit),
            // The current space is looked up now: it may have changed since
            // the hook took the key.
            SelectionKey::Back => {
                if let Some(Surface::Space(id)) = self.selection.surface {
                    self.browse_up(ui, id);
                }
            }
            SelectionKey::CycleSurfaceNext => self.cycle_surface(ui, true),
            SelectionKey::CycleSurfacePrev => self.cycle_surface(ui, false),
            SelectionKey::CycleTabNext => self.cycle_tab_or_surface(ui, true),
            SelectionKey::CycleTabPrev => self.cycle_tab_or_surface(ui, false),
            SelectionKey::JumpSurface(dir) => self.jump_surface(ui, dir),
        }
    }

    /// Opens the focused (last-selected) item, as Enter does in Explorer, or
    /// unfolds a folded focused space when no item is selected (D66).
    fn open_selected_item(&mut self, ui: &mut Ui) {
        if let Some(item) = self.selection.items.last().copied() {
            self.open_item(ui, item);
            return;
        }
        if let Some(Surface::Space(id)) = self.selection.surface
            && self.is_effectively_folded(id)
        {
            self.set_folded_persisted(ui, id, false);
        }
    }

    /// Opens `item` as Explorer would: a folder in a lens shows in place
    /// (D18), and anything else opens with its default verb.
    fn open_item(&mut self, ui: &mut Ui, item: ItemId) {
        if self.browse_into_item(ui, item) {
            return;
        }
        if let Some(path) = self.config.desktop.item(item).map(|item| item.path.clone()) {
            ui.open_path(&path);
            self.dismiss_peek(ui, visibility::PeekDismiss::ItemOpen);
        }
    }

    fn toggle_fold(&mut self, ui: &mut Ui, id: SpaceId) {
        let effects = self.toggle_space_fold(id);
        self.run(ui, effects);
    }

    fn toggle_space_fold(&mut self, id: SpaceId) -> Vec<Effect> {
        let label = match self.config.desktop.space(id) {
            Some(space) if space.folded() => "Unfold space",
            _ => "Fold space",
        };
        let near = self.space_center(id);
        // A folded space hides its items, so it cannot keep one selected.
        if self.selection.surface == Some(Surface::Space(id)) {
            self.selection.clear();
        }
        self.record_effects(
            label,
            Command::ToggleFold { id },
            near,
            vec![Effect::FoldSpace(id)],
        )
    }

    // ---- timers --------------------------------------------------------

    fn set_timer(ui: &mut Ui, timer: Timer, millis: u32) {
        ui.set_timer(timer as usize, millis);
    }

    fn clear_timer(ui: &mut Ui, timer: Timer) {
        ui.clear_timer(timer as usize);
    }

    /// Runs the work of a timer that fired.
    fn on_timer(&mut self, ui: &mut Ui, timer: Timer) {
        match timer {
            Timer::Autosave => self.flush_save(ui),
            Timer::Caret => self.blink_caret(ui),
            Timer::InfoTip => self.show_info_tip(ui),
            Timer::Update => self.on_update_timer(ui),
            Timer::Highlight => self.clear_highlight(ui),
            Timer::Preview => self.flush_preview(ui),
            // The type-to-select prefix expired; the next key starts fresh.
            Timer::Type => self.selection.clear_typed(),
            Timer::Health => self.health_tick(ui),
            Timer::UpdateIdle => self.on_update_idle_timer(ui),
            Timer::ZoomBar => self.on_zoom_bar_timer(ui),
            Timer::DebugLog => self.feed_debug_log(ui),
            Timer::DebugRefresh => self.refresh_debug(ui),
            Timer::ExplorerRename => self.poll_explorer_rename(ui),
            Timer::Notice => self.clear_notices(ui),
            Timer::DesktopRules => self.settle_desktop_files(ui),
            Timer::LensWindow => self.sync_watches(ui),
            Timer::LensNewFade => self.on_lens_new_tick(ui, std::time::Instant::now()),
            Timer::FoldTick => self.on_fold_tick(ui, std::time::Instant::now()),
            Timer::PrivacyMask => self.on_privacy_tick(ui, std::time::Instant::now()),
            Timer::SeasonalIcon => self.sync_seasonal_icon(ui),
            Timer::FitColumns => self.continue_fit(ui),
            Timer::StartupIcons => self.reveal_startup(ui, true),
            Timer::LockFlash => self.clear_lock_flash(ui),
            Timer::PresentationCheck => self.on_presentation_timer(ui),
            Timer::AutoHideIdle => self.on_auto_hide_timer(ui, std::time::Instant::now()),
            Timer::HoverSelect => self.on_hover_select_timer(ui),
            Timer::PageBar => self.on_page_bar_timer(ui),
            Timer::SharedCleanup => self.on_shared_cleanup_timer(ui),
            Timer::SnapGuides => self.on_snap_guides_timer(ui),
            Timer::OrganizeOffer => self.offer_organizing(ui),
            Timer::AppSuggestions => self.suggest_apps(ui),
            Timer::AppList => Self::list_apps_again(ui),
        }
    }

    // ---- hotkey --------------------------------------------------------

    /// Runs the action of the binding whose hotkey `id` was pressed.
    fn on_hotkey(&mut self, ui: &mut Ui, id: i32) {
        let Some(binding) = Hotkeys::slot_for(id).map(|slot| &settings::HOTKEY_BINDINGS[slot])
        else {
            return;
        };
        match binding.action {
            HotkeyAction::ToggleSpaces => self.set_visible(ui, !self.spaces_visible()),
            HotkeyAction::NewSpace => {
                self.create_space(ui, cursor_pos());
            }
            HotkeyAction::OpenSettings => self.open_settings(ui),
            HotkeyAction::Peek => self.toggle_peek(ui),
            HotkeyAction::TogglePrivacy => self.toggle_global_privacy(ui),
            HotkeyAction::QuickHide => self.toggle_quick_hide(ui),
            HotkeyAction::ToggleLock => {
                self.toggle_desktop_lock(ui);
                ui.pause_keys(LOCK_KEY_PAUSE_MS);
            }
            HotkeyAction::FindAnything => self.toggle_find_popup(ui),
            HotkeyAction::NextPage => self.step_page_at(ui, cursor_pos(), 1),
            HotkeyAction::PrevPage => self.step_page_at(ui, cursor_pos(), -1),
            HotkeyAction::FocusSpaces => self.focus_desktop_spaces(ui),
            HotkeyAction::Overview => self.toggle_overview(ui),
        }
    }
}

impl EventHandler for App {
    fn on_event(&mut self, event: Event, ui: &mut Ui) {
        self.trace_event(&event);
        if visibility::is_desktop_activity(&event) {
            self.note_desktop_activity(std::time::Instant::now());
        }
        match event {
            Event::Started => self.on_started(ui),
            Event::Space { id, event } => self.on_space_event(ui, SpaceId(id), event),
            Event::EditKey(key) => {
                if self.on_overview_edit_key(ui, key) || self.on_find_edit_key(ui, key) {
                    return;
                }
                self.on_space_keys(ui);
                if !self.apply_filter_key(ui, key) {
                    self.apply_edit_key(ui, key);
                }
            }
            Event::DeleteSelection => self.delete_selected_items(ui, false),
            Event::Clipboard(ClipboardAction::Copy) => self.copy_selection(ui, false),
            Event::Clipboard(ClipboardAction::Cut) => self.copy_selection(ui, true),
            Event::Clipboard(ClipboardAction::Paste) => self.paste_clipboard(ui),
            Event::ClipboardChanged => self.sync_cut_with_clipboard(ui),
            Event::RenameSelection => self.begin_f2_rename(ui),
            Event::ShowProperties => self.show_properties(ui),
            Event::SelectionKey(key) => {
                self.on_space_keys(ui);
                self.on_selection_key(ui, key);
            }
            Event::SelectAll => {
                self.on_space_keys(ui);
                self.select_all_in_space(ui);
            }
            Event::Typed(ch) => {
                self.on_space_keys(ui);
                self.on_typed(ui, ch);
            }
            Event::Navigate(key) => {
                self.on_space_keys(ui);
                self.unfocus_filter_bar(ui);
                self.on_navigate(ui, key);
            }
            Event::PointerDownOutside { on_desktop } => {
                self.close_overview(ui);
                if self.find.is_open() {
                    self.close_find_popup(ui);
                }
                self.dismiss_info_tip(ui);
                self.end_keyboard_reveal(ui);
                self.unfocus_filter_bar(ui);
                if self.edit.is_active() {
                    self.finish_rename(ui, true);
                } else if on_desktop {
                    self.clear_selection(ui);
                }
                self.dismiss_peek(ui, visibility::PeekDismiss::OutsideClick);
            }
            Event::Verb(verb) => self.on_verb(ui, verb),
            Event::FolderChanged {
                key: WatchKey::Desktop,
                folder,
                listing,
            } => self.on_desktop_listing(ui, &folder, listing),
            Event::FolderChanged {
                key: WatchKey::PublicDesktop,
                ..
            } => self.resync_desktop_layer(ui),
            Event::FolderChanged {
                key: WatchKey::StartMenu | WatchKey::PublicStartMenu,
                ..
            }
            | Event::AppsChanged => Self::on_app_list_change(ui),
            Event::FolderChanged {
                key: WatchKey::Store,
                folder,
                listing,
            } => self.on_store_listing(&folder, listing),
            Event::FolderChanged {
                key: WatchKey::Space(id),
                folder,
                listing,
            } => {
                self.on_lens_listing(ui, id, &folder, listing);
                if let Some(startup) = &mut self.startup {
                    startup.lenses.remove(&id);
                }
            }
            Event::Hotkey { id } => self.on_hotkey(ui, id),
            Event::Tray(TrayEvent::Activated) => {
                self.ask_icon_consent(ui);
                self.open_settings(ui);
            }
            Event::Tray(TrayEvent::MenuRequested { x, y }) => {
                self.ask_icon_consent(ui);
                self.show_tray_menu(ui, Point::new(x, y));
            }
            Event::Settings(event) => self.on_settings_event(ui, event),
            Event::Debug(event) => self.on_debug(ui, event),
            Event::Timer { id } => {
                if let Some(timer) = Timer::from_id(id) {
                    self.on_timer(ui, timer);
                }
            }
            // Worker threads hand their result back through the waker.
            Event::Wake { id } if id == UPDATE_WAKE => self.on_update_results(ui),
            Event::Wake { id } if id == ICONS_WAKE => {
                let (changed, missing) = self.space_icons.take_results();
                for spec in missing {
                    self.need_icon_set(ui, spec);
                }
                if changed {
                    self.repaint_spaces(ui);
                    // The settings window shows the icons too.
                    self.refresh_settings(ui);
                }
                // "Suggest icons" waits for the default set too.
                self.resume_pending_suggestion(ui);
                // A picker that waited for a set to load opens now, unless
                // the rename or settings page it belonged to has gone.
                if let Some(space) = self.space_icons.pending_picker() {
                    self.space_icons.set_pending_picker(None);
                    if self.is_renaming_title(space) || self.settings_shows(space) {
                        self.pick_space_icon(ui, space);
                    }
                }
            }
            Event::Wake { id } if id == TEMPLATE_WAKE => self.on_template_loaded(ui),
            Event::Wake { .. } => {}
            Event::IconsLoaded => {
                for user in self.icons.take_loaded() {
                    match user {
                        IconUser::Space(id) => self.refresh_space(ui, SpaceId(id)),
                        IconUser::DesktopLayer => self.refresh_desktop_layer(ui),
                        IconUser::SettingsPreview(id) => {
                            self.refresh_preview(ui, SpaceId(id));
                        }
                    }
                }
            }
            Event::ItemFactsRead => self.collect_item_facts(),
            Event::Zoom(action) => self.zoom(ui, action),
            Event::PageBar(action) => self.on_page_bar_action(ui, action),
            Event::DesktopPageTilt { x, y, delta } => {
                self.on_desktop_page_tilt(ui, Point::new(x, y), delta);
            }
            Event::FindPopup(plinth_platform::FindPopupEvent::Click { index, shift }) => {
                self.on_find_click(ui, index, shift);
            }
            Event::Overview(event) => self.on_overview_event(ui, event),
            Event::RecentColors(colors) => {
                self.config.recent_colors = colors;
                self.schedule_save(ui);
            }
            Event::SystemThemeChanged => self.on_system_theme_changed(ui),
            Event::SystemColorChanged => {
                if self.system.refresh() {
                    ui.set_ui_dark(self.ui_dark());
                    self.restyle_all(ui);
                    self.refresh_settings(ui);
                }
            }
            Event::SystemAnimationsChanged => {
                self.system.refresh_animations();
                self.refresh_settings(ui);
            }
            Event::PolicyChanged => self.reload_policy(ui),
            Event::WallpaperChanged => self.on_wallpaper_changed(ui),
            Event::DisplayTopologyChanged => self.on_display_topology_changed(ui),
            Event::DesktopDoubleClicked => self.toggle_quick_hide(ui),
            Event::DesktopLasso {
                from_x,
                from_y,
                to_x,
                to_y,
                items,
            } => self.on_explorer_lasso(
                ui,
                Point::new(from_x, from_y),
                Point::new(to_x, to_y),
                items,
            ),
            Event::DesktopActivity => {}
            Event::TimeChanged => self.sync_seasonal_icon(ui),
            Event::RestackPaused {
                foreground_app,
                paused_for,
            } => self.on_restack_paused(ui, foreground_app.as_deref(), paused_for),
            Event::CloseRequested => self.on_close_requested(ui),
        }
        // Item facts the worker read are applied here, after whichever event
        // brought them or closed the undo entry they waited for.
        let effects = self.apply_item_facts();
        self.run(ui, effects);
        if self.startup.is_some() {
            self.reveal_startup(ui, false);
        }
        self.sync_viewed_lenses(ui);
        // The keyboard hook is on only while it is needed: editing captures
        // keys, a selection or current space watches the item keys, and a
        // current lens shown below its own folder watches the keys that go
        // back.
        let filtering = self.filter.is_focused();
        let editing = self.captures_text_input();
        ui.capture_text_input(editing);
        ui.capture_filter_input(filtering);
        let browsed = matches!(
            self.selection.surface,
            Some(Surface::Space(id)) if self.is_browsed(id)
        );
        ui.watch_selection_keys(
            !editing && !self.selection.items.is_empty(),
            !editing && (self.selection.surface.is_some() || !self.selection.spaces.is_empty()),
            !editing && browsed,
        );
        ui.watch_peek_escape(self.peek.is_active());
        ui.watch_win_space_peek(self.committed_window().peek_win_space);
        ui.watch_desktop_page_tilt(
            self.committed_window().page_swipe_gesture
                && !self.layer_active()
                && self.has_multi_page_monitor(),
        );
        self.sync_outside_watch(ui);
    }
}

pub(crate) use visibility::tray_tooltip;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures;
    use plinth_core::ItemFacts;
    use plinth_core::{Desktop, ItemId, Rect, Space};
    use std::path::PathBuf;

    #[test]
    fn item_cells_place_each_dragged_item_in_desktop_coordinates() {
        let store = ConfigStore::with_path("C:/nowhere/plinth.toml");
        let mut app = App::new(Config::new(), store, false);
        let desktop = &mut app.config.desktop;
        let id = fixtures::create_space(desktop, "S", Rect::new(100, 100, 240, 200));
        let first = fixtures::add_item(desktop, id, "C:/missing/1.txt");
        let second = fixtures::add_item(desktop, id, "C:/missing/2.txt");
        let space = app.config.desktop.space(id).unwrap();
        let content = space.content_rect();
        let at = |item| {
            let position = space.item(item).unwrap().position;
            Point::new(content.x + position.x, content.y + position.y)
        };

        // Drag order is kept, and an id not in the space is skipped.
        let cells = app.item_cells(Surface::Space(id), &[second, ItemId(9), first]);
        assert_eq!(
            cells,
            [
                (PathBuf::from("C:/missing/2.txt"), at(second)),
                (PathBuf::from("C:/missing/1.txt"), at(first)),
            ]
        );
    }

    #[test]
    fn autosave_coalesces_changes_into_one_write() {
        let mut save = Autosave::default();
        assert!(!save.take());
        save.mark();
        save.mark();
        assert!(save.take());
        assert!(!save.take());
    }

    #[test]
    fn the_layer_id_is_the_desktop_surface() {
        assert_eq!(Surface::of(SpaceId(0)), Surface::Desktop);
        assert_eq!(Surface::of(SpaceId(7)), Surface::Space(SpaceId(7)));
    }

    #[test]
    fn takeover_activates_the_layer_and_icon_hiding() {
        let store = ConfigStore::with_path("C:/nowhere/plinth.toml");
        let mut app = App::new(Config::new(), store, false);
        assert!(app.layer_active());
        assert!(app.desktop_takeover());

        app.config.window.take_over_desktop = false;
        assert!(!app.layer_active());
        assert!(!app.desktop_takeover());

        // The additive dev flag draws the layer but does not hide icons.
        app.layer = LayerState::new(true, false);
        assert!(app.layer_active());
        assert!(!app.desktop_takeover());

        // The full takeover flag hides icons and implies the layer.
        app.layer = LayerState::new(false, true);
        assert!(app.layer_active());
        assert!(app.desktop_takeover());
    }

    #[test]
    fn a_loose_item_is_hit_on_the_desktop_surface() {
        use plinth_core::Item;
        let store = ConfigStore::with_path("C:/nowhere/plinth.toml");
        let mut app = App::new(Config::new(), store, false);
        let mut item = Item::new(ItemId(9), "C:/missing/loose.txt", ItemFacts::default());
        item.position = Point::new(40, 60);
        fixtures::apply(
            &mut app.config.desktop,
            Command::SyncDesktop { items: vec![item] },
        );
        let loose = app.config.desktop.layer().items()[0].id;

        assert_eq!(
            app.surface_item_at(Surface::Desktop, Point::new(50, 70)),
            Some(loose)
        );
        assert_eq!(
            app.surface_item_at(Surface::Desktop, Point::new(500, 500)),
            None
        );
        let cell = app.surface_layout(Surface::Desktop).cell();
        let entry = app.config.desktop.layer().item(loose).unwrap();
        assert_eq!(
            app.surface_cell(Surface::Desktop, entry),
            Rect::new(40, 60, cell.width, cell.height)
        );
    }

    #[test]
    fn only_spaces_with_items_ask_before_deleting() {
        let mut space = Space::new(SpaceId(1), "S", Rect::new(0, 0, 200, 200));
        assert!(!delete_needs_confirmation(&space));
        space.push_item(plinth_core::Item::new(
            ItemId(1),
            "C:/a.txt",
            ItemFacts::default(),
        ));
        assert!(delete_needs_confirmation(&space));
    }

    #[test]
    fn a_lens_asks_even_when_empty_and_says_its_folder_stays() {
        let mut desktop = Desktop::new();
        let id = fixtures::create_lens(
            &mut desktop,
            "Lens",
            Rect::new(0, 0, 200, 200),
            "C:/Users/me/Downloads",
        );
        let lens = desktop.space(id).unwrap();
        assert!(delete_needs_confirmation(lens));
        let message = delete_consequence(lens, 0);
        assert!(message.contains("C:/Users/me/Downloads"));
        assert!(message.contains("stay where they are"));
    }

    #[test]
    fn delete_message_names_both_choices_for_stored_files() {
        let space_with = |count: u64| {
            let mut space = Space::new(SpaceId(1), "S", Rect::new(0, 0, 200, 200));
            for n in 0..count {
                space.push_item(plinth_core::Item::new(
                    ItemId(n),
                    format!("C:/{n}.txt"),
                    ItemFacts::default(),
                ));
            }
            space
        };
        assert_eq!(delete_consequence(&space_with(0), 0), "It is empty.");
        assert!(delete_consequence(&space_with(1), 0).contains("1 item will be removed"));
        let mixed = delete_consequence(&space_with(3), 2);
        assert!(mixed.contains("3 items"));
        assert!(mixed.contains("2 files stored in the space can move back to the desktop"));
        assert!(mixed.contains("Recycle Bin"));
        assert!(mixed.contains("shown in place keep their files"));
        let all_stored = delete_consequence(&space_with(1), 1);
        assert!(all_stored.contains("1 file stored"));
        assert!(!all_stored.contains("shown in place"));
    }

    #[test]
    fn desktop_activity_matches_user_input_and_ignores_background_events() {
        use plinth_platform::SpaceEvent;
        use visibility::is_desktop_activity;
        assert!(is_desktop_activity(&Event::DesktopActivity));
        assert!(is_desktop_activity(&Event::DesktopDoubleClicked));
        assert!(is_desktop_activity(&Event::DesktopLasso {
            from_x: 0,
            from_y: 0,
            to_x: 100,
            to_y: 100,
            items: Vec::new(),
        }));
        assert!(is_desktop_activity(&Event::PointerDownOutside {
            on_desktop: true
        }));
        assert!(is_desktop_activity(&Event::Space {
            id: 1,
            event: SpaceEvent::MouseMove { x: 10, y: 20 }
        }));
        assert!(is_desktop_activity(&Event::Typed('a')));
        assert!(is_desktop_activity(&Event::SelectAll));

        assert!(!is_desktop_activity(&Event::PointerDownOutside {
            on_desktop: false
        }));
        assert!(!is_desktop_activity(&Event::Timer { id: 1 }));
        assert!(!is_desktop_activity(&Event::Wake { id: 0 }));
        assert!(!is_desktop_activity(&Event::Space {
            id: 1,
            event: SpaceEvent::MouseLeave
        }));
        assert!(!is_desktop_activity(&Event::Space {
            id: 1,
            event: SpaceEvent::DpiChanged { dpi: 144 }
        }));
    }

    #[test]
    fn tooltip_pluralizes() {
        let mut desktop = Desktop::new();
        assert_eq!(tray_tooltip(&desktop), "Plinth \u{2014} 0 spaces, 0 items");
        fixtures::create_space(&mut desktop, "A", Rect::new(0, 0, 10, 10));
        assert_eq!(tray_tooltip(&desktop), "Plinth \u{2014} 1 space, 0 items");
    }
}
