//! Workplace policies (ROADMAP F-83, D48): a pure overlay laid over
//! `WindowSettings` at runtime without writing policy values into the user's
//! `plinth.toml`.
//!
//! `POLICIES` is the single source of truth for every registry value name and
//! type under `SOFTWARE\Policies\Plinth`. `plinth-platform` reads raw registry
//! layers (`HKLM` and `HKCU`); this module parses, merges (`HKLM` wins over
//! `HKCU`), and overlays them without any OS dependency.

use crate::schema::{IconDownloads, WindowSettings};

/// The Windows registry subkey under `HKLM` and `HKCU` holding Plinth policies.
pub const POLICY_SUBKEY: &str = r"SOFTWARE\Policies\Plinth";

/// Upper bound on text policy values (such as a template path or UNC share),
/// capping untrusted registry strings.
pub const MAX_POLICY_TEXT_LEN: usize = 1024;

/// Every workplace policy Plinth recognizes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PolicyKey {
    TakeOverDesktop,
    StartWithWindows,
    CheckForUpdates,
    InstallUpdates,
    PreReleaseUpdates,
    IconDownloads,
    RulesEnabled,
    LockSpaces,
    DisableSettings,
    AllowCleanupRecycleBin,
    LayoutTemplatePath,
    LayoutTemplateMode,
}

/// The registry value type and accepted values of a [`PolicySpec`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PolicyValueKind {
    /// `REG_DWORD`: `0` = false, non-zero = true.
    Bool,
    /// `REG_SZ`: case-insensitive match against `variants`.
    Enum(&'static [&'static str]),
    /// `REG_SZ` or `REG_EXPAND_SZ`: trimmed string up to `MAX_POLICY_TEXT_LEN`.
    Text,
}

/// One row of [`POLICIES`], describing a single policy's key, registry value
/// name (shared with the ADMX template), and value kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PolicySpec {
    pub key: PolicyKey,
    pub value_name: &'static str,
    pub kind: PolicyValueKind,
}

const ICON_DOWNLOAD_VALUES: &[&str] = &["ask", "allowed", "declined"];
const LAYOUT_TEMPLATE_MODE_VALUES: &[&str] = &["locked", "flexible", "unlocked"];

/// Every workplace policy Plinth reads, in canonical order.
pub const POLICIES: &[PolicySpec] = &[
    PolicySpec {
        key: PolicyKey::TakeOverDesktop,
        value_name: "TakeOverDesktop",
        kind: PolicyValueKind::Bool,
    },
    PolicySpec {
        key: PolicyKey::StartWithWindows,
        value_name: "StartWithWindows",
        kind: PolicyValueKind::Bool,
    },
    PolicySpec {
        key: PolicyKey::CheckForUpdates,
        value_name: "CheckForUpdates",
        kind: PolicyValueKind::Bool,
    },
    PolicySpec {
        key: PolicyKey::InstallUpdates,
        value_name: "InstallUpdates",
        kind: PolicyValueKind::Bool,
    },
    PolicySpec {
        key: PolicyKey::PreReleaseUpdates,
        value_name: "PreReleaseUpdates",
        kind: PolicyValueKind::Bool,
    },
    PolicySpec {
        key: PolicyKey::IconDownloads,
        value_name: "IconDownloads",
        kind: PolicyValueKind::Enum(ICON_DOWNLOAD_VALUES),
    },
    PolicySpec {
        key: PolicyKey::RulesEnabled,
        value_name: "RulesEnabled",
        kind: PolicyValueKind::Bool,
    },
    PolicySpec {
        key: PolicyKey::LockSpaces,
        value_name: "LockSpaces",
        kind: PolicyValueKind::Bool,
    },
    PolicySpec {
        key: PolicyKey::DisableSettings,
        value_name: "DisableSettings",
        kind: PolicyValueKind::Bool,
    },
    PolicySpec {
        key: PolicyKey::AllowCleanupRecycleBin,
        value_name: "AllowCleanupRecycleBin",
        kind: PolicyValueKind::Bool,
    },
    PolicySpec {
        key: PolicyKey::LayoutTemplatePath,
        value_name: "LayoutTemplatePath",
        kind: PolicyValueKind::Text,
    },
    PolicySpec {
        key: PolicyKey::LayoutTemplateMode,
        value_name: "LayoutTemplateMode",
        kind: PolicyValueKind::Enum(LAYOUT_TEMPLATE_MODE_VALUES),
    },
];

/// How a policy-deployed layout template manages spaces (ROADMAP F-84, D48).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LayoutTemplateMode {
    /// Template spaces cannot be moved, resized, deleted, or re-pointed.
    Locked,
    /// Users may arrange spaces; the template owns their contents.
    Flexible,
    /// Applied once as a seed, then fully editable.
    Unlocked,
}

/// One raw registry value supplied by the platform reader.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PolicyInput<'a> {
    Dword(u32),
    Text(&'a str),
}

/// Active workplace policies loaded from `SOFTWARE\Policies\Plinth`.
///
/// Every `None` field leaves the user's own preference in force. Never
/// serialized into `plinth.toml`: `apply_to` overlays it onto a copy of
/// `WindowSettings` at runtime.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Policy {
    pub take_over_desktop: Option<bool>,
    pub start_with_windows: Option<bool>,
    pub check_for_updates: Option<bool>,
    pub install_updates: Option<bool>,
    pub prerelease_updates: Option<bool>,
    pub icon_downloads: Option<IconDownloads>,
    pub rules_enabled: Option<bool>,
    pub lock_spaces: Option<bool>,
    pub disable_settings: Option<bool>,
    pub allow_cleanup_recycle_bin: Option<bool>,
    pub layout_template_path: Option<String>,
    pub layout_template_mode: Option<LayoutTemplateMode>,
}

impl Policy {
    /// Parses one registry layer's raw `(name, value)` pairs into a `Policy`.
    /// Unknown names, wrong value types, empty strings, and unknown enum words
    /// are ignored without discarding valid sibling policies.
    pub fn from_entries<'a>(entries: impl IntoIterator<Item = (&'a str, PolicyInput<'a>)>) -> Self {
        let mut policy = Self::default();
        for (name, value) in entries {
            let Some(spec) = POLICIES
                .iter()
                .find(|spec| spec.value_name.eq_ignore_ascii_case(name))
            else {
                continue;
            };
            policy.set(spec.key, value);
        }
        policy
    }

    /// Merges two layers, with `self` (machine / `HKLM`) winning field-by-field
    /// over `fallback` (user / `HKCU`).
    pub fn merge(&self, fallback: &Self) -> Self {
        Self {
            take_over_desktop: self.take_over_desktop.or(fallback.take_over_desktop),
            start_with_windows: self.start_with_windows.or(fallback.start_with_windows),
            check_for_updates: self.check_for_updates.or(fallback.check_for_updates),
            install_updates: self.install_updates.or(fallback.install_updates),
            prerelease_updates: self.prerelease_updates.or(fallback.prerelease_updates),
            icon_downloads: self.icon_downloads.or(fallback.icon_downloads),
            rules_enabled: self.rules_enabled.or(fallback.rules_enabled),
            lock_spaces: self.lock_spaces.or(fallback.lock_spaces),
            disable_settings: self.disable_settings.or(fallback.disable_settings),
            allow_cleanup_recycle_bin: self
                .allow_cleanup_recycle_bin
                .or(fallback.allow_cleanup_recycle_bin),
            layout_template_path: self
                .layout_template_path
                .clone()
                .or_else(|| fallback.layout_template_path.clone()),
            layout_template_mode: self.layout_template_mode.or(fallback.layout_template_mode),
        }
    }

    /// Returns `user` with every set policy value overlaid on top, leaving
    /// `user` itself untouched so user config is never overwritten.
    pub fn apply_to(&self, user: &WindowSettings) -> WindowSettings {
        let mut effective = user.clone();
        if let Some(on) = self.take_over_desktop {
            effective.take_over_desktop = on;
        }
        if let Some(on) = self.start_with_windows {
            effective.start_with_windows = on;
        }
        if let Some(on) = self.check_for_updates {
            effective.check_for_updates = on;
        }
        if let Some(on) = self.install_updates {
            effective.install_updates = on;
        }
        if let Some(on) = self.prerelease_updates {
            effective.prerelease_updates = on;
        }
        if let Some(downloads) = self.icon_downloads {
            effective.icon_downloads = downloads;
        }
        if let Some(on) = self.rules_enabled {
            effective.rules_enabled = on;
        }
        effective
    }

    /// Whether no policy is currently set.
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// Whether `key` is set (and therefore locked) by policy. Exhaustive with
    /// no wildcard so every new policy key is classified here.
    pub fn locks(&self, key: PolicyKey) -> bool {
        match key {
            PolicyKey::TakeOverDesktop => self.take_over_desktop.is_some(),
            PolicyKey::StartWithWindows => self.start_with_windows.is_some(),
            PolicyKey::CheckForUpdates => self.check_for_updates.is_some(),
            PolicyKey::InstallUpdates => self.install_updates.is_some(),
            PolicyKey::PreReleaseUpdates => self.prerelease_updates.is_some(),
            PolicyKey::IconDownloads => self.icon_downloads.is_some(),
            PolicyKey::RulesEnabled => self.rules_enabled.is_some(),
            PolicyKey::LockSpaces => self.lock_spaces.is_some(),
            PolicyKey::DisableSettings => self.disable_settings.is_some(),
            PolicyKey::AllowCleanupRecycleBin => self.allow_cleanup_recycle_bin.is_some(),
            PolicyKey::LayoutTemplatePath => self.layout_template_path.is_some(),
            PolicyKey::LayoutTemplateMode => self.layout_template_mode.is_some(),
        }
    }

    /// Whether policy forces all spaces and the desktop layout locked.
    pub fn spaces_locked(&self) -> bool {
        self.lock_spaces == Some(true)
    }

    /// Whether policy prevents opening the Settings window.
    pub fn settings_disabled(&self) -> bool {
        self.disable_settings == Some(true)
    }

    /// Value names of every policy currently set, in `POLICIES` order, for
    /// diagnostics and logs.
    pub fn active_names(&self) -> Vec<&'static str> {
        POLICIES
            .iter()
            .filter(|spec| self.locks(spec.key))
            .map(|spec| spec.value_name)
            .collect()
    }

    fn set(&mut self, key: PolicyKey, value: PolicyInput<'_>) {
        match (key, value) {
            (PolicyKey::TakeOverDesktop, PolicyInput::Dword(raw)) => {
                self.take_over_desktop = Some(raw != 0);
            }
            (PolicyKey::StartWithWindows, PolicyInput::Dword(raw)) => {
                self.start_with_windows = Some(raw != 0);
            }
            (PolicyKey::CheckForUpdates, PolicyInput::Dword(raw)) => {
                self.check_for_updates = Some(raw != 0);
            }
            (PolicyKey::InstallUpdates, PolicyInput::Dword(raw)) => {
                self.install_updates = Some(raw != 0);
            }
            (PolicyKey::PreReleaseUpdates, PolicyInput::Dword(raw)) => {
                self.prerelease_updates = Some(raw != 0);
            }
            (PolicyKey::IconDownloads, PolicyInput::Text(text)) => {
                if let Some(parsed) = parse_icon_downloads(text) {
                    self.icon_downloads = Some(parsed);
                }
            }
            (PolicyKey::RulesEnabled, PolicyInput::Dword(raw)) => {
                self.rules_enabled = Some(raw != 0);
            }
            (PolicyKey::LockSpaces, PolicyInput::Dword(raw)) => {
                self.lock_spaces = Some(raw != 0);
            }
            (PolicyKey::DisableSettings, PolicyInput::Dword(raw)) => {
                self.disable_settings = Some(raw != 0);
            }
            (PolicyKey::AllowCleanupRecycleBin, PolicyInput::Dword(raw)) => {
                self.allow_cleanup_recycle_bin = Some(raw != 0);
            }
            (PolicyKey::LayoutTemplatePath, PolicyInput::Text(text)) => {
                if let Some(cleaned) = clean_text(text) {
                    self.layout_template_path = Some(cleaned);
                }
            }
            (PolicyKey::LayoutTemplateMode, PolicyInput::Text(text)) => {
                if let Some(parsed) = parse_layout_mode(text) {
                    self.layout_template_mode = Some(parsed);
                }
            }
            _ => {}
        }
    }
}

fn parse_icon_downloads(text: &str) -> Option<IconDownloads> {
    let trimmed = text.trim();
    if trimmed.eq_ignore_ascii_case("ask") {
        Some(IconDownloads::Ask)
    } else if trimmed.eq_ignore_ascii_case("allowed") {
        Some(IconDownloads::Allowed)
    } else if trimmed.eq_ignore_ascii_case("declined") {
        Some(IconDownloads::Declined)
    } else {
        None
    }
}

fn parse_layout_mode(text: &str) -> Option<LayoutTemplateMode> {
    let trimmed = text.trim();
    if trimmed.eq_ignore_ascii_case("locked") {
        Some(LayoutTemplateMode::Locked)
    } else if trimmed.eq_ignore_ascii_case("flexible") {
        Some(LayoutTemplateMode::Flexible)
    } else if trimmed.eq_ignore_ascii_case("unlocked") {
        Some(LayoutTemplateMode::Unlocked)
    } else {
        None
    }
}

fn clean_text(text: &str) -> Option<String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    Some(trimmed.chars().take(MAX_POLICY_TEXT_LEN).collect())
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;
    use crate::Config;

    #[test]
    fn policy_specs_are_unique_and_non_empty() {
        let mut keys = HashSet::new();
        let mut names = HashSet::new();
        for spec in POLICIES {
            assert!(!spec.value_name.is_empty());
            assert!(
                spec.value_name.chars().all(|ch| ch.is_ascii_alphanumeric()),
                "registry value names stay plain ASCII identifiers: {}",
                spec.value_name
            );
            assert!(keys.insert(spec.key), "duplicate key {:?}", spec.key);
            assert!(
                names.insert(spec.value_name.to_ascii_lowercase()),
                "duplicate value_name {}",
                spec.value_name
            );
            if let PolicyValueKind::Enum(variants) = spec.kind {
                assert!(!variants.is_empty(), "empty enum for {}", spec.value_name);
            }
        }
    }

    #[test]
    fn empty_policy_leaves_window_settings_unchanged() {
        let user = WindowSettings {
            take_over_desktop: false,
            start_with_windows: true,
            check_for_updates: true,
            install_updates: true,
            prerelease_updates: true,
            icon_downloads: IconDownloads::Allowed,
            rules_enabled: true,
            ..WindowSettings::default()
        };
        let policy = Policy::default();
        assert!(policy.is_empty());
        assert!(policy.active_names().is_empty());
        assert_eq!(policy.apply_to(&user), user);
    }

    #[test]
    fn overlay_applies_every_window_policy_without_mutating_user_config() {
        let mut config = Config::new();
        config.window.take_over_desktop = true;
        config.window.start_with_windows = false;
        config.window.check_for_updates = true;
        config.window.install_updates = true;
        config.window.prerelease_updates = true;
        config.window.icon_downloads = IconDownloads::Allowed;
        config.window.rules_enabled = false;
        let saved_toml = toml::to_string(&config).unwrap();

        let policy = Policy::from_entries([
            ("TakeOverDesktop", PolicyInput::Dword(0)),
            ("StartWithWindows", PolicyInput::Dword(1)),
            ("CheckForUpdates", PolicyInput::Dword(0)),
            ("InstallUpdates", PolicyInput::Dword(0)),
            ("PreReleaseUpdates", PolicyInput::Dword(0)),
            ("IconDownloads", PolicyInput::Text("declined")),
            ("RulesEnabled", PolicyInput::Dword(1)),
            ("LockSpaces", PolicyInput::Dword(1)),
            ("DisableSettings", PolicyInput::Dword(1)),
            ("AllowCleanupRecycleBin", PolicyInput::Dword(1)),
            (
                "LayoutTemplatePath",
                PolicyInput::Text(r"  \\corp\share\desktop.plinth-layout.toml  "),
            ),
            ("LayoutTemplateMode", PolicyInput::Text("Flexible")),
        ]);

        assert!(!policy.is_empty());
        assert!(policy.spaces_locked());
        assert!(policy.settings_disabled());
        assert_eq!(policy.allow_cleanup_recycle_bin, Some(true));
        assert_eq!(
            policy.layout_template_path.as_deref(),
            Some(r"\\corp\share\desktop.plinth-layout.toml")
        );
        assert_eq!(
            policy.layout_template_mode,
            Some(LayoutTemplateMode::Flexible)
        );
        for spec in POLICIES {
            assert!(policy.locks(spec.key), "expected {:?} locked", spec.key);
        }
        assert_eq!(policy.active_names().len(), POLICIES.len());

        let effective = policy.apply_to(&config.window);
        assert!(!effective.take_over_desktop);
        assert!(effective.start_with_windows);
        assert!(!effective.check_for_updates);
        assert!(!effective.install_updates);
        assert!(!effective.prerelease_updates);
        assert_eq!(effective.icon_downloads, IconDownloads::Declined);
        assert!(effective.rules_enabled);

        // User config itself stays untouched and serializes identically.
        assert_eq!(toml::to_string(&config).unwrap(), saved_toml);
    }

    #[test]
    fn hklm_wins_over_hkcu_field_by_field() {
        let machine = Policy::from_entries([
            ("TakeOverDesktop", PolicyInput::Dword(0)),
            ("IconDownloads", PolicyInput::Text("declined")),
            ("LayoutTemplateMode", PolicyInput::Text("locked")),
        ]);
        let user = Policy::from_entries([
            ("TakeOverDesktop", PolicyInput::Dword(1)),
            ("StartWithWindows", PolicyInput::Dword(1)),
            ("IconDownloads", PolicyInput::Text("allowed")),
            ("LockSpaces", PolicyInput::Dword(1)),
            ("LayoutTemplateMode", PolicyInput::Text("unlocked")),
        ]);
        let merged = machine.merge(&user);
        assert_eq!(merged.take_over_desktop, Some(false), "HKLM wins");
        assert_eq!(merged.icon_downloads, Some(IconDownloads::Declined));
        assert_eq!(
            merged.layout_template_mode,
            Some(LayoutTemplateMode::Locked)
        );
        assert_eq!(merged.start_with_windows, Some(true), "HKCU fills unset");
        assert_eq!(merged.lock_spaces, Some(true), "HKCU fills unset");
    }

    #[test]
    fn hostile_and_malformed_entries_are_ignored_without_dropping_valid_ones() {
        let oversized = "x".repeat(MAX_POLICY_TEXT_LEN + 200);
        let policy = Policy::from_entries([
            ("takeoverdesktop", PolicyInput::Text("1")),
            ("StartWithWindows", PolicyInput::Dword(42)),
            ("IconDownloads", PolicyInput::Dword(1)),
            ("IconDownloads", PolicyInput::Text("bogus")),
            ("LayoutTemplateMode", PolicyInput::Text("invalid")),
            ("LayoutTemplatePath", PolicyInput::Text("   ")),
            ("LayoutTemplatePath", PolicyInput::Text(&oversized)),
            ("UnknownFuturePolicy", PolicyInput::Dword(1)),
            ("checkforupdates", PolicyInput::Dword(0)),
        ]);
        assert_eq!(policy.take_over_desktop, None, "wrong type ignored");
        assert_eq!(policy.start_with_windows, Some(true), "non-zero is true");
        assert_eq!(policy.icon_downloads, None, "bad type & enum ignored");
        assert_eq!(policy.layout_template_mode, None);
        assert_eq!(
            policy.layout_template_path.as_deref().map(str::len),
            Some(MAX_POLICY_TEXT_LEN)
        );
        assert_eq!(policy.check_for_updates, Some(false), "case-insensitive");
    }

    #[test]
    fn every_declared_enum_variant_parses_round_trip() {
        for variant in ICON_DOWNLOAD_VALUES {
            let policy = Policy::from_entries([("IconDownloads", PolicyInput::Text(variant))]);
            assert!(policy.icon_downloads.is_some(), "{variant}");
        }
        for variant in LAYOUT_TEMPLATE_MODE_VALUES {
            let policy = Policy::from_entries([("LayoutTemplateMode", PolicyInput::Text(variant))]);
            assert!(policy.layout_template_mode.is_some(), "{variant}");
        }
    }
}
