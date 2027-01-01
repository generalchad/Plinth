//! Pure layout template types shared across `plinth-core`, `plinth-config`,
//! and `plinth-app` (ROADMAP F-84, D48).

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::id::{PageId, SpaceId};
use crate::snapshot::MAX_SNAPSHOT_SPACES;

/// Maximum length of a persisted template source identifier in characters.
pub const MAX_TEMPLATE_SOURCE_CHARS: usize = 1024;

/// How a deployed layout template manages its spaces (ROADMAP F-84, D48).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LayoutTemplateMode {
    /// Template spaces cannot be moved, resized, deleted, renamed, or
    /// re-pointed; their contents are owned by the template.
    Locked,
    /// Users may arrange template spaces; the template owns their existence
    /// and contents.
    Flexible,
    /// Applied once as a seed, then fully editable by the user.
    #[default]
    Unlocked,
}

/// Maps one template `SpaceId` to the local `SpaceId` allocated on the user's
/// desktop so revision updates never collide with user spaces.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TemplateSpaceLink {
    pub template: SpaceId,
    pub local: SpaceId,
}

/// Maps one template `PageId` to the local `PageId` allocated on the user's
/// desktop.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TemplatePageLink {
    pub template: PageId,
    pub local: PageId,
}

/// Bookkeeping saved with `Config` after applying a layout template so
/// subsequent startups and revision bumps reconcile cleanly without touching
/// the user's own spaces. Never stores policy enforcement flags: active locks
/// come solely from the live policy or session template mode.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AppliedTemplate {
    /// Normalized source identifier (policy template path or verb file path).
    pub source: String,
    /// Template revision last applied.
    pub revision: u64,
    /// Mapping from template space IDs to local desktop space IDs.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub spaces: Vec<TemplateSpaceLink>,
    /// Mapping from template page IDs to local desktop page IDs.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pages: Vec<TemplatePageLink>,
    /// Number of leading `consolidate_rules` installed by this template.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub rule_count: usize,
}

fn is_zero(value: &usize) -> bool {
    *value == 0
}

impl AppliedTemplate {
    /// Sanitizes untrusted or hand-edited bookkeeping: caps source length,
    /// drops zero or duplicate space/page links, and caps counts.
    pub fn clamped(self) -> Self {
        let mut seen_tpl_spaces = HashSet::new();
        let mut seen_local_spaces = HashSet::new();
        let spaces = self
            .spaces
            .into_iter()
            .filter(|link| {
                link.template.0 != 0
                    && link.local.0 != 0
                    && seen_tpl_spaces.insert(link.template)
                    && seen_local_spaces.insert(link.local)
            })
            .take(MAX_SNAPSHOT_SPACES)
            .collect();

        let mut seen_tpl_pages = HashSet::new();
        let mut seen_local_pages = HashSet::new();
        let pages = self
            .pages
            .into_iter()
            .filter(|link| {
                link.template.0 != 0
                    && link.local.0 != 0
                    && seen_tpl_pages.insert(link.template)
                    && seen_local_pages.insert(link.local)
            })
            .take(MAX_SNAPSHOT_SPACES)
            .collect();

        Self {
            source: self
                .source
                .trim()
                .chars()
                .take(MAX_TEMPLATE_SOURCE_CHARS)
                .collect(),
            revision: self.revision,
            spaces,
            pages,
            rule_count: self
                .rule_count
                .min(crate::consolidate::MAX_CONSOLIDATE_RULES),
        }
    }

    /// Looks up the local `SpaceId` previously assigned to `template_id`.
    pub fn local_space(&self, template_id: SpaceId) -> Option<SpaceId> {
        self.spaces
            .iter()
            .find(|link| link.template == template_id)
            .map(|link| link.local)
    }

    /// Looks up the local `PageId` previously assigned to `template_id`.
    pub fn local_page(&self, template_id: PageId) -> Option<PageId> {
        self.pages
            .iter()
            .find(|link| link.template == template_id)
            .map(|link| link.local)
    }

    /// All local space IDs linked to this template.
    pub fn local_space_ids(&self) -> Vec<SpaceId> {
        self.spaces.iter().map(|link| link.local).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn applied_template_clamps_source_duplicates_and_zeros() {
        let applied = AppliedTemplate {
            source: format!("  {}  ", "a".repeat(MAX_TEMPLATE_SOURCE_CHARS + 50)),
            revision: 3,
            spaces: vec![
                TemplateSpaceLink {
                    template: SpaceId(0),
                    local: SpaceId(1),
                },
                TemplateSpaceLink {
                    template: SpaceId(1),
                    local: SpaceId(10),
                },
                TemplateSpaceLink {
                    template: SpaceId(1),
                    local: SpaceId(11),
                },
                TemplateSpaceLink {
                    template: SpaceId(2),
                    local: SpaceId(10),
                },
            ],
            pages: vec![
                TemplatePageLink {
                    template: PageId(1),
                    local: PageId(5),
                },
                TemplatePageLink {
                    template: PageId(1),
                    local: PageId(6),
                },
            ],
            rule_count: 999,
        }
        .clamped();

        assert_eq!(applied.source.chars().count(), MAX_TEMPLATE_SOURCE_CHARS);
        assert_eq!(applied.spaces.len(), 1);
        assert_eq!(applied.local_space(SpaceId(1)), Some(SpaceId(10)));
        assert_eq!(applied.local_space_ids(), [SpaceId(10)]);
        assert_eq!(applied.pages.len(), 1);
        assert_eq!(applied.local_page(PageId(1)), Some(PageId(5)));
        assert_eq!(
            applied.rule_count,
            crate::consolidate::MAX_CONSOLIDATE_RULES
        );
    }
}
