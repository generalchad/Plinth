//! Shared-device desktop cleanup execution (ROADMAP F-85, D48): runs logon,
//! periodic age-threshold, and `--verb clean-desktop` triggers with automatic
//! pre-run layout snapshots, single-entry undo, per-file log lines, and strict
//! policy gating for Recycle Bin routing (never permanent delete).

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use plinth_config::KnownFolders;
use plinth_core::review::counted;
use plinth_core::{
    CleanupBlockReason, CleanupCandidate, CleanupInvocation, Command, DryRunReport,
    PlannedCleanupAction, ResolvedCleanupTarget, SharedCleanupConfig, SharedCleanupDestination,
    SharedCleanupPlan, SharedCleanupTrigger, SpaceId, is_shortcut_file, resolve_cleanup_target,
};
use plinth_platform::{
    OnCollision, Ui, desktop_directory, item_facts, link_target, loose_desktop_files, notify_moved,
    upper_name,
};

use super::files::ShortcutSource;
use super::layout_templates::collect_known_folders;
use super::rules::is_partial_download;
use super::undo::FileChange;
use super::update::now_unix;
use super::{App, Timer};
use crate::storage::{StoreError, move_into_folder, path_key};

const UNDO_LABEL: &str = "Shared-device cleanup";
/// Hourly cadence for age-based shared-device cleanup checks.
const AGE_CHECK_MS: u32 = 60 * 60 * 1_000;

/// One file's execution result during a live shared-device cleanup run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum CleanupFileOutcome {
    Moved { to: PathBuf },
    LinkedInSpace { space: SpaceId },
    MovedShortcutToSpace { space: SpaceId },
    Recycled,
    Failed { reason: String },
}

/// One structured per-file log entry produced by a cleanup run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct CleanupLogEntry {
    pub(super) path: PathBuf,
    pub(super) action: &'static str,
    pub(super) outcome: CleanupFileOutcome,
}

/// Full outcome of running shared-device cleanup once (live or dry-run).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct SharedCleanupOutcome {
    pub(super) invocation: CleanupInvocation,
    pub(super) dry_run: bool,
    pub(super) blocked: Option<CleanupBlockReason>,
    pub(super) snapshot_taken: bool,
    pub(super) snapshot_failed: bool,
    pub(super) cleaned: usize,
    pub(super) failed: usize,
    pub(super) skipped: usize,
    pub(super) report: DryRunReport,
    pub(super) log: Vec<CleanupLogEntry>,
    pub(super) touched_spaces: HashMap<SpaceId, usize>,
}

impl SharedCleanupOutcome {
    fn summary(&self) -> String {
        if self.snapshot_failed {
            return "aborted (pre-run snapshot failed)".to_owned();
        }
        if self.dry_run || self.blocked.is_some() {
            return self.report.summary();
        }
        format!(
            "{} cleaned, {} failed, {} skipped",
            counted(self.cleaned, "file"),
            self.failed,
            self.skipped
        )
    }
}

impl App {
    /// Arms or clears the hourly age-check timer according to the committed
    /// shared-device cleanup configuration.
    pub(super) fn sync_shared_cleanup_timer(&self, ui: &mut Ui) {
        let cfg = &self.committed_window().shared_cleanup;
        if cfg.should_run(CleanupInvocation::AgeTick) {
            Self::set_timer(ui, Timer::SharedCleanup, AGE_CHECK_MS);
        } else {
            Self::clear_timer(ui, Timer::SharedCleanup);
        }
    }

    /// Runs logon/startup shared-device cleanup if enabled, and arms periodic
    /// age checks when configured.
    pub(super) fn on_startup_shared_cleanup(&mut self, ui: &mut Ui) {
        self.sync_shared_cleanup_timer(ui);
        if self
            .committed_window()
            .shared_cleanup
            .should_run(CleanupInvocation::Logon)
        {
            self.execute_shared_cleanup(ui, CleanupInvocation::Logon);
        }
    }

    /// Periodic hourly tick for `SharedCleanupTrigger::Age`.
    pub(super) fn on_shared_cleanup_timer(&mut self, ui: &mut Ui) {
        if !self
            .committed_window()
            .shared_cleanup
            .should_run(CleanupInvocation::AgeTick)
        {
            Self::clear_timer(ui, Timer::SharedCleanup);
            return;
        }
        self.execute_shared_cleanup(ui, CleanupInvocation::AgeTick);
    }

    /// `--verb clean-desktop`: runs shared-device cleanup immediately using
    /// the committed configuration and active workplace policies.
    pub(super) fn run_shared_cleanup_verb(&mut self, ui: &mut Ui) {
        self.execute_shared_cleanup(ui, CleanupInvocation::Verb);
    }

    /// Short diagnostics summary for Debug Diagnostics (`app/debug/diagnostics.rs`).
    pub(super) fn shared_cleanup_diagnostics(&self) -> String {
        let cfg = &self.committed_window().shared_cleanup;
        let mode = if !cfg.is_configured() {
            "not configured".to_owned()
        } else {
            let state = if cfg.enabled { "on" } else { "verb-only" };
            let dry = if cfg.dry_run { ", dry-run" } else { "" };
            let trigger = match cfg.trigger {
                SharedCleanupTrigger::VerbOnly => "verb".to_owned(),
                SharedCleanupTrigger::OnLogon => "logon".to_owned(),
                SharedCleanupTrigger::Age => {
                    format!(
                        "age > {}d",
                        cfg.effective_min_age_days(CleanupInvocation::AgeTick)
                    )
                }
            };
            format!("{state} ({trigger}{dry})")
        };
        match &self.last_shared_cleanup {
            Some(last) => format!("{mode}; last: {last}"),
            None => mode,
        }
    }

    fn execute_shared_cleanup(&mut self, ui: &mut Ui, invocation: CleanupInvocation) {
        if self.undo.is_recording() {
            tracing::debug!(
                ?invocation,
                "shared-device cleanup deferred because an undo entry is open"
            );
            return;
        }
        let (Ok(desktop_folder), Ok(loose)) = (desktop_directory(), loose_desktop_files()) else {
            tracing::warn!(
                ?invocation,
                "shared-device cleanup skipped: could not read the Desktop folder"
            );
            return;
        };
        let known = collect_known_folders();
        let outcome = self.run_shared_cleanup_on(
            &mut Some(ui),
            &desktop_folder,
            &loose,
            &known,
            invocation,
            now_unix(),
        );
        self.last_shared_cleanup = Some(outcome.summary());

        if outcome.cleaned > 0 {
            for (&space_id, &count) in &outcome.touched_spaces {
                self.notices.insert(
                    space_id,
                    format!("Shared-device cleanup added {}", counted(count, "file")),
                );
                self.refresh_space(ui, space_id);
            }
            if !outcome.touched_spaces.is_empty() {
                Self::set_timer(ui, Timer::Notice, super::lens::NOTICE_MS);
            }
            self.sync_watches(ui);
            self.resync_desktop_layer(ui);
            self.refresh_tray(ui);
            self.refresh_settings(ui);
            self.save(ui);
        }
    }

    /// Evaluates and executes shared-device cleanup against `desktop_folder`
    /// and `loose_files`. Separated from Win32 shell enumeration so unit tests
    /// verify snapshots, single-entry undo/redo, policy gating, dry-run reports,
    /// and per-file logging headlessly.
    pub(super) fn run_shared_cleanup_on(
        &mut self,
        ui: &mut Option<&mut Ui>,
        desktop_folder: &Path,
        loose_files: &[PathBuf],
        known: &KnownFolders,
        invocation: CleanupInvocation,
        now: u64,
    ) -> SharedCleanupOutcome {
        let config = self.committed_window().shared_cleanup.clone().clamped();
        let target = self.resolve_shared_cleanup_target(&config, known);
        let candidates = self.build_cleanup_candidates(loose_files, &target);
        let plan = SharedCleanupPlan::build(
            &config,
            &target,
            desktop_folder,
            &candidates,
            invocation,
            now,
        );
        let report = plan.to_dry_run_report();

        if let Some(reason) = plan.blocked {
            tracing::warn!(
                ?invocation,
                reason = %reason.describe(),
                "shared-device cleanup blocked"
            );
            return SharedCleanupOutcome {
                invocation,
                dry_run: plan.dry_run,
                blocked: Some(reason),
                snapshot_taken: false,
                snapshot_failed: false,
                cleaned: 0,
                failed: 0,
                skipped: plan.skipped.len(),
                report,
                log: Vec::new(),
                touched_spaces: HashMap::new(),
            };
        }

        if plan.dry_run {
            tracing::info!(
                ?invocation,
                dry_run = true,
                planned = report.planned_count,
                skipped = report.skipped_count,
                total_bytes = report.total_bytes,
                summary = %report.summary(),
                "shared-device cleanup dry run"
            );
            for entry in &report.entries {
                tracing::info!(
                    path = %entry.path.display(),
                    detail = %entry.line,
                    "shared-device cleanup dry-run file"
                );
            }
            return SharedCleanupOutcome {
                invocation,
                dry_run: true,
                blocked: None,
                snapshot_taken: false,
                snapshot_failed: false,
                cleaned: 0,
                failed: 0,
                skipped: plan.skipped.len(),
                report,
                log: Vec::new(),
                touched_spaces: HashMap::new(),
            };
        }

        if plan.actions.is_empty() {
            for skipped in &plan.skipped {
                tracing::info!(
                    path = %skipped.path.display(),
                    reason = %skipped.reason.describe(),
                    "shared-device cleanup: skipped file"
                );
            }
            tracing::info!(
                ?invocation,
                skipped = plan.skipped.len(),
                "shared-device cleanup: no files to clean"
            );
            return SharedCleanupOutcome {
                invocation,
                dry_run: false,
                blocked: None,
                snapshot_taken: false,
                snapshot_failed: false,
                cleaned: 0,
                failed: 0,
                skipped: plan.skipped.len(),
                report,
                log: Vec::new(),
                touched_spaces: HashMap::new(),
            };
        }

        if let Err(error) = self.take_automatic_snapshot("shared-device cleanup") {
            tracing::warn!(
                %error,
                ?invocation,
                "shared-device cleanup aborted: could not save pre-run snapshot"
            );
            return SharedCleanupOutcome {
                invocation,
                dry_run: false,
                blocked: None,
                snapshot_taken: false,
                snapshot_failed: true,
                cleaned: 0,
                failed: 0,
                skipped: plan.skipped.len(),
                report,
                log: Vec::new(),
                touched_spaces: HashMap::new(),
            };
        }

        for skipped in &plan.skipped {
            tracing::info!(
                path = %skipped.path.display(),
                reason = %skipped.reason.describe(),
                "shared-device cleanup: skipped file"
            );
        }

        let mut cleaned = 0usize;
        let mut failed = 0usize;
        let mut log = Vec::with_capacity(plan.actions.len());
        let mut touched_spaces: HashMap<SpaceId, usize> = HashMap::new();
        let mut other_drives = true;

        self.undo.begin(UNDO_LABEL);
        for action in &plan.actions {
            let outcome = self.apply_cleanup_action(ui, action, &mut other_drives);
            match &outcome {
                CleanupFileOutcome::Moved { to } => {
                    cleaned += 1;
                    if let PlannedCleanupAction::MoveToLens { space, .. } = action {
                        *touched_spaces.entry(*space).or_default() += 1;
                    }
                    tracing::info!(
                        action = action.kind_label(),
                        from = %action.source().display(),
                        to = %to.display(),
                        "shared-device cleanup: moved file"
                    );
                }
                CleanupFileOutcome::MovedShortcutToSpace { space } => {
                    cleaned += 1;
                    *touched_spaces.entry(*space).or_default() += 1;
                    tracing::info!(
                        action = action.kind_label(),
                        from = %action.source().display(),
                        space = space.0,
                        "shared-device cleanup: moved shortcut into space"
                    );
                }
                CleanupFileOutcome::LinkedInSpace { space } => {
                    cleaned += 1;
                    *touched_spaces.entry(*space).or_default() += 1;
                    tracing::info!(
                        action = action.kind_label(),
                        from = %action.source().display(),
                        space = space.0,
                        "shared-device cleanup: created shortcut in space"
                    );
                }
                CleanupFileOutcome::Recycled => {
                    cleaned += 1;
                    tracing::info!(
                        action = action.kind_label(),
                        path = %action.source().display(),
                        "shared-device cleanup: recycled file"
                    );
                }
                CleanupFileOutcome::Failed { reason } => {
                    failed += 1;
                    tracing::warn!(
                        action = action.kind_label(),
                        path = %action.source().display(),
                        reason,
                        "shared-device cleanup: file action failed"
                    );
                }
            }
            log.push(CleanupLogEntry {
                path: action.source().to_path_buf(),
                action: action.kind_label(),
                outcome,
            });
        }
        self.finish_undo();

        tracing::info!(
            ?invocation,
            cleaned,
            failed,
            skipped = plan.skipped.len(),
            "shared-device cleanup finished"
        );

        SharedCleanupOutcome {
            invocation,
            dry_run: false,
            blocked: None,
            snapshot_taken: true,
            snapshot_failed: false,
            cleaned,
            failed,
            skipped: plan.skipped.len(),
            report,
            log,
            touched_spaces,
        }
    }

    fn resolve_shared_cleanup_target(
        &self,
        config: &SharedCleanupConfig,
        known: &KnownFolders,
    ) -> ResolvedCleanupTarget {
        let expanded = match &config.destination {
            Some(SharedCleanupDestination::Archive { folder }) => match known.expand_path(folder) {
                Ok(resolved) => Some(SharedCleanupDestination::Archive { folder: resolved }),
                Err(_) => {
                    return ResolvedCleanupTarget::Blocked(CleanupBlockReason::ArchiveUnavailable);
                }
            },
            other => other.clone(),
        };
        let is_lens_space = matches!(
            &expanded,
            Some(SharedCleanupDestination::Space { space })
                if self.config.desktop.space(*space).is_some_and(plinth_core::Space::is_lens)
        );
        resolve_cleanup_target(
            expanded.as_ref(),
            &self.config.desktop,
            self.policy.cleanup_recycle_bin_allowed(),
            |folder| {
                folder.is_absolute()
                    && self.storage.allows_lens(folder)
                    && (!is_lens_space || folder.is_dir())
            },
        )
    }

    fn build_cleanup_candidates(
        &self,
        loose_files: &[PathBuf],
        target: &ResolvedCleanupTarget,
    ) -> Vec<CleanupCandidate> {
        let claimed: HashSet<PathBuf> = self.item_index().into_keys().collect();
        let linked: HashSet<std::ffi::OsString> = match target {
            ResolvedCleanupTarget::Space { space, .. } => self
                .config
                .desktop
                .space(*space)
                .into_iter()
                .flat_map(plinth_core::Space::items)
                .filter(|item| self.storage.contains(&item.path) && is_shortcut_file(&item.path))
                .filter_map(|item| link_target(&item.path))
                .map(|target| upper_name(target.as_os_str()))
                .collect(),
            _ => HashSet::new(),
        };

        loose_files
            .iter()
            .map(|path| {
                let facts = item_facts(path);
                let is_claimed = self.storage.contains(path)
                    || claimed.contains(&path_key(path))
                    || path
                        .parent()
                        .is_some_and(|parent| self.lens_on(parent).is_some());
                let already_linked = !linked.is_empty()
                    && !is_shortcut_file(path)
                    && linked.contains(&upper_name(path.as_os_str()));
                CleanupCandidate {
                    path: path.clone(),
                    created: facts.created,
                    modified: facts.modified,
                    size: facts.size,
                    is_folder: facts.is_folder,
                    is_partial: is_partial_download(path),
                    is_claimed,
                    already_linked_in_target: already_linked,
                }
            })
            .collect()
    }

    fn apply_cleanup_action(
        &mut self,
        ui: &mut Option<&mut Ui>,
        action: &PlannedCleanupAction,
        other_drives: &mut bool,
    ) -> CleanupFileOutcome {
        let source = action.source();
        if !source.is_file() {
            return CleanupFileOutcome::Failed {
                reason: "file is no longer on the desktop".to_owned(),
            };
        }
        match action {
            PlannedCleanupAction::MoveToArchive { from, to }
            | PlannedCleanupAction::MoveToLens { from, to, .. } => {
                let Some(folder) = to.parent() else {
                    return CleanupFileOutcome::Failed {
                        reason: "destination has no parent folder".to_owned(),
                    };
                };
                if let Err(error) = std::fs::create_dir_all(folder) {
                    return CleanupFileOutcome::Failed {
                        reason: format!("could not create destination folder: {error}"),
                    };
                }
                if !self.storage.allows_lens(folder) {
                    return CleanupFileOutcome::Failed {
                        reason: "destination resolves inside Plinth storage".to_owned(),
                    };
                }
                match move_cleanup_file(ui, from, folder, other_drives) {
                    Ok(landed) => {
                        notify_moved(from, &landed);
                        self.icons.invalidate(from);
                        self.icons.invalidate(&landed);
                        self.undo.note_file(FileChange::Filed {
                            from: from.clone(),
                            to: landed.clone(),
                        });
                        CleanupFileOutcome::Moved { to: landed }
                    }
                    Err(reason) => CleanupFileOutcome::Failed { reason },
                }
            }
            PlannedCleanupAction::MoveShortcutToSpace { from, space } => {
                let at = self.space_center(*space);
                let Some(stored) = self.place_dropped(from) else {
                    return CleanupFileOutcome::Failed {
                        reason: "could not move shortcut into Plinth storage".to_owned(),
                    };
                };
                let applied = self
                    .dispatch(
                        Command::AddItem {
                            space: *space,
                            facts: item_facts(&stored),
                            path: stored.clone(),
                        },
                        at,
                    )
                    .is_applied();
                if applied {
                    CleanupFileOutcome::MovedShortcutToSpace { space: *space }
                } else {
                    // Roll back the file move if the target space refused AddItem
                    // (for example, under a policy or template lock).
                    if self.storage.move_between(&stored, from).is_ok() {
                        notify_moved(&stored, from);
                    }
                    CleanupFileOutcome::Failed {
                        reason: format!("space #{} refused adding the shortcut", space.0),
                    }
                }
            }
            PlannedCleanupAction::LinkInSpace { from, space } => {
                let at = self.space_center(*space);
                if self.create_shortcuts(*space, at, vec![ShortcutSource::LinkTo(from.clone())])
                    == Some(1)
                {
                    CleanupFileOutcome::LinkedInSpace { space: *space }
                } else {
                    CleanupFileOutcome::Failed {
                        reason: format!("could not create shortcut in space #{}", space.0),
                    }
                }
            }
            PlannedCleanupAction::Recycle { path } => {
                // Defense in depth: re-check the workplace policy gate before
                // sending any file to the Recycle Bin, and never delete
                // permanently (`permanent = false`).
                if !self.policy.cleanup_recycle_bin_allowed() {
                    return CleanupFileOutcome::Failed {
                        reason: CleanupBlockReason::RecycleBinDisallowed.describe(),
                    };
                }
                let at = SystemTime::now();
                let recycled = match ui.as_deref_mut() {
                    Some(ui) => {
                        ui.delete_files(std::slice::from_ref(path), false) && !path.exists()
                    }
                    None => self.test_recycle(path),
                };
                if recycled {
                    self.icons.invalidate(path);
                    self.undo.note_file(FileChange::Recycled {
                        original: path.clone(),
                        at,
                    });
                    CleanupFileOutcome::Recycled
                } else {
                    CleanupFileOutcome::Failed {
                        reason: "could not move file to the Recycle Bin".to_owned(),
                    }
                }
            }
        }
    }
}

/// Moves `from` into `folder` without ever overwriting an existing file.
/// Uses atomic clash-numbering (`stem (2).ext`) on the same volume, and falls
/// back to shell `transfer_files(..., OnCollision::Rename)` across volumes.
fn move_cleanup_file(
    ui: &mut Option<&mut Ui>,
    from: &Path,
    folder: &Path,
    other_drives: &mut bool,
) -> Result<PathBuf, String> {
    match move_into_folder(from, folder) {
        Ok(landed) => Ok(landed),
        Err(StoreError::OtherVolume(_)) if *other_drives => {
            let Some(ui) = ui.as_deref_mut() else {
                return Err("destination is on another drive".to_owned());
            };
            let Some(landed) = ui
                .transfer_files(&[from.to_path_buf()], folder, true, OnCollision::Rename)
                .and_then(|moved| moved.into_iter().next())
            else {
                *other_drives = false;
                return Err("cross-drive move was cancelled or failed".to_owned());
            };
            if from.exists() {
                return Err(format!(
                    "copied to {} but the original could not be removed",
                    landed.display()
                ));
            }
            Ok(landed)
        }
        Err(error) => Err(error.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use plinth_config::{Config, ConfigStore, PackKind, Policy, SnapshotFile};
    use plinth_core::{Rect, SharedCleanupConfig, SharedCleanupDestination, SharedCleanupTrigger};

    use super::*;
    use crate::app::undo::StepOutcome;
    use crate::fixtures;

    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!(
                "plinth-shared-cleanup-{name}-{}",
                std::process::id()
            ));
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

    fn test_app(root: &Path) -> App {
        let store = ConfigStore::with_path(root.join("plinth.toml"));
        App::new(Config::new(), store, false)
    }

    #[test]
    fn archive_cleanup_snapshots_numbers_clashes_logs_and_undoes_in_one_step() {
        let scratch = Scratch::new("archive-undo");
        let desktop = scratch.0.join("Desktop");
        let archive = scratch.0.join("Documents").join("Desktop Archive");
        std::fs::create_dir_all(&desktop).unwrap();
        std::fs::create_dir_all(&archive).unwrap();

        let file_a = desktop.join("report.txt");
        let file_b = desktop.join("notes.pdf");
        let keep = desktop.join("keep.txt");
        std::fs::write(&file_a, "fresh report").unwrap();
        std::fs::write(&file_b, "notes").unwrap();
        std::fs::write(&keep, "excluded").unwrap();
        // Existing file with the same name must never be overwritten.
        let existing = archive.join("report.txt");
        std::fs::write(&existing, "older archive").unwrap();

        let mut app = test_app(&scratch.0);
        app.config.window.shared_cleanup = SharedCleanupConfig {
            enabled: true,
            trigger: SharedCleanupTrigger::OnLogon,
            older_than_days: 0,
            destination: Some(SharedCleanupDestination::Archive {
                folder: PathBuf::from(r"{Documents}\Desktop Archive"),
            }),
            include: Vec::new(),
            exclude: vec!["keep*".into()],
            dry_run: false,
        };
        let known = KnownFolders {
            documents: Some(scratch.0.join("Documents")),
            ..KnownFolders::default()
        };

        let outcome = app.run_shared_cleanup_on(
            &mut None,
            &desktop,
            &[file_a.clone(), file_b.clone(), keep.clone()],
            &known,
            CleanupInvocation::Logon,
            now_unix(),
        );

        assert!(outcome.snapshot_taken);
        assert!(!outcome.snapshot_failed);
        assert_eq!(outcome.cleaned, 2);
        assert_eq!(outcome.failed, 0);
        assert_eq!(outcome.skipped, 1);
        assert_eq!(outcome.log.len(), 2);

        // Pre-run automatic snapshot was saved.
        let snapshots = SnapshotFile::list(&app.store.pack_dir(PackKind::Snapshot));
        assert_eq!(snapshots.len(), 1);

        // Original archive file is untouched; clash was numbered.
        assert_eq!(std::fs::read_to_string(&existing).unwrap(), "older archive");
        let numbered = archive.join("report (2).txt");
        assert_eq!(std::fs::read_to_string(&numbered).unwrap(), "fresh report");
        assert_eq!(
            std::fs::read_to_string(archive.join("notes.pdf")).unwrap(),
            "notes"
        );
        assert!(!file_a.exists() && !file_b.exists());
        assert!(keep.exists(), "excluded file stayed on desktop");

        // Single undo entry restores both files back to Desktop.
        assert_eq!(app.undo.undo_label(), Some(UNDO_LABEL));
        assert!(matches!(app.apply_undo(), StepOutcome::Applied { .. }));
        assert_eq!(std::fs::read_to_string(&file_a).unwrap(), "fresh report");
        assert_eq!(std::fs::read_to_string(&file_b).unwrap(), "notes");
        assert!(!numbered.exists());
        assert!(!archive.join("notes.pdf").exists());
        assert_eq!(std::fs::read_to_string(&existing).unwrap(), "older archive");

        // Redo moves them back cleanly.
        assert!(matches!(app.apply_redo(), StepOutcome::Applied { .. }));
        assert!(!file_a.exists() && !file_b.exists());
        assert!(numbered.exists() && archive.join("notes.pdf").exists());
    }

    #[test]
    fn dry_run_logs_plan_without_taking_snapshot_or_touching_files() {
        let scratch = Scratch::new("dry-run");
        let desktop = scratch.0.join("Desktop");
        let archive = scratch.0.join("Archive");
        std::fs::create_dir_all(&desktop).unwrap();
        let file = desktop.join("draft.txt");
        std::fs::write(&file, "content").unwrap();

        let mut app = test_app(&scratch.0);
        app.config.window.shared_cleanup = SharedCleanupConfig {
            enabled: true,
            trigger: SharedCleanupTrigger::VerbOnly,
            older_than_days: 0,
            destination: Some(SharedCleanupDestination::Archive {
                folder: archive.clone(),
            }),
            include: Vec::new(),
            exclude: Vec::new(),
            dry_run: true,
        };

        let outcome = app.run_shared_cleanup_on(
            &mut None,
            &desktop,
            std::slice::from_ref(&file),
            &KnownFolders::default(),
            CleanupInvocation::Verb,
            now_unix(),
        );
        assert!(outcome.dry_run);
        assert!(!outcome.snapshot_taken);
        assert_eq!(outcome.cleaned, 0);
        assert_eq!(outcome.report.planned_count, 1);
        assert!(file.exists(), "dry run must never move files");
        assert!(!archive.exists(), "dry run must not create archive folder");
        assert!(SnapshotFile::list(&app.store.pack_dir(PackKind::Snapshot)).is_empty());
        assert_eq!(app.undo.undo_label(), None);
    }

    #[test]
    fn recycle_bin_routing_is_blocked_without_policy_and_undoable_when_allowed() {
        let scratch = Scratch::new("recycle-policy");
        let desktop = scratch.0.join("Desktop");
        std::fs::create_dir_all(&desktop).unwrap();
        let file = desktop.join("temp.txt");
        std::fs::write(&file, "bye").unwrap();

        let mut app = test_app(&scratch.0);
        app.config.window.shared_cleanup = SharedCleanupConfig {
            enabled: true,
            trigger: SharedCleanupTrigger::VerbOnly,
            older_than_days: 0,
            destination: Some(SharedCleanupDestination::RecycleBin),
            include: Vec::new(),
            exclude: Vec::new(),
            dry_run: false,
        };

        // Without policy AllowCleanupRecycleBin=1: blocked, nothing touched.
        let blocked = app.run_shared_cleanup_on(
            &mut None,
            &desktop,
            std::slice::from_ref(&file),
            &KnownFolders::default(),
            CleanupInvocation::Verb,
            now_unix(),
        );
        assert_eq!(
            blocked.blocked,
            Some(CleanupBlockReason::RecycleBinDisallowed)
        );
        assert!(!blocked.snapshot_taken);
        assert!(file.exists());
        assert_eq!(app.undo.undo_label(), None);

        // With policy AllowCleanupRecycleBin=1 (even with LockSpaces=1 on a kiosk!):
        // recycles, snapshots, and undoes back to Desktop.
        app.apply_initial_policy(Policy {
            allow_cleanup_recycle_bin: Some(true),
            lock_spaces: Some(true),
            ..Policy::default()
        });
        let allowed = app.run_shared_cleanup_on(
            &mut None,
            &desktop,
            std::slice::from_ref(&file),
            &KnownFolders::default(),
            CleanupInvocation::Verb,
            now_unix(),
        );
        assert_eq!(allowed.blocked, None);
        assert!(allowed.snapshot_taken);
        assert_eq!(allowed.cleaned, 1);
        assert_eq!(allowed.log[0].outcome, CleanupFileOutcome::Recycled);
        assert!(!file.exists());
        assert_eq!(app.undo.undo_label(), Some(UNDO_LABEL));

        // Undo restores the recycled file back onto the desktop.
        app.apply_initial_policy(Policy::default());
        assert!(matches!(app.apply_undo(), StepOutcome::Applied { .. }));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "bye");
    }

    #[test]
    fn space_and_lens_routing_follow_d3_and_record_single_undo() {
        let scratch = Scratch::new("space-lens");
        let desktop = scratch.0.join("Desktop");
        let lens_dir = scratch.0.join("InboxFolder");
        std::fs::create_dir_all(&desktop).unwrap();
        std::fs::create_dir_all(&lens_dir).unwrap();

        let shortcut = desktop.join("Tool.lnk");
        let doc = desktop.join("memo.txt");
        std::fs::write(&shortcut, "lnk-bytes").unwrap();
        std::fs::write(&doc, "memo-bytes").unwrap();

        let mut app = test_app(&scratch.0);
        let space_id = fixtures::create_space(
            &mut app.config.desktop,
            "Kiosk Inbox",
            Rect::new(20, 20, 260, 180),
        );
        let lens_id = fixtures::create_lens(
            &mut app.config.desktop,
            "Archive Lens",
            Rect::new(300, 20, 260, 180),
            lens_dir.to_str().unwrap(),
        );
        assert_eq!(
            app.config
                .desktop
                .space(lens_id)
                .unwrap()
                .folder_view()
                .map(|view| view.path.as_path()),
            Some(lens_dir.as_path())
        );

        // Route `.lnk` into normal space: moves shortcut into store and adds item.
        app.config.window.shared_cleanup = SharedCleanupConfig {
            enabled: true,
            trigger: SharedCleanupTrigger::VerbOnly,
            older_than_days: 0,
            destination: Some(SharedCleanupDestination::Space { space: space_id }),
            include: vec!["*.lnk".into()],
            exclude: Vec::new(),
            dry_run: false,
        };
        let space_out = app.run_shared_cleanup_on(
            &mut None,
            &desktop,
            &[shortcut.clone(), doc.clone()],
            &KnownFolders::default(),
            CleanupInvocation::Verb,
            now_unix(),
        );
        assert_eq!(space_out.cleaned, 1);
        assert_eq!(space_out.skipped, 1);
        assert!(!shortcut.exists());
        assert_eq!(app.config.desktop.space(space_id).unwrap().items().len(), 1);
        assert!(matches!(app.apply_undo(), StepOutcome::Applied { .. }));
        assert!(shortcut.exists());
        assert!(
            app.config
                .desktop
                .space(space_id)
                .unwrap()
                .items()
                .is_empty()
        );

        // Route `.txt` into lens: moves file into lens folder in one undo.
        app.config.window.shared_cleanup = SharedCleanupConfig {
            enabled: true,
            trigger: SharedCleanupTrigger::VerbOnly,
            older_than_days: 0,
            destination: Some(SharedCleanupDestination::Space { space: lens_id }),
            include: vec!["*.txt".into()],
            exclude: Vec::new(),
            dry_run: false,
        };
        let lens_out = app.run_shared_cleanup_on(
            &mut None,
            &desktop,
            std::slice::from_ref(&doc),
            &KnownFolders::default(),
            CleanupInvocation::Verb,
            now_unix(),
        );
        assert_eq!(lens_out.cleaned, 1);
        assert!(!doc.exists());
        assert_eq!(
            std::fs::read_to_string(lens_dir.join("memo.txt")).unwrap(),
            "memo-bytes"
        );
        assert!(matches!(app.apply_undo(), StepOutcome::Applied { .. }));
        assert_eq!(std::fs::read_to_string(&doc).unwrap(), "memo-bytes");
        assert!(!lens_dir.join("memo.txt").exists());
    }
}
