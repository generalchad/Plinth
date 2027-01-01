//! Workplace layout templates (ROADMAP F-84, D48): `.plinth-layout.toml` pack
//! files sharing [`LayoutSnapshot`]'s layout schema (without a managed-store
//! manifest), known-folder path tokens (`{Documents}`, `{Downloads}`,
//! `{OneDrive}`, `%USERPROFILE%`, and standard user folders), enforcement modes
//! (`Locked`, `Flexible`, `Unlocked`), and read-only cached fallback loading.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use plinth_core::consolidate::{ConsolidateRule, RuleAction, clamp_rules, known_rules};
use plinth_core::lenient::known_or_default;
use plinth_core::{
    Desktop, LayoutSnapshot, LayoutTemplateMode, SharedCleanupConfig, SharedCleanupDestination,
    SpaceId, Theme,
};
use serde::{Deserialize, Serialize};

use crate::error::ConfigError;
use crate::pack::{self, Listed, PackHeader, PackKind};

/// The layout-template pack format this build writes.
pub const FORMAT: u32 = 1;

/// Maximum length of any lens or item path inside an untrusted layout template.
pub const MAX_TEMPLATE_PATH_CHARS: usize = 1024;

/// When a policy-deployed layout template applies automatically (ROADMAP F-84).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LayoutApplyWhen {
    /// Apply only on first run (when no saved profile exists yet).
    FirstRun,
    /// Apply on first run and whenever the template's `revision` or source
    /// changes (the default).
    #[default]
    RevisionChange,
    /// Re-apply on every Plinth start (honoring `mode`; `Unlocked` still only
    /// seeds once per revision).
    EveryStart,
}

/// Per-user known folder locations supplied by the platform layer so
/// `plinth-config` expands and tokenizes template paths purely without OS IO.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct KnownFolders {
    pub documents: Option<PathBuf>,
    pub downloads: Option<PathBuf>,
    pub onedrive: Option<PathBuf>,
    pub user_profile: Option<PathBuf>,
    pub desktop: Option<PathBuf>,
    pub pictures: Option<PathBuf>,
    pub music: Option<PathBuf>,
    pub videos: Option<PathBuf>,
}

/// Why a template path could not be expanded safely.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PathExpandError {
    Empty,
    TooLong,
    InvalidCharacters,
    Traversal,
    UnresolvedToken(&'static str),
    NotAbsolute,
}

/// Paths dropped while expanding an untrusted template against [`KnownFolders`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExpandReport {
    pub dropped_lenses: Vec<(SpaceId, PathBuf, PathExpandError)>,
    pub dropped_items: usize,
    pub dropped_cleanup_archive: Option<(PathBuf, PathExpandError)>,
}

impl KnownFolders {
    fn tokens(&self) -> [(&'static str, Option<&Path>); 8] {
        [
            ("{Documents}", self.documents.as_deref()),
            ("{Downloads}", self.downloads.as_deref()),
            ("{OneDrive}", self.onedrive.as_deref()),
            ("%USERPROFILE%", self.user_profile.as_deref()),
            ("{Desktop}", self.desktop.as_deref()),
            ("{Pictures}", self.pictures.as_deref()),
            ("{Music}", self.music.as_deref()),
            ("{Videos}", self.videos.as_deref()),
        ]
    }

    /// Expands a known-folder token at the start of `raw` (case-insensitive)
    /// or validates an already-absolute local/UNC path. Rejects path traversal
    /// (`..`), nested roots, relative paths, control characters, unknown
    /// tokens, and overlong paths.
    pub fn expand_path(&self, raw: &Path) -> Result<PathBuf, PathExpandError> {
        let text = raw
            .to_str()
            .ok_or(PathExpandError::InvalidCharacters)?
            .trim();
        if text.is_empty() {
            return Err(PathExpandError::Empty);
        }
        if text.chars().count() > MAX_TEMPLATE_PATH_CHARS {
            return Err(PathExpandError::TooLong);
        }
        if text.chars().any(|ch| ch == '\0' || ch.is_control()) {
            return Err(PathExpandError::InvalidCharacters);
        }

        for (token, resolved) in self.tokens() {
            let Some(rest) = strip_leading_token(text, token) else {
                continue;
            };
            let root = resolved
                .filter(|path| !path.as_os_str().is_empty())
                .ok_or(PathExpandError::UnresolvedToken(token))?;
            return join_safe_relative(root, rest);
        }

        validate_absolute_path(text)
    }

    /// Rewrites `path` to start with the longest matching known-folder token
    /// (so `{Documents}` wins over `%USERPROFILE%`), leaving paths outside
    /// known folders untouched.
    pub fn tokenize_path(&self, path: &Path) -> PathBuf {
        let Some(raw) = path.to_str() else {
            return path.to_path_buf();
        };
        let normalized_input = normalize_slashes(raw);
        let input_trimmed = normalized_input.trim_end_matches('\\');

        let mut candidates: Vec<(&'static str, String)> = self
            .tokens()
            .into_iter()
            .filter_map(|(token, root)| {
                let root_str = root?.to_str()?.trim();
                if root_str.is_empty() {
                    return None;
                }
                let normalized = normalize_slashes(root_str);
                let trimmed = normalized.trim_end_matches('\\').to_owned();
                (!trimmed.is_empty()).then_some((token, trimmed))
            })
            .collect();
        // Longest root first so specific folders (`{Documents}`, `{OneDrive}`)
        // beat `%USERPROFILE%`.
        candidates.sort_by_key(|(_, root)| std::cmp::Reverse(root.len()));

        for (token, root) in candidates {
            if input_trimmed.eq_ignore_ascii_case(&root) {
                return PathBuf::from(token);
            }
            if input_trimmed.len() > root.len()
                && input_trimmed
                    .get(..root.len())
                    .is_some_and(|head| head.eq_ignore_ascii_case(&root))
                && input_trimmed.as_bytes().get(root.len()) == Some(&b'\\')
            {
                let suffix = &input_trimmed[root.len() + 1..];
                return PathBuf::from(format!("{token}\\{suffix}"));
            }
        }
        path.to_path_buf()
    }
}

/// Strips `token` from the start of `text` (case-insensitive) only when `text`
/// ends right after `token` or continues with `\` or `/`.
fn strip_leading_token<'a>(text: &'a str, token: &str) -> Option<&'a str> {
    let head = text.get(..token.len())?;
    if !head.eq_ignore_ascii_case(token) {
        return None;
    }
    let tail = &text[token.len()..];
    if tail.is_empty() {
        return Some("");
    }
    let first = tail.as_bytes()[0];
    if first == b'\\' || first == b'/' {
        Some(&tail[1..])
    } else {
        None
    }
}

/// Joins a sanitized relative suffix onto `root`, rejecting `..`, nested
/// roots/UNC prefixes, drive-letter colons, or leading separators.
fn join_safe_relative(root: &Path, rest: &str) -> Result<PathBuf, PathExpandError> {
    if rest.is_empty() {
        return Ok(root.to_path_buf());
    }
    if rest.starts_with('\\') || rest.starts_with('/') {
        return Err(PathExpandError::Traversal);
    }
    let mut out = root.to_path_buf();
    for segment in rest.split(['\\', '/']) {
        if segment.is_empty() || segment == "." {
            continue;
        }
        if segment == ".." || segment.contains(':') {
            return Err(PathExpandError::Traversal);
        }
        out.push(segment);
    }
    Ok(out)
}

/// Validates a non-tokenized absolute local (`C:\...`) or UNC (`\\server\share\...`)
/// path, rejecting relative paths, device namespaces (`\\?\`, `\\.\`), and `..`.
fn validate_absolute_path(text: &str) -> Result<PathBuf, PathExpandError> {
    let normalized = normalize_slashes(text);
    if normalized.starts_with(r"\\?\") || normalized.starts_with(r"\\.\") {
        return Err(PathExpandError::InvalidCharacters);
    }
    let is_unc = normalized.starts_with(r"\\") && !normalized.starts_with(r"\\\");
    let is_drive = normalized.len() >= 3
        && normalized.as_bytes()[0].is_ascii_alphabetic()
        && normalized.as_bytes()[1] == b':'
        && normalized.as_bytes()[2] == b'\\';
    if !is_unc && !is_drive {
        return Err(PathExpandError::NotAbsolute);
    }
    let body = if is_unc {
        let rest = &normalized[2..];
        let mut parts = rest.split('\\').filter(|part| !part.is_empty());
        let server = parts.next().ok_or(PathExpandError::NotAbsolute)?;
        let share = parts.next().ok_or(PathExpandError::NotAbsolute)?;
        if server == "." || server == ".." || share == "." || share == ".." {
            return Err(PathExpandError::Traversal);
        }
        rest
    } else {
        &normalized[3..]
    };
    for segment in body.split('\\') {
        if segment == ".." {
            return Err(PathExpandError::Traversal);
        }
    }
    Ok(PathBuf::from(normalized))
}

fn normalize_slashes(text: &str) -> String {
    text.replace('/', "\\")
}

/// A workplace layout template pack (`.plinth-layout.toml`, ROADMAP F-84, D48).
///
/// Shares [`LayoutSnapshot`]'s schema with snapshots (`F-20`) without a
/// managed-store manifest, adding `revision`, `mode`, `apply`, optional global
/// `theme`, and optional `consolidate_rules`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LayoutTemplateFile {
    #[serde(flatten)]
    pub header: PackHeader,
    /// Monotonic revision bumped by administrators to roll out updates.
    pub revision: u64,
    /// Default enforcement mode (`Locked`, `Flexible`, or `Unlocked`). A
    /// `LayoutTemplateMode` workplace policy overrides this when set.
    #[serde(deserialize_with = "known_or_default")]
    pub mode: LayoutTemplateMode,
    /// When a policy-deployed template applies automatically.
    #[serde(deserialize_with = "known_or_default")]
    pub apply: LayoutApplyWhen,
    /// Optional global theme deployed with the template.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub theme: Option<Theme>,
    /// Shared spaces, lenses, pages, and grid (no store manifest).
    pub layout: LayoutSnapshot,
    /// Optional desktop auto-consolidate rules targeting template spaces.
    #[serde(
        default,
        deserialize_with = "known_rules",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub consolidate_rules: Vec<ConsolidateRule>,
    /// Optional shared-device desktop cleanup configuration deployed with this
    /// template (ROADMAP F-85, D48). Archive paths support known-folder tokens.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shared_cleanup: Option<SharedCleanupConfig>,
}

impl Default for LayoutTemplateFile {
    fn default() -> Self {
        Self {
            header: PackHeader {
                format: FORMAT,
                name: String::new(),
                author: None,
            },
            revision: 1,
            mode: LayoutTemplateMode::Unlocked,
            apply: LayoutApplyWhen::RevisionChange,
            theme: None,
            layout: LayoutSnapshot::default(),
            consolidate_rules: Vec::new(),
            shared_cleanup: None,
        }
    }
}

impl LayoutTemplateFile {
    /// Exports `desktop`, `theme`, and `rules` into a portable layout template:
    /// lens roots and external item paths are rewritten with [`KnownFolders`]
    /// tokens, while live lens items and local managed-store items (identified
    /// by `is_stored`) are stripped because templates carry no store manifest.
    pub fn from_desktop(
        name: impl Into<String>,
        desktop: &Desktop,
        theme: Option<Theme>,
        rules: Vec<ConsolidateRule>,
        known: &KnownFolders,
        is_stored: impl Fn(&Path) -> bool,
    ) -> Self {
        let mut layout = LayoutSnapshot::from_desktop(desktop);
        layout.rewrite_paths(
            |_, path| Some(known.tokenize_path(path)),
            |_, path| (!is_stored(path)).then(|| known.tokenize_path(path)),
        );
        Self {
            header: PackHeader {
                format: FORMAT,
                name: name.into(),
                author: None,
            },
            revision: 1,
            mode: LayoutTemplateMode::Unlocked,
            apply: LayoutApplyWhen::RevisionChange,
            theme: theme.map(Theme::clamped),
            layout: layout.clamped(),
            consolidate_rules: clamp_rules(rules),
            shared_cleanup: None,
        }
    }

    /// Attaches `cleanup` to this template, rewriting any `Archive` path using
    /// [`KnownFolders`] tokens so exported templates stay portable across users.
    pub fn with_shared_cleanup(
        mut self,
        cleanup: SharedCleanupConfig,
        known: &KnownFolders,
    ) -> Self {
        let mut cleanup = cleanup.clamped();
        if let Some(SharedCleanupDestination::Archive { folder }) = cleanup.destination {
            cleanup.destination = Some(SharedCleanupDestination::Archive {
                folder: known.tokenize_path(&folder),
            });
        }
        self.shared_cleanup = Some(cleanup);
        self
    }

    /// Reads, validates, and clamps the layout template pack at `path`. Files
    /// over `PackKind::Layout.max_bytes()` are refused before parsing; a newer
    /// `format` warns and still loads.
    pub fn load(path: &Path) -> Result<Self, ConfigError> {
        let template: Self = pack::parse(path, PackKind::Layout)?;
        template.header.warn_if_newer(path, FORMAT);
        Ok(template.clamped())
    }

    /// Writes the template atomically at `path`, creating parent folders.
    pub fn save(&self, path: &Path) -> Result<(), ConfigError> {
        pack::save(self, path, PackKind::Layout)
    }

    /// Lists layout template files directly in `dir`, sorted by name.
    pub fn list(dir: &Path) -> Vec<Listed> {
        pack::list(dir, PackKind::Layout)
    }

    /// Resolves the effective enforcement mode: workplace policy wins when
    /// configured, otherwise the template's own `mode`.
    pub fn effective_mode(&self, policy_mode: Option<LayoutTemplateMode>) -> LayoutTemplateMode {
        policy_mode.unwrap_or(self.mode)
    }

    /// Returns a copy of this template with all known-folder tokens expanded
    /// against `known`. Lenses or items whose paths are hostile, unresolved,
    /// or non-absolute are dropped and recorded in [`ExpandReport`], and any
    /// `MoveTo` rule pointing at a dropped lens is removed.
    pub fn expand(&self, known: &KnownFolders) -> (Self, ExpandReport) {
        let mut expanded = self.clone();
        let mut report = ExpandReport::default();
        let mut dropped_spaces = HashSet::new();

        expanded.layout.rewrite_paths(
            |space_id, path| match known.expand_path(path) {
                Ok(resolved) => Some(resolved),
                Err(error) => {
                    dropped_spaces.insert(space_id);
                    report
                        .dropped_lenses
                        .push((space_id, path.to_path_buf(), error));
                    None
                }
            },
            |_, path| match known.expand_path(path) {
                Ok(resolved) => Some(resolved),
                Err(_) => {
                    report.dropped_items += 1;
                    None
                }
            },
        );

        if !dropped_spaces.is_empty() {
            expanded.consolidate_rules.retain(|rule| match rule.action {
                RuleAction::MoveTo { space } => !dropped_spaces.contains(&space),
                RuleAction::NewSpace { .. } | RuleAction::Ignore => true,
            });
        }
        if let Some(cleanup) = &mut expanded.shared_cleanup {
            match &cleanup.destination {
                Some(SharedCleanupDestination::Archive { folder }) => {
                    match known.expand_path(folder) {
                        Ok(resolved) => {
                            cleanup.destination =
                                Some(SharedCleanupDestination::Archive { folder: resolved });
                        }
                        Err(error) => {
                            report.dropped_cleanup_archive = Some((folder.clone(), error));
                            cleanup.destination = None;
                        }
                    }
                }
                Some(SharedCleanupDestination::Space { space })
                    if dropped_spaces.contains(space) =>
                {
                    cleanup.destination = None;
                }
                _ => {}
            }
        }
        (expanded, report)
    }

    fn clamped(self) -> Self {
        Self {
            header: self.header.clamped(),
            revision: self.revision,
            mode: self.mode,
            apply: self.apply,
            theme: self.theme.map(Theme::clamped),
            layout: self.layout.clamped(),
            consolidate_rules: clamp_rules(self.consolidate_rules),
            shared_cleanup: self.shared_cleanup.map(SharedCleanupConfig::clamped),
        }
    }
}

/// On-disk local cache entry storing the last good template loaded from a
/// read-only local or UNC path (ROADMAP F-84, D48).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct CachedLayoutTemplate {
    source: String,
    template: LayoutTemplateFile,
}

/// Outcome of loading a workplace layout template with cached fallback.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedLayoutTemplate {
    pub template: LayoutTemplateFile,
    /// True when `source_path` could not be loaded and the last good cached
    /// copy was returned instead.
    pub from_cache: bool,
}

/// Loads `source_path` read-only and updates `cache_path` atomically on
/// success. If `source_path` is unreachable, unreadable, oversized, or
/// corrupt, falls back to `cache_path` when it holds a last-good copy for the
/// same source path.
pub fn load_with_cache(
    source_path: &Path,
    cache_path: &Path,
) -> Result<LoadedLayoutTemplate, ConfigError> {
    match LayoutTemplateFile::load(source_path) {
        Ok(template) => {
            if let Err(error) = save_cached(source_path, &template, cache_path) {
                tracing::warn!(
                    %error,
                    cache = %cache_path.display(),
                    "could not update layout template cache"
                );
            }
            Ok(LoadedLayoutTemplate {
                template,
                from_cache: false,
            })
        }
        Err(error) => {
            if let Some(template) = load_cached(source_path, cache_path) {
                tracing::warn!(
                    %error,
                    source = %source_path.display(),
                    cache = %cache_path.display(),
                    "layout template unavailable; using last good cached copy"
                );
                return Ok(LoadedLayoutTemplate {
                    template,
                    from_cache: true,
                });
            }
            Err(error)
        }
    }
}

/// Saves `template` as the last good cached copy for `source_path`.
pub fn save_cached(
    source_path: &Path,
    template: &LayoutTemplateFile,
    cache_path: &Path,
) -> Result<(), ConfigError> {
    let entry = CachedLayoutTemplate {
        source: normalized_source_key(source_path),
        template: template.clone(),
    };
    pack::save(&entry, cache_path, PackKind::Layout)
}

/// Reads the last good cached copy from `cache_path` when it matches
/// `source_path` (case-insensitive) and parses cleanly within the pack cap.
pub fn load_cached(source_path: &Path, cache_path: &Path) -> Option<LayoutTemplateFile> {
    let entry: CachedLayoutTemplate = pack::parse(cache_path, PackKind::Layout).ok()?;
    let expected = normalized_source_key(source_path);
    if !entry.source.eq_ignore_ascii_case(&expected) {
        return None;
    }
    Some(entry.template.clamped())
}

/// Normalizes a source path string for case-insensitive cache and revision
/// matching.
pub fn normalized_source_key(path: &Path) -> String {
    normalize_slashes(path.to_string_lossy().trim())
}

#[cfg(test)]
mod tests {
    use plinth_core::consolidate::{RuleCondition, RuleEntry};
    use plinth_core::{
        Backdrop, Command, FolderView, ItemFacts, Point, Rect, Size, SpaceIcon, SpaceView,
    };

    use super::*;

    const BOUNDS: Rect = Rect::new(0, 0, 1920, 1040);

    fn sample_known() -> KnownFolders {
        KnownFolders {
            documents: Some(PathBuf::from(r"C:\Users\Alice\Documents")),
            downloads: Some(PathBuf::from(r"C:\Users\Alice\Downloads")),
            onedrive: Some(PathBuf::from(r"C:\Users\Alice\OneDrive - Contoso")),
            user_profile: Some(PathBuf::from(r"C:\Users\Alice")),
            desktop: Some(PathBuf::from(r"C:\Users\Alice\Desktop")),
            pictures: Some(PathBuf::from(r"C:\Users\Alice\Pictures")),
            music: Some(PathBuf::from(r"C:\Users\Alice\Music")),
            videos: Some(PathBuf::from(r"C:\Users\Alice\Videos")),
        }
    }

    #[test]
    fn known_folder_tokens_expand_case_insensitively_and_preserve_subpaths() {
        let known = sample_known();
        assert_eq!(
            known.expand_path(Path::new("{Documents}")),
            Ok(PathBuf::from(r"C:\Users\Alice\Documents"))
        );
        assert_eq!(
            known.expand_path(Path::new(r"{documents}\Projects/2026")),
            Ok(PathBuf::from(r"C:\Users\Alice\Documents\Projects\2026"))
        );
        assert_eq!(
            known.expand_path(Path::new(r"{Downloads}\")),
            Ok(PathBuf::from(r"C:\Users\Alice\Downloads"))
        );
        assert_eq!(
            known.expand_path(Path::new(r"{OneDrive}\Shared\Specs")),
            Ok(PathBuf::from(
                r"C:\Users\Alice\OneDrive - Contoso\Shared\Specs"
            ))
        );
        assert_eq!(
            known.expand_path(Path::new(r"%userprofile%\Work\App.lnk")),
            Ok(PathBuf::from(r"C:\Users\Alice\Work\App.lnk"))
        );
        assert_eq!(
            known.expand_path(Path::new(r"\\corp\share\TeamDocs")),
            Ok(PathBuf::from(r"\\corp\share\TeamDocs"))
        );
        assert_eq!(
            known.expand_path(Path::new(r"C:\ProgramData\Company\Tools")),
            Ok(PathBuf::from(r"C:\ProgramData\Company\Tools"))
        );
    }

    #[test]
    fn hostile_and_unresolved_paths_are_rejected() {
        let mut known = sample_known();
        known.onedrive = None;

        assert_eq!(
            known.expand_path(Path::new("")),
            Err(PathExpandError::Empty)
        );
        assert_eq!(
            known.expand_path(Path::new(r"{Documents}\..\Secret")),
            Err(PathExpandError::Traversal)
        );
        assert_eq!(
            known.expand_path(Path::new("{Documents}/../../Windows/System32")),
            Err(PathExpandError::Traversal)
        );
        assert_eq!(
            known.expand_path(Path::new(r"{Documents}\C:\Windows")),
            Err(PathExpandError::Traversal)
        );
        assert_eq!(
            known.expand_path(Path::new(r"{Documents}\\evil\share")),
            Err(PathExpandError::Traversal)
        );
        assert_eq!(
            known.expand_path(Path::new(r"C:\Users\..\Windows")),
            Err(PathExpandError::Traversal)
        );
        assert_eq!(
            known.expand_path(Path::new(r"{OneDrive}\Specs")),
            Err(PathExpandError::UnresolvedToken("{OneDrive}"))
        );
        assert_eq!(
            known.expand_path(Path::new("{Documents}Evil")),
            Err(PathExpandError::NotAbsolute)
        );
        assert_eq!(
            known.expand_path(Path::new(r"{Unknown}\Sub")),
            Err(PathExpandError::NotAbsolute)
        );
        assert_eq!(
            known.expand_path(Path::new("%COMSPEC%")),
            Err(PathExpandError::NotAbsolute)
        );
        assert_eq!(
            known.expand_path(Path::new(r"relative\folder")),
            Err(PathExpandError::NotAbsolute)
        );
        assert_eq!(
            known.expand_path(Path::new(r"\\?\C:\Windows")),
            Err(PathExpandError::InvalidCharacters)
        );
        assert_eq!(
            known.expand_path(Path::new("C:\\ok\0evil")),
            Err(PathExpandError::InvalidCharacters)
        );
        let overlong = format!(r"C:\{}", "a".repeat(MAX_TEMPLATE_PATH_CHARS));
        assert_eq!(
            known.expand_path(Path::new(&overlong)),
            Err(PathExpandError::TooLong)
        );
    }

    #[test]
    fn tokenize_prefers_most_specific_known_folder_and_respects_boundaries() {
        let mut known = sample_known();
        // Redirected Documents inside OneDrive: {Documents} is longer and wins.
        known.documents = Some(PathBuf::from(
            r"C:\Users\Alice\OneDrive - Contoso\Documents",
        ));

        assert_eq!(
            known.tokenize_path(Path::new(
                r"C:\Users\Alice\OneDrive - Contoso\Documents\Specs"
            )),
            PathBuf::from(r"{Documents}\Specs")
        );
        assert_eq!(
            known.tokenize_path(Path::new(r"C:\Users\Alice\OneDrive - Contoso\Shared")),
            PathBuf::from(r"{OneDrive}\Shared")
        );
        assert_eq!(
            known.tokenize_path(Path::new(r"c:\users\alice\downloads")),
            PathBuf::from("{Downloads}")
        );
        assert_eq!(
            known.tokenize_path(Path::new(r"C:\Users\Alice\Custom")),
            PathBuf::from(r"%USERPROFILE%\Custom")
        );
        // Must not match a sibling folder sharing a string prefix.
        assert_eq!(
            known.tokenize_path(Path::new(r"C:\Users\Alice2\Docs")),
            PathBuf::from(r"C:\Users\Alice2\Docs")
        );
        assert_eq!(
            known.tokenize_path(Path::new(r"\\corp\share\Team")),
            PathBuf::from(r"\\corp\share\Team")
        );
    }

    #[test]
    fn export_then_expand_strips_store_items_and_round_trips_tokens() {
        let dir = tempfile::tempdir().unwrap();
        let store_dir = dir.path().join("storage");
        let known = sample_known();

        let mut desktop = Desktop::new();
        assert!(
            desktop
                .apply(
                    Command::CreateSpace {
                        title: "Company Tools".to_owned(),
                        at: Point::new(16, 16),
                        size: Size::new(320, 200),
                        locked: false,
                        icon: SpaceIcon::None,
                        view: SpaceView::default(),
                    },
                    BOUNDS,
                )
                .is_applied()
        );
        let tools_id = desktop.spaces()[0].id;
        assert!(
            desktop
                .apply(
                    Command::AddItem {
                        space: tools_id,
                        path: store_dir.join("LocalOnly.lnk"),
                        facts: ItemFacts::default(),
                    },
                    BOUNDS,
                )
                .is_applied()
        );
        assert!(
            desktop
                .apply(
                    Command::AddItem {
                        space: tools_id,
                        path: PathBuf::from(r"C:\Users\Alice\Work\SharedTool.lnk"),
                        facts: ItemFacts::default(),
                    },
                    BOUNDS,
                )
                .is_applied()
        );
        assert!(
            desktop
                .apply(
                    Command::CreateLens {
                        title: "Documents".to_owned(),
                        at: Point::new(360, 16),
                        size: Size::new(320, 200),
                        folder: FolderView {
                            path: PathBuf::from(r"C:\Users\Alice\Documents\Projects"),
                            ..FolderView::default()
                        },
                        locked: false,
                        view: SpaceView::default(),
                    },
                    BOUNDS,
                )
                .is_applied()
        );

        let theme = Theme {
            backdrop: Backdrop::Solid,
            ..Theme::default()
        };
        let rules = vec![ConsolidateRule {
            condition: RuleCondition::Extension {
                extensions: vec!["pdf".to_owned()],
            },
            action: RuleAction::MoveTo { space: tools_id },
        }];

        let mut template = LayoutTemplateFile::from_desktop(
            "Standard Workstation",
            &desktop,
            Some(theme),
            rules,
            &known,
            |path| path.parent() == Some(store_dir.as_path()),
        );
        template.revision = 4;
        template.mode = LayoutTemplateMode::Flexible;
        template.apply = LayoutApplyWhen::EveryStart;

        let path = PackKind::Layout.with_extension(&dir.path().join("standard"));
        template.save(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(
            text.starts_with("format = 1\nname = \"Standard Workstation\"\n"),
            "{text}"
        );
        assert!(text.contains("{Documents}"), "{text}");
        assert!(text.contains("%USERPROFILE%"), "{text}");
        assert!(
            !text.contains("LocalOnly.lnk"),
            "store items stripped:\n{text}"
        );

        let loaded = LayoutTemplateFile::load(&path).unwrap();
        assert_eq!(loaded, template);
        assert_eq!(
            loaded.effective_mode(Some(LayoutTemplateMode::Locked)),
            LayoutTemplateMode::Locked
        );
        assert_eq!(loaded.effective_mode(None), LayoutTemplateMode::Flexible);

        // Expand for a different user (Bob).
        let bob = KnownFolders {
            documents: Some(PathBuf::from(r"D:\Profiles\Bob\Documents")),
            user_profile: Some(PathBuf::from(r"C:\Users\Bob")),
            ..KnownFolders::default()
        };
        let (expanded, report) = loaded.expand(&bob);
        assert!(report.dropped_lenses.is_empty());
        assert_eq!(report.dropped_items, 0);
        assert_eq!(
            expanded.layout.spaces[0].items()[0].path,
            PathBuf::from(r"C:\Users\Bob\Work\SharedTool.lnk")
        );
        assert_eq!(
            expanded.layout.spaces[1].folder_view().unwrap().path,
            PathBuf::from(r"D:\Profiles\Bob\Documents\Projects")
        );
        assert!(expanded.consolidate_rules[0].condition.matches(
            RuleEntry {
                name: "spec.pdf",
                created: None,
            },
            0
        ));
    }

    #[test]
    fn load_with_cache_falls_back_to_last_good_copy_only_for_matching_source() {
        let dir = tempfile::tempdir().unwrap();
        let source_a = dir.path().join("dept-a.plinth-layout.toml");
        let source_b = dir.path().join("dept-b.plinth-layout.toml");
        let cache = dir.path().join("layout-template.cache.toml");

        let mut tpl = LayoutTemplateFile {
            revision: 7,
            mode: LayoutTemplateMode::Locked,
            ..LayoutTemplateFile::default()
        };
        tpl.header.name = "Dept A".to_owned();
        tpl.save(&source_a).unwrap();

        // First load succeeds from source and populates cache.
        let fresh = load_with_cache(&source_a, &cache).unwrap();
        assert!(!fresh.from_cache);
        assert_eq!(fresh.template.revision, 7);
        assert!(cache.is_file());

        // Source goes offline (deleted or unreachable): returns cached copy.
        std::fs::remove_file(&source_a).unwrap();
        let fallback = load_with_cache(&source_a, &cache).unwrap();
        assert!(fallback.from_cache);
        assert_eq!(fallback.template.header.name, "Dept A");
        assert_eq!(fallback.template.revision, 7);

        // Corrupt source file also falls back to last good cached copy.
        std::fs::write(&source_a, "revision = \"corrupt\"\n").unwrap();
        let corrupt_fallback = load_with_cache(&source_a, &cache).unwrap();
        assert!(corrupt_fallback.from_cache);
        assert_eq!(corrupt_fallback.template.revision, 7);

        // A different missing source path must NOT silently reuse Dept A's cache.
        assert!(load_with_cache(&source_b, &cache).is_err());
    }
}
