//! Theme and colour-scheme pack dialogs for the settings window (ROADMAP D46).

use plinth_config::{ColorSchemeFile, PackKind, ThemeFile};
use plinth_core::{ColorScheme, Command, Theme};
use plinth_platform::Ui;

use crate::settings;

use super::App;

const THEME_SAVE_FILTER: &[(&str, &str)] = &[("Plinth theme", "*.plinth-theme.toml")];
const THEME_OPEN_FILTER: &[(&str, &str)] =
    &[("Plinth theme", "*.plinth-theme.toml;*.deskspace-theme.toml")];
const COLORS_SAVE_FILTER: &[(&str, &str)] = &[("Plinth color scheme", "*.plinth-colors.toml")];
const COLORS_OPEN_FILTER: &[(&str, &str)] = &[(
    "Plinth color scheme",
    "*.plinth-colors.toml;*.deskspace-colors.toml",
)];

impl App {
    /// Writes the selected scope's look to a theme file. The theme's name is
    /// the file's, and the folder defaults to `PackKind::Theme`'s pack folder
    /// (`themes` beside the configuration).
    pub(super) fn save_theme(&mut self, ui: &mut Ui) {
        let dir = self.pack_dialog_dir(PackKind::Theme);
        let Some(chosen) = ui.pick_save_path(
            "Save theme",
            "theme.plinth-theme.toml",
            THEME_SAVE_FILTER,
            dir.as_deref(),
        ) else {
            return;
        };
        let path = PackKind::Theme.with_extension(&chosen);
        if path != chosen
            && path.exists()
            && !ui.confirm(
                "Replace theme",
                &format!("{} already exists.\n\nReplace it?", path.display()),
            )
        {
            return;
        }
        // The dialog and the confirmation pump messages, so read the scope
        // again afterwards.
        let Some(scope) = self
            .settings_ui
            .session
            .as_ref()
            .map(|session| session.scope.space())
        else {
            return;
        };
        let Some(look) = settings::look_to_save(&self.config, scope) else {
            return;
        };
        let theme = ThemeFile::new(PackKind::Theme.name_from_path(&path), look);
        match theme.save(&path) {
            Ok(()) => {
                tracing::info!(path = %path.display(), "saved a theme");
                self.reload_session_themes();
                self.refresh_settings(ui);
            }
            Err(error) => ui.alert("Plinth could not save the theme", &error.to_string()),
        }
    }

    /// Opens a theme file and previews its look on the selected scope.
    pub(super) fn load_theme(&mut self, ui: &mut Ui) {
        let dir = self.pack_dialog_dir(PackKind::Theme);
        let Some(path) = ui.pick_file("Load theme", THEME_OPEN_FILTER, dir.as_deref()) else {
            return;
        };
        match ThemeFile::load(&path) {
            Ok(mut theme) => {
                theme.look.theme_pair = plinth_core::ThemePair::default();
                self.reload_session_themes();
                self.use_theme_file(ui, theme);
            }
            Err(error) => ui.alert("Plinth could not load the theme", &error.to_string()),
        }
    }

    /// Previews `theme` on the selected scope as any other settings edit, so
    /// Cancel puts the previous look, fonts, animations, and defaults back.
    fn use_theme_file(&mut self, ui: &mut Ui, theme: ThemeFile) {
        let Some(scope) = self
            .settings_ui
            .session
            .as_ref()
            .map(|session| session.scope.space())
        else {
            return;
        };
        match scope {
            Some(_) => {
                let command = match self.settings_ui.session.as_mut() {
                    Some(session) => settings::apply_space_theme(&self.config, session, theme.look),
                    None => None,
                };
                self.apply_space_setting(ui, command);
            }
            None => {
                let effects = self.stage_theme_file(&theme);
                self.run(ui, effects);
            }
        }
    }

    /// Writes the selected scope's colour fields to a `.plinth-colors.toml`
    /// pack file in `PackKind::Colors`' folder (`colors` beside the config).
    pub(super) fn save_colors(&mut self, ui: &mut Ui) {
        let dir = self.pack_dialog_dir(PackKind::Colors);
        let Some(chosen) = ui.pick_save_path(
            "Save colors",
            "colors.plinth-colors.toml",
            COLORS_SAVE_FILTER,
            dir.as_deref(),
        ) else {
            return;
        };
        let path = PackKind::Colors.with_extension(&chosen);
        if path != chosen
            && path.exists()
            && !ui.confirm(
                "Replace color scheme",
                &format!("{} already exists.\n\nReplace it?", path.display()),
            )
        {
            return;
        }
        let Some(scope) = self
            .settings_ui
            .session
            .as_ref()
            .map(|session| session.scope.space())
        else {
            return;
        };
        let Some(look) = settings::look_to_save(&self.config, scope) else {
            return;
        };
        let scheme = ColorSchemeFile::new(
            PackKind::Colors.name_from_path(&path),
            scheme_to_save(&look.theme, self.system.dark()),
        );
        match scheme.save(&path) {
            Ok(()) => tracing::info!(path = %path.display(), "saved a color scheme"),
            Err(error) => ui.alert("Plinth could not save the color scheme", &error.to_string()),
        }
    }

    /// Opens a `.plinth-colors.toml` file and previews its colours on the
    /// selected scope without touching layout, backdrop, or chrome.
    pub(super) fn load_colors(&mut self, ui: &mut Ui) {
        let dir = self.pack_dialog_dir(PackKind::Colors);
        let Some(path) = ui.pick_file("Load colors", COLORS_OPEN_FILTER, dir.as_deref()) else {
            return;
        };
        match ColorSchemeFile::load(&path) {
            Ok(scheme) => self.use_color_scheme_file(ui, scheme),
            Err(error) => ui.alert("Plinth could not load the color scheme", &error.to_string()),
        }
    }

    /// Previews `scheme` on the selected scope so Cancel puts the previous
    /// colours back.
    fn use_color_scheme_file(&mut self, ui: &mut Ui, scheme: ColorSchemeFile) {
        let Some(scope) = self
            .settings_ui
            .session
            .as_ref()
            .map(|session| session.scope.space())
        else {
            return;
        };
        match scope {
            Some(_) => {
                let command = match self.settings_ui.session.as_mut() {
                    Some(session) => {
                        settings::apply_space_colors(&self.config, session, &scheme.colors)
                    }
                    None => None,
                };
                self.apply_space_setting(ui, command);
            }
            None => {
                if let Some(session) = self.settings_ui.session.as_mut() {
                    settings::apply_color_scheme(&mut self.config, session, &scheme.colors);
                }
                self.restyle_all(ui);
                self.refresh_settings(ui);
            }
        }
    }

    /// Dispatches a space command from the settings window (the banner's
    /// button, "Copy from All spaces") and shows its result.
    pub(super) fn apply_space_setting(&mut self, ui: &mut Ui, command: Option<Command>) {
        let id = match &command {
            Some(
                Command::CustomizeSpace { id, .. }
                | Command::SetSpaceLook { id, .. }
                | Command::SetSpaceFold { id, .. }
                | Command::SetSpaceAnimations { id, .. },
            ) => *id,
            _ => return self.refresh_settings(ui),
        };
        // Not `commit`: a new look needs a restyle and re-flow, not a repaint.
        if let Some(command) = command
            && self
                .dispatch_preview(command, self.space_center(id))
                .is_applied()
        {
            self.restyle_space(ui, id);
            self.reflow_space(ui, id);
            self.arm_fold_timer(ui, std::time::Instant::now());
        }
        self.refresh_settings(ui);
    }
}

/// Resolves the colours to write to a `.plinth-colors.toml` file: when
/// `custom_colors` is off, materialize the active mode's resolved palette
/// colours (matching `CUSTOM_COLORS` in Settings) so saving a Light-mode space
/// never writes dark-mode backing defaults.
fn scheme_to_save(theme: &Theme, system_dark: bool) -> ColorScheme {
    let mut scheme = theme.colors();
    if !theme.custom_colors {
        let palette = theme.palette(system_dark);
        scheme.tint = palette.tint.with_alpha(255);
        scheme.text = palette.title_text.with_alpha(255);
    }
    scheme
}

#[cfg(test)]
mod tests {
    use super::*;
    use plinth_core::{Color, ThemeMode};

    #[test]
    fn scheme_to_save_materializes_resolved_light_palette_when_custom_colors_is_off() {
        let light = Theme {
            mode: ThemeMode::Light,
            custom_colors: false,
            ..Theme::default()
        };
        let saved = scheme_to_save(&light, true);
        let expected_palette = light.palette(true);
        assert_eq!(saved.tint, expected_palette.tint.with_alpha(255));
        assert_eq!(saved.text, expected_palette.title_text.with_alpha(255));
        assert_ne!(saved.tint, light.tint);

        let custom = Theme {
            mode: ThemeMode::Light,
            custom_colors: true,
            tint: Color::rgb(0x11, 0x22, 0x33),
            text: Color::rgb(0xAA, 0xBB, 0xCC),
            ..Theme::default()
        };
        assert_eq!(scheme_to_save(&custom, false), custom.colors());
    }
}
