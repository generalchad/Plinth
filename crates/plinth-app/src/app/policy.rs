//! Workplace policy overlay and live reload (ROADMAP F-83, D48).
//!
//! Policies read from `HKLM\SOFTWARE\Policies\Plinth` over `HKCU` are overlaid
//! onto `WindowSettings` at runtime via `App::effective_window` and onto
//! `Desktop::set_policy_locked`, without ever writing policy values to the
//! user's `plinth.toml`.

use plinth_config::{IconDownloads, Policy, PolicyInput, WindowSettings};
use plinth_platform::{PolicyLayers, RegistryValue, Ui, WatchKey, read_policy_layers};

use super::App;
use super::space_icons::SpaceIcons;

/// Reads and merges the active workplace policies from `HKLM` over `HKCU`.
pub(crate) fn load_policy() -> Policy {
    parse_policy_layers(&read_policy_layers())
}

/// Converts raw registry layers (`HKLM` over `HKCU`) into a merged [`Policy`].
fn parse_policy_layers(layers: &PolicyLayers) -> Policy {
    let parse = |entries: &[(String, RegistryValue)]| {
        Policy::from_entries(entries.iter().map(|(name, value)| {
            let input = match value {
                RegistryValue::Dword(raw) => PolicyInput::Dword(*raw),
                RegistryValue::Text(text) => PolicyInput::Text(text.as_str()),
            };
            (name.as_str(), input)
        }))
    };
    parse(&layers.machine).merge(&parse(&layers.user))
}

/// Side effects owed when the active workplace policy changes at runtime.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct PolicyTransition {
    start_with_windows: Option<bool>,
    takeover: bool,
    rules: bool,
    updates: bool,
    update_channel: bool,
    icon_downloads: Option<IconDownloads>,
    lock_changed: bool,
    lock_turned_on: bool,
    template_changed: bool,
    template_path_changed: bool,
    close_settings: bool,
    refresh_settings: bool,
}

impl PolicyTransition {
    fn between(old: &Policy, new: &Policy, committed: &WindowSettings, user_locked: bool) -> Self {
        let before = old.apply_to(committed);
        let after = new.apply_to(committed);
        let update_channel = before.prerelease_updates != after.prerelease_updates;
        let updates = update_channel
            || before.check_for_updates != after.check_for_updates
            || before.install_updates != after.install_updates
            || (old.check_for_updates == Some(false)) != (new.check_for_updates == Some(false));
        let was_locked = user_locked || old.spaces_locked();
        let now_locked = user_locked || new.spaces_locked();
        let close_settings = !old.settings_disabled() && new.settings_disabled();
        let template_path_changed = old.layout_template_path != new.layout_template_path;
        let template_changed =
            template_path_changed || old.layout_template_mode != new.layout_template_mode;
        Self {
            start_with_windows: (before.start_with_windows != after.start_with_windows
                || (old.start_with_windows != new.start_with_windows
                    && new.start_with_windows.is_some()))
            .then_some(after.start_with_windows),
            takeover: before.take_over_desktop != after.take_over_desktop
                || old.take_over_desktop != new.take_over_desktop,
            rules: before.rules_enabled != after.rules_enabled,
            updates,
            update_channel,
            icon_downloads: (before.icon_downloads != after.icon_downloads)
                .then_some(after.icon_downloads),
            lock_changed: was_locked != now_locked || old.spaces_locked() != new.spaces_locked(),
            lock_turned_on: !was_locked && now_locked,
            template_changed,
            template_path_changed,
            close_settings,
            refresh_settings: !close_settings && old != new,
        }
    }
}

impl App {
    /// Applies the initial workplace policy loaded at startup before the
    /// window loop begins. Never writes to `plinth.toml`.
    pub(crate) fn apply_initial_policy(&mut self, policy: Policy) {
        self.policy = policy;
        self.config
            .desktop
            .set_policy_locked(self.policy.spaces_locked());
    }

    /// Committed `WindowSettings` with active workplace policies overlaid.
    /// Runtime features read from this rather than `self.config.window` so
    /// policies take effect without modifying the saved user config.
    pub(super) fn effective_window(&self) -> WindowSettings {
        self.policy.apply_to(self.committed_window())
    }

    /// Reloads workplace policies after Windows broadcasts a Group Policy
    /// refresh (`Event::PolicyChanged`).
    pub(super) fn reload_policy(&mut self, ui: &mut Ui) {
        let next = load_policy();
        self.apply_policy(ui, next);
    }

    /// Switches the active policy to `next` and reconciles live subsystems
    /// without writing policy values to the user's `plinth.toml`.
    pub(super) fn apply_policy(&mut self, ui: &mut Ui, next: Policy) {
        if self.policy == next {
            return;
        }
        let user_locked = self.config.desktop.is_user_locked();
        let diff =
            PolicyTransition::between(&self.policy, &next, self.committed_window(), user_locked);
        let active = next.active_names();
        tracing::info!(policies = ?active, "reloaded workplace policies");

        if diff.lock_turned_on {
            self.settle_for_lock(ui);
        }
        self.policy = next;
        self.config
            .desktop
            .set_policy_locked(self.policy.spaces_locked());

        if diff.close_settings && self.settings_ui.is_open() {
            self.cancel_settings(ui);
            ui.close_settings();
        }
        if let Some(enabled) = diff.start_with_windows {
            self.sync_start_with_windows(enabled);
        }
        if diff.takeover {
            self.apply_takeover(ui);
        }
        if diff.rules {
            self.reset_desktop_rules(ui);
            ui.unwatch_folder(WatchKey::Desktop);
            self.sync_watches(ui);
        }
        if diff.updates {
            self.sync_updates(ui, diff.update_channel);
        }
        if let Some(consent) = diff.icon_downloads {
            self.space_icons.clear_pending_consent();
            if consent == IconDownloads::Allowed {
                for spec in SpaceIcons::sets_in_use(self.config.desktop.spaces()) {
                    self.need_icon_set(ui, spec);
                }
            }
        }
        if diff.lock_changed {
            self.repaint_spaces(ui);
            self.refresh_desktop_layer(ui);
        }
        if diff.template_changed {
            self.sync_policy_template_live(ui, diff.template_path_changed);
        }
        if diff.refresh_settings {
            self.refresh_settings(ui);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use plinth_config::{Config, ConfigStore, POLICY_SUBKEY, PolicyKey};
    use plinth_core::geometry::{Point, Rect};
    use plinth_core::{Command, CommandOutcome};
    use plinth_platform::MenuEntry;

    use super::*;
    use crate::app::space_icons::IconStep;
    use crate::fixtures;

    fn app_with_store(path: PathBuf) -> App {
        let mut config = Config::new();
        config.window.take_over_desktop = true;
        config.window.start_with_windows = false;
        config.window.check_for_updates = true;
        config.window.install_updates = true;
        config.window.icon_downloads = IconDownloads::Allowed;
        config.window.rules_enabled = false;
        let store = ConfigStore::with_path(path);
        App::new(config, store, false)
    }

    #[test]
    fn config_and_platform_share_the_same_policy_registry_subkey() {
        assert_eq!(POLICY_SUBKEY, plinth_platform::POLICY_SUBKEY);
    }

    #[test]
    fn parse_policy_layers_lets_machine_win_over_user() {
        let layers = PolicyLayers {
            machine: vec![
                ("TakeOverDesktop".into(), RegistryValue::Dword(0)),
                (
                    "IconDownloads".into(),
                    RegistryValue::Text("declined".into()),
                ),
            ],
            user: vec![
                ("TakeOverDesktop".into(), RegistryValue::Dword(1)),
                ("LockSpaces".into(), RegistryValue::Dword(1)),
                (
                    "IconDownloads".into(),
                    RegistryValue::Text("allowed".into()),
                ),
            ],
        };
        let policy = parse_policy_layers(&layers);
        assert_eq!(policy.take_over_desktop, Some(false));
        assert_eq!(policy.icon_downloads, Some(IconDownloads::Declined));
        assert_eq!(policy.lock_spaces, Some(true));
        assert!(policy.locks(PolicyKey::TakeOverDesktop));
        assert!(policy.locks(PolicyKey::LockSpaces));
    }

    #[test]
    fn policy_overlay_takes_effect_without_writing_to_user_config() {
        let root = std::env::temp_dir().join(format!("plinth-policy-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let path = root.join("plinth.toml");
        let mut app = app_with_store(path.clone());
        let id = fixtures::create_space(&mut app.config.desktop, "Work", Rect::new(0, 0, 240, 180));

        let policy = Policy {
            take_over_desktop: Some(false),
            start_with_windows: Some(true),
            check_for_updates: Some(false),
            install_updates: Some(false),
            icon_downloads: Some(IconDownloads::Declined),
            rules_enabled: Some(true),
            lock_spaces: Some(true),
            ..Policy::default()
        };
        app.apply_initial_policy(policy);

        // Runtime readers see the policy overlay.
        assert!(!app.desktop_takeover());
        assert!(!app.layer_active());
        assert!(app.effective_window().start_with_windows);
        assert!(!app.effective_window().check_for_updates);
        assert!(app.effective_window().rules_enabled);
        assert!(
            app.desired_watches([(WatchKey::Desktop, PathBuf::from(r"C:\Users\me\Desktop"))])
                .contains_key(&WatchKey::Desktop),
            "rules_enabled policy watches the desktop folder even with takeover off"
        );
        assert!(app.config.desktop.is_locked());
        assert!(app.config.desktop.is_policy_locked());
        assert_eq!(
            app.icon_step(plinth_config::default_set()),
            IconStep::Load,
            "missing cache will then refuse download under Declined"
        );

        // LockSpaces enforces locked spaces directly at Command and greys the tray entry.
        assert_eq!(
            app.dispatch(
                Command::MoveSpace {
                    id,
                    delta: Point::new(40, 0),
                },
                Point::default(),
            ),
            CommandOutcome::Rejected
        );
        assert_eq!(
            app.dispatch(Command::DeleteSpace { id }, Point::default()),
            CommandOutcome::Rejected
        );
        assert_eq!(
            app.dispatch(Command::SetDesktopLocked { on: false }, Point::default()),
            CommandOutcome::Rejected
        );
        assert!(matches!(
            app.desktop_lock_entry(),
            MenuEntry::Item {
                checked: true,
                enabled: false,
                ..
            }
        ));

        // Saving writes only the user's own config, never policy values.
        app.write_config().unwrap();
        let on_disk = app.store.load().unwrap();
        assert!(on_disk.window.take_over_desktop);
        assert!(!on_disk.window.start_with_windows);
        assert!(on_disk.window.check_for_updates);
        assert!(on_disk.window.install_updates);
        assert_eq!(on_disk.window.icon_downloads, IconDownloads::Allowed);
        assert!(!on_disk.window.rules_enabled);
        assert!(!on_disk.desktop.is_locked());

        // Removing the policy immediately restores the user's original settings.
        app.apply_initial_policy(Policy::default());
        assert!(app.desktop_takeover());
        assert!(!app.effective_window().start_with_windows);
        assert!(app.effective_window().check_for_updates);
        assert!(!app.effective_window().rules_enabled);
        assert!(!app.config.desktop.is_locked());

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn policy_transition_tracks_only_changed_effective_subsystems() {
        let user = WindowSettings {
            take_over_desktop: true,
            start_with_windows: false,
            check_for_updates: false,
            prerelease_updates: false,
            icon_downloads: IconDownloads::Ask,
            rules_enabled: false,
            ..WindowSettings::default()
        };
        let none = Policy::default();
        assert_eq!(
            PolicyTransition::between(&none, &none, &user, false),
            PolicyTransition::default()
        );

        let next = Policy {
            take_over_desktop: Some(false),
            start_with_windows: Some(true),
            check_for_updates: Some(true),
            prerelease_updates: Some(true),
            icon_downloads: Some(IconDownloads::Declined),
            rules_enabled: Some(true),
            lock_spaces: Some(true),
            disable_settings: Some(true),
            ..Policy::default()
        };
        let diff = PolicyTransition::between(&none, &next, &user, false);
        assert_eq!(diff.start_with_windows, Some(true));
        assert!(diff.takeover);
        assert!(diff.rules);
        assert!(diff.updates);
        assert!(diff.update_channel);
        assert_eq!(diff.icon_downloads, Some(IconDownloads::Declined));
        assert!(diff.lock_changed);
        assert!(diff.lock_turned_on);
        assert!(diff.close_settings);
        assert!(!diff.refresh_settings);

        let cleared = PolicyTransition::between(&next, &none, &user, false);
        assert_eq!(cleared.start_with_windows, Some(false));
        assert!(cleared.takeover);
        assert!(cleared.rules);
        assert!(cleared.updates);
        assert!(cleared.update_channel);
        assert_eq!(cleared.icon_downloads, Some(IconDownloads::Ask));
        assert!(cleared.lock_changed);
        assert!(!cleared.lock_turned_on);
        assert!(!cleared.close_settings);
        assert!(cleared.refresh_settings);
    }
}
