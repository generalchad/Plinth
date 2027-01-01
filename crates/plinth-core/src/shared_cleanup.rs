//! Shared-device desktop cleanup (ROADMAP F-85, D48): triggers (logon/start,
//! age > N days, and the `clean-desktop` verb), archive-folder / space /
//! policy-gated Recycle Bin routing (never permanent delete), and the dry-run
//! report model.
//!
//! Pure domain logic with no OS or IO calls: callers enumerate desktop files,
//! supply policy and storage checks, and execute the planned actions.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::desktop::Desktop;
use crate::id::SpaceId;
use crate::item::is_shortcut_file;
use crate::lenient::known_or_default;
use crate::review::{counted, folded};
use crate::source::{MAX_MODIFIED_WITHIN_DAYS, clamp_patterns};
use crate::wildcard;

/// Maximum age threshold in days (`3650` ≈ 10 years, matching lens windows).
pub const MAX_CLEANUP_AGE_DAYS: u32 = MAX_MODIFIED_WITHIN_DAYS;
/// Maximum archive folder path length in characters when clamping untrusted config.
pub const MAX_CLEANUP_PATH_CHARS: usize = 1024;
const SECS_PER_DAY: u64 = 24 * 60 * 60;

/// When shared-device cleanup runs automatically (ROADMAP F-85, D48).
/// Explicit `--verb clean-desktop` invocations always run when a destination
/// is configured.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SharedCleanupTrigger {
    /// Manual/scripted only: runs only when `--verb clean-desktop` is invoked.
    #[default]
    VerbOnly,
    /// Runs once at logon / Plinth startup (and on `--verb clean-desktop`).
    OnLogon,
    /// Runs at startup and periodically for loose files older than
    /// `older_than_days` (minimum 1 day), as well as on `--verb clean-desktop`.
    Age,
}

/// Which runtime event is asking shared-device cleanup to evaluate the desktop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CleanupInvocation {
    /// Plinth just started / user logged on.
    Logon,
    /// Periodic age-check timer while Plinth is running.
    AgeTick,
    /// Explicit `--verb clean-desktop` command.
    Verb,
}

/// Where shared-device cleanup routes matched desktop files (ROADMAP F-85,
/// D48). There is intentionally no permanent-delete variant: matched items
/// either move into an archive folder, route into a space or lens, or (only
/// when workplace policy allows it) move to the Windows Recycle Bin.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SharedCleanupDestination {
    /// Move matched desktop files into an archive folder (supports known-folder
    /// tokens such as `{Documents}\Desktop Archive` in layout templates).
    Archive { folder: PathBuf },
    /// Route matched desktop files into an existing space or lens using D3
    /// semantics (moves into a lens folder; moves `.lnk` or creates a shortcut
    /// in a normal space).
    Space { space: SpaceId },
    /// Move matched desktop files to the Windows Recycle Bin. Refused unless
    /// workplace policy `AllowCleanupRecycleBin = 1` is active; never deletes
    /// permanently.
    RecycleBin,
    /// A destination written by a newer build: matches nothing and touches no
    /// files.
    #[serde(other)]
    Unknown,
}

impl SharedCleanupDestination {
    fn clamped(self) -> Self {
        match self {
            Self::Archive { folder } => {
                let raw = folder.to_string_lossy();
                let trimmed = raw.trim();
                let capped: String = trimmed.chars().take(MAX_CLEANUP_PATH_CHARS).collect();
                Self::Archive {
                    folder: PathBuf::from(capped),
                }
            }
            Self::Space { space } => Self::Space { space },
            Self::RecycleBin => Self::RecycleBin,
            Self::Unknown => Self::Unknown,
        }
    }
}

/// Persisted settings for shared-device desktop cleanup (ROADMAP F-85, D48).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SharedCleanupConfig {
    /// Enables automatic logon/age triggers. Explicit `--verb clean-desktop`
    /// runs whenever `destination` is configured.
    pub enabled: bool,
    /// Automatic trigger mode (`verb_only`, `on_logon`, or `age`).
    #[serde(deserialize_with = "known_or_default")]
    pub trigger: SharedCleanupTrigger,
    /// Minimum file age in whole days before cleanup acts (`age > N days`).
    /// `0` means no age filter for `OnLogon` / `VerbOnly`; `Age` enforces at
    /// least `1` day so brand-new desktop files are never swept immediately.
    pub older_than_days: u32,
    /// Where matched desktop files are routed. `None` leaves cleanup unconfigured.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub destination: Option<SharedCleanupDestination>,
    /// Optional wildcard patterns (`*`/`?`); when non-empty, only matching
    /// filenames are eligible.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub include: Vec<String>,
    /// Optional wildcard patterns (`*`/`?`) always left untouched on the desktop.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub exclude: Vec<String>,
    /// When true, runs build and log the dry-run report without creating a
    /// snapshot or touching any files.
    pub dry_run: bool,
}

impl SharedCleanupConfig {
    /// Sanitizes untrusted or hand-edited values: clamps age, caps wildcard
    /// lists, and trims/caps archive paths.
    pub fn clamped(self) -> Self {
        let destination = self.destination.and_then(|dest| match dest.clamped() {
            SharedCleanupDestination::Space { space } if space.0 == 0 => None,
            other => Some(other),
        });
        Self {
            enabled: self.enabled,
            trigger: self.trigger,
            older_than_days: self.older_than_days.min(MAX_CLEANUP_AGE_DAYS),
            destination,
            include: clamp_patterns(self.include),
            exclude: clamp_patterns(self.exclude),
            dry_run: self.dry_run,
        }
    }

    /// Whether a destination is configured.
    pub fn is_configured(&self) -> bool {
        self.destination.is_some()
    }

    /// Whether cleanup should evaluate the desktop for `invocation`.
    pub fn should_run(&self, invocation: CleanupInvocation) -> bool {
        if !self.is_configured() {
            return false;
        }
        match invocation {
            CleanupInvocation::Logon => {
                self.enabled
                    && matches!(
                        self.trigger,
                        SharedCleanupTrigger::OnLogon | SharedCleanupTrigger::Age
                    )
            }
            CleanupInvocation::AgeTick => self.enabled && self.trigger == SharedCleanupTrigger::Age,
            CleanupInvocation::Verb => true,
        }
    }

    /// Minimum age in days required for `invocation`. An `Age` trigger or
    /// periodic tick always requires at least 1 day so active work is not
    /// swept mid-session.
    pub fn effective_min_age_days(&self, invocation: CleanupInvocation) -> u32 {
        let clamped = self.older_than_days.min(MAX_CLEANUP_AGE_DAYS);
        if self.trigger == SharedCleanupTrigger::Age || invocation == CleanupInvocation::AgeTick {
            clamped.max(1)
        } else {
            clamped
        }
    }
}

/// Why a shared-device cleanup destination cannot run right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CleanupBlockReason {
    /// No cleanup destination is configured.
    NotConfigured,
    /// `RecycleBin` routing requires workplace policy `AllowCleanupRecycleBin = 1`.
    RecycleBinDisallowed,
    /// Archive folder path is empty, invalid, or points inside Plinth's store.
    ArchiveUnavailable,
    /// Configured target space no longer exists.
    SpaceNotFound(SpaceId),
    /// Configured target lens's folder is unavailable or disallowed.
    LensUnavailable(SpaceId),
    /// Destination came from a newer build and is unknown here.
    UnknownDestination,
}

impl CleanupBlockReason {
    /// Plain-language explanation for logs and dry-run reports.
    pub fn describe(self) -> String {
        match self {
            Self::NotConfigured => "shared-device cleanup has no destination configured".to_owned(),
            Self::RecycleBinDisallowed => {
                "Recycle Bin routing requires workplace policy AllowCleanupRecycleBin = 1"
                    .to_owned()
            }
            Self::ArchiveUnavailable => {
                "archive folder path is empty or not allowed for cleanup".to_owned()
            }
            Self::SpaceNotFound(id) => format!("target space #{} does not exist", id.0),
            Self::LensUnavailable(id) => {
                format!("target lens #{} folder is unavailable or not allowed", id.0)
            }
            Self::UnknownDestination => {
                "cleanup destination was written by a newer version of Plinth".to_owned()
            }
        }
    }
}

/// Resolved target produced from [`SharedCleanupDestination`], the live
/// `Desktop`, workplace policy, and storage safety checks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResolvedCleanupTarget {
    Archive {
        folder: PathBuf,
    },
    Lens {
        space: SpaceId,
        title: String,
        folder: PathBuf,
    },
    Space {
        space: SpaceId,
        title: String,
    },
    RecycleBin,
    Blocked(CleanupBlockReason),
}

/// Purely resolves a configured destination against `desktop`, policy
/// (`allow_recycle_bin`), and `is_folder_allowed` (for example
/// `storage.allows_lens` and absolute-path checks).
pub fn resolve_cleanup_target(
    destination: Option<&SharedCleanupDestination>,
    desktop: &Desktop,
    allow_recycle_bin: bool,
    is_folder_allowed: impl Fn(&Path) -> bool,
) -> ResolvedCleanupTarget {
    let Some(destination) = destination else {
        return ResolvedCleanupTarget::Blocked(CleanupBlockReason::NotConfigured);
    };
    match destination {
        SharedCleanupDestination::Archive { folder } => {
            if folder.as_os_str().is_empty() || !is_folder_allowed(folder) {
                ResolvedCleanupTarget::Blocked(CleanupBlockReason::ArchiveUnavailable)
            } else {
                ResolvedCleanupTarget::Archive {
                    folder: folder.clone(),
                }
            }
        }
        SharedCleanupDestination::Space { space } => {
            let Some(target) = desktop.space(*space) else {
                return ResolvedCleanupTarget::Blocked(CleanupBlockReason::SpaceNotFound(*space));
            };
            if let Some(view) = target.folder_view() {
                if view.path.as_os_str().is_empty() || !is_folder_allowed(&view.path) {
                    ResolvedCleanupTarget::Blocked(CleanupBlockReason::LensUnavailable(*space))
                } else {
                    ResolvedCleanupTarget::Lens {
                        space: *space,
                        title: target.title().to_owned(),
                        folder: view.path.clone(),
                    }
                }
            } else {
                ResolvedCleanupTarget::Space {
                    space: *space,
                    title: target.title().to_owned(),
                }
            }
        }
        SharedCleanupDestination::RecycleBin => {
            if allow_recycle_bin {
                ResolvedCleanupTarget::RecycleBin
            } else {
                ResolvedCleanupTarget::Blocked(CleanupBlockReason::RecycleBinDisallowed)
            }
        }
        SharedCleanupDestination::Unknown => {
            ResolvedCleanupTarget::Blocked(CleanupBlockReason::UnknownDestination)
        }
    }
}

/// One loose desktop entry supplied by the caller for cleanup evaluation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CleanupCandidate {
    pub path: PathBuf,
    /// Creation timestamp in Unix seconds, if known.
    pub created: Option<u64>,
    /// Last modification timestamp in Unix seconds, if known.
    pub modified: Option<u64>,
    /// File size in bytes, if known.
    pub size: Option<u64>,
    pub is_folder: bool,
    /// True for in-progress browser/download files (`.crdownload`, `.part`, etc.).
    pub is_partial: bool,
    /// True when the file is already owned by a space, a lens on the desktop,
    /// or Plinth's managed storage.
    pub is_claimed: bool,
    /// True when routing to a normal space that already has a shortcut pointing
    /// to this file.
    pub already_linked_in_target: bool,
}

impl CleanupCandidate {
    /// Newest known timestamp (`max(created, modified)`), preventing cleanup
    /// from sweeping files that were either just copied to the desktop or
    /// actively edited recently.
    fn freshest_timestamp(&self) -> Option<u64> {
        match (self.created, self.modified) {
            (Some(c), Some(m)) => Some(c.max(m)),
            (Some(t), None) | (None, Some(t)) => Some(t),
            (None, None) => None,
        }
    }
}

/// One planned non-destructive cleanup action for a single desktop file.
/// Permanent deletion is never representable here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlannedCleanupAction {
    MoveToArchive {
        from: PathBuf,
        to: PathBuf,
    },
    MoveToLens {
        from: PathBuf,
        space: SpaceId,
        to: PathBuf,
    },
    MoveShortcutToSpace {
        from: PathBuf,
        space: SpaceId,
    },
    LinkInSpace {
        from: PathBuf,
        space: SpaceId,
    },
    Recycle {
        path: PathBuf,
    },
}

impl PlannedCleanupAction {
    /// The desktop file this action operates on.
    pub fn source(&self) -> &Path {
        match self {
            Self::MoveToArchive { from, .. }
            | Self::MoveToLens { from, .. }
            | Self::MoveShortcutToSpace { from, .. }
            | Self::LinkInSpace { from, .. } => from,
            Self::Recycle { path } => path,
        }
    }

    /// Short machine-friendly action label for structured logs.
    pub fn kind_label(&self) -> &'static str {
        match self {
            Self::MoveToArchive { .. } => "archive",
            Self::MoveToLens { .. } => "lens",
            Self::MoveShortcutToSpace { .. } => "space_move_shortcut",
            Self::LinkInSpace { .. } => "space_link",
            Self::Recycle { .. } => "recycle",
        }
    }

    /// Human-readable description of the planned action for dry-run reports
    /// and per-file log lines.
    pub fn describe(&self) -> String {
        match self {
            Self::MoveToArchive { from, to } => {
                format!("archive {} -> {}", from.display(), to.display())
            }
            Self::MoveToLens { from, space, to } => format!(
                "move to lens #{} {} -> {}",
                space.0,
                from.display(),
                to.display()
            ),
            Self::MoveShortcutToSpace { from, space } => {
                format!("move shortcut to space #{} {}", space.0, from.display())
            }
            Self::LinkInSpace { from, space } => {
                format!(
                    "create shortcut in space #{} for {}",
                    space.0,
                    from.display()
                )
            }
            Self::Recycle { path } => format!("recycle {}", path.display()),
        }
    }
}

/// Why a candidate desktop entry was left untouched by shared-device cleanup.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CleanupSkipReason {
    Folder,
    PartialDownload,
    ClaimedBySpace,
    Excluded,
    NotIncluded,
    TooNew { age_days: u64, required_days: u32 },
    UnknownAge { required_days: u32 },
    AlreadyInDestination,
    AlreadyLinked,
    Blocked(CleanupBlockReason),
}

impl CleanupSkipReason {
    /// Human-readable reason for dry-run reports and per-file logs.
    pub fn describe(self) -> String {
        match self {
            Self::Folder => "folder (left on desktop)".to_owned(),
            Self::PartialDownload => "in-progress download".to_owned(),
            Self::ClaimedBySpace => "already owned by a space or lens".to_owned(),
            Self::Excluded => "matched exclude pattern".to_owned(),
            Self::NotIncluded => "did not match include pattern".to_owned(),
            Self::TooNew {
                age_days,
                required_days,
            } => format!("age {age_days}d is not older than {required_days}d"),
            Self::UnknownAge { required_days } => {
                format!("unknown timestamp (requires older than {required_days}d)")
            }
            Self::AlreadyInDestination => "already in destination folder".to_owned(),
            Self::AlreadyLinked => "already linked in target space".to_owned(),
            Self::Blocked(reason) => reason.describe(),
        }
    }
}

/// One candidate skipped during cleanup planning, with the reason.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkippedCleanupFile {
    pub path: PathBuf,
    pub reason: CleanupSkipReason,
}

/// Complete, pure execution plan for one shared-device cleanup run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SharedCleanupPlan {
    pub invocation: CleanupInvocation,
    pub dry_run: bool,
    pub blocked: Option<CleanupBlockReason>,
    pub actions: Vec<PlannedCleanupAction>,
    pub skipped: Vec<SkippedCleanupFile>,
    pub total_bytes: u64,
}

impl SharedCleanupPlan {
    /// Evaluates `candidates` against `config` and `target` at `now_unix`
    /// without performing any filesystem IO.
    pub fn build(
        config: &SharedCleanupConfig,
        target: &ResolvedCleanupTarget,
        desktop_folder: &Path,
        candidates: &[CleanupCandidate],
        invocation: CleanupInvocation,
        now_unix: u64,
    ) -> Self {
        let mut seen = HashSet::new();
        let mut ordered: Vec<&CleanupCandidate> = candidates
            .iter()
            .filter(|candidate| seen.insert(folded(&candidate.path)))
            .collect();
        ordered.sort_by_cached_key(|candidate| {
            let name = candidate
                .path
                .file_name()
                .map(|n| n.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            (name, folded(&candidate.path))
        });

        let mut plan = Self {
            invocation,
            dry_run: config.dry_run,
            blocked: match target {
                ResolvedCleanupTarget::Blocked(reason) => Some(*reason),
                _ => None,
            },
            actions: Vec::new(),
            skipped: Vec::new(),
            total_bytes: 0,
        };

        if let ResolvedCleanupTarget::Blocked(reason) = target {
            for candidate in ordered {
                plan.skipped.push(SkippedCleanupFile {
                    path: candidate.path.clone(),
                    reason: CleanupSkipReason::Blocked(*reason),
                });
            }
            return plan;
        }

        let desktop_key = folded(desktop_folder);
        let min_age_days = config.effective_min_age_days(invocation);

        for candidate in ordered {
            if let Some(reason) = skip_reason(
                candidate,
                config,
                target,
                &desktop_key,
                min_age_days,
                now_unix,
            ) {
                plan.skipped.push(SkippedCleanupFile {
                    path: candidate.path.clone(),
                    reason,
                });
                continue;
            }
            let Some(name) = candidate.path.file_name().and_then(|n| n.to_str()) else {
                plan.skipped.push(SkippedCleanupFile {
                    path: candidate.path.clone(),
                    reason: CleanupSkipReason::NotIncluded,
                });
                continue;
            };
            let action = match target {
                ResolvedCleanupTarget::Archive { folder } => PlannedCleanupAction::MoveToArchive {
                    from: candidate.path.clone(),
                    to: folder.join(name),
                },
                ResolvedCleanupTarget::Lens { space, folder, .. } => {
                    PlannedCleanupAction::MoveToLens {
                        from: candidate.path.clone(),
                        space: *space,
                        to: folder.join(name),
                    }
                }
                ResolvedCleanupTarget::Space { space, .. } => {
                    if is_shortcut_file(&candidate.path) {
                        PlannedCleanupAction::MoveShortcutToSpace {
                            from: candidate.path.clone(),
                            space: *space,
                        }
                    } else {
                        PlannedCleanupAction::LinkInSpace {
                            from: candidate.path.clone(),
                            space: *space,
                        }
                    }
                }
                ResolvedCleanupTarget::RecycleBin => PlannedCleanupAction::Recycle {
                    path: candidate.path.clone(),
                },
                ResolvedCleanupTarget::Blocked(_) => unreachable!("checked above"),
            };
            if let Some(bytes) = candidate.size {
                plan.total_bytes = plan.total_bytes.saturating_add(bytes);
            }
            plan.actions.push(action);
        }

        plan
    }

    /// Converts this plan into a structured [`DryRunReport`] for preview or logging.
    pub fn to_dry_run_report(&self) -> DryRunReport {
        let mut entries = Vec::with_capacity(self.actions.len() + self.skipped.len());
        for action in &self.actions {
            entries.push(DryRunEntry {
                path: action.source().to_path_buf(),
                disposition: DryRunDisposition::Planned(action.clone()),
                line: format!("[plan] {}", action.describe()),
            });
        }
        for skipped in &self.skipped {
            entries.push(DryRunEntry {
                path: skipped.path.clone(),
                disposition: DryRunDisposition::Skipped(skipped.reason),
                line: format!(
                    "[skip] {}: {}",
                    skipped.path.display(),
                    skipped.reason.describe()
                ),
            });
        }
        DryRunReport {
            dry_run: self.dry_run,
            blocked: self.blocked,
            planned_count: self.actions.len(),
            skipped_count: self.skipped.len(),
            total_bytes: self.total_bytes,
            entries,
        }
    }
}

fn skip_reason(
    candidate: &CleanupCandidate,
    config: &SharedCleanupConfig,
    target: &ResolvedCleanupTarget,
    desktop_key: &str,
    min_age_days: u32,
    now_unix: u64,
) -> Option<CleanupSkipReason> {
    if candidate.is_folder {
        return Some(CleanupSkipReason::Folder);
    }
    if candidate.is_partial {
        return Some(CleanupSkipReason::PartialDownload);
    }
    if candidate.is_claimed {
        return Some(CleanupSkipReason::ClaimedBySpace);
    }
    let name = candidate.path.file_name()?.to_str()?;
    if config
        .exclude
        .iter()
        .any(|pattern| wildcard::matches(pattern, name))
    {
        return Some(CleanupSkipReason::Excluded);
    }
    if !config.include.is_empty()
        && !config
            .include
            .iter()
            .any(|pattern| wildcard::matches(pattern, name))
    {
        return Some(CleanupSkipReason::NotIncluded);
    }
    if min_age_days > 0 {
        let Some(freshest) = candidate.freshest_timestamp() else {
            return Some(CleanupSkipReason::UnknownAge {
                required_days: min_age_days,
            });
        };
        let age_secs = now_unix.saturating_sub(freshest);
        let limit_secs = u64::from(min_age_days) * SECS_PER_DAY;
        if age_secs <= limit_secs {
            return Some(CleanupSkipReason::TooNew {
                age_days: age_secs / SECS_PER_DAY,
                required_days: min_age_days,
            });
        }
    }
    match target {
        ResolvedCleanupTarget::Archive { folder } | ResolvedCleanupTarget::Lens { folder, .. } => {
            let folder_key = folded(folder);
            let same_desktop = !desktop_key.is_empty() && folder_key == desktop_key;
            let same_parent = candidate
                .path
                .parent()
                .is_some_and(|parent| folded(parent) == folder_key);
            if same_desktop || same_parent {
                return Some(CleanupSkipReason::AlreadyInDestination);
            }
        }
        ResolvedCleanupTarget::Space { .. } => {
            if !is_shortcut_file(&candidate.path) && candidate.already_linked_in_target {
                return Some(CleanupSkipReason::AlreadyLinked);
            }
        }
        ResolvedCleanupTarget::RecycleBin | ResolvedCleanupTarget::Blocked(_) => {}
    }
    None
}

/// One file's planned or skipped outcome in a [`DryRunReport`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DryRunDisposition {
    Planned(PlannedCleanupAction),
    Skipped(CleanupSkipReason),
}

/// One line item in a [`DryRunReport`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DryRunEntry {
    pub path: PathBuf,
    pub disposition: DryRunDisposition,
    pub line: String,
}

/// Preview and log summary produced without touching disk (ROADMAP F-85, D48).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DryRunReport {
    pub dry_run: bool,
    pub blocked: Option<CleanupBlockReason>,
    pub planned_count: usize,
    pub skipped_count: usize,
    pub total_bytes: u64,
    pub entries: Vec<DryRunEntry>,
}

impl DryRunReport {
    /// One-line summary suitable for notifications and log headers.
    pub fn summary(&self) -> String {
        let prefix = if self.dry_run { "Dry run: " } else { "" };
        if let Some(reason) = self.blocked {
            return format!("{prefix}cleanup blocked: {}", reason.describe());
        }
        format!(
            "{prefix}{} to clean, {} skipped",
            counted(self.planned_count, "file"),
            counted(self.skipped_count, "file")
        )
    }

    /// All per-file lines in deterministic plan order.
    pub fn lines(&self) -> Vec<String> {
        self.entries
            .iter()
            .map(|entry| entry.line.clone())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Command, FolderView, Point, Rect, Size, SpaceIcon, SpaceView};

    const DESKTOP: &str = r"C:\Users\Alex\Desktop";
    const NOW: u64 = 1_000 * SECS_PER_DAY;
    const BOUNDS: Rect = Rect::new(0, 0, 1920, 1040);

    fn candidate(name: &str, age_days: Option<u64>) -> CleanupCandidate {
        let ts = age_days.map(|days| NOW.saturating_sub(days * SECS_PER_DAY));
        CleanupCandidate {
            path: Path::new(DESKTOP).join(name),
            created: ts,
            modified: ts,
            size: Some(1024),
            is_folder: false,
            is_partial: false,
            is_claimed: false,
            already_linked_in_target: false,
        }
    }

    fn archive_config(trigger: SharedCleanupTrigger, older_than_days: u32) -> SharedCleanupConfig {
        SharedCleanupConfig {
            enabled: true,
            trigger,
            older_than_days,
            destination: Some(SharedCleanupDestination::Archive {
                folder: PathBuf::from(r"C:\Users\Alex\Documents\Desktop Archive"),
            }),
            include: Vec::new(),
            exclude: Vec::new(),
            dry_run: false,
        }
    }

    #[test]
    fn triggers_decide_when_cleanup_runs_and_minimum_age() {
        let unconfigured = SharedCleanupConfig::default();
        for invocation in [
            CleanupInvocation::Logon,
            CleanupInvocation::AgeTick,
            CleanupInvocation::Verb,
        ] {
            assert!(!unconfigured.should_run(invocation));
        }

        let verb_only = archive_config(SharedCleanupTrigger::VerbOnly, 0);
        assert!(!verb_only.should_run(CleanupInvocation::Logon));
        assert!(!verb_only.should_run(CleanupInvocation::AgeTick));
        assert!(verb_only.should_run(CleanupInvocation::Verb));
        assert_eq!(verb_only.effective_min_age_days(CleanupInvocation::Verb), 0);

        let mut on_logon = archive_config(SharedCleanupTrigger::OnLogon, 0);
        assert!(on_logon.should_run(CleanupInvocation::Logon));
        assert!(!on_logon.should_run(CleanupInvocation::AgeTick));
        assert!(on_logon.should_run(CleanupInvocation::Verb));
        on_logon.enabled = false;
        assert!(!on_logon.should_run(CleanupInvocation::Logon));
        assert!(
            on_logon.should_run(CleanupInvocation::Verb),
            "explicit verb still works when destination is configured"
        );

        let age = archive_config(SharedCleanupTrigger::Age, 0);
        assert!(age.should_run(CleanupInvocation::Logon));
        assert!(age.should_run(CleanupInvocation::AgeTick));
        assert!(age.should_run(CleanupInvocation::Verb));
        assert_eq!(
            age.effective_min_age_days(CleanupInvocation::Logon),
            1,
            "Age trigger enforces at least 1 day"
        );
        assert_eq!(age.effective_min_age_days(CleanupInvocation::AgeTick), 1);

        let age_week = archive_config(SharedCleanupTrigger::Age, 7);
        assert_eq!(
            age_week.effective_min_age_days(CleanupInvocation::AgeTick),
            7
        );
    }

    #[test]
    fn recycle_bin_destination_is_strictly_policy_gated() {
        let desktop = Desktop::new();
        let dest = SharedCleanupDestination::RecycleBin;

        let blocked = resolve_cleanup_target(Some(&dest), &desktop, false, |_| true);
        assert_eq!(
            blocked,
            ResolvedCleanupTarget::Blocked(CleanupBlockReason::RecycleBinDisallowed)
        );

        let allowed = resolve_cleanup_target(Some(&dest), &desktop, true, |_| true);
        assert_eq!(allowed, ResolvedCleanupTarget::RecycleBin);

        // Plan under disallowed policy yields zero actions and marks every candidate blocked.
        let cfg = SharedCleanupConfig {
            enabled: true,
            trigger: SharedCleanupTrigger::OnLogon,
            destination: Some(dest),
            dry_run: true,
            ..SharedCleanupConfig::default()
        };
        let files = [candidate("notes.txt", Some(10))];
        let plan = SharedCleanupPlan::build(
            &cfg,
            &blocked,
            Path::new(DESKTOP),
            &files,
            CleanupInvocation::Logon,
            NOW,
        );
        assert!(plan.actions.is_empty());
        assert_eq!(plan.blocked, Some(CleanupBlockReason::RecycleBinDisallowed));
        assert_eq!(plan.skipped.len(), 1);
        assert_eq!(
            plan.skipped[0].reason,
            CleanupSkipReason::Blocked(CleanupBlockReason::RecycleBinDisallowed)
        );

        let report = plan.to_dry_run_report();
        assert!(report.summary().contains("AllowCleanupRecycleBin"));
        assert_eq!(report.planned_count, 0);
        assert_eq!(report.skipped_count, 1);

        // Once policy allows Recycle Bin, files plan as Recycle (never permanent delete).
        let allowed_plan = SharedCleanupPlan::build(
            &cfg,
            &allowed,
            Path::new(DESKTOP),
            &files,
            CleanupInvocation::Logon,
            NOW,
        );
        assert_eq!(
            allowed_plan.actions,
            [PlannedCleanupAction::Recycle {
                path: Path::new(DESKTOP).join("notes.txt"),
            }]
        );
        assert_eq!(allowed_plan.actions[0].kind_label(), "recycle");
    }

    #[test]
    fn age_threshold_uses_freshest_timestamp_and_strictly_exceeds_days() {
        let cfg = archive_config(SharedCleanupTrigger::Age, 7);
        let target = ResolvedCleanupTarget::Archive {
            folder: PathBuf::from(r"C:\Archive"),
        };

        // Strictly older than 7 days (7 days + 1 second) matches.
        let mut just_over = candidate("over.txt", None);
        just_over.created = Some(NOW - 7 * SECS_PER_DAY - 1);
        just_over.modified = just_over.created;

        // Exactly 7 days old does NOT exceed 7 days.
        let exact = candidate("exact.txt", Some(7));

        // Old modified date copied to desktop today (created today) is too new.
        let mut copied_old = candidate("copied.pdf", None);
        copied_old.created = Some(NOW - 3600);
        copied_old.modified = Some(NOW - 30 * SECS_PER_DAY);

        // Created 10 days ago but edited 2 hours ago is too new.
        let mut edited = candidate("active.docx", None);
        edited.created = Some(NOW - 10 * SECS_PER_DAY);
        edited.modified = Some(NOW - 7200);

        // Unknown timestamp is never swept when an age limit applies.
        let unknown = candidate("mystery.dat", None);

        let plan = SharedCleanupPlan::build(
            &cfg,
            &target,
            Path::new(DESKTOP),
            &[exact, just_over, copied_old, edited, unknown],
            CleanupInvocation::AgeTick,
            NOW,
        );
        assert_eq!(plan.actions.len(), 1);
        assert_eq!(
            plan.actions[0].source(),
            Path::new(DESKTOP).join("over.txt")
        );
        assert_eq!(plan.skipped.len(), 4);
        assert!(plan.skipped.iter().any(|s| matches!(
            s.reason,
            CleanupSkipReason::TooNew {
                age_days: 7,
                required_days: 7
            }
        )));
        assert!(
            plan.skipped
                .iter()
                .any(|s| matches!(s.reason, CleanupSkipReason::UnknownAge { required_days: 7 }))
        );
    }

    #[test]
    fn archive_space_and_lens_routing_respect_filters_exclusions_and_dedup() {
        let mut desktop = Desktop::new();
        assert!(
            desktop
                .apply(
                    Command::CreateSpace {
                        title: "Inbox".to_owned(),
                        at: Point::new(20, 20),
                        size: Size::new(240, 160),
                        locked: false,
                        icon: SpaceIcon::None,
                        view: SpaceView::default(),
                    },
                    BOUNDS,
                )
                .is_applied()
        );
        let space_id = desktop.spaces()[0].id;
        assert!(
            desktop
                .apply(
                    Command::CreateLens {
                        title: "Archive Lens".to_owned(),
                        at: Point::new(280, 20),
                        size: Size::new(240, 160),
                        folder: FolderView {
                            path: PathBuf::from(r"C:\Archive"),
                            ..FolderView::default()
                        },
                        locked: false,
                        view: SpaceView::default(),
                    },
                    BOUNDS,
                )
                .is_applied()
        );
        let lens_id = desktop.spaces()[1].id;

        // Space target: moves .lnk, links plain files, skips already-linked.
        let space_target = resolve_cleanup_target(
            Some(&SharedCleanupDestination::Space { space: space_id }),
            &desktop,
            false,
            |_| true,
        );
        assert!(matches!(space_target, ResolvedCleanupTarget::Space { .. }));

        let mut already_linked = candidate("dup.txt", Some(3));
        already_linked.already_linked_in_target = true;
        let mut folder = candidate("MyFolder", Some(3));
        folder.is_folder = true;
        let mut partial = candidate("big.zip.crdownload", Some(3));
        partial.is_partial = true;
        let mut claimed = candidate("inspace.lnk", Some(3));
        claimed.is_claimed = true;

        let mut cfg = SharedCleanupConfig {
            enabled: true,
            trigger: SharedCleanupTrigger::OnLogon,
            destination: Some(SharedCleanupDestination::Space { space: space_id }),
            include: vec!["*.txt".into(), "*.lnk".into()],
            exclude: vec!["keep*".into()],
            dry_run: true,
            ..SharedCleanupConfig::default()
        };

        let candidates = vec![
            candidate("App.lnk", Some(1)),
            candidate("notes.txt", Some(1)),
            candidate("NOTES.TXT", Some(1)), // duplicate case-folded path
            candidate("keep.txt", Some(1)),
            candidate("photo.png", Some(1)),
            already_linked,
            folder,
            partial,
            claimed,
        ];
        let plan = SharedCleanupPlan::build(
            &cfg,
            &space_target,
            Path::new(DESKTOP),
            &candidates,
            CleanupInvocation::Logon,
            NOW,
        );
        assert_eq!(
            plan.actions,
            [
                PlannedCleanupAction::MoveShortcutToSpace {
                    from: Path::new(DESKTOP).join("App.lnk"),
                    space: space_id,
                },
                PlannedCleanupAction::LinkInSpace {
                    from: Path::new(DESKTOP).join("notes.txt"),
                    space: space_id,
                },
            ]
        );
        assert_eq!(plan.total_bytes, 2048);
        assert_eq!(plan.skipped.len(), 6);

        let report = plan.to_dry_run_report();
        assert_eq!(
            report.summary(),
            "Dry run: 2 files to clean, 6 files skipped"
        );
        assert_eq!(report.lines().len(), 8);
        assert!(report.lines()[0].starts_with("[plan] move shortcut to space"));
        assert!(report.lines()[1].starts_with("[plan] create shortcut in space"));

        // Lens target moves files into the lens's folder.
        cfg.include.clear();
        cfg.exclude.clear();
        let lens_target = resolve_cleanup_target(
            Some(&SharedCleanupDestination::Space { space: lens_id }),
            &desktop,
            false,
            |_| true,
        );
        assert!(matches!(lens_target, ResolvedCleanupTarget::Lens { .. }));
        let lens_plan = SharedCleanupPlan::build(
            &cfg,
            &lens_target,
            Path::new(DESKTOP),
            &[candidate("report.pdf", Some(2))],
            CleanupInvocation::Verb,
            NOW,
        );
        assert_eq!(
            lens_plan.actions,
            [PlannedCleanupAction::MoveToLens {
                from: Path::new(DESKTOP).join("report.pdf"),
                space: lens_id,
                to: PathBuf::from(r"C:\Archive\report.pdf"),
            }]
        );

        // Destination pointing at the Desktop itself skips files cleanly.
        let same_as_desktop = ResolvedCleanupTarget::Archive {
            folder: PathBuf::from(r"c:/users/alex/desktop/"),
        };
        let self_plan = SharedCleanupPlan::build(
            &cfg,
            &same_as_desktop,
            Path::new(DESKTOP),
            &[candidate("report.pdf", Some(2))],
            CleanupInvocation::Verb,
            NOW,
        );
        assert!(self_plan.actions.is_empty());
        assert_eq!(
            self_plan.skipped[0].reason,
            CleanupSkipReason::AlreadyInDestination
        );
    }

    #[test]
    fn resolve_target_handles_missing_spaces_disallowed_folders_and_unknown_variants() {
        let mut desktop = Desktop::new();
        assert!(
            desktop
                .apply(
                    Command::CreateLens {
                        title: "StoreLens".to_owned(),
                        at: Point::new(0, 0),
                        size: Size::new(200, 140),
                        folder: FolderView {
                            path: PathBuf::from(r"C:\Forbidden"),
                            ..FolderView::default()
                        },
                        locked: false,
                        view: SpaceView::default(),
                    },
                    BOUNDS,
                )
                .is_applied()
        );
        let lens_id = desktop.spaces()[0].id;

        assert_eq!(
            resolve_cleanup_target(None, &desktop, true, |_| true),
            ResolvedCleanupTarget::Blocked(CleanupBlockReason::NotConfigured)
        );
        assert_eq!(
            resolve_cleanup_target(
                Some(&SharedCleanupDestination::Space { space: SpaceId(99) }),
                &desktop,
                true,
                |_| true,
            ),
            ResolvedCleanupTarget::Blocked(CleanupBlockReason::SpaceNotFound(SpaceId(99)))
        );
        assert_eq!(
            resolve_cleanup_target(
                Some(&SharedCleanupDestination::Space { space: lens_id }),
                &desktop,
                true,
                |_| false,
            ),
            ResolvedCleanupTarget::Blocked(CleanupBlockReason::LensUnavailable(lens_id))
        );
        assert_eq!(
            resolve_cleanup_target(
                Some(&SharedCleanupDestination::Archive {
                    folder: PathBuf::from(r"C:\Forbidden"),
                }),
                &desktop,
                true,
                |_| false,
            ),
            ResolvedCleanupTarget::Blocked(CleanupBlockReason::ArchiveUnavailable)
        );
        assert_eq!(
            resolve_cleanup_target(
                Some(&SharedCleanupDestination::Unknown),
                &desktop,
                true,
                |_| true,
            ),
            ResolvedCleanupTarget::Blocked(CleanupBlockReason::UnknownDestination)
        );
    }

    #[test]
    fn clamping_caps_age_paths_patterns_and_drops_zero_space_id() {
        let overlong = format!(r"  C:\{}  ", "a".repeat(MAX_CLEANUP_PATH_CHARS + 50));
        let clamped = SharedCleanupConfig {
            enabled: true,
            trigger: SharedCleanupTrigger::Age,
            older_than_days: u32::MAX,
            destination: Some(SharedCleanupDestination::Archive {
                folder: PathBuf::from(overlong),
            }),
            include: vec!["".into(), "  *.pdf ".into(), "*.pdf".into()],
            exclude: vec!["*.lnk".into()],
            dry_run: false,
        }
        .clamped();

        assert_eq!(clamped.older_than_days, MAX_CLEANUP_AGE_DAYS);
        assert_eq!(clamped.include, ["*.pdf"]);
        assert_eq!(clamped.exclude, ["*.lnk"]);
        let Some(SharedCleanupDestination::Archive { folder }) = clamped.destination else {
            panic!("expected archive destination");
        };
        assert_eq!(
            folder.to_string_lossy().chars().count(),
            MAX_CLEANUP_PATH_CHARS
        );

        let zero_space = SharedCleanupConfig {
            destination: Some(SharedCleanupDestination::Space { space: SpaceId(0) }),
            ..SharedCleanupConfig::default()
        }
        .clamped();
        assert_eq!(zero_space.destination, None);
    }
}
