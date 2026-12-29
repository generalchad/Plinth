//! Automatic switching of light and dark theme-file pairs (ROADMAP F-90).

use std::path::Path;

use plinth_config::{Config, PackKind, ThemeFile};
use plinth_core::{Command, Space, SpaceId};
use plinth_platform::Ui;

use super::App;

/// Applies `look` onto `config` globally while keeping `ui_mode` intact.
/// Returns `true` if any global look field changed.
fn apply_global_pair_look(config: &mut Config, look: plinth_core::SpaceLook) -> bool {
    let look = look.clamped();
    let mut next_theme = look.theme;
    next_theme.ui_mode = config.theme.ui_mode;
    let next_typo = look.typography.unwrap_or_default();
    if config.theme == next_theme
        && config.desktop.layout.gap == look.gap
        && config.desktop.layout.padding == look.padding
        && config.desktop.layout.title_height == look.title_height
        && config.typography == next_typo
    {
        return false;
    }
    config.theme = next_theme;
    config.desktop.layout.gap = look.gap;
    config.desktop.layout.padding = look.padding;
    config.desktop.layout.title_height = look.title_height;
    config.typography = next_typo;
    true
}

impl App {
    /// Applies any configured light/dark theme-file pairs matching Windows'
    /// current color mode (ROADMAP F-90). Skips while Settings is open so a
    /// live preview is never overwritten behind the user's back.
    pub(in crate::app) fn sync_theme_pairs(&mut self, ui: &mut Ui) {
        if self.settings_ui.is_open() {
            return;
        }
        self.sync_theme_pairs_now(ui);
    }

    pub(in crate::app) fn sync_theme_pairs_now(&mut self, ui: &mut Ui) {
        let dark = self.system.dark();
        let themes_dir = self.store.pack_dir(PackKind::Theme);
        let mut changed_global = false;
        if let Some(name) = self.config.window.theme_pair.for_mode(dark)
            && let Ok(theme) = ThemeFile::resolve_in(Path::new(name), &themes_dir)
        {
            changed_global = apply_global_pair_look(&mut self.config, theme.look);
        }
        let mut changed_spaces = Vec::new();
        let targets: Vec<(SpaceId, String)> = self
            .config
            .desktop
            .spaces()
            .iter()
            .filter_map(|space| {
                let look = space.active_look()?;
                let name = look.theme_pair.for_mode(dark)?;
                Some((space.id, name.to_owned()))
            })
            .collect();
        for (id, name) in targets {
            let Ok(theme) = ThemeFile::resolve_in(Path::new(&name), &themes_dir) else {
                continue;
            };
            let Some(current) = self
                .config
                .desktop
                .space(id)
                .and_then(Space::active_look)
                .cloned()
            else {
                continue;
            };
            let mut next = theme.look.clamped();
            next.theme_pair = current.theme_pair.clone();
            if next != current
                && self
                    .dispatch(
                        Command::SetSpaceLook {
                            id,
                            custom: true,
                            look: Some(next),
                        },
                        self.space_center(id),
                    )
                    .is_applied()
            {
                changed_spaces.push(id);
            }
        }
        if changed_global {
            self.sync_typography(ui);
            self.relayout_all(ui);
            self.restyle_all(ui);
        } else {
            for id in &changed_spaces {
                self.restyle_space(ui, *id);
                self.reflow_space(ui, *id);
            }
        }
        if changed_global || !changed_spaces.is_empty() {
            self.schedule_save(ui);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use plinth_core::{Backdrop, SpaceLook, ThemeMode};

    #[test]
    fn apply_global_pair_look_preserves_ui_mode_and_reports_changes() {
        let mut config = Config::new();
        config.theme.ui_mode = ThemeMode::Dark;
        let mut look = SpaceLook::from_global(&config.theme, &config.desktop.layout);
        look.theme.ui_mode = ThemeMode::Light;
        look.theme.backdrop = Backdrop::Solid;
        assert!(apply_global_pair_look(&mut config, look.clone()));
        assert_eq!(config.theme.backdrop, Backdrop::Solid);
        assert_eq!(config.theme.ui_mode, ThemeMode::Dark);
        assert!(!apply_global_pair_look(&mut config, look));
    }

    #[test]
    fn dormant_space_look_is_not_active_for_theme_pairs() {
        let mut config = Config::new();
        let id = crate::fixtures::create_space(
            &mut config.desktop,
            "Work",
            plinth_core::Rect::new(0, 0, 200, 160),
        );
        let mut look = SpaceLook::from_global(&config.theme, &config.desktop.layout);
        look.theme_pair.light = "light.plinth-theme.toml".to_owned();
        crate::fixtures::apply(
            &mut config.desktop,
            Command::SetSpaceLook {
                id,
                custom: false,
                look: Some(look),
            },
        );
        assert!(config.desktop.space(id).unwrap().look().is_some());
        assert!(config.desktop.space(id).unwrap().active_look().is_none());
    }

    #[test]
    fn look_to_save_strips_theme_pair_and_space_theme_preserves_it() {
        let mut config = Config::new();
        let id = crate::fixtures::create_space(
            &mut config.desktop,
            "Work",
            plinth_core::Rect::new(0, 0, 200, 160),
        );
        let mut look = SpaceLook::from_global(&config.theme, &config.desktop.layout);
        look.theme_pair.light = "l.plinth-theme.toml".to_owned();
        look.theme_pair.dark = "d.plinth-theme.toml".to_owned();
        crate::fixtures::apply(
            &mut config.desktop,
            Command::SetSpaceLook {
                id,
                custom: true,
                look: Some(look.clone()),
            },
        );
        let saved = crate::settings::look_to_save(&config, Some(id)).unwrap();
        assert!(saved.theme_pair.is_empty());

        let mut session = crate::settings::Session::new(&config);
        session.scope = crate::settings::Scope::Space(id);
        let next_look = SpaceLook::default();
        let cmd = crate::settings::apply_space_theme(&config, &mut session, next_look).unwrap();
        crate::fixtures::apply(&mut config.desktop, cmd);
        let after = config.desktop.space(id).unwrap().active_look().unwrap();
        assert_eq!(after.theme_pair, look.theme_pair);

        let cmd = crate::settings::copy_shared_look(&config, &mut session).unwrap();
        crate::fixtures::apply(&mut config.desktop, cmd);
        let after = config.desktop.space(id).unwrap().active_look().unwrap();
        assert_eq!(after.theme_pair, look.theme_pair);
    }
}
