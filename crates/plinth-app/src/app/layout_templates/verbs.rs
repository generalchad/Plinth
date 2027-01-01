//! `apply-layout` and `export-layout` scripting verbs for layout templates
//! (ROADMAP F-84, D46, D48).

use std::path::Path;

use plinth_config::layout_template::{normalized_source_key, save_cached};
use plinth_config::{KnownFolders, LayoutTemplateFile, LayoutTemplateMode, PackKind};
use plinth_core::{
    Command, ReconcileOptions, SharedCleanupConfig, SpaceId, merge_template_rules,
    reconcile_template_layout, remap_shared_cleanup,
};
use plinth_platform::Ui;

use super::{collect_known_folders, log_expand_report};
use crate::app::App;
use crate::app::committed::Change;
use crate::app::desktop_lock::LockedAt;
use crate::app::effect::Effect;

impl App {
    /// `--verb export-layout <file>`: writes the committed desktop layout,
    /// global theme, and consolidate rules to `file` (adding `.plinth-layout.toml`
    /// if missing) with known-folder tokens and without managed-store items.
    pub(in crate::app) fn export_layout_to(&mut self, ui: &mut Ui, file: &Path) {
        let path = PackKind::Layout.with_extension(file);
        let known = collect_known_folders();
        let template =
            self.capture_layout_template(&PackKind::Layout.name_from_path(&path), &known);
        match template.save(&path) {
            Ok(()) => tracing::info!(path = %path.display(), "exported layout template"),
            Err(error) => ui.alert("Plinth could not export the layout", &error.to_string()),
        }
    }

    /// Captures the committed desktop, theme, and consolidate rules as a
    /// portable [`LayoutTemplateFile`], excluding open Settings previews and
    /// managed-store items.
    pub(super) fn capture_layout_template(
        &mut self,
        name: &str,
        known: &KnownFolders,
    ) -> LayoutTemplateFile {
        let storage = self.storage.clone();
        self.with_committed_config(|_, config| {
            let template = LayoutTemplateFile::from_desktop(
                name,
                &config.desktop,
                Some(config.theme.clone()),
                config.window.consolidate_rules.clone(),
                known,
                |path| storage.contains(path),
            );
            if config.window.shared_cleanup.is_configured() {
                template.with_shared_cleanup(config.window.shared_cleanup.clone(), known)
            } else {
                template
            }
        })
    }

    /// `--verb apply-layout <file>`: validates, takes an automatic safety
    /// snapshot, expands known-folder tokens, reconciles onto the desktop
    /// (preserving user spaces), applies or stages theme/rules cleanly, and
    /// updates windows and watches.
    pub(in crate::app) fn apply_layout_from(&mut self, ui: &mut Ui, file: &Path) {
        if self.lock_refuses(ui, LockedAt::Anywhere) {
            return;
        }
        if self.policy_blocks_manual_layout_verb() {
            ui.alert(
                "Layout managed by your organization",
                "A locked workplace layout template is active, so another layout cannot be applied.",
            );
            return;
        }
        let template = match LayoutTemplateFile::load(file) {
            Ok(template) => template,
            Err(error) => {
                ui.alert(
                    "Plinth could not load the layout template",
                    &error.to_string(),
                );
                return;
            }
        };
        if let Err(error) = self.take_automatic_snapshot("apply layout template") {
            tracing::warn!(%error, "could not save automatic snapshot before applying layout");
        }
        let known = collect_known_folders();
        let source_key = normalized_source_key(file);
        let mode = template.effective_mode(self.policy.layout_template_mode);
        let (expanded, report) = template.expand(&known);
        log_expand_report(file, &report);

        self.cancel_layout_transient_ui(ui);
        let outcome = self.apply_reconciled_template_verb(ui, &expanded, mode, &source_key, file);
        if let Err(message) = outcome {
            ui.alert("Plinth could not apply the layout template", message);
            return;
        }
        self.after_layout_template_change(ui);
        tracing::info!(
            path = %file.display(),
            revision = template.revision,
            ?mode,
            "applied layout template"
        );
    }

    fn policy_blocks_manual_layout_verb(&self) -> bool {
        self.policy.layout_template_path.is_some()
            && (self.policy.layout_template_mode == Some(LayoutTemplateMode::Locked)
                || self.layout_templates.active.as_ref().is_some_and(|info| {
                    info.from_policy && info.mode == LayoutTemplateMode::Locked
                }))
    }

    /// Applies an explicit `--verb apply-layout` template: reconciles spaces
    /// inside a single undo entry and stages/commits theme, grid, and rules
    /// cleanly whether the Settings window is open or closed.
    fn apply_reconciled_template_verb(
        &mut self,
        ui: &mut Ui,
        expanded: &LayoutTemplateFile,
        mode: LayoutTemplateMode,
        source_key: &str,
        file: &Path,
    ) -> Result<(), &'static str> {
        let previous = self.config.applied_template.clone();
        let prev_rules = previous.as_ref().map_or(0, |prev| prev.rule_count);
        let mut plan = reconcile_template_layout(
            &self.config.desktop,
            &expanded.layout,
            previous.as_ref(),
            source_key,
            expanded.revision,
            ReconcileOptions {
                mode,
                explicit_apply: true,
            },
        );

        let had_template_locks = self.config.desktop.template_locked_spaces();
        self.config.desktop.clear_template_locks();

        self.undo.begin("Apply layout template");
        if !plan.restore_spaces.is_empty() {
            let outcome = self.dispatch_as(
                Command::RestoreSpaces {
                    spaces: plan.restore_spaces.clone(),
                },
                plinth_core::geometry::Point::new(0, 0),
                Change::Restored,
            );
            if !outcome.is_applied() {
                self.undo.cancel();
                restore_template_locks(&mut self.config.desktop, &had_template_locks);
                return Err("The layout template could not be applied to the desktop.");
            }
        }
        if let Some(pages) = &plan.restore_pages {
            let _ = self.dispatch_as(
                Command::RestorePages {
                    pages: pages.clone(),
                },
                plinth_core::geometry::Point::new(0, 0),
                Change::Restored,
            );
        }
        self.finish_undo();

        let (merged_rules, rule_count) = merge_template_rules(
            &self.committed_window().consolidate_rules,
            prev_rules,
            &expanded.consolidate_rules,
            &plan.space_id_map,
        );
        plan.applied.rule_count = rule_count;
        self.config.applied_template = Some(plan.applied);
        self.forget_removed_spaces(&plan.removed_spaces);

        let matches_policy = self
            .policy
            .layout_template_path
            .as_deref()
            .is_some_and(|p| normalized_source_key(Path::new(p)).eq_ignore_ascii_case(source_key));
        if matches_policy {
            let _ = save_cached(file, expanded, &self.store.layout_cache_path());
        }

        let new_theme = expanded.theme.clone();
        let new_grid = expanded.layout.layout;
        let new_cleanup = expanded
            .shared_cleanup
            .as_ref()
            .map(|cleanup| remap_shared_cleanup(cleanup, &plan.space_id_map));
        if self.settings_ui.is_open() {
            let effects =
                self.stage_layout_settings(new_theme, new_grid, merged_rules, new_cleanup);
            self.run(ui, effects);
        } else {
            let saved = self.apply_without_window(ui, |app, ui| {
                let effects =
                    app.stage_layout_settings(new_theme, new_grid, merged_rules, new_cleanup);
                app.run(ui, effects);
            });
            if !saved {
                self.save(ui);
            }
        }

        self.set_active_policy_template_state(expanded, source_key, mode, false, matches_policy);
        Ok(())
    }

    /// Stages a layout template's theme, grid, and rules into the active
    /// settings session (open window or windowless verb session).
    pub(super) fn stage_layout_settings(
        &mut self,
        theme: Option<plinth_core::Theme>,
        grid: plinth_core::GridSpec,
        rules: Vec<plinth_core::consolidate::ConsolidateRule>,
        shared_cleanup: Option<SharedCleanupConfig>,
    ) -> Vec<Effect> {
        if let Some(theme) = theme {
            self.config.theme = theme;
        }
        self.config.desktop.layout = grid;
        self.config.window.consolidate_rules = rules;
        if let Some(cleanup) = shared_cleanup {
            self.config.window.shared_cleanup = cleanup;
        }
        if let Some(session) = self.settings_ui.session_mut() {
            session.dirty = true;
        }
        Self::staged_effects()
    }
}

fn restore_template_locks(
    desktop: &mut plinth_core::Desktop,
    locks: &[(SpaceId, LayoutTemplateMode)],
) {
    let Some(&(_, mode)) = locks.first() else {
        desktop.clear_template_locks();
        return;
    };
    desktop.set_template_locks(mode, locks.iter().map(|&(id, _)| id));
}
