//! Workplace policy locking in the Settings window (ROADMAP F-83, D48).
//!
//! Policy-governed Settings rows display the effective policy value, disable
//! editing, and label the control with `"Set by your organization"` without
//! mutating the user's underlying `plinth.toml` values.

use plinth_config::{IconDownloads, LayoutTemplateMode, Policy, PolicyKey, WindowSettings};
use plinth_platform::{Field, FieldKind, SettingsPage};

use super::ids::field;
use super::index_of;
use super::tables::ICON_DOWNLOAD_OPTIONS;

/// Suffix shown on Settings rows locked by workplace policy (ROADMAP D48).
pub const POLICY_LOCKED_TEXT: &str = "Set by your organization";

/// Maps each Settings field id governed by a workplace policy to the
/// [`PolicyKey`] that controls it.
const POLICY_FIELDS: &[(u32, PolicyKey)] = &[
    (field::START_WITH_WINDOWS, PolicyKey::StartWithWindows),
    (field::TAKE_OVER_DESKTOP, PolicyKey::TakeOverDesktop),
    (field::CHECK_UPDATES, PolicyKey::CheckForUpdates),
    (field::INSTALL_UPDATES, PolicyKey::InstallUpdates),
    (field::PRERELEASE_UPDATES, PolicyKey::PreReleaseUpdates),
    (field::ICON_DOWNLOADS, PolicyKey::IconDownloads),
    (field::RULES_ENABLED, PolicyKey::RulesEnabled),
];

/// Whether `field_id` is currently locked by `policy`.
pub(super) fn policy_locks_field(policy: &Policy, field_id: u32) -> bool {
    if policy.is_empty() {
        return false;
    }
    if field_id == field::INSTALL_UPDATES && policy.check_for_updates == Some(false) {
        return true;
    }
    POLICY_FIELDS
        .iter()
        .find(|&&(id, _)| id == field_id)
        .is_some_and(|&(_, key)| policy.locks(key))
}

/// Whether `field_id` on a space scope is locked by `mode`, an active
/// workplace layout template mode (ROADMAP F-84, D48).
pub(super) fn template_locks_field(mode: LayoutTemplateMode, field_id: u32) -> bool {
    match mode {
        LayoutTemplateMode::Unlocked => false,
        LayoutTemplateMode::Flexible => matches!(
            field_id,
            field::LENS_CHANGE
                | field::LENS_SHOW_HIDDEN
                | field::LENS_SHOW_ONLY
                | field::LENS_HIDE
                | field::LENS_LIMIT
                | field::LENS_MODIFIED
                | field::LENS_RESIZE_TO_FIT
                | field::SPACE_SHOW_ONLY
                | field::SPACE_HIDE
        ),
        LayoutTemplateMode::Locked => matches!(
            field_id,
            field::LENS_CHANGE
                | field::LENS_SHOW_HIDDEN
                | field::LENS_SHOW_ONLY
                | field::LENS_HIDE
                | field::LENS_LIMIT
                | field::LENS_MODIFIED
                | field::LENS_RESIZE_TO_FIT
                | field::SPACE_SHOW_ONLY
                | field::SPACE_HIDE
                | field::LENS_TITLE_MODE
                | field::LENS_TITLE_TEXT
                | field::FIT_CONTENTS
                | field::SPACE_MONITOR
                | field::SPACE_DESKTOP_PAGE
                | field::SPACE_PINNED
        ),
    }
}

/// Greys space-scope Settings fields governed by a layout template's `mode`
/// (`Locked` or `Flexible`) and labels them with `"Set by your organization"`.
pub(super) fn apply_template_to_space_pages(pages: &mut [SettingsPage], mode: LayoutTemplateMode) {
    if mode == LayoutTemplateMode::Unlocked {
        return;
    }
    for page in pages {
        for item in &mut page.fields {
            if template_locks_field(mode, item.id) {
                mark_locked(item);
            }
        }
    }
}

/// Applies `policy` to every rendered Settings page: greys locked rows,
/// displays the effective policy value, appends `"Set by your organization"`,
/// and disables dependent action buttons.
pub(super) fn apply_policy_to_pages(pages: &mut [SettingsPage], policy: &Policy) {
    if policy.is_empty() {
        return;
    }
    for page in pages {
        for item in &mut page.fields {
            apply_policy_to_field(item, policy);
        }
    }
}

fn apply_policy_to_field(item: &mut Field, policy: &Policy) {
    match item.id {
        field::START_WITH_WINDOWS => {
            if let Some(on) = policy.start_with_windows {
                lock_toggle(item, on);
            }
        }
        field::TAKE_OVER_DESKTOP => {
            if let Some(on) = policy.take_over_desktop {
                lock_toggle(item, on);
            }
        }
        field::CHECK_UPDATES => {
            if let Some(on) = policy.check_for_updates {
                lock_toggle(item, on);
            }
        }
        field::INSTALL_UPDATES => {
            if let Some(on) = policy.install_updates {
                lock_toggle(item, on && policy.check_for_updates != Some(false));
            } else if policy.check_for_updates == Some(false) {
                lock_toggle(item, false);
            }
        }
        field::PRERELEASE_UPDATES => {
            if let Some(on) = policy.prerelease_updates {
                lock_toggle(item, on);
            }
        }
        field::ICON_DOWNLOADS => {
            if let Some(downloads) = policy.icon_downloads {
                lock_choice(item, index_of(&ICON_DOWNLOAD_OPTIONS, downloads));
            }
        }
        field::RULES_ENABLED => {
            if let Some(on) = policy.rules_enabled {
                lock_toggle(item, on);
            }
        }
        field::CHECK_UPDATES_NOW if policy.check_for_updates == Some(false) => {
            item.enabled = false;
        }
        field::SUGGEST_ICONS if policy.icon_downloads == Some(IconDownloads::Declined) => {
            item.enabled = false;
        }
        _ => {}
    }
}

fn lock_toggle(item: &mut Field, effective: bool) {
    if let FieldKind::Toggle { on } = &mut item.kind {
        *on = effective;
    }
    mark_locked(item);
}

fn lock_choice(item: &mut Field, effective: usize) {
    if let FieldKind::Choice { selected, .. } = &mut item.kind {
        *selected = effective;
    }
    mark_locked(item);
}

fn mark_locked(item: &mut Field) {
    item.enabled = false;
    item.label = format!("{} \u{2014} {POLICY_LOCKED_TEXT}", item.label);
}

/// Restores policy-locked fields on `target` from `saved` so staging a backup
/// or reset never overwrites a setting governed by policy in `plinth.toml`.
pub(super) fn preserve_policy_locked_window(
    target: &mut WindowSettings,
    saved: &WindowSettings,
    policy: &Policy,
) {
    if policy.take_over_desktop.is_some() {
        target.take_over_desktop = saved.take_over_desktop;
    }
    if policy.start_with_windows.is_some() {
        target.start_with_windows = saved.start_with_windows;
    }
    if policy.check_for_updates.is_some() {
        target.check_for_updates = saved.check_for_updates;
    }
    if policy.install_updates.is_some() {
        target.install_updates = saved.install_updates;
    }
    if policy.prerelease_updates.is_some() {
        target.prerelease_updates = saved.prerelease_updates;
    }
    if policy.icon_downloads.is_some() {
        target.icon_downloads = saved.icon_downloads;
    }
    if policy.rules_enabled.is_some() {
        target.rules_enabled = saved.rules_enabled;
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use plinth_config::{Config, IconDownloads, Policy, SettingsBackup};
    use plinth_platform::{FieldKind, FieldValue, SpacePreview};

    use super::*;
    use crate::settings::{
        FieldEffect, Restore, Session, apply_field, build_form, restored_system_changes,
        stage_backup,
    };

    fn field_in(form: &plinth_platform::SettingsForm, id: u32) -> &Field {
        form.pages
            .iter()
            .flat_map(|page| &page.fields)
            .find(|field| field.id == id)
            .unwrap_or_else(|| panic!("missing field id {id}"))
    }

    #[test]
    fn policy_locked_rows_grey_show_effective_value_and_organization_label() {
        let mut config = Config::new();
        config.window.start_with_windows = false;
        config.window.take_over_desktop = true;
        config.window.check_for_updates = true;
        config.window.install_updates = true;
        config.window.prerelease_updates = true;
        config.window.icon_downloads = IconDownloads::Allowed;
        config.window.rules_enabled = false;

        let mut session = Session::new(&config);
        session.policy = Policy {
            start_with_windows: Some(true),
            take_over_desktop: Some(false),
            check_for_updates: Some(false),
            install_updates: Some(false),
            prerelease_updates: Some(false),
            icon_downloads: Some(IconDownloads::Declined),
            rules_enabled: Some(true),
            ..Policy::default()
        };

        let form = build_form(
            &config,
            &session,
            true,
            true,
            Path::new(""),
            SpacePreview::default(),
        );

        for &(id, _) in POLICY_FIELDS {
            let item = field_in(&form, id);
            assert!(!item.enabled, "field {id} must be greyed");
            assert!(
                item.label.contains(POLICY_LOCKED_TEXT),
                "field {id} label {:?} must mention {POLICY_LOCKED_TEXT:?}",
                item.label
            );
        }

        assert_eq!(
            field_in(&form, field::START_WITH_WINDOWS).kind,
            FieldKind::Toggle { on: true }
        );
        assert_eq!(
            field_in(&form, field::TAKE_OVER_DESKTOP).kind,
            FieldKind::Toggle { on: false }
        );
        assert_eq!(
            field_in(&form, field::CHECK_UPDATES).kind,
            FieldKind::Toggle { on: false }
        );
        assert_eq!(
            field_in(&form, field::INSTALL_UPDATES).kind,
            FieldKind::Toggle { on: false }
        );
        assert_eq!(
            field_in(&form, field::PRERELEASE_UPDATES).kind,
            FieldKind::Toggle { on: false }
        );
        assert_eq!(
            field_in(&form, field::RULES_ENABLED).kind,
            FieldKind::Toggle { on: true }
        );
        assert!(matches!(
            field_in(&form, field::ICON_DOWNLOADS).kind,
            FieldKind::Choice { selected, .. }
                if selected == index_of(&ICON_DOWNLOAD_OPTIONS, IconDownloads::Declined)
        ));
        assert!(!field_in(&form, field::CHECK_UPDATES_NOW).enabled);
        assert!(!field_in(&form, field::SUGGEST_ICONS).enabled);
    }

    #[test]
    fn edits_to_policy_locked_fields_are_refused_without_dirtying_session() {
        let mut config = Config::new();
        let original = config.window.clone();
        let mut session = Session::new(&config);
        session.policy = Policy {
            start_with_windows: Some(true),
            take_over_desktop: Some(false),
            check_for_updates: Some(false),
            install_updates: Some(false),
            prerelease_updates: Some(false),
            icon_downloads: Some(IconDownloads::Declined),
            rules_enabled: Some(true),
            ..Policy::default()
        };

        for (id, value) in [
            (field::START_WITH_WINDOWS, FieldValue::Toggle(true)),
            (field::TAKE_OVER_DESKTOP, FieldValue::Toggle(false)),
            (field::CHECK_UPDATES, FieldValue::Toggle(true)),
            (field::INSTALL_UPDATES, FieldValue::Toggle(true)),
            (field::PRERELEASE_UPDATES, FieldValue::Toggle(true)),
            (field::ICON_DOWNLOADS, FieldValue::Choice(1)),
            (field::RULES_ENABLED, FieldValue::Toggle(true)),
        ] {
            assert_eq!(
                apply_field(&mut config, &mut session, id, value, true),
                FieldEffect::None,
                "field {id} must ignore edits while locked"
            );
        }
        assert!(!session.dirty);
        assert_eq!(config.window, original);
    }

    #[test]
    fn staging_a_backup_preserves_policy_locked_user_values_and_skips_confirm() {
        let mut config = Config::new();
        config.window.start_with_windows = false;
        config.window.take_over_desktop = true;
        let mut session = Session::new(&config);
        session.policy = Policy {
            start_with_windows: Some(true),
            take_over_desktop: Some(false),
            ..Policy::default()
        };

        let mut incoming = Config::new();
        incoming.window.start_with_windows = true;
        incoming.window.take_over_desktop = false;
        let backup = SettingsBackup::new("Imported", &incoming);
        stage_backup(&mut config, &mut session, &backup, Restore::Import);

        assert!(!config.window.start_with_windows);
        assert!(config.window.take_over_desktop);
        assert!(restored_system_changes(&config, &session).is_empty());
    }

    #[test]
    fn template_locked_and_flexible_space_scopes_grey_governed_fields_and_show_banner() {
        use plinth_core::{Command, FolderView, Point, Rect, Size, SpaceView};
        let mut config = Config::new();
        assert!(
            config
                .desktop
                .apply(
                    Command::CreateLens {
                        title: "Docs".to_owned(),
                        at: Point::new(20, 20),
                        size: Size::new(280, 180),
                        folder: FolderView {
                            path: std::path::PathBuf::from(r"C:\Users\me\Documents"),
                            ..FolderView::default()
                        },
                        locked: false,
                        view: SpaceView::default(),
                    },
                    Rect::new(0, 0, 1920, 1040),
                )
                .is_applied()
        );
        let id = config.desktop.spaces()[0].id;
        config
            .desktop
            .set_template_locks(LayoutTemplateMode::Flexible, [id]);
        let mut session = Session::new(&config);
        session.scope = crate::settings::Scope::Space(id);
        session.scope_kind = crate::settings::ScopeKind::Lens;
        session.monitors = vec![
            plinth_core::MonitorInfo {
                id: plinth_core::MonitorId::new("mon-1"),
                name: "Display 1".to_owned(),
                device_name: r"\\.\DISPLAY1".to_owned(),
                rect: Rect::new(0, 0, 1920, 1080),
                work: Rect::new(0, 0, 1920, 1040),
                dpi: 96,
                primary: true,
            },
            plinth_core::MonitorInfo {
                id: plinth_core::MonitorId::new("mon-2"),
                name: "Display 2".to_owned(),
                device_name: r"\\.\DISPLAY2".to_owned(),
                rect: Rect::new(1920, 0, 1920, 1080),
                work: Rect::new(1920, 0, 1920, 1040),
                dpi: 96,
                primary: false,
            },
        ];

        let form = build_form(
            &config,
            &session,
            true,
            true,
            Path::new(""),
            SpacePreview::default(),
        );
        assert!(!field_in(&form, field::LENS_CHANGE).enabled);
        assert!(
            field_in(&form, field::LENS_CHANGE)
                .label
                .contains(POLICY_LOCKED_TEXT)
        );
        assert!(
            field_in(&form, field::SPACE_MONITOR).enabled,
            "Flexible keeps monitor/position editable"
        );
        assert!(
            field_in(&form, field::LENS_TITLE_MODE).enabled,
            "Flexible keeps lens title mode editable"
        );
        assert!(
            form.nav.header.as_ref().unwrap().renamable,
            "Flexible keeps space title renamable"
        );
        assert!(
            form.nav.groups[0].entries[0]
                .banner
                .text
                .contains("layout template (Flexible)")
        );

        config
            .desktop
            .set_template_locks(LayoutTemplateMode::Locked, [id]);
        let locked_form = build_form(
            &config,
            &session,
            true,
            true,
            Path::new(""),
            SpacePreview::default(),
        );
        assert!(!field_in(&locked_form, field::SPACE_MONITOR).enabled);
        assert!(!field_in(&locked_form, field::SPACE_PINNED).enabled);
        assert!(!field_in(&locked_form, field::LENS_TITLE_MODE).enabled);
        assert!(!locked_form.nav.header.as_ref().unwrap().renamable);
    }
}
