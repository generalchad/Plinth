//! Workplace layout template loading, reconciliation, UNC cached fallback, and
//! live Group Policy reload (ROADMAP F-84, D48).

mod verbs;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError, mpsc};
use std::time::Duration;

use plinth_config::layout_template::{load_cached, load_with_cache, normalized_source_key};
use plinth_config::{
    ConfigError, KnownFolders, LayoutApplyWhen, LayoutTemplateFile, LayoutTemplateMode,
    LoadedLayoutTemplate,
};
use plinth_core::collections::StandardFolder;
use plinth_core::{
    AppliedTemplate, Command, ReconcileOptions, SpaceId, merge_template_rules,
    reconcile_template_layout, remap_shared_cleanup,
};
use plinth_platform::{
    IconUser, Ui, desktop_directory, onedrive_directory, profile_directory, standard_folder,
};

use super::space_icons::SpaceIcons;
use super::{App, Surface, TEMPLATE_WAKE};

/// Maximum time startup waits for a UNC layout template before falling back
/// to the last good local cache and letting the read finish in the background.
const UNC_STARTUP_WAIT: Duration = Duration::from_millis(500);

/// What automatic event triggered a workplace policy layout template check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ApplyTrigger {
    /// First launch with no saved profile.
    FirstRun,
    /// Startup with an existing saved profile.
    Startup,
    /// Live Group Policy refresh (`Event::PolicyChanged`).
    PolicyReload,
}

/// Summary of the currently active workplace layout template, shown in
/// Debug Diagnostics and used to report cached UNC fallbacks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ActiveTemplateInfo {
    pub(super) name: String,
    pub(super) source: String,
    pub(super) revision: u64,
    pub(super) mode: LayoutTemplateMode,
    pub(super) from_cache: bool,
    pub(super) from_policy: bool,
}

struct PendingTemplateLoad {
    generation: u64,
    source: PathBuf,
    trigger: ApplyTrigger,
    result: Result<LoadedLayoutTemplate, ConfigError>,
}

/// Session-only layout template runtime state owned by `App`.
#[derive(Default)]
pub(super) struct LayoutTemplateState {
    pub(super) active: Option<ActiveTemplateInfo>,
    generation: u64,
    pending: Arc<Mutex<Option<PendingTemplateLoad>>>,
    /// Set when startup fell back to cache (or timed out) on a UNC template so
    /// `Event::Started` launches a background refresh once `Ui` is live.
    deferred_unc_refresh: Option<(PathBuf, ApplyTrigger)>,
}

impl LayoutTemplateState {
    fn next_generation(&mut self) -> u64 {
        self.generation = self.generation.wrapping_add(1);
        self.generation
    }
}

/// Collects the current user's known folders from Windows Shell / OneDrive for
/// expanding and tokenizing `.plinth-layout.toml` paths.
pub(crate) fn collect_known_folders() -> KnownFolders {
    KnownFolders {
        documents: standard_folder(StandardFolder::Documents).ok(),
        downloads: standard_folder(StandardFolder::Downloads).ok(),
        onedrive: onedrive_directory(),
        user_profile: profile_directory().ok(),
        desktop: desktop_directory().ok(),
        pictures: standard_folder(StandardFolder::Pictures).ok(),
        music: standard_folder(StandardFolder::Music).ok(),
        videos: standard_folder(StandardFolder::Videos).ok(),
    }
}

/// Whether `path` names a network UNC share (`\\server\share` or `//server/share`).
pub(crate) fn is_unc_path(path: &Path) -> bool {
    let raw = path.to_string_lossy();
    let trimmed = raw.trim();
    (trimmed.starts_with(r"\\") && !trimmed.starts_with(r"\\?\") && !trimmed.starts_with(r"\\.\"))
        || trimmed.starts_with("//")
}

/// Whether `template` should reconcile onto the desktop right now for `trigger`.
/// Even when this returns `false` (for example, an unchanged revision on
/// restart), policy template locks are still re-armed from `applied`.
pub(crate) fn should_apply_template(
    template: &LayoutTemplateFile,
    applied: Option<&AppliedTemplate>,
    mode: LayoutTemplateMode,
    source_key: &str,
    trigger: ApplyTrigger,
) -> bool {
    match trigger {
        ApplyTrigger::FirstRun => true,
        ApplyTrigger::Startup | ApplyTrigger::PolicyReload => {
            let same_source =
                applied.is_some_and(|prev| prev.source.eq_ignore_ascii_case(source_key));
            let same_revision =
                same_source && applied.is_some_and(|prev| prev.revision == template.revision);
            match template.apply {
                LayoutApplyWhen::FirstRun => false,
                LayoutApplyWhen::RevisionChange => !same_revision,
                LayoutApplyWhen::EveryStart => {
                    if mode == LayoutTemplateMode::Unlocked {
                        !same_revision
                    } else {
                        true
                    }
                }
            }
        }
    }
}

/// Loads a policy template at startup. Local paths read directly; UNC paths
/// read on a background thread bounded by `timeout` so an off-VPN share falls
/// back immediately to the last good local cache instead of stalling startup.
/// Returns `(loaded, timed_out)`.
fn load_policy_template_bounded(
    source: &Path,
    cache: &Path,
    timeout: Duration,
) -> (Result<LoadedLayoutTemplate, ConfigError>, bool) {
    if !is_unc_path(source) {
        return (load_with_cache(source, cache), false);
    }
    let source_owned = source.to_path_buf();
    let cache_owned = cache.to_path_buf();
    let (tx, rx) = mpsc::channel();
    std::thread::Builder::new()
        .name("plinth-template-startup".into())
        .spawn(move || {
            let outcome = load_with_cache(&source_owned, &cache_owned);
            let _ = tx.send(outcome);
        })
        .ok();
    match rx.recv_timeout(timeout) {
        Ok(result) => (result, false),
        Err(_) => {
            if let Some(template) = load_cached(source, cache) {
                tracing::warn!(
                    source = %source.display(),
                    "UNC layout template did not answer in time; starting with cached copy"
                );
                return (
                    Ok(LoadedLayoutTemplate {
                        template,
                        from_cache: true,
                    }),
                    true,
                );
            }
            (
                Err(ConfigError::io(
                    source,
                    std::io::Error::new(
                        std::io::ErrorKind::TimedOut,
                        "UNC layout template did not answer before startup timeout",
                    ),
                )),
                true,
            )
        }
    }
}

impl App {
    /// Applies the active workplace policy's `LayoutTemplatePath` at startup
    /// before space windows are created. Never writes policy lock flags to
    /// `plinth.toml`; only saves `Config` when reconciliation actually updates
    /// spaces, rules, or `applied_template`.
    pub(crate) fn apply_initial_policy_template(&mut self, first_run: bool, known: &KnownFolders) {
        let Some(raw_path) = self.policy.layout_template_path.clone() else {
            self.config.desktop.clear_template_locks();
            self.layout_templates.active = None;
            return;
        };
        let source = PathBuf::from(&raw_path);
        let trigger = if first_run {
            ApplyTrigger::FirstRun
        } else {
            ApplyTrigger::Startup
        };
        let cache_path = self.store.layout_cache_path();
        let (loaded, timed_out) =
            load_policy_template_bounded(&source, &cache_path, UNC_STARTUP_WAIT);
        if timed_out {
            self.layout_templates.deferred_unc_refresh = Some((source.clone(), trigger));
        }
        match loaded {
            Ok(loaded) => {
                let changed =
                    self.apply_loaded_policy_template_headless(&source, loaded, trigger, known);
                if changed && let Err(error) = self.store.save(&self.config) {
                    tracing::warn!(%error, "could not save profile after applying layout template");
                }
            }
            Err(error) => {
                tracing::warn!(
                    %error,
                    source = %source.display(),
                    "could not load workplace layout template"
                );
                self.rearm_policy_locks_from_applied(&source);
            }
        }
    }

    /// Starts any deferred UNC template refresh once `Event::Started` has a live `Ui`.
    pub(super) fn start_deferred_template_refresh(&mut self, ui: &mut Ui) {
        if let Some((source, trigger)) = self.layout_templates.deferred_unc_refresh.take() {
            self.start_async_template_load(ui, source, trigger);
        }
    }

    /// Reconciles template locks and reloads `LayoutTemplatePath` after a live
    /// `PolicyChanged` event. Local paths load immediately; UNC paths load off
    /// the UI thread and wake `TEMPLATE_WAKE` when ready.
    pub(super) fn sync_policy_template_live(&mut self, ui: &mut Ui, path_changed: bool) {
        let Some(raw_path) = self.policy.layout_template_path.clone() else {
            let had_locks = self.config.desktop.template_lock_mode()
                != LayoutTemplateMode::Unlocked
                || self.layout_templates.active.is_some();
            self.layout_templates.next_generation();
            self.layout_templates.active = None;
            self.config.desktop.clear_template_locks();
            if had_locks {
                self.repaint_spaces(ui);
                self.refresh_settings(ui);
            }
            return;
        };
        let source = PathBuf::from(&raw_path);
        if is_unc_path(&source) {
            self.rearm_policy_locks_from_applied(&source);
            self.repaint_spaces(ui);
            self.refresh_settings(ui);
            self.start_async_template_load(ui, source, ApplyTrigger::PolicyReload);
            return;
        }
        let cache_path = self.store.layout_cache_path();
        match load_with_cache(&source, &cache_path) {
            Ok(loaded) => {
                let known = collect_known_folders();
                self.apply_loaded_policy_template_live(
                    ui,
                    &source,
                    loaded,
                    ApplyTrigger::PolicyReload,
                    &known,
                );
            }
            Err(error) => {
                if path_changed {
                    tracing::warn!(
                        %error,
                        source = %source.display(),
                        "could not load workplace layout template on policy reload"
                    );
                }
                self.rearm_policy_locks_from_applied(&source);
                self.repaint_spaces(ui);
                self.refresh_settings(ui);
            }
        }
    }

    fn start_async_template_load(&mut self, ui: &mut Ui, source: PathBuf, trigger: ApplyTrigger) {
        let generation = self.layout_templates.next_generation();
        let cache_path = self.store.layout_cache_path();
        let pending = Arc::clone(&self.layout_templates.pending);
        let waker = ui.waker();
        let _ = std::thread::Builder::new()
            .name("plinth-template-fetch".into())
            .spawn(move || {
                let result = load_with_cache(&source, &cache_path);
                *pending.lock().unwrap_or_else(PoisonError::into_inner) =
                    Some(PendingTemplateLoad {
                        generation,
                        source,
                        trigger,
                        result,
                    });
                waker.wake(TEMPLATE_WAKE);
            });
    }

    /// Consumes a completed background UNC template fetch on `Event::Wake { id: TEMPLATE_WAKE }`.
    pub(super) fn on_template_loaded(&mut self, ui: &mut Ui) {
        let Some(completed) = self
            .layout_templates
            .pending
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
        else {
            return;
        };
        if completed.generation != self.layout_templates.generation {
            return;
        }
        let Some(current_policy_path) = self.policy.layout_template_path.as_deref() else {
            return;
        };
        if !normalized_source_key(&completed.source)
            .eq_ignore_ascii_case(&normalized_source_key(Path::new(current_policy_path)))
        {
            return;
        }
        match completed.result {
            Ok(loaded) => {
                let known = collect_known_folders();
                self.apply_loaded_policy_template_live(
                    ui,
                    &completed.source,
                    loaded,
                    completed.trigger,
                    &known,
                );
            }
            Err(error) => {
                tracing::warn!(
                    %error,
                    source = %completed.source.display(),
                    "background workplace layout template refresh failed"
                );
            }
        }
    }

    fn apply_loaded_policy_template_headless(
        &mut self,
        source: &Path,
        loaded: LoadedLayoutTemplate,
        trigger: ApplyTrigger,
        known: &KnownFolders,
    ) -> bool {
        let source_key = normalized_source_key(source);
        let mode = loaded
            .template
            .effective_mode(self.policy.layout_template_mode);
        let applied_now = should_apply_template(
            &loaded.template,
            self.config.applied_template.as_ref(),
            mode,
            &source_key,
            trigger,
        );
        let (expanded, report) = loaded.template.expand(known);
        log_expand_report(source, &report);

        if applied_now {
            let previous = self.config.applied_template.clone();
            let prev_rules = previous.as_ref().map_or(0, |prev| prev.rule_count);
            let mut plan = reconcile_template_layout(
                &self.config.desktop,
                &expanded.layout,
                previous.as_ref(),
                &source_key,
                expanded.revision,
                ReconcileOptions {
                    mode,
                    explicit_apply: false,
                },
            );
            self.apply_plan_bypassing_locks(&plan, &expanded, mode, trigger);
            let (merged_rules, rule_count) = merge_template_rules(
                &self.config.window.consolidate_rules,
                prev_rules,
                &expanded.consolidate_rules,
                &plan.space_id_map,
            );
            self.config.window.consolidate_rules = merged_rules;
            if let Some(cleanup) = &expanded.shared_cleanup {
                self.config.window.shared_cleanup =
                    remap_shared_cleanup(cleanup, &plan.space_id_map);
            }
            plan.applied.rule_count = rule_count;
            self.config.applied_template = Some(plan.applied);
        }

        self.set_active_policy_template_state(
            &loaded.template,
            &source_key,
            mode,
            loaded.from_cache,
            true,
        );
        applied_now
    }

    fn apply_loaded_policy_template_live(
        &mut self,
        ui: &mut Ui,
        source: &Path,
        loaded: LoadedLayoutTemplate,
        trigger: ApplyTrigger,
        known: &KnownFolders,
    ) {
        let source_key = normalized_source_key(source);
        let mode = loaded
            .template
            .effective_mode(self.policy.layout_template_mode);
        let applied_now = should_apply_template(
            &loaded.template,
            self.config.applied_template.as_ref(),
            mode,
            &source_key,
            trigger,
        );
        if applied_now {
            let (expanded, report) = loaded.template.expand(known);
            log_expand_report(source, &report);
            self.cancel_layout_transient_ui(ui);
            let previous = self.config.applied_template.clone();
            let prev_rules = previous.as_ref().map_or(0, |prev| prev.rule_count);
            let mut plan = reconcile_template_layout(
                &self.config.desktop,
                &expanded.layout,
                previous.as_ref(),
                &source_key,
                expanded.revision,
                ReconcileOptions {
                    mode,
                    explicit_apply: false,
                },
            );
            self.apply_plan_bypassing_locks(&plan, &expanded, mode, trigger);
            let (merged_rules, rule_count) = merge_template_rules(
                self.committed_window().consolidate_rules.as_slice(),
                prev_rules,
                &expanded.consolidate_rules,
                &plan.space_id_map,
            );
            let remapped_cleanup = expanded
                .shared_cleanup
                .as_ref()
                .map(|cleanup| remap_shared_cleanup(cleanup, &plan.space_id_map));
            self.update_committed_window(|window| {
                window.consolidate_rules = merged_rules.clone();
                if let Some(cleanup) = &remapped_cleanup {
                    window.shared_cleanup = cleanup.clone();
                }
            });
            plan.applied.rule_count = rule_count;
            self.config.applied_template = Some(plan.applied);
            self.forget_removed_spaces(&plan.removed_spaces);
            self.set_active_policy_template_state(
                &loaded.template,
                &source_key,
                mode,
                loaded.from_cache,
                true,
            );
            self.save(ui);
            self.after_layout_template_change(ui);
            tracing::info!(
                source = %source.display(),
                revision = loaded.template.revision,
                ?mode,
                from_cache = loaded.from_cache,
                "applied workplace layout template"
            );
        } else {
            self.set_active_policy_template_state(
                &loaded.template,
                &source_key,
                mode,
                loaded.from_cache,
                true,
            );
            self.repaint_spaces(ui);
            self.refresh_settings(ui);
        }
    }

    fn apply_plan_bypassing_locks(
        &mut self,
        plan: &plinth_core::ReconciledTemplate,
        expanded: &LayoutTemplateFile,
        mode: LayoutTemplateMode,
        trigger: ApplyTrigger,
    ) {
        let was_policy_locked = self.config.desktop.is_policy_locked();
        self.config.desktop.set_policy_locked(false);
        self.config.desktop.clear_template_locks();
        let bounds = plinth_core::Rect::new(0, 0, 1920, 1040);
        if !plan.restore_spaces.is_empty() {
            let _ = self.config.desktop.apply(
                Command::RestoreSpaces {
                    spaces: plan.restore_spaces.clone(),
                },
                bounds,
            );
        }
        if let Some(pages) = &plan.restore_pages {
            let _ = self.config.desktop.apply(
                Command::RestorePages {
                    pages: pages.clone(),
                },
                bounds,
            );
        }
        if mode == LayoutTemplateMode::Locked || trigger == ApplyTrigger::FirstRun {
            self.config.desktop.layout = expanded.layout.layout;
            if let Some(session) = self.settings_ui.session_mut() {
                session.saved_layout = expanded.layout.layout;
            }
        }
        if let Some(theme) = &expanded.theme {
            self.config.theme = theme.clone();
            if let Some(session) = self.settings_ui.session_mut() {
                session.saved_theme = theme.clone();
            }
        }
        self.config.desktop.set_policy_locked(was_policy_locked);
    }

    fn set_active_policy_template_state(
        &mut self,
        template: &LayoutTemplateFile,
        source_key: &str,
        mode: LayoutTemplateMode,
        from_cache: bool,
        from_policy: bool,
    ) {
        let linked: Vec<SpaceId> = self
            .config
            .applied_template
            .as_ref()
            .filter(|applied| applied.source.eq_ignore_ascii_case(source_key))
            .map(AppliedTemplate::local_space_ids)
            .unwrap_or_default();
        self.config.desktop.set_template_locks(mode, linked);
        self.layout_templates.active = Some(ActiveTemplateInfo {
            name: if template.header.name.is_empty() {
                source_key.to_owned()
            } else {
                template.header.name.clone()
            },
            source: source_key.to_owned(),
            revision: template.revision,
            mode,
            from_cache,
            from_policy,
        });
    }

    fn rearm_policy_locks_from_applied(&mut self, source: &Path) {
        let source_key = normalized_source_key(source);
        let Some(applied) = self
            .config
            .applied_template
            .as_ref()
            .filter(|applied| applied.source.eq_ignore_ascii_case(&source_key))
        else {
            self.config.desktop.clear_template_locks();
            return;
        };
        let mode = self
            .policy
            .layout_template_mode
            .or_else(|| self.layout_templates.active.as_ref().map(|info| info.mode))
            .unwrap_or(LayoutTemplateMode::Unlocked);
        self.config
            .desktop
            .set_template_locks(mode, applied.local_space_ids());
        if let Some(active) = &mut self.layout_templates.active {
            active.mode = mode;
        }
    }

    fn cancel_layout_transient_ui(&mut self, ui: &mut Ui) {
        self.cancel_edit(ui);
        self.pointer.drag = super::drag::Drag::None;
        self.selection.clear();
    }

    fn forget_removed_spaces(&mut self, removed_spaces: &[SpaceId]) {
        for &id in removed_spaces {
            if self.selection.surface == Some(Surface::Space(id)) {
                self.selection.clear();
            }
            if self.zoom_target == Some(Surface::Space(id)) {
                self.zoom_target = None;
            }
            self.pointer.clear_hover_on(Surface::Space(id));
            self.view_cache.forget(id);
            self.filter.remove(id);
            self.icons.forget_user(IconUser::Space(id.0));
            self.desktop_lock.forget(id);
        }
    }

    fn after_layout_template_change(&mut self, ui: &mut Ui) {
        self.sync_windows(ui);
        self.restyle_all(ui);
        self.sync_quick_hide_visibility(ui);
        self.arm_fold_timer(ui, std::time::Instant::now());
        self.sync_watches(ui);
        self.request_item_facts();
        for spec in SpaceIcons::sets_in_use(self.config.desktop.spaces()) {
            self.need_icon_set(ui, spec);
        }
        self.refresh_tray(ui);
        self.refresh_settings(ui);
        self.sync_shared_cleanup_timer(ui);
    }

    /// Short diagnostics summary of the active layout template for the Debug
    /// window (`app/debug/diagnostics.rs`).
    pub(super) fn layout_template_diagnostics(&self) -> String {
        match &self.layout_templates.active {
            Some(info) => {
                let cache = if info.from_cache { ", cached" } else { "" };
                format!(
                    "{} (rev {}, {:?}{cache})",
                    info.name, info.revision, info.mode
                )
            }
            None => "none".to_owned(),
        }
    }
}

fn log_expand_report(source: &Path, report: &plinth_config::ExpandReport) {
    for (space_id, path, error) in &report.dropped_lenses {
        tracing::warn!(
            source = %source.display(),
            space = space_id.0,
            path = %path.display(),
            ?error,
            "skipped lens from layout template because its path could not be expanded"
        );
    }
    if report.dropped_items > 0 {
        tracing::warn!(
            source = %source.display(),
            dropped_items = report.dropped_items,
            "skipped unsafe or unresolved items from layout template"
        );
    }
    if let Some((path, error)) = &report.dropped_cleanup_archive {
        tracing::warn!(
            source = %source.display(),
            path = %path.display(),
            ?error,
            "dropped unsafe or unresolved shared_cleanup archive path from layout template"
        );
    }
}

#[cfg(test)]
mod tests {
    use plinth_config::{Config, ConfigStore, Policy};
    use plinth_core::consolidate::{ConsolidateRule, RuleAction, RuleCondition};
    use plinth_core::{
        Backdrop, Command, CommandOutcome, FolderView, Point, Rect, Size, SpaceIcon, SpaceView,
    };

    use super::*;
    use crate::app::persist::write_config_to;
    use crate::app::settings_session::{FakeApplyHost, PostApply};
    use crate::fixtures;
    use crate::settings::Session;

    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir()
                .join(format!("plinth-layout-tpl-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn test_known() -> KnownFolders {
        KnownFolders {
            documents: Some(PathBuf::from(r"C:\Users\Alex\Documents")),
            downloads: Some(PathBuf::from(r"C:\Users\Alex\Downloads")),
            onedrive: Some(PathBuf::from(r"C:\Users\Alex\OneDrive - Contoso")),
            user_profile: Some(PathBuf::from(r"C:\Users\Alex")),
            ..KnownFolders::default()
        }
    }

    fn sample_template(
        revision: u64,
        mode: LayoutTemplateMode,
        apply: LayoutApplyWhen,
    ) -> LayoutTemplateFile {
        let mut desktop = plinth_core::Desktop::new();
        let bounds = Rect::new(0, 0, 1920, 1040);
        assert!(
            desktop
                .apply(
                    Command::CreateSpace {
                        title: "Company Tools".to_owned(),
                        at: Point::new(20, 20),
                        size: Size::new(280, 180),
                        locked: false,
                        icon: SpaceIcon::None,
                        view: SpaceView::default(),
                    },
                    bounds,
                )
                .is_applied()
        );
        let tools_id = desktop.spaces()[0].id;
        assert!(
            desktop
                .apply(
                    Command::CreateLens {
                        title: "Docs".to_owned(),
                        at: Point::new(340, 20),
                        size: Size::new(280, 180),
                        folder: FolderView {
                            path: PathBuf::from(r"C:\Users\Alex\Documents"),
                            ..FolderView::default()
                        },
                        locked: false,
                        view: SpaceView::default(),
                    },
                    bounds,
                )
                .is_applied()
        );
        let mut tpl = LayoutTemplateFile::from_desktop(
            "Corporate",
            &desktop,
            Some(plinth_core::Theme {
                backdrop: Backdrop::Solid,
                ..plinth_core::Theme::default()
            }),
            vec![ConsolidateRule {
                condition: RuleCondition::Extension {
                    extensions: vec!["pdf".to_owned()],
                },
                action: RuleAction::MoveTo { space: tools_id },
            }],
            &test_known(),
            |_| false,
        );
        tpl.revision = revision;
        tpl.mode = mode;
        tpl.apply = apply;
        tpl
    }

    #[test]
    fn should_apply_covers_first_run_revision_change_and_every_start() {
        let tpl = |apply| LayoutTemplateFile {
            revision: 2,
            apply,
            ..LayoutTemplateFile::default()
        };
        let applied = AppliedTemplate {
            source: r"\\corp\share\a.plinth-layout.toml".to_owned(),
            revision: 2,
            ..AppliedTemplate::default()
        };
        let src = r"\\corp\share\a.plinth-layout.toml";

        for apply in [
            LayoutApplyWhen::FirstRun,
            LayoutApplyWhen::RevisionChange,
            LayoutApplyWhen::EveryStart,
        ] {
            assert!(should_apply_template(
                &tpl(apply),
                None,
                LayoutTemplateMode::Locked,
                src,
                ApplyTrigger::FirstRun
            ));
        }

        assert!(!should_apply_template(
            &tpl(LayoutApplyWhen::FirstRun),
            Some(&applied),
            LayoutTemplateMode::Locked,
            src,
            ApplyTrigger::Startup
        ));

        assert!(!should_apply_template(
            &tpl(LayoutApplyWhen::RevisionChange),
            Some(&applied),
            LayoutTemplateMode::Locked,
            src,
            ApplyTrigger::Startup
        ));
        let bumped = LayoutTemplateFile {
            revision: 3,
            apply: LayoutApplyWhen::RevisionChange,
            ..LayoutTemplateFile::default()
        };
        assert!(should_apply_template(
            &bumped,
            Some(&applied),
            LayoutTemplateMode::Locked,
            src,
            ApplyTrigger::Startup
        ));

        assert!(should_apply_template(
            &tpl(LayoutApplyWhen::EveryStart),
            Some(&applied),
            LayoutTemplateMode::Flexible,
            src,
            ApplyTrigger::Startup
        ));
        assert!(!should_apply_template(
            &tpl(LayoutApplyWhen::EveryStart),
            Some(&applied),
            LayoutTemplateMode::Unlocked,
            src,
            ApplyTrigger::Startup
        ));
    }

    #[test]
    fn unc_path_detection_handles_shares_and_local_paths() {
        assert!(is_unc_path(Path::new(
            r"\\corp\share\layout.plinth-layout.toml"
        )));
        assert!(is_unc_path(Path::new(
            "//corp/share/layout.plinth-layout.toml"
        )));
        assert!(!is_unc_path(Path::new(
            r"C:\ProgramData\Plinth\layout.plinth-layout.toml"
        )));
        assert!(!is_unc_path(Path::new(r"\\?\C:\local.toml")));
    }

    #[test]
    fn initial_policy_template_applies_under_lock_spaces_preserves_user_spaces_and_uses_cache() {
        let scratch = Scratch::new("initial-policy");
        let tpl_path = scratch.0.join("corp.plinth-layout.toml");
        sample_template(
            1,
            LayoutTemplateMode::Locked,
            LayoutApplyWhen::RevisionChange,
        )
        .save(&tpl_path)
        .unwrap();

        let store = ConfigStore::with_path(scratch.0.join("plinth.toml"));
        let mut config = Config::new();
        let user_space =
            fixtures::create_space(&mut config.desktop, "Personal", Rect::new(0, 400, 200, 160));
        store.save(&config).unwrap();

        let mut app = App::new(config, store.clone(), false);
        app.apply_initial_policy(Policy {
            lock_spaces: Some(true),
            layout_template_path: Some(tpl_path.to_string_lossy().into_owned()),
            layout_template_mode: Some(LayoutTemplateMode::Locked),
            ..Policy::default()
        });
        app.apply_initial_policy_template(false, &test_known());

        assert_eq!(app.config.desktop.spaces().len(), 3);
        assert!(app.config.desktop.space(user_space).is_some());
        assert!(app.config.desktop.is_policy_locked());
        assert_eq!(
            app.config.desktop.template_lock_mode(),
            LayoutTemplateMode::Locked
        );
        assert_eq!(app.config.theme.backdrop, Backdrop::Solid);
        let applied = app.config.applied_template.as_ref().unwrap();
        assert_eq!(applied.revision, 1);
        assert_eq!(applied.spaces.len(), 2);
        assert_eq!(applied.rule_count, 1);
        let local_tools = applied.local_space(SpaceId(1)).unwrap();
        assert_ne!(local_tools, user_space);
        assert_eq!(
            app.config.window.consolidate_rules[0].action,
            RuleAction::MoveTo { space: local_tools }
        );
        assert!(store.layout_cache_path().is_file(), "cache populated");

        std::fs::remove_file(&tpl_path).unwrap();
        let reloaded_config = store.load().unwrap();
        let mut restarted = App::new(reloaded_config, store, false);
        restarted.apply_initial_policy(Policy {
            layout_template_path: Some(tpl_path.to_string_lossy().into_owned()),
            layout_template_mode: Some(LayoutTemplateMode::Flexible),
            ..Policy::default()
        });
        restarted.apply_initial_policy_template(false, &test_known());
        assert_eq!(
            restarted.config.desktop.template_lock_mode(),
            LayoutTemplateMode::Flexible
        );
        assert!(restarted.layout_template_diagnostics().contains("cached"));
        assert_eq!(
            restarted.dispatch(Command::DeleteSpace { id: local_tools }, Point::default()),
            CommandOutcome::Rejected
        );
        assert!(
            restarted
                .dispatch(
                    Command::MoveSpace {
                        id: local_tools,
                        delta: Point::new(20, 0),
                    },
                    Point::default(),
                )
                .is_applied()
        );
    }

    #[test]
    fn export_excludes_open_settings_previews_and_stage_layout_works_open_and_windowless() {
        let scratch = Scratch::new("verb-paths");
        let store = ConfigStore::with_path(scratch.0.join("plinth.toml"));
        let mut config = Config::new();
        fixtures::create_space(&mut config.desktop, "Work", Rect::new(20, 20, 240, 180));
        write_config_to(&store, &config).unwrap();

        let mut app = App::new(config, store, false);
        let session = Session::new(&app.config);
        app.config.theme.backdrop = Backdrop::Solid;
        app.settings_ui.set_windowless(Some(session));

        let exported = app.capture_layout_template("Exported", &test_known());
        assert_eq!(
            exported.theme.as_ref().unwrap().backdrop,
            Backdrop::default(),
            "export captures committed theme, not unapplied Settings preview"
        );

        let original_theme = app.settings_ui.session().unwrap().saved_theme.clone();
        let _ = app.stage_layout_settings(
            Some(plinth_core::Theme {
                backdrop: Backdrop::Solid,
                ..plinth_core::Theme::default()
            }),
            plinth_core::GridSpec {
                gap: 12,
                ..plinth_core::GridSpec::default()
            },
            Vec::new(),
            None,
        );
        assert!(app.settings_ui.session().unwrap().dirty);
        assert_eq!(app.config.theme.backdrop, Backdrop::Solid);
        let revert = app.settings_ui.session().unwrap().clone();
        revert.revert(&mut app.config);
        assert_eq!(app.config.theme, original_theme);
        app.settings_ui.set_windowless(None);

        let mut host = FakeApplyHost::default();
        let mut applied_calls = 0usize;
        let ok = app.apply_without_window_with(
            &mut host,
            |app, _| {
                let _ = app.stage_layout_settings(
                    Some(plinth_core::Theme {
                        backdrop: Backdrop::Solid,
                        ..plinth_core::Theme::default()
                    }),
                    plinth_core::GridSpec {
                        gap: 14,
                        ..plinth_core::GridSpec::default()
                    },
                    Vec::new(),
                    None,
                );
            },
            App::back_up_store,
            write_config_to,
            |_, _, post| {
                assert_eq!(post, PostApply::default());
                applied_calls += 1;
            },
            |app, _| {
                app.settings_ui.set_windowless(None);
            },
        );
        assert!(ok);
        assert_eq!(applied_calls, 1);
        let on_disk = app.store.load().unwrap();
        assert_eq!(on_disk.theme.backdrop, Backdrop::Solid);
        assert_eq!(on_disk.desktop.layout.gap, 14);
    }
}
