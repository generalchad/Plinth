use plinth_core::animation::{Animations, Effect, EffectChoice};
use plinth_core::consolidate::{ConsolidateRule, clamp_rules, known_rules};
use plinth_core::lenient::known_or_default;
use plinth_core::source::LensTitle;
use plinth_core::theme::RECENT_COLORS_LIMIT;
use plinth_core::typography::Typography;
use plinth_core::{
    AppliedTemplate, Color, Desktop, FoldSettings, SharedCleanupConfig, SharedCleanupDestination,
    SpaceIcon, SpaceView, Theme, ThemePair,
};
use serde::{Deserialize, Serialize};

/// Version 2 replaced the color-key theme with the Windows 11 theme model and
/// made item positions relative to their space.
pub const CURRENT_VERSION: u32 = 2;

/// The inclusive range of a new space's default width and height, in pixels.
pub const NEW_SPACE_SIZE_RANGE: (i32, i32) = (120, 1200);
/// Bounds for `WindowSettings::auto_hide_idle_secs` (`0` = disabled).
pub const AUTO_HIDE_IDLE_SECS_RANGE: (u16, u16) = (0, 3600);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Config {
    /// A missing version deserializes as 0 so `migrate` treats the file as legacy.
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub desktop: Desktop,
    #[serde(default)]
    pub theme: Theme,
    #[serde(default)]
    pub window: WindowSettings,
    /// The color picker's recent colors, most recent first. Kept outside
    /// `window` so a settings Cancel, which restores `window`, keeps them.
    #[serde(default)]
    pub recent_colors: Vec<Color>,
    /// The fonts of the spaces' text, from the settings window's Fonts page.
    /// Global only: a space's look does not carry fonts.
    #[serde(default)]
    pub typography: Typography,
    /// Bookkeeping for the last workplace layout template applied to this
    /// profile (ROADMAP F-84, D48). Omitted when no template was applied.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub applied_template: Option<AppliedTemplate>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct WindowSettings {
    /// Shows or hides the spaces. Empty means unbound.
    pub toggle_hotkey: String,
    /// Creates a space on the pointer's monitor. Empty means unbound.
    pub new_space_hotkey: String,
    /// Opens the settings window. Empty means unbound.
    pub settings_hotkey: String,
    /// Brings spaces above open windows to peek at items. Empty means unbound.
    pub peek_hotkey: String,
    /// Catch `Win+Space` globally to toggle Peek, overriding Windows' input
    /// language switcher while Plinth runs (ROADMAP F-13, D32).
    pub peek_win_space: bool,
    /// Turns Privacy mode for every space on or off (ROADMAP D34). Empty
    /// means unbound.
    pub privacy_hotkey: String,
    /// Hides or shows spaces and desktop icons together (Quick-hide, ROADMAP
    /// D35). Empty means unbound.
    pub quick_hide_hotkey: String,
    /// Locks or unlocks the whole desktop's arrangement (ROADMAP D57). Empty
    /// means unbound.
    pub lock_hotkey: String,
    /// Opens the Find anything global search pop-up (ROADMAP F-87). Empty
    /// means unbound.
    pub find_hotkey: String,
    /// Switches to the next desktop page on the pointer's monitor (ROADMAP
    /// F-12, D40). Empty means unbound.
    pub next_page_hotkey: String,
    /// Switches to the previous desktop page on the pointer's monitor (ROADMAP
    /// F-12, D40). Empty means unbound.
    pub prev_page_hotkey: String,
    /// Focuses the desktop and active/first space from anywhere to arm
    /// keyboard navigation (ROADMAP F-23, D66). Empty means unbound.
    pub focus_spaces_hotkey: String,
    /// Opens or closes the interactive Desktop overview map overlay (ROADMAP
    /// F-47, D67). Empty means unbound.
    pub overview_hotkey: String,
    /// Start with the spaces hidden (`--show` overrides it).
    pub start_hidden: bool,
    /// Run Plinth at sign-in through the per-user `Run` key.
    pub start_with_windows: bool,
    /// Hide Explorer's desktop icons and draw the loose items on Plinth's
    /// own desktop layer (M2 takeover).
    pub take_over_desktop: bool,
    /// Quick-hide (ROADMAP D35) hides only the spaces and leaves the
    /// desktop's loose icons showing. Off by default.
    pub keep_loose_icons_visible: bool,
    /// The title a space created from a menu or hotkey starts with.
    pub new_space_title: String,
    /// The size a new space starts with, in pixels, clamped to
    /// `NEW_SPACE_SIZE_RANGE`.
    pub new_space_width: i32,
    /// See `new_space_width`.
    pub new_space_height: i32,
    /// Whether a new space starts locked (kept at its size, scrolling instead
    /// of growing).
    pub new_space_locked: bool,
    /// Whether Plinth may download an icon set, and whether the question
    /// was asked. Nothing is fetched before the user agrees.
    #[serde(deserialize_with = "known_or_default")]
    pub icon_downloads: IconDownloads,
    /// The icon a new space starts with.
    #[serde(deserialize_with = "known_or_default")]
    pub new_space_icon: NewSpaceIcon,
    /// Suggest installed apps for a new space once its title says what it is
    /// for (ROADMAP D60). Off by default.
    pub suggest_apps: bool,
    /// The view settings a new space starts with: its mode, status
    /// bar, and sort rule. The default is today's view, so nothing changes
    /// until the user changes it.
    pub new_space_view: SpaceView,
    /// Folding for all spaces and lenses without an explicit override.
    /// Keep the original configuration key for older profiles.
    pub new_space_fold: FoldSettings,
    /// Check for a newer release in the background, about once a day. Off by
    /// default: no network traffic happens unless the user turns this on or
    /// starts a check from the tray.
    pub check_for_updates: bool,
    /// Install an update the automatic check finds without asking: download
    /// it in the background, then install it while the user is away. Off by
    /// default; it only takes effect with `check_for_updates` on, in the
    /// installed build.
    pub install_updates: bool,
    /// Offer pre-releases too: every check, automatic or not, reads the
    /// pre-release feed, which also carries each stable release. Off by
    /// default.
    pub prerelease_updates: bool,
    /// Unix seconds of the last completed update check, so an automatic check
    /// runs at most once a day.
    pub last_update_check: Option<u64>,
    /// A version the user chose to skip; an automatic check does not offer it
    /// again.
    pub skipped_version: Option<String>,
    /// What each kind of moment plays (ROADMAP D12), clamped on load.
    pub animations: Animations,
    /// The defaults a new lens starts with (D17).
    pub new_lens: NewLens,
    /// Whether zooming out past 16 px crosses into Explorer's non-icon views
    /// (`SmallIcons`..`Content`) and zooming in past `SmallIcons` re-enters
    /// smooth icon zoom (D52).
    pub zoom_switches_views: bool,
    /// Whether dragging or resizing spaces snaps edges and centers to sibling
    /// spaces and matches inferred gutters.
    pub snap_to_spaces: bool,
    /// Whether live alignment lines and pixel spacing guides appear while
    /// moving or resizing spaces.
    pub show_measuring_guides: bool,
    /// What Privacy mode hides and what reveals it, for every space it masks
    /// (ROADMAP D34).
    pub privacy: PrivacyChoices,
    /// Typing in a space or lens opens the inline filter bar instead of jumping
    /// to a matching item (D33). Off by default.
    pub type_to_filter: bool,
    /// Hide spaces automatically during full-screen apps or presentations and
    /// restore them when done (ROADMAP F-89). Off by default.
    pub step_aside_while_presenting: bool,
    /// Seconds without desktop or space activity before Quick-hiding spaces
    /// and loose desktop icons (`0` = disabled; ROADMAP F-11, D35).
    pub auto_hide_idle_secs: u16,
    /// Whether clicking an item opens it on a single click, double-click, or
    /// following Explorer's folder option (ROADMAP F-81, D44).
    #[serde(deserialize_with = "known_or_default")]
    pub open_click_mode: OpenClickMode,
    /// Transition played on a monitor's spaces when switching desktop pages
    /// (ROADMAP F-12, D40).
    #[serde(deserialize_with = "known_or_default")]
    pub page_transition: PageTransition,
    /// Switch desktop pages via empty-desktop horizontal tilt or swipe
    /// gestures (ROADMAP F-12, D40). Off by default so scrolling and marquee
    /// drags stay unchanged until opted in.
    pub page_swipe_gesture: bool,
    /// Optional light and dark theme-file pair for automatic switching on
    /// Windows color mode changes (ROADMAP F-90).
    #[serde(default)]
    pub theme_pair: ThemePair,
    /// Apply saved rules to new desktop files. A saved list alone never opts in.
    pub rules_enabled: bool,
    /// The rules for files that arrive on the desktop (ROADMAP D41), first
    /// match first. Clamped on load.
    #[serde(deserialize_with = "known_rules")]
    pub consolidate_rules: Vec<ConsolidateRule>,
    /// Shared-device desktop cleanup configuration (ROADMAP F-85, D48).
    #[serde(default)]
    pub shared_cleanup: SharedCleanupConfig,
}

/// What Privacy mode hides in a space it masks, and whether pointing at the
/// space reveals it (ROADMAP D34). One choice for every space; the defaults
/// are what Privacy mode did before there was a choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PrivacyChoices {
    /// Blur the items' icons.
    pub blur_icons: bool,
    /// Hide the items' names, Details cells, tile and Content lines, and
    /// group headers, and their info tips.
    pub hide_names: bool,
    /// Hide the space's title and its tabs' names. Off by default.
    pub hide_titles: bool,
    /// Pointing at a masked space reveals it. Off, only a rename or the
    /// keyboard working in it does.
    pub reveal_on_hover: bool,
}

impl Default for PrivacyChoices {
    fn default() -> Self {
        Self {
            blur_icons: true,
            hide_names: true,
            hide_titles: false,
            reveal_on_hover: true,
        }
    }
}

/// The defaults a new lens starts with: its view, and what its folder view
/// starts as.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct NewLens {
    /// The new lens's view settings. The default turns the status bar on.
    pub view: SpaceView,
    /// How the new lens's title follows its folder.
    #[serde(deserialize_with = "known_or_default")]
    pub title: LensTitle,
    /// Whether the new lens lists hidden files.
    pub show_hidden: bool,
    /// Whether the new lens resizes to fit as its contents change.
    pub resize_to_fit: bool,
}

impl Default for NewLens {
    fn default() -> Self {
        Self {
            view: SpaceView {
                status_bar: true,
                ..SpaceView::default()
            },
            title: LensTitle::FolderName,
            show_hidden: false,
            resize_to_fit: false,
        }
    }
}

impl NewLens {
    pub fn folder_view(&self, path: std::path::PathBuf) -> plinth_core::FolderView {
        plinth_core::FolderView {
            path,
            title: self.title,
            show_hidden: self.show_hidden,
            resize_to_fit: self.resize_to_fit,
            ..plinth_core::FolderView::default()
        }
    }
}

/// Whether Plinth may download an icon set, and whether it has asked yet.
/// `Ask` is the default, so no download happens before the user agrees.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IconDownloads {
    /// Ask once before the first download (the default).
    #[default]
    Ask,
    /// Download icon sets without asking again.
    Allowed,
    /// Never download icon sets.
    Declined,
}

/// The icon a new space starts with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NewSpaceIcon {
    /// Match an icon from the space's title (the default).
    #[default]
    Automatic,
    /// No icon; the title starts where it always did.
    None,
}

impl NewSpaceIcon {
    /// The icon a space made with this setting gets.
    pub fn space_icon(self) -> SpaceIcon {
        match self {
            Self::Automatic => SpaceIcon::Automatic,
            Self::None => SpaceIcon::None,
        }
    }
}

/// How clicking an item in a space or on the desktop layer opens it
/// (ROADMAP F-81, D44).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OpenClickMode {
    /// Follow Explorer's "Single-click to open an item" folder option.
    #[default]
    Automatic,
    /// Hover selects after Windows' hover delay and a single click opens.
    SingleClick,
    /// Require a double-click to open items.
    DoubleClick,
}

impl OpenClickMode {
    /// Whether items open with a single click given Explorer's current mode.
    pub const fn is_single_click(self, explorer_single_click: bool) -> bool {
        match self {
            Self::Automatic => explorer_single_click,
            Self::SingleClick => true,
            Self::DoubleClick => false,
        }
    }
}

/// How a monitor's spaces transition when switching desktop pages (ROADMAP
/// F-12, D40).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PageTransition {
    /// Swap visibility immediately with no animation.
    #[default]
    Instant,
    /// Cross-fade leaving and arriving spaces.
    Fade,
    /// Slide leaving and arriving spaces across the monitor's work area.
    Fly,
}

impl Default for WindowSettings {
    fn default() -> Self {
        Self {
            toggle_hotkey: "Ctrl+Alt+D".to_string(),
            new_space_hotkey: String::new(),
            settings_hotkey: String::new(),
            peek_hotkey: String::new(),
            peek_win_space: false,
            privacy_hotkey: String::new(),
            quick_hide_hotkey: String::new(),
            lock_hotkey: "Win+Alt+L".to_string(),
            find_hotkey: String::new(),
            next_page_hotkey: String::new(),
            prev_page_hotkey: String::new(),
            focus_spaces_hotkey: String::new(),
            overview_hotkey: String::new(),
            start_hidden: false,
            start_with_windows: false,
            take_over_desktop: true,
            keep_loose_icons_visible: false,
            new_space_title: "New space".to_string(),
            new_space_width: 240,
            new_space_height: 120,
            new_space_locked: false,
            icon_downloads: IconDownloads::Ask,
            new_space_icon: NewSpaceIcon::Automatic,
            suggest_apps: false,
            new_space_view: SpaceView::default(),
            new_space_fold: FoldSettings::default(),
            check_for_updates: false,
            install_updates: false,
            prerelease_updates: false,
            last_update_check: None,
            skipped_version: None,
            animations: Animations::default(),
            new_lens: NewLens::default(),
            zoom_switches_views: true,
            snap_to_spaces: true,
            show_measuring_guides: true,
            privacy: PrivacyChoices::default(),
            type_to_filter: false,
            step_aside_while_presenting: false,
            auto_hide_idle_secs: 0,
            open_click_mode: OpenClickMode::Automatic,
            page_transition: PageTransition::Instant,
            page_swipe_gesture: false,
            theme_pair: ThemePair::default(),
            rules_enabled: false,
            consolidate_rules: Vec::new(),
            shared_cleanup: SharedCleanupConfig::default(),
        }
    }
}

impl WindowSettings {
    /// The settings with `new_space_width` and `new_space_height` brought into
    /// `NEW_SPACE_SIZE_RANGE` and the animations into their ranges, so a
    /// hand-edited file loads in range.
    pub fn clamped(self) -> Self {
        let size = |value: i32| value.clamp(NEW_SPACE_SIZE_RANGE.0, NEW_SPACE_SIZE_RANGE.1);
        let mut new_lens = self.new_lens;
        new_lens.view = new_lens.view.clamped();
        Self {
            new_space_width: size(self.new_space_width),
            new_space_height: size(self.new_space_height),
            auto_hide_idle_secs: self
                .auto_hide_idle_secs
                .clamp(AUTO_HIDE_IDLE_SECS_RANGE.0, AUTO_HIDE_IDLE_SECS_RANGE.1),
            new_space_fold: self.new_space_fold.clamped(),
            new_space_view: self.new_space_view.clamped(),
            new_lens,
            animations: self.animations.clamped(),
            consolidate_rules: clamp_rules(self.consolidate_rules),
            shared_cleanup: self.shared_cleanup.clamped(),
            ..self
        }
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            version: CURRENT_VERSION,
            desktop: Desktop::default(),
            theme: Theme::default(),
            window: WindowSettings::default(),
            recent_colors: Vec::new(),
            typography: Typography::default(),
            applied_template: None,
        }
    }
}

impl Config {
    pub fn new() -> Self {
        Self::default()
    }

    /// Only a missing profile gets the new look. Serde also uses Default for
    /// partial profiles, older themes and backups, which must keep their look.
    pub fn fresh_install() -> Self {
        let mut config = Self::new();
        config.theme.auto_hide_scroll_bar = true;
        let window = &mut config.window;
        window.new_space_width = 320;
        window.new_space_height = 200;
        window.new_space_fold.compact = true;
        window.animations.startup_exit.effect = EffectChoice::Effect(Effect::Fade);
        config
    }

    /// Whether this file was written by a newer Plinth. Saving it would drop
    /// fields this build does not know about.
    pub fn is_from_newer_version(&self) -> bool {
        self.version > CURRENT_VERSION
    }

    pub fn migrate(&mut self) {
        if self.version < 2 {
            // The v1 theme was opaque colors tuned for a color-keyed GDI
            // overlay; carried over, they would hide the acrylic backdrop.
            self.theme = Theme::default();
            self.desktop.reset_v1_spaces();
        }
        if self.version < CURRENT_VERSION {
            self.version = CURRENT_VERSION;
        }
        // Clamp ranged values so a hand-edited out-of-range setting cannot
        // leave the settings window showing no choice selected.
        self.theme = self.theme.clone().clamped();
        self.window = self.window.clone().clamped();
        for rule in &self.window.consolidate_rules {
            if let plinth_core::consolidate::RuleAction::MoveTo { space } = rule.action {
                self.desktop.reserve_space_id(space);
            }
        }
        if let Some(SharedCleanupDestination::Space { space }) =
            &self.window.shared_cleanup.destination
        {
            self.desktop.reserve_space_id(*space);
        }
        self.desktop.layout = self.desktop.layout.clamped();
        self.desktop.clamp_looks();
        self.desktop.clamp_space_views();
        self.desktop.clamp_space_tabs();
        self.desktop.clamp_monitors();
        self.desktop.repair_pages();
        self.desktop.repair_tab_groups();
        self.desktop.clamp_lens_views();
        // A lens's items are a live view of its folder, never saved; drop any
        // a hand-edited file listed so the next sync fills them again.
        self.desktop.clear_lens_items();
        self.recent_colors.truncate(RECENT_COLORS_LIMIT);
        self.applied_template = self.applied_template.take().map(AppliedTemplate::clamped);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use plinth_core::consolidate::{RuleAction, RuleCondition};
    use plinth_core::layout::{GAP_RANGE, SNAP_RANGE};
    use plinth_core::theme::{ICON_SIZE_RANGE, OVERLAY_SIZE_RANGE, corner};
    use plinth_core::{
        Backdrop, Command, FolderEntry, ItemKind, LensBuilder, LensRules, Point, Rect, Size,
        SortKey,
    };
    use plinth_core::{SortRule, SpaceId};

    #[test]
    fn missing_fields_fall_back_to_defaults() {
        let parsed: Config = toml::from_str("version = 2\n").unwrap();
        assert_eq!(parsed.version, 2);
        assert!(parsed.desktop.spaces().is_empty());
        assert_eq!(parsed.window.toggle_hotkey, "Ctrl+Alt+D");
        assert_eq!(parsed.window.peek_hotkey, "");
        assert_eq!(parsed.theme, Theme::default());
    }

    #[test]
    fn peek_win_space_defaults_false_and_round_trips() {
        let parsed: Config = toml::from_str("version = 2\n[window]\n").unwrap();
        assert!(!parsed.window.peek_win_space);

        let mut config = Config::new();
        config.window.peek_win_space = true;
        let text = toml::to_string_pretty(&config).unwrap();
        let back: Config = toml::from_str(&text).unwrap();
        assert!(back.window.peek_win_space);
    }

    #[test]
    fn peek_and_privacy_hotkeys_default_empty_and_round_trip() {
        let parsed: Config = toml::from_str("version = 2\n[window]\n").unwrap();
        assert!(parsed.window.peek_hotkey.is_empty());
        assert!(parsed.window.privacy_hotkey.is_empty());

        let mut config = Config::new();
        config.window.peek_hotkey = "Ctrl+Alt+P".to_string();
        config.window.privacy_hotkey = "Ctrl+Alt+H".to_string();
        let text = toml::to_string_pretty(&config).unwrap();
        let back: Config = toml::from_str(&text).unwrap();
        assert_eq!(back.window.peek_hotkey, "Ctrl+Alt+P");
        assert_eq!(back.window.privacy_hotkey, "Ctrl+Alt+H");
    }

    #[test]
    fn icon_settings_default_and_round_trip() {
        let parsed: Config = toml::from_str("version = 2\n").unwrap();
        assert_eq!(parsed.window.icon_downloads, IconDownloads::Ask);
        assert_eq!(parsed.window.new_space_icon, NewSpaceIcon::Automatic);

        let mut config = Config::new();
        config.window.icon_downloads = IconDownloads::Declined;
        config.window.new_space_icon = NewSpaceIcon::None;
        let text = toml::to_string_pretty(&config).unwrap();
        assert!(text.contains("icon_downloads = \"declined\""), "{text}");
        assert!(text.contains("new_space_icon = \"none\""), "{text}");
        let back: Config = toml::from_str(&text).unwrap();
        assert_eq!(back.window.icon_downloads, IconDownloads::Declined);
        assert_eq!(back.window.new_space_icon, NewSpaceIcon::None);
    }

    #[test]
    fn a_new_space_icon_maps_to_the_space_icon() {
        assert_eq!(NewSpaceIcon::Automatic.space_icon(), SpaceIcon::Automatic);
        assert_eq!(NewSpaceIcon::None.space_icon(), SpaceIcon::None);
    }

    #[test]
    fn new_lens_defaults_load_and_round_trip() {
        let parsed: Config = toml::from_str("version = 2\n").unwrap();
        assert!(parsed.window.new_lens.view.status_bar);
        assert_eq!(parsed.window.new_lens.title, LensTitle::FolderName);
        assert!(!parsed.window.new_lens.show_hidden);
        assert!(!parsed.window.new_lens.resize_to_fit);

        let mut config = Config::new();
        config.window.new_lens.view.mode = plinth_core::ViewMode::LargeIcons;
        config.window.new_lens.view.sort.key = SortKey::Size;
        config.window.new_lens.view.sort.descending = true;
        config.window.new_lens.title = LensTitle::FullPath;
        config.window.new_lens.show_hidden = true;
        config.window.new_lens.resize_to_fit = true;
        let text = toml::to_string_pretty(&config).unwrap();
        let back: Config = toml::from_str(&text).unwrap();
        assert_eq!(back.window.new_lens, config.window.new_lens);
    }

    #[test]
    fn a_new_space_view_defaults_to_today_s_view_and_round_trips() {
        let parsed: Config = toml::from_str("version = 2\n[window]\n").unwrap();
        assert_eq!(parsed.window.new_space_view, SpaceView::default());

        let mut config = Config::new();
        config.window.new_space_view.mode = plinth_core::ViewMode::Details;
        config.window.new_space_view.status_bar = true;
        config.window.new_space_view.sort.key = SortKey::Size;
        config.window.new_space_view.sort.descending = true;
        config.window.new_space_view.keep_sorted = true;
        let text = toml::to_string_pretty(&config).unwrap();
        let back: Config = toml::from_str(&text).unwrap();
        assert_eq!(back.window.new_space_view, config.window.new_space_view);
    }

    #[test]
    fn partial_tables_keep_spaces_and_fill_defaults() {
        let text = r#"
            version = 2

            [window]
            toggle_hotkey = "Ctrl+Shift+F"

            [desktop.layout]
            columns = 6

            [theme]
            backdrop = "mica"

            [[desktop.spaces]]
            id = 1
            title = "Work"
            rect = { x = 0, y = 0, width = 100, height = 100 }

            [[desktop.spaces.items]]
            id = 1
            path = "C:/a.txt"
            label = "a"
        "#;
        let parsed: Config = toml::from_str(text).unwrap();
        assert_eq!(parsed.window.toggle_hotkey, "Ctrl+Shift+F");
        assert_eq!(parsed.desktop.layout.columns, 6);
        assert_eq!(
            parsed.desktop.layout.snap,
            plinth_core::GridSpec::default().snap
        );
        // mica from early v2 files maps onto the blur material.
        assert_eq!(parsed.theme.backdrop, Backdrop::Blur);
        assert_eq!(parsed.theme.tint_opacity, Theme::default().tint_opacity);
        assert_eq!(parsed.desktop.spaces()[0].items().len(), 1);
    }

    #[test]
    fn theme_enums_serialize_as_snake_case() {
        let text = toml::to_string_pretty(&Config::new()).unwrap();
        assert!(text.contains("backdrop = \"acrylic\""));
        assert!(text.contains("mode = \"system\""));
        assert!(text.contains("corner_radius = 8"));

        let wallpaper: Config =
            toml::from_str("version = 2\n[theme]\nbackdrop = \"wallpaper\"").unwrap();
        assert_eq!(wallpaper.theme.backdrop, Backdrop::Wallpaper);
        assert!(
            toml::to_string_pretty(&wallpaper)
                .unwrap()
                .contains("backdrop = \"wallpaper\"")
        );

        let mut migrated: Config = toml::from_str(
            "version = 2\n[window.new_space_fold]\nopen_mode = \"hover\"\nhover_delay_ms = 5000\ncompact = true\nanchor = \"right\"",
        )
        .unwrap();
        migrated.migrate();
        assert_eq!(
            migrated.window.new_space_fold.open_mode,
            plinth_core::FoldOpenMode::Hover
        );
        assert_eq!(
            migrated.window.new_space_fold.hover_delay_ms,
            plinth_core::FOLD_HOVER_DELAY_RANGE.1
        );
        assert!(migrated.window.new_space_fold.compact);
        assert_eq!(
            migrated.window.new_space_fold.anchor,
            plinth_core::FoldAnchor::Right
        );

        let unknown_fold: Config = toml::from_str(
            "version = 2\n[window.new_space_fold]\nopen_mode = \"future\"\nanchor = \"unknown\"\ncompact = true",
        )
        .unwrap();
        assert_eq!(
            unknown_fold.window.new_space_fold.open_mode,
            plinth_core::FoldOpenMode::Manual
        );
        assert_eq!(
            unknown_fold.window.new_space_fold.anchor,
            plinth_core::FoldAnchor::Left
        );
        assert!(unknown_fold.window.new_space_fold.compact);
    }

    #[test]
    fn corner_radius_reads_numbers_and_old_styles() {
        let parse = |theme: &str| {
            toml::from_str::<Config>(&format!("version = 2\n[theme]\n{theme}"))
                .unwrap()
                .theme
                .corner_radius
        };
        assert_eq!(parse("corner_radius = 12"), 12);
        assert_eq!(parse("corner_radius = 99"), corner::MAX);
        assert_eq!(parse("corners = \"square\""), corner::SQUARE);
        assert_eq!(parse("corners = \"small\""), corner::SMALL);
        assert_eq!(parse("corners = \"round\""), corner::WINDOWS);
        assert_eq!(parse(""), corner::WINDOWS);
    }

    #[test]
    fn missing_version_is_migrated() {
        let mut parsed: Config = toml::from_str("").unwrap();
        assert_eq!(parsed.version, 0);
        parsed.migrate();
        assert_eq!(parsed.version, CURRENT_VERSION);
    }

    #[test]
    fn v1_files_get_the_new_theme_and_relative_items() {
        let text = r#"
            version = 1

            [theme]
            background_fill = { r = 1, g = 2, b = 3, a = 255 }
            title_text = { r = 9, g = 9, b = 9, a = 255 }

            [[desktop.spaces]]
            id = 1
            title = "Work"
            rect = { x = 400, y = 300, width = 100, height = 100 }
            opacity = 210

            [[desktop.spaces.items]]
            id = 1
            path = "C:/a.txt"
            label = "a"
            position = { x = 412, y = 340 }
        "#;
        let mut parsed: Config = toml::from_str(text).unwrap();
        parsed.migrate();
        assert_eq!(parsed.version, CURRENT_VERSION);
        assert_eq!(parsed.theme, Theme::default());
        let space = &parsed.desktop.spaces()[0];
        assert!(!space.custom() && space.look().is_none());
        assert_eq!(
            space.items()[0].position,
            parsed.desktop.layout.grid_position(0)
        );
        assert_ne!(space.items()[0].position, Point::new(412, 340));
        let theme = parsed.theme.clone();
        assert!(!parsed.desktop.merge_legacy_overrides(&theme, false));
    }

    #[test]
    fn current_files_are_not_rewritten_by_migrate() {
        let mut config = Config::new();
        config.theme.tint_opacity = 77;
        config.migrate();
        assert_eq!(config.theme.tint_opacity, 77);
    }

    #[test]
    fn migrate_clamps_out_of_range_values() {
        let text = r#"
            version = 2

            [theme]
            icon_size = 1
            tint_opacity = 250
            label_lines = 7

            [[desktop.spaces]]
            id = 1
            title = "Work"
            rect = { x = 0, y = 0, width = 100, height = 100 }

            [desktop.spaces.look]
            gap = 999
            padding = -4

            [desktop.spaces.look.theme]
            overlay_size = 5
        "#;
        let mut parsed: Config = toml::from_str(text).unwrap();
        parsed.migrate();
        assert_eq!(parsed.theme.icon_size, ICON_SIZE_RANGE.0);
        assert_eq!(parsed.theme.tint_opacity, 100);
        assert_eq!(parsed.theme.label_lines, 2);
        let look = parsed.desktop.spaces()[0].look().unwrap();
        assert_eq!(look.gap, GAP_RANGE.1);
        assert_eq!(look.padding, GAP_RANGE.0);
        assert_eq!(look.theme.overlay_size, OVERLAY_SIZE_RANGE.0);
    }

    #[test]
    fn fonts_load_and_save_with_the_config() {
        use plinth_core::typography::{Font, Role};

        let parsed: Config = toml::from_str(
            "version = 2
",
        )
        .unwrap();
        assert_eq!(parsed.typography, Typography::default(), "an older file");
        let mut config = Config::new();
        config
            .typography
            .set(Role::ItemLabel, Font::new("Consolas", 11.0, 400));
        let saved = toml::to_string(&config).unwrap();
        let reloaded: Config = toml::from_str(&saved).unwrap();
        assert_eq!(reloaded.typography, config.typography);
    }

    #[test]
    fn recent_colors_load_and_are_capped() {
        let mut text = String::from("version = 2\n");
        for shade in 0..RECENT_COLORS_LIMIT + 2 {
            text.push_str(&format!(
                "[[recent_colors]]\nr = {shade}\ng = 0\nb = 0\na = 255\n"
            ));
        }
        let mut parsed: Config = toml::from_str(&text).unwrap();
        parsed.migrate();
        assert_eq!(parsed.recent_colors.len(), RECENT_COLORS_LIMIT);
        assert_eq!(parsed.recent_colors[0], Color::rgb(0, 0, 0));
        let saved = toml::to_string(&parsed).unwrap();
        let reloaded: Config = toml::from_str(&saved).unwrap();
        assert_eq!(reloaded.recent_colors, parsed.recent_colors);
    }

    #[test]
    fn auto_hide_idle_secs_defaults_round_trips_and_clamps() {
        let parsed: Config = toml::from_str("version = 2\n[window]\n").unwrap();
        assert_eq!(parsed.window.auto_hide_idle_secs, 0);

        let mut config = Config::new();
        config.window.auto_hide_idle_secs = 120;
        let text = toml::to_string_pretty(&config).unwrap();
        let back: Config = toml::from_str(&text).unwrap();
        assert_eq!(back.window.auto_hide_idle_secs, 120);

        let mut clamped: Config =
            toml::from_str("version = 2\n[window]\nauto_hide_idle_secs = 9999\n").unwrap();
        clamped.migrate();
        assert_eq!(
            clamped.window.auto_hide_idle_secs,
            AUTO_HIDE_IDLE_SECS_RANGE.1
        );
    }

    #[test]
    fn window_settings_clamped_brings_sizes_into_range() {
        let settings = WindowSettings {
            new_space_width: 5,
            new_space_height: 9999,
            ..WindowSettings::default()
        }
        .clamped();
        assert_eq!(settings.new_space_width, NEW_SPACE_SIZE_RANGE.0);
        assert_eq!(settings.new_space_height, NEW_SPACE_SIZE_RANGE.1);
        assert_eq!(
            WindowSettings::default().clamped(),
            WindowSettings::default()
        );
    }

    #[test]
    fn a_deleted_rule_destination_is_not_reassigned_after_reloading() {
        let mut config: Config = toml::from_str(
            r#"
            [[window.consolidate_rules]]
            condition = { kind = "name", patterns = ["*"] }
            action = { kind = "move_to", space = 1 }
        "#,
        )
        .unwrap();
        config.migrate();
        assert_eq!(config.desktop.next_space_id(), SpaceId(2));
    }

    #[test]
    fn consolidate_rules_survive_a_newer_or_broken_file_and_round_trip() {
        let text = r#"
            version = 2

            [[window.consolidate_rules]]
            condition = { kind = "extension", extensions = ["png", " png ", ""] }
            action = { kind = "move_to", space = 4 }

            [[window.consolidate_rules]]
            condition = { kind = "from_a_newer_build", depth = 3 }
            action = { kind = "new_space", title = "Rest" }

            [[window.consolidate_rules]]
            condition = { kind = "name", patterns = ["*.iso"] }
            action = { kind = "from_a_newer_build", where = "cloud" }

            [[window.consolidate_rules]]
            condition = { kind = "older_than", days = -1 }
            action = { kind = "ignore" }

            [[window.consolidate_rules]]
            condition = { kind = "older_than", days = 4000000000 }
            action = { kind = "ignore" }
        "#;
        let mut parsed: Config = toml::from_str(text).unwrap();
        parsed.migrate();
        assert!(!parsed.window.rules_enabled);
        parsed.window.rules_enabled = true;
        let rules = &parsed.window.consolidate_rules;
        let expected = [
            ConsolidateRule {
                condition: RuleCondition::Extension {
                    extensions: vec!["png".into()],
                },
                action: RuleAction::MoveTo { space: SpaceId(4) },
            },
            ConsolidateRule {
                condition: RuleCondition::Unknown,
                action: RuleAction::NewSpace {
                    title: "Rest".into(),
                },
            },
            ConsolidateRule {
                condition: RuleCondition::Name {
                    patterns: vec!["*.iso".into()],
                },
                action: RuleAction::Ignore,
            },
            ConsolidateRule {
                condition: RuleCondition::OlderThan { days: 36_500 },
                action: RuleAction::Ignore,
            },
        ];
        assert_eq!(rules[..], expected);

        let saved = toml::to_string_pretty(&parsed).unwrap();
        let reloaded: Config = toml::from_str(&saved).unwrap();
        assert!(reloaded.window.rules_enabled);
        assert_eq!(reloaded.window.consolidate_rules, *rules);
    }

    #[test]
    fn migrate_clamps_the_grid_and_new_space_size() {
        let text = r#"
            version = 2

            [desktop.layout]
            gap = 999
            padding = -4
            snap = 500

            [window]
            new_space_width = 5
            new_space_height = 9999
        "#;
        let mut parsed: Config = toml::from_str(text).unwrap();
        parsed.migrate();
        assert_eq!(parsed.desktop.layout.gap, GAP_RANGE.1);
        assert_eq!(parsed.desktop.layout.padding, GAP_RANGE.0);
        assert_eq!(parsed.desktop.layout.snap, SNAP_RANGE.1);
        assert_eq!(parsed.window.new_space_width, NEW_SPACE_SIZE_RANGE.0);
        assert_eq!(parsed.window.new_space_height, NEW_SPACE_SIZE_RANGE.1);
    }

    #[test]
    fn v2_space_overrides_merge_into_a_custom_look_that_round_trips() {
        let text = r#"
            version = 2

            [[desktop.spaces]]
            id = 1
            title = "Work"
            rect = { x = 0, y = 0, width = 100, height = 100 }

            [[desktop.spaces]]
            id = 2
            title = "Big"
            rect = { x = 0, y = 0, width = 100, height = 100 }
            icon_size = 150
        "#;
        let mut parsed: Config = toml::from_str(text).unwrap();
        let theme = parsed.theme.clone();
        assert!(parsed.desktop.merge_legacy_overrides(&theme, false));
        assert!(!parsed.desktop.spaces()[0].custom());
        let big = &parsed.desktop.spaces()[1];
        assert!(big.custom());
        assert_eq!(big.look().unwrap().theme.icon_size, 150);

        let written = toml::to_string(&parsed).unwrap();
        let reread: Config = toml::from_str(&written).unwrap();
        assert_eq!(reread, parsed);
    }

    #[test]
    fn animations_load_their_defaults_and_clamp() {
        use plinth_core::animation::{
            DURATION_MS_RANGE, Effect, EffectChoice, Kind, STAGGER_MS_RANGE, StartupOrder,
        };

        let parsed: Config = toml::from_str(
            "version = 2
[window]
",
        )
        .unwrap();
        assert_eq!(parsed.window.animations, Animations::default());

        // As builds wrote it before Hide and show and New space merged into
        // Startup: `hide_show` is read as Startup, `new_space` is
        // ignored, and Delete's old "same as" falls back to its default.
        let text = r#"
            version = 2

            [window.animations]
            startup = "all_at_once"
            stagger_ms = 0

            [window.animations.hide_show]
            effect = "teleport"
            duration_ms = 5

            [window.animations.new_space]
            effect = "fade"

            [window.animations.delete]
            effect = "same_as_new_space"
            duration_ms = 400

            [window.animations.fold]
            effect = "fade"
        "#;
        let mut parsed: Config = toml::from_str(text).unwrap();
        parsed.migrate();
        let animations = &parsed.window.animations;
        assert_eq!(
            animations.startup_exit.effect,
            EffectChoice::Effect(Effect::Roll)
        );
        assert_eq!(animations.startup_exit.duration_ms, DURATION_MS_RANGE.0);
        assert_eq!(animations.startup, StartupOrder::AllAtOnce);
        assert_eq!(
            animations.delete.effect,
            EffectChoice::SameAs(Kind::Startup)
        );
        assert_eq!(animations.delete.duration_ms, 400);
        assert_eq!(animations.fold.effect, EffectChoice::Effect(Effect::Roll));
        assert_eq!(animations.stagger_ms, STAGGER_MS_RANGE.0);

        let written = toml::to_string(&parsed).unwrap();
        assert!(
            written.contains("effect = \"same_as_startup\""),
            "{written}"
        );
        assert!(
            written.contains("[window.animations.startup_exit]"),
            "{written}"
        );
        assert!(!written.contains("hide_show"), "{written}");
        let reread: Config = toml::from_str(&written).unwrap();
        assert_eq!(reread, parsed);
    }

    #[test]
    fn absent_behavior_follows_shared_settings_and_explicit_values_survive_saves() {
        let text = r#"
            version = 2
            [[desktop.spaces]]
            id = 1
            title = "Shared"
            rect = { x = 0, y = 0, width = 100, height = 100 }
            [[desktop.spaces]]
            id = 2
            title = "Custom"
            rect = { x = 100, y = 0, width = 100, height = 100 }
            fold = { compact = true }
            [desktop.spaces.animations.fold]
            duration_ms = 430
        "#;
        let parsed: Config = toml::from_str(text).unwrap();
        let written = toml::to_string(&parsed).unwrap();
        let reparsed: Config = toml::from_str(&written).unwrap();
        let spaces = reparsed.desktop.spaces();
        assert_eq!(spaces[0].fold(), None);
        assert_eq!(spaces[0].animations(), None);
        assert!(spaces[1].fold().unwrap().compact);
        assert_eq!(spaces[1].animations().unwrap().fold.duration_ms, 430);
    }

    #[test]
    fn a_folded_space_keeps_the_rolled_up_key() {
        let text = r#"
            version = 2

            [[desktop.spaces]]
            id = 1
            title = "Work"
            rect = { x = 0, y = 0, width = 100, height = 100 }
            rolled_up = true
        "#;
        let parsed: Config = toml::from_str(text).unwrap();
        assert!(parsed.desktop.spaces()[0].folded());

        let written = toml::to_string(&parsed).unwrap();
        assert!(written.contains("rolled_up = true"), "{written}");
        assert!(!written.contains("folded"), "{written}");
    }

    #[test]
    fn use_accent_defaults_to_false_and_parses_when_set() {
        let parsed: Config = toml::from_str("version = 2\n[theme]\n").unwrap();
        assert!(!parsed.theme.use_accent);
        let parsed: Config = toml::from_str("version = 2\n[theme]\nuse_accent = true\n").unwrap();
        assert!(parsed.theme.use_accent);
    }

    #[test]
    fn ui_mode_defaults_to_system_and_parses_when_set() {
        let parsed: Config = toml::from_str("version = 2\n[theme]\n").unwrap();
        assert_eq!(parsed.theme.ui_mode, plinth_core::ThemeMode::System);
        let parsed: Config = toml::from_str("version = 2\n[theme]\nui_mode = \"dark\"\n").unwrap();
        assert_eq!(parsed.theme.ui_mode, plinth_core::ThemeMode::Dark);
    }

    #[test]
    fn selection_box_defaults_and_parses_when_set() {
        let parsed: Config = toml::from_str("version = 2\n[theme]\n").unwrap();
        assert_eq!(
            parsed.theme.marquee_color,
            plinth_core::theme::MARQUEE_COLOR_DEFAULT
        );
        assert!(parsed.theme.show_marquee_border);
        let parsed: Config = toml::from_str(
            "version = 2\n[theme]\nmarquee_color = { r = 1, g = 2, b = 3, a = 255 }\n\
             show_marquee_border = false\n",
        )
        .unwrap();
        assert_eq!(parsed.theme.marquee_color, plinth_core::Color::rgb(1, 2, 3));
        assert!(!parsed.theme.show_marquee_border);
    }

    #[test]
    fn the_scroll_bar_shows_by_default_and_auto_hides_when_set() {
        let parsed: Config = toml::from_str("version = 2\n[theme]\n").unwrap();
        assert!(!parsed.theme.auto_hide_scroll_bar);
        let parsed: Config =
            toml::from_str("version = 2\n[theme]\nauto_hide_scroll_bar = true\n").unwrap();
        assert!(parsed.theme.auto_hide_scroll_bar);
        let saved = toml::to_string(&parsed).unwrap();
        let reloaded: Config = toml::from_str(&saved).unwrap();
        assert!(reloaded.theme.auto_hide_scroll_bar, "{saved}");
    }

    #[test]
    fn the_scroll_bars_style_round_trips_and_survives_hand_edits() {
        use plinth_core::theme::{SCROLL_BAR_OPACITY_DEFAULT, SCROLL_BAR_OPACITY_RANGE};
        use plinth_core::{ScrollBarColor, ScrollBarShape, ScrollBarWidth};
        let parsed: Config = toml::from_str("version = 2\n[theme]\n").unwrap();
        assert_eq!(parsed.theme.scroll_bar_width, ScrollBarWidth::Thin);
        assert_eq!(parsed.theme.scroll_bar_shape, ScrollBarShape::Rounded);
        assert_eq!(parsed.theme.scroll_bar_source, ScrollBarColor::Text);
        assert_eq!(parsed.theme.scroll_bar_opacity, SCROLL_BAR_OPACITY_DEFAULT);

        let mut config = Config::new();
        config.theme.scroll_bar_width = ScrollBarWidth::Wide;
        config.theme.scroll_bar_shape = ScrollBarShape::Square;
        config.theme.scroll_bar_source = ScrollBarColor::Custom;
        config.theme.scroll_bar_color = plinth_core::Color::rgb(10, 20, 30);
        config.theme.scroll_bar_opacity = 80;
        let text = toml::to_string_pretty(&config).unwrap();
        let parsed: Config = toml::from_str(&text).unwrap();
        assert_eq!(parsed.theme, config.theme, "{text}");

        // A name from a newer Plinth falls back, and an opacity out of range
        // is brought into it.
        let mut parsed: Config = toml::from_str(
            "version = 2\n[theme]\nscroll_bar_width = \"huge\"\nscroll_bar_shape = \"star\"\n\
             scroll_bar_source = \"rainbow\"\nscroll_bar_opacity = 0\n",
        )
        .unwrap();
        parsed.migrate();
        assert_eq!(parsed.theme.scroll_bar_width, ScrollBarWidth::Thin);
        assert_eq!(parsed.theme.scroll_bar_shape, ScrollBarShape::Rounded);
        assert_eq!(parsed.theme.scroll_bar_source, ScrollBarColor::Text);
        assert_eq!(parsed.theme.scroll_bar_opacity, SCROLL_BAR_OPACITY_RANGE.0);
    }

    #[test]
    fn preset_defaults_to_match_explorer_and_reads_the_legacy_flag() {
        let parsed: Config = toml::from_str("version = 2\n[theme]\n").unwrap();
        assert_eq!(parsed.theme.preset, plinth_core::Preset::MatchExplorer);
        assert!(parsed.theme.match_explorer());
        let parsed: Config = toml::from_str("version = 2\n[theme]\npreset = \"custom\"\n").unwrap();
        assert_eq!(parsed.theme.preset, plinth_core::Preset::Custom);
        // The older boolean setting maps onto the preset.
        let parsed: Config =
            toml::from_str("version = 2\n[theme]\nmatch_explorer = false\n").unwrap();
        assert_eq!(parsed.theme.preset, plinth_core::Preset::Custom);
        assert!(!parsed.theme.match_explorer());
        let parsed: Config =
            toml::from_str("version = 2\n[theme]\nmatch_explorer = true\n").unwrap();
        assert_eq!(parsed.theme.preset, plinth_core::Preset::MatchExplorer);
    }

    #[test]
    fn preset_serializes_as_snake_case_without_the_legacy_flag() {
        let mut config = Config::new();
        config.theme.preset = plinth_core::Preset::Custom;
        let text = toml::to_string(&config).unwrap();
        assert!(text.contains("preset = \"custom\""), "{text}");
        assert!(!text.contains("match_explorer"), "{text}");
    }

    #[test]
    fn extra_hotkeys_default_to_unbound_and_parse_when_set() {
        let parsed: Config = toml::from_str("version = 2\n[window]\n").unwrap();
        assert!(parsed.window.new_space_hotkey.is_empty());
        assert!(parsed.window.settings_hotkey.is_empty());
        let parsed: Config = toml::from_str(
            "version = 2\n[window]\nnew_space_hotkey = \"Ctrl+Alt+N\"\nsettings_hotkey = \"Ctrl+Alt+S\"\n",
        )
        .unwrap();
        assert_eq!(parsed.window.new_space_hotkey, "Ctrl+Alt+N");
        assert_eq!(parsed.window.settings_hotkey, "Ctrl+Alt+S");
    }

    #[test]
    fn new_space_defaults_are_the_historic_title_and_size() {
        let parsed: Config = toml::from_str("version = 2\n[window]\n").unwrap();
        assert_eq!(parsed.window.new_space_title, "New space");
        assert_eq!(parsed.window.new_space_width, 240);
        assert_eq!(parsed.window.new_space_height, 120);
        assert!(!parsed.window.new_space_locked);
        let parsed: Config = toml::from_str(
            "version = 2\n[window]\nnew_space_title = \"Inbox\"\nnew_space_width = 320\n\
             new_space_height = 200\nnew_space_locked = true\n",
        )
        .unwrap();
        assert_eq!(parsed.window.new_space_title, "Inbox");
        assert_eq!(parsed.window.new_space_width, 320);
        assert_eq!(parsed.window.new_space_height, 200);
        assert!(parsed.window.new_space_locked);
    }

    #[test]
    fn start_with_windows_defaults_to_false() {
        let parsed: Config = toml::from_str("version = 2\n[window]\n").unwrap();
        assert!(!parsed.window.start_with_windows);
    }

    #[test]
    fn takeover_defaults_on_and_respects_a_saved_opt_out() {
        assert!(Config::new().window.take_over_desktop);
        for text in ["version = 2\n", "version = 2\n[window]\n"] {
            let parsed: Config = toml::from_str(text).unwrap();
            assert!(parsed.window.take_over_desktop);
        }
        let mut config = Config::new();
        config.window.take_over_desktop = false;
        let saved = toml::to_string(&config).unwrap();
        let parsed: Config = toml::from_str(&saved).unwrap();
        assert!(!parsed.window.take_over_desktop);
    }

    #[test]
    fn keep_loose_icons_visible_defaults_to_false_and_round_trips() {
        let parsed: Config = toml::from_str("version = 2\n[window]\n").unwrap();
        assert!(!parsed.window.keep_loose_icons_visible);

        let mut config = Config::new();
        config.window.keep_loose_icons_visible = true;
        let text = toml::to_string(&config).unwrap();
        let back: Config = toml::from_str(&text).unwrap();
        assert!(back.window.keep_loose_icons_visible);
    }

    #[test]
    fn quick_hide_hotkey_defaults_to_empty_and_round_trips() {
        let parsed: Config = toml::from_str("version = 2\n[window]\n").unwrap();
        assert!(parsed.window.quick_hide_hotkey.is_empty());

        let mut config = Config::new();
        config.window.quick_hide_hotkey = "Ctrl+Alt+Q".to_string();
        let text = toml::to_string(&config).unwrap();
        let back: Config = toml::from_str(&text).unwrap();
        assert_eq!(back.window.quick_hide_hotkey, "Ctrl+Alt+Q");
    }

    #[test]
    fn lock_hotkey_defaults_to_win_alt_l_and_round_trips() {
        let parsed: Config = toml::from_str("version = 2\n[window]\n").unwrap();
        assert_eq!(parsed.window.lock_hotkey, "Win+Alt+L");
        assert_eq!(Config::new().window.lock_hotkey, "Win+Alt+L");

        let mut config = Config::new();
        config.window.lock_hotkey = "Ctrl+Alt+K".to_string();
        let text = toml::to_string(&config).unwrap();
        let back: Config = toml::from_str(&text).unwrap();
        assert_eq!(back.window.lock_hotkey, "Ctrl+Alt+K");

        config.window.lock_hotkey.clear();
        let text = toml::to_string(&config).unwrap();
        let back: Config = toml::from_str(&text).unwrap();
        assert!(back.window.lock_hotkey.is_empty(), "unbound stays unbound");
    }

    #[test]
    fn find_hotkey_defaults_empty_and_round_trips() {
        let parsed: Config = toml::from_str("version = 2\n[window]\n").unwrap();
        assert!(parsed.window.find_hotkey.is_empty());
        let mut config = Config::new();
        config.window.find_hotkey = "Ctrl+Alt+F".to_string();
        let text = toml::to_string(&config).unwrap();
        let back: Config = toml::from_str(&text).unwrap();
        assert_eq!(back.window.find_hotkey, "Ctrl+Alt+F");
    }

    #[test]
    fn update_settings_default_and_parse() {
        let parsed: Config = toml::from_str("version = 2\n[window]\n").unwrap();
        assert!(!parsed.window.check_for_updates);
        assert_eq!(parsed.window.last_update_check, None);
        assert_eq!(parsed.window.skipped_version, None);
        assert!(!parsed.window.install_updates);
        assert!(!parsed.window.prerelease_updates);

        let parsed: Config = toml::from_str(
            "version = 2\n[window]\ncheck_for_updates = true\ninstall_updates = true\nprerelease_updates = true\nlast_update_check = 42\nskipped_version = \"0.3.0\"\n",
        )
        .unwrap();
        assert!(parsed.window.check_for_updates);
        assert!(parsed.window.install_updates);
        assert!(parsed.window.prerelease_updates);
        assert_eq!(parsed.window.last_update_check, Some(42));
        assert_eq!(parsed.window.skipped_version.as_deref(), Some("0.3.0"));
    }

    #[test]
    fn desktop_layer_defaults_to_empty() {
        let parsed: Config = toml::from_str("version = 2\n").unwrap();
        assert!(parsed.desktop.layer().items().is_empty());
    }

    fn config_with_icon(icon: plinth_core::SpaceIcon) -> Config {
        let mut config = Config::new();
        let create = plinth_core::Command::CreateSpace {
            title: "Games".to_owned(),
            at: Point::new(10, 20),
            size: plinth_core::Size::new(300, 200),
            locked: false,
            icon,
            view: plinth_core::SpaceView::default(),
        };
        let bounds = plinth_core::Rect::new(0, 0, 1920, 1040);
        assert!(config.desktop.apply(create, bounds).is_applied());
        config
    }

    #[test]
    fn a_space_icon_survives_a_toml_save_and_load() {
        use plinth_core::{IconRef, SpaceIcon};
        let chosen = SpaceIcon::Chosen(IconRef::parse("fluent:games").unwrap());
        for icon in [SpaceIcon::Automatic, chosen] {
            let text = toml::to_string_pretty(&config_with_icon(icon.clone())).unwrap();
            let parsed: Config = toml::from_str(&text).unwrap();
            assert_eq!(parsed.desktop.spaces()[0].icon(), &icon);
        }
    }

    #[test]
    fn a_space_without_an_icon_loads_and_writes_none() {
        let text = toml::to_string_pretty(&config_with_icon(plinth_core::SpaceIcon::None)).unwrap();
        assert!(
            !text
                .lines()
                .any(|line| line.trim_start().starts_with("icon ="))
        );
        let parsed: Config = toml::from_str(&text).unwrap();
        assert!(parsed.desktop.spaces()[0].icon().is_none());
    }

    #[test]
    fn an_unreadable_space_icon_loads_as_none() {
        let text = toml::to_string_pretty(&config_with_icon(plinth_core::SpaceIcon::Automatic))
            .unwrap()
            .replace("\nicon = \"automatic\"", "\nicon = \"?\"");
        assert!(text.contains("\nicon = \"?\""), "{text}");
        let parsed: Config = toml::from_str(&text).unwrap();
        assert!(parsed.desktop.spaces()[0].icon().is_none());
    }

    #[test]
    fn a_theme_without_border_settings_keeps_the_old_border() {
        let text = format!(
            "version = {CURRENT_VERSION}
[theme]
show_border = true
"
        );
        let parsed: Config = toml::from_str(&text).unwrap();
        assert_eq!(parsed.theme.border_width, 1);
        assert_eq!(parsed.theme.border_source, plinth_core::BorderSource::Mode);
        assert_eq!(
            parsed.theme.border_opacity,
            plinth_core::theme::BORDER_OPACITY_DEFAULT
        );
    }

    #[test]
    fn border_settings_round_trip_through_toml() {
        let mut config = Config::new();
        config.theme.border_width = 4;
        config.theme.border_source = plinth_core::BorderSource::Custom;
        config.theme.border_color = plinth_core::Color::rgb(10, 20, 30);
        config.theme.border_opacity = 75;
        let text = toml::to_string_pretty(&config).unwrap();
        let parsed: Config = toml::from_str(&text).unwrap();
        assert_eq!(parsed.theme, config.theme);
    }

    #[test]
    fn wallpaper_and_icon_tints_round_trip_and_stay_off_in_other_configs() {
        use plinth_core::{Color, IconTint};

        let theme = |settings: &str| {
            let text = format!("version = {CURRENT_VERSION}\n[theme]\n{settings}\n");
            toml::from_str::<Config>(&text).unwrap().theme
        };
        assert_eq!(theme("show_border = true").icon_tint, IconTint::Off);
        assert!(!theme("show_border = true").tint_from_wallpaper);
        assert_eq!(theme("icon_tint = \"sepia\"").icon_tint, IconTint::Off);

        let mut config = Config::new();
        config.theme.icon_tint = IconTint::FromWallpaper;
        config.theme.icon_tint_color = Color::rgb(10, 20, 30);
        config.theme.icon_tint_strength = 45;
        config.theme.tint_from_wallpaper = true;
        let text = toml::to_string_pretty(&config).unwrap();
        assert!(text.contains("icon_tint = \"from_wallpaper\""), "{text}");
        let parsed: Config = toml::from_str(&text).unwrap();
        assert_eq!(parsed.theme, config.theme);
    }

    #[test]
    fn a_theme_from_before_shadows_gets_the_default_shadow() {
        let text = format!(
            "version = {CURRENT_VERSION}
[theme]
show_border = true
"
        );
        let parsed: Config = toml::from_str(&text).unwrap();
        assert!(parsed.theme.show_shadow, "D15: an upgrade gets its shadow");
        assert_eq!(
            parsed.theme.shadow_size,
            plinth_core::theme::SHADOW_SIZE_DEFAULT
        );
        assert_eq!(
            parsed.theme.shadow_opacity,
            plinth_core::theme::SHADOW_OPACITY_DEFAULT
        );
    }

    #[test]
    fn shadow_settings_round_trip_through_toml() {
        let mut config = Config::new();
        config.theme.show_shadow = false;
        config.theme.shadow_size = 30;
        config.theme.shadow_opacity = 60;
        let text = toml::to_string_pretty(&config).unwrap();
        let parsed: Config = toml::from_str(&text).unwrap();
        assert_eq!(parsed.theme, config.theme);
    }

    #[test]
    fn round_trips_through_toml() {
        let mut config = Config::new();
        let create = plinth_core::Command::CreateSpace {
            title: "Work".to_owned(),
            at: Point::new(10, 20),
            size: plinth_core::Size::new(300, 200),
            locked: false,
            icon: plinth_core::SpaceIcon::None,
            view: plinth_core::SpaceView::default(),
        };
        let bounds = plinth_core::Rect::new(0, 0, 1920, 1040);
        assert!(config.desktop.apply(create, bounds).is_applied());
        config.theme.custom_colors = true;
        let text = toml::to_string_pretty(&config).unwrap();
        assert!(!text.contains("items_revision"));
        let parsed: Config = toml::from_str(&text).unwrap();
        assert_eq!(parsed.desktop.spaces().len(), 1);
        assert_eq!(parsed.desktop.spaces()[0].title(), "Work");
        assert_eq!(parsed.desktop.spaces()[0].items_revision(), 0);
        assert!(config.desktop.spaces()[0].items_revision() > 0);
        assert_eq!(parsed.desktop, config.desktop);
        assert!(parsed.theme.custom_colors);
    }

    fn bounds() -> Rect {
        Rect::new(0, 0, 1920, 1080)
    }

    fn entry(name: &str) -> FolderEntry {
        FolderEntry {
            path: format!("C:/Docs/{name}").into(),
            label: name.trim_end_matches(".txt").into(),
            kind: ItemKind::File,
            size: Some(3),
            modified: Some(4),
            created: None,
            hidden: false,
            cloud_status: plinth_core::CloudStatus::None,
        }
    }

    #[test]
    fn a_space_with_items_still_round_trips() {
        let mut config = Config::new();
        assert!(
            config
                .desktop
                .apply(
                    Command::CreateSpace {
                        title: "Work".into(),
                        at: Point::ZERO,
                        size: Size::new(240, 120),
                        locked: false,
                        icon: plinth_core::SpaceIcon::None,
                        view: plinth_core::SpaceView::default(),
                    },
                    bounds(),
                )
                .is_applied()
        );
        let id = config.desktop.spaces()[0].id;
        assert!(
            config
                .desktop
                .apply(
                    Command::AddItem {
                        space: id,
                        path: "C:/Docs/a.txt".into(),
                        facts: plinth_core::ItemFacts::default(),
                    },
                    bounds(),
                )
                .is_applied()
        );
        let text = toml::to_string_pretty(&config).unwrap();
        let parsed: Config = toml::from_str(&text).unwrap();
        assert_eq!(parsed.desktop.spaces()[0].items().len(), 1);
        assert!(!parsed.desktop.spaces()[0].is_lens());
    }

    #[test]
    fn lens_views_round_trip_and_lens_items_are_not_written() {
        let mut config = Config::new();
        assert!(
            config
                .desktop
                .apply(
                    Command::CreateLens {
                        title: "Docs".into(),
                        at: Point::ZERO,
                        size: Size::new(240, 120),
                        folder: plinth_core::source::FolderView {
                            path: "C:/Docs".into(),
                            title: LensTitle::FolderName,
                            ..Default::default()
                        },
                        locked: false,
                        view: plinth_core::SpaceView::default(),
                    },
                    bounds(),
                )
                .is_applied()
        );
        let id = config.desktop.spaces()[0].id;
        let ids = config.desktop.reserve_item_ids();
        let items = LensBuilder::new(LensRules::default(), ids, &[])
            .listed(vec![entry("a.txt")])
            .items;
        assert!(
            config
                .desktop
                .apply(Command::SyncLens { id, items }, bounds())
                .is_applied()
        );
        assert_eq!(config.desktop.spaces()[0].items().len(), 1);

        let text = toml::to_string_pretty(&config).unwrap();
        assert!(text.contains("source"), "{text}");
        assert!(text.contains("folder"), "{text}");
        assert!(!text.contains("[[desktop.spaces.items]]"), "{text}");

        let parsed: Config = toml::from_str(&text).unwrap();
        let space = &parsed.desktop.spaces()[0];
        assert!(space.is_lens());
        assert_eq!(
            space.folder_view().unwrap().path,
            std::path::PathBuf::from("C:/Docs")
        );
        assert!(space.items().is_empty(), "items are a live view");
    }

    #[test]
    fn a_hand_edited_lens_with_items_loads_empty() {
        let text = r#"
            version = 2

            [[desktop.spaces]]
            id = 1
            title = "Docs"
            rect = { x = 0, y = 0, width = 240, height = 120 }
            source = { folder = { path = "C:/Docs" } }

            [[desktop.spaces.items]]
            id = 1
            path = "C:/Docs/a.txt"
            label = "a"
        "#;
        let mut parsed: Config = toml::from_str(text).unwrap();
        assert_eq!(parsed.desktop.spaces()[0].items().len(), 1);
        parsed.migrate();
        assert!(parsed.desktop.spaces()[0].is_lens());
        assert!(parsed.desktop.spaces()[0].items().is_empty());
    }

    #[test]
    fn a_lens_view_defaults_and_its_saved_rule_parse() {
        let text = r#"
            version = 2

            [[desktop.spaces]]
            id = 1
            title = "Docs"
            rect = { x = 0, y = 0, width = 240, height = 120 }
            source = { folder = { path = "C:/Docs" } }
        "#;
        let parsed: Config = toml::from_str(text).unwrap();
        let space = &parsed.desktop.spaces()[0];
        let view = space.folder_view().unwrap();
        assert!(!view.show_hidden);
        assert!(view.include.is_empty() && view.exclude.is_empty());
        assert_eq!(space.view().sort, SortRule::default());

        let text = text.replace(
            "source = { folder = { path = \"C:/Docs\" } }",
            "source = { folder = { path = \"C:/Docs\" } }\n            \
             view = { sort = { key = \"modified\", descending = true, folders_first = true } }",
        );
        let parsed: Config = toml::from_str(&text).unwrap();
        let sort = parsed.desktop.spaces()[0].view().sort;
        assert_eq!(sort.key, SortKey::Modified);
        assert!(sort.descending && sort.folders_first);
    }

    #[test]
    fn zoom_switches_views_defaults_true_and_round_trips() {
        let parsed: Config = toml::from_str("version = 2\n[window]\n").unwrap();
        assert!(parsed.window.zoom_switches_views);

        let mut config = Config::new();
        config.window.zoom_switches_views = false;
        let text = toml::to_string_pretty(&config).unwrap();
        let back: Config = toml::from_str(&text).unwrap();
        assert!(!back.window.zoom_switches_views);
    }

    #[test]
    fn snap_to_spaces_defaults_true_and_round_trips() {
        let parsed: Config = toml::from_str("version = 2\n[window]\n").unwrap();
        assert!(parsed.window.snap_to_spaces);

        let mut config = Config::new();
        config.window.snap_to_spaces = false;
        let text = toml::to_string_pretty(&config).unwrap();
        let back: Config = toml::from_str(&text).unwrap();
        assert!(!back.window.snap_to_spaces);
    }

    #[test]
    fn step_aside_while_presenting_defaults_false_and_round_trips() {
        let parsed: Config = toml::from_str("version = 2\n[window]\n").unwrap();
        assert!(!parsed.window.step_aside_while_presenting);

        let mut config = Config::new();
        config.window.step_aside_while_presenting = true;
        let saved = toml::to_string(&config).unwrap();
        let reloaded: Config = toml::from_str(&saved).unwrap();
        assert!(reloaded.window.step_aside_while_presenting);
    }

    #[test]
    fn suggest_apps_defaults_false_and_round_trips() {
        let parsed: Config = toml::from_str("version = 2\n[window]\n").unwrap();
        assert!(!parsed.window.suggest_apps);

        let mut config = Config::new();
        config.window.suggest_apps = true;
        let text = toml::to_string_pretty(&config).unwrap();
        let back: Config = toml::from_str(&text).unwrap();
        assert!(back.window.suggest_apps);
    }

    #[test]
    fn type_to_filter_defaults_false_and_round_trips() {
        let parsed: Config = toml::from_str("version = 2\n[window]\n").unwrap();
        assert!(!parsed.window.type_to_filter);

        let mut config = Config::new();
        config.window.type_to_filter = true;
        let text = toml::to_string_pretty(&config).unwrap();
        let back: Config = toml::from_str(&text).unwrap();
        assert!(back.window.type_to_filter);
    }

    #[test]
    fn show_measuring_guides_defaults_true_and_round_trips() {
        let parsed: Config = toml::from_str("version = 2\n[window]\n").unwrap();
        assert!(parsed.window.show_measuring_guides);

        let mut config = Config::new();
        config.window.show_measuring_guides = false;
        let text = toml::to_string_pretty(&config).unwrap();
        let back: Config = toml::from_str(&text).unwrap();
        assert!(!back.window.show_measuring_guides);
    }

    #[test]
    fn privacy_choices_default_to_what_privacy_mode_always_hid_and_round_trip() {
        let parsed: Config = toml::from_str("version = 2\n[window]\n").unwrap();
        let choices = parsed.window.privacy;
        assert!(choices.blur_icons && choices.hide_names && choices.reveal_on_hover);
        assert!(!choices.hide_titles, "titles show unless chosen");

        let partial: Config =
            toml::from_str("version = 2\n[window.privacy]\nhide_titles = true\n").unwrap();
        assert_eq!(
            partial.window.privacy,
            PrivacyChoices {
                hide_titles: true,
                ..PrivacyChoices::default()
            }
        );

        let mut config = Config::new();
        config.window.privacy = PrivacyChoices {
            blur_icons: false,
            hide_names: false,
            hide_titles: true,
            reveal_on_hover: false,
        };
        let text = toml::to_string_pretty(&config).unwrap();
        let back: Config = toml::from_str(&text).unwrap();
        assert_eq!(back.window.privacy, config.window.privacy);
    }

    #[test]
    fn migrate_clamps_space_view_icon_sizes() {
        let text = r#"
            version = 2

            [[desktop.spaces]]
            id = 1
            title = "Work"
            rect = { x = 0, y = 0, width = 240, height = 120 }
            view = { icon_size = 9999 }
        "#;
        let mut parsed: Config = toml::from_str(text).unwrap();
        parsed.migrate();
        assert_eq!(
            parsed.desktop.spaces()[0].view().icon_size,
            Some(plinth_core::SPACE_ICON_SIZE_RANGE.1)
        );
    }

    #[test]
    fn migrate_repairs_tab_groups() {
        let text = r#"
            version = 2

            [[desktop.spaces]]
            id = 1
            title = "Alone"
            rect = { x = 0, y = 0, width = 240, height = 120 }
            tab = { group = 5, active = true }

            [[desktop.spaces]]
            id = 2
            title = "Work"
            rect = { x = 0, y = 0, width = 240, height = 120 }
            tab = { group = 9, order = 3 }

            [[desktop.spaces]]
            id = 3
            title = "Games"
            rect = { x = 500, y = 40, width = 300, height = 200 }
            tab = { group = 9, order = 3 }
        "#;
        let mut parsed: Config = toml::from_str(text).unwrap();
        parsed.migrate();
        let desktop = &parsed.desktop;
        let alone = desktop.space(plinth_core::SpaceId(1)).unwrap();
        assert_eq!(alone.tab(), None);
        let group = plinth_core::GroupId(9);
        let members = desktop.tab_members(group);
        assert_eq!(members.len(), 2);
        assert_eq!(desktop.active_tab(group), Some(members[0]));
        let [work, games] = [members[0], members[1]].map(|id| desktop.space(id).unwrap());
        assert_eq!(work.rect(), games.rect());
    }

    #[test]
    fn open_click_mode_defaults_round_trips_and_falls_back_on_unknown() {
        let missing: Config = toml::from_str("version = 2\n").unwrap();
        assert_eq!(missing.window.open_click_mode, OpenClickMode::Automatic);

        for mode in [
            OpenClickMode::Automatic,
            OpenClickMode::SingleClick,
            OpenClickMode::DoubleClick,
        ] {
            let mut config = Config::new();
            config.window.open_click_mode = mode;
            let text = toml::to_string(&config).unwrap();
            let parsed: Config = toml::from_str(&text).unwrap();
            assert_eq!(parsed.window.open_click_mode, mode);
        }

        let unknown: Config =
            toml::from_str("version = 2\n[window]\nopen_click_mode = \"triple_click\"\n").unwrap();
        assert_eq!(unknown.window.open_click_mode, OpenClickMode::Automatic);
    }

    #[test]
    fn open_click_mode_resolves_against_explorer() {
        assert!(!OpenClickMode::Automatic.is_single_click(false));
        assert!(OpenClickMode::Automatic.is_single_click(true));
        assert!(OpenClickMode::SingleClick.is_single_click(false));
        assert!(OpenClickMode::SingleClick.is_single_click(true));
        assert!(!OpenClickMode::DoubleClick.is_single_click(false));
        assert!(!OpenClickMode::DoubleClick.is_single_click(true));
    }

    #[test]
    fn configs_without_pages_load_cleanly_and_omit_empty_page_fields() {
        let text = r#"
            version = 2

            [[desktop.spaces]]
            id = 1
            title = "Work"
            rect = { x = 0, y = 0, width = 240, height = 120 }
        "#;
        let mut parsed: Config = toml::from_str(text).unwrap();
        parsed.migrate();
        assert!(parsed.desktop.pages().is_empty());
        assert_eq!(parsed.desktop.spaces()[0].page(), None);
        assert!(!parsed.desktop.spaces()[0].pinned());

        let saved = toml::to_string(&parsed).unwrap();
        assert!(!saved.contains("[[desktop.pages]]"), "{saved}");
        assert!(!saved.contains("pinned ="), "{saved}");
        assert!(!saved.contains("page ="), "{saved}");
    }

    #[test]
    fn pages_round_trip_and_migrate_repairs_hostile_entries() {
        let mut config = Config::new();
        let mon_a = plinth_core::MonitorId::new("mon-a");
        let mon_b = plinth_core::MonitorId::new("mon-b");
        let bounds = Rect::new(0, 0, 1920, 1080);
        for (mon, name) in [(&mon_a, "Work"), (&mon_a, "Gaming"), (&mon_b, "Media")] {
            assert!(
                config
                    .desktop
                    .apply(
                        Command::CreatePage {
                            monitor: Some(mon.clone()),
                            name: name.into(),
                        },
                        bounds,
                    )
                    .is_applied()
            );
        }
        assert!(
            config
                .desktop
                .apply(
                    Command::CreateSpace {
                        title: "Pinned".into(),
                        at: Point::new(0, 0),
                        size: Size::new(240, 120),
                        locked: false,
                        icon: SpaceIcon::None,
                        view: SpaceView::default(),
                    },
                    bounds,
                )
                .is_applied()
        );
        let id = config.desktop.spaces()[0].id;
        assert!(
            config
                .desktop
                .apply(Command::SetSpacePinned { id, pinned: true }, bounds)
                .is_applied()
        );

        let text = toml::to_string(&config).unwrap();
        let mut loaded: Config = toml::from_str(&text).unwrap();
        loaded.migrate();
        assert_eq!(loaded.desktop.pages().len(), 3);
        assert_eq!(loaded.desktop.pages()[0].name, "Work");
        assert!(loaded.desktop.pages()[0].active);
        assert_eq!(loaded.desktop.pages()[1].name, "Gaming");
        assert!(!loaded.desktop.pages()[1].active);
        assert_eq!(loaded.desktop.pages()[2].name, "Media");
        assert!(loaded.desktop.pages()[2].active);
        assert!(loaded.desktop.spaces()[0].pinned());

        let mut hostile_lines = String::from(
            "version = 2\n\
             [[desktop.pages]]\nid = 0\nname = 'Zero'\nactive = true\n\
             [[desktop.pages]]\nid = 1\nname = 'Work'\nmonitor = 'mon-a'\nactive = true\n\
             [[desktop.pages]]\nid = 1\nname = 'Dup'\nmonitor = 'mon-a'\nactive = true\n\
             [[desktop.pages]]\nid = 2\nname = 'Gaming'\nmonitor = 'mon-a'\nactive = true\n\
             [[desktop.spaces]]\nid = 1\ntitle = 'Bad'\nrect = { x = 0, y = 0, width = 200, height = 120 }\nmonitor = 'mon-a'\npage = 999\n",
        );
        for i in 0..(plinth_core::MAX_PAGES_PER_MONITOR + 4) {
            hostile_lines.push_str(&format!(
                "[[desktop.pages]]\nid = {}\nname = 'P{i}'\nmonitor = 'mon-b'\n",
                100 + i
            ));
        }
        let mut hostile: Config = toml::from_str(&hostile_lines).unwrap();
        hostile.migrate();
        let mon_a_pages = hostile.desktop.pages_for_monitor(Some(&mon_a));
        assert_eq!(mon_a_pages.len(), 2);
        assert_eq!(mon_a_pages.iter().filter(|p| p.active).count(), 1);
        let mon_b_pages = hostile.desktop.pages_for_monitor(Some(&mon_b));
        assert_eq!(mon_b_pages.len(), plinth_core::MAX_PAGES_PER_MONITOR);
        assert_eq!(mon_b_pages.iter().filter(|p| p.active).count(), 1);
        assert_eq!(hostile.desktop.spaces()[0].page(), None);
    }

    #[test]
    fn desktop_page_hotkeys_default_empty_and_round_trip() {
        let legacy: Config = toml::from_str("version = 2\n").unwrap();
        assert_eq!(legacy.window.next_page_hotkey, "");
        assert_eq!(legacy.window.prev_page_hotkey, "");

        let mut config = Config::new();
        config.window.next_page_hotkey = "Ctrl+Alt+Right".to_owned();
        config.window.prev_page_hotkey = "Ctrl+Alt+Left".to_owned();
        let text = toml::to_string(&config).unwrap();
        let loaded: Config = toml::from_str(&text).unwrap();
        assert_eq!(loaded.window.next_page_hotkey, "Ctrl+Alt+Right");
        assert_eq!(loaded.window.prev_page_hotkey, "Ctrl+Alt+Left");
    }

    #[test]
    fn focus_spaces_hotkey_defaults_empty_and_round_trips() {
        let legacy: Config = toml::from_str("version = 2\n").unwrap();
        assert_eq!(legacy.window.focus_spaces_hotkey, "");

        let mut config = Config::new();
        config.window.focus_spaces_hotkey = "Ctrl+Alt+Space".to_owned();
        let text = toml::to_string(&config).unwrap();
        let loaded: Config = toml::from_str(&text).unwrap();
        assert_eq!(loaded.window.focus_spaces_hotkey, "Ctrl+Alt+Space");
    }

    #[test]
    fn overview_hotkey_defaults_empty_and_round_trips() {
        let legacy: Config = toml::from_str("version = 2\n").unwrap();
        assert_eq!(legacy.window.overview_hotkey, "");

        let mut config = Config::new();
        config.window.overview_hotkey = "Ctrl+Alt+O".to_owned();
        let text = toml::to_string(&config).unwrap();
        let loaded: Config = toml::from_str(&text).unwrap();
        assert_eq!(loaded.window.overview_hotkey, "Ctrl+Alt+O");
    }

    #[test]
    fn page_transition_and_swipe_gesture_default_leniently_and_round_trip() {
        let legacy: Config = toml::from_str("version = 2\n").unwrap();
        assert_eq!(legacy.window.page_transition, PageTransition::Instant);
        assert!(!legacy.window.page_swipe_gesture);

        let unknown: Config =
            toml::from_str("version = 2\n[window]\npage_transition = 'warp'\n").unwrap();
        assert_eq!(unknown.window.page_transition, PageTransition::Instant);

        let mut config = Config::new();
        config.window.page_transition = PageTransition::Fly;
        config.window.page_swipe_gesture = true;
        let text = toml::to_string(&config).unwrap();
        let loaded: Config = toml::from_str(&text).unwrap();
        assert_eq!(loaded.window.page_transition, PageTransition::Fly);
        assert!(loaded.window.page_swipe_gesture);
    }

    #[test]
    fn shared_cleanup_defaults_round_trips_clamps_and_handles_unknown_words() {
        use plinth_core::{MAX_CLEANUP_AGE_DAYS, SharedCleanupTrigger};

        let legacy: Config = toml::from_str("version = 2\n").unwrap();
        assert_eq!(legacy.window.shared_cleanup, SharedCleanupConfig::default());
        assert!(!legacy.window.shared_cleanup.enabled);

        let mut config = Config::new();
        config.window.shared_cleanup = SharedCleanupConfig {
            enabled: true,
            trigger: SharedCleanupTrigger::Age,
            older_than_days: 14,
            destination: Some(SharedCleanupDestination::Archive {
                folder: std::path::PathBuf::from(r"C:\Archive"),
            }),
            include: vec!["*.pdf".into()],
            exclude: vec!["keep*".into()],
            dry_run: true,
        };
        let text = toml::to_string_pretty(&config).unwrap();
        let reloaded: Config = toml::from_str(&text).unwrap();
        assert_eq!(reloaded.window.shared_cleanup, config.window.shared_cleanup);

        // Unknown trigger and destination words fall back safely without failing load.
        let mut future: Config = toml::from_str(
            "version = 2\n\
             [window.shared_cleanup]\n\
             enabled = true\n\
             trigger = \"on_moon_phase\"\n\
             older_than_days = 999999\n\
             destination = { kind = \"shred_permanently\" }\n",
        )
        .unwrap();
        future.migrate();
        assert_eq!(
            future.window.shared_cleanup.trigger,
            SharedCleanupTrigger::VerbOnly
        );
        assert_eq!(
            future.window.shared_cleanup.older_than_days,
            MAX_CLEANUP_AGE_DAYS
        );
        assert_eq!(
            future.window.shared_cleanup.destination,
            Some(SharedCleanupDestination::Unknown)
        );

        // Migrate reserves a space id referenced by shared_cleanup so the next
        // created space skips it instead of accidentally inheriting cleanup.
        let mut with_space: Config = toml::from_str(
            "version = 2\n\
             [window.shared_cleanup]\n\
             destination = { kind = \"space\", space = 1 }\n",
        )
        .unwrap();
        with_space.migrate();
        assert_eq!(with_space.desktop.next_space_id(), SpaceId(2));
    }
}
