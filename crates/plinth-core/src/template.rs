//! Pure layout template types shared across `plinth-core`, `plinth-config`,
//! and `plinth-app` (ROADMAP F-84, D48).

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::consolidate::{ConsolidateRule, MAX_CONSOLIDATE_RULES, RuleAction, clamp_rules};
use crate::desktop::Desktop;
use crate::id::{GroupId, ItemId, PageId, SpaceId};
use crate::page::Page;
use crate::shared_cleanup::{SharedCleanupConfig, SharedCleanupDestination};
use crate::snapshot::{LayoutSnapshot, MAX_SNAPSHOT_SPACES};
use crate::space::Space;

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

/// Options controlling how [`reconcile_template_layout`] merges template spaces
/// into an existing desktop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReconcileOptions {
    pub mode: LayoutTemplateMode,
    /// True for an explicit `--verb apply-layout`, which updates linked spaces
    /// even when `mode` is `Unlocked` rather than skipping already-seeded ones.
    pub explicit_apply: bool,
}

/// Pure reconciliation plan produced by [`reconcile_template_layout`], ready
/// to apply via `Command::RestoreSpaces` and `Command::RestorePages`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReconciledTemplate {
    /// Payload for `Command::RestoreSpaces` touching only template spaces
    /// (never user-owned spaces).
    pub restore_spaces: Vec<(SpaceId, Option<(usize, Space)>)>,
    /// Payload for `Command::RestorePages` when the template defines pages.
    pub restore_pages: Option<Vec<Page>>,
    /// Local space IDs dropped because a newer template revision removed them.
    pub removed_spaces: Vec<SpaceId>,
    /// Updated bookkeeping to persist on `Config::applied_template`.
    pub applied: AppliedTemplate,
    /// Mapping from template `SpaceId` to local `SpaceId` for rule remapping.
    pub space_id_map: HashMap<SpaceId, SpaceId>,
}

/// Reconciles an expanded template `layout` against `desktop` without ever
/// touching the user's own spaces or reusing deleted session IDs (ROADMAP F-84,
/// D48).
///
/// - In `Locked` mode: template spaces are overwritten in place, missing ones
///   are recreated, and spaces dropped in a newer revision are removed.
/// - In `Flexible` mode: template spaces keep the user's arrangement (`rect`,
///   `home_rect`, `monitor`, `page`, `pinned`, `folded`, `user_sized`,
///   `locked`, `tab`, `title_height`) while taking the template's updated
///   contents (`source`, `items`, `title`, `icon`, `view`, `look`, `tabs`,
///   `privacy`, `exclude_capture`, `never_hide`, `fold`, `animations`).
/// - In `Unlocked` mode: automatic reconciliation seeds only newly introduced
///   template spaces and never overwrites or resurrects user-owned ones; an
///   explicit `apply-layout` verb updates linked spaces cleanly.
pub fn reconcile_template_layout(
    desktop: &Desktop,
    template_layout: &LayoutSnapshot,
    previous: Option<&AppliedTemplate>,
    source: &str,
    revision: u64,
    options: ReconcileOptions,
) -> ReconciledTemplate {
    let same_source = previous.is_some_and(|prev| prev.source.eq_ignore_ascii_case(source));
    let previous_local_spaces: HashSet<SpaceId> = previous
        .map(|prev| prev.local_space_ids().into_iter().collect())
        .unwrap_or_default();

    let (restore_pages, page_links, page_id_map) = reconcile_pages(
        desktop,
        &template_layout.pages,
        previous,
        same_source,
        options,
    );

    let mut next_group = desktop.next_group_id_raw();
    let mut group_id_map: HashMap<GroupId, GroupId> = HashMap::new();
    for space in &template_layout.spaces {
        if let Some(tab) = space.tab {
            group_id_map.entry(tab.group).or_insert_with(|| {
                let id = GroupId(next_group);
                next_group += 1;
                id
            });
        }
    }

    let mut next_space = desktop.next_space_id().0;
    let mut next_item = desktop.next_item_id().0;
    let mut next_index = desktop.spaces().len();

    let mut restore_spaces = Vec::new();
    let mut retained_local = HashSet::new();
    let mut space_links = Vec::new();
    let mut space_id_map = HashMap::new();

    for tpl_space in &template_layout.spaces {
        let prev_local = if same_source {
            previous.and_then(|prev| prev.local_space(tpl_space.id))
        } else {
            None
        };
        let existing = prev_local.and_then(|id| {
            desktop
                .spaces()
                .iter()
                .enumerate()
                .find(|(_, space)| space.id == id)
        });

        if let Some((existing_index, current)) = existing {
            let local_id = current.id;
            retained_local.insert(local_id);
            space_links.push(TemplateSpaceLink {
                template: tpl_space.id,
                local: local_id,
            });
            space_id_map.insert(tpl_space.id, local_id);

            if options.mode == LayoutTemplateMode::Unlocked && !options.explicit_apply {
                continue;
            }
            let mut next = tpl_space.undo_snapshot();
            next.id = local_id;
            if options.mode == LayoutTemplateMode::Flexible {
                next.rect = current.rect;
                next.home_rect = current.home_rect;
                next.monitor = current.monitor.clone();
                next.page = current.page;
                next.pinned = current.pinned;
                next.folded = current.folded;
                next.user_sized = current.user_sized;
                next.locked = current.locked;
                next.tab = current.tab;
                next.title_height = current.title_height;
            } else {
                remap_page_and_group(&mut next, &page_id_map, &group_id_map);
            }
            assign_fresh_item_ids(&mut next, &mut next_item);
            restore_spaces.push((local_id, Some((existing_index, next))));
            continue;
        }

        if let Some(deleted_local) = prev_local
            && options.mode == LayoutTemplateMode::Unlocked
            && !options.explicit_apply
        {
            // Keep the historical link so future Unlocked revisions do not
            // resurrect a space the user intentionally deleted.
            space_links.push(TemplateSpaceLink {
                template: tpl_space.id,
                local: deleted_local,
            });
            continue;
        }

        let local_id = SpaceId(next_space);
        next_space += 1;
        let mut created = tpl_space.undo_snapshot();
        created.id = local_id;
        remap_page_and_group(&mut created, &page_id_map, &group_id_map);
        assign_fresh_item_ids(&mut created, &mut next_item);
        restore_spaces.push((local_id, Some((next_index, created))));
        next_index += 1;
        retained_local.insert(local_id);
        space_links.push(TemplateSpaceLink {
            template: tpl_space.id,
            local: local_id,
        });
        space_id_map.insert(tpl_space.id, local_id);
    }

    let mut removed_spaces = Vec::new();
    if options.mode != LayoutTemplateMode::Unlocked {
        for space in desktop.spaces() {
            if previous_local_spaces.contains(&space.id) && !retained_local.contains(&space.id) {
                restore_spaces.push((space.id, None));
                removed_spaces.push(space.id);
            }
        }
    }

    let applied = AppliedTemplate {
        source: source.to_owned(),
        revision,
        spaces: space_links,
        pages: page_links,
        rule_count: 0,
    }
    .clamped();

    ReconciledTemplate {
        restore_spaces,
        restore_pages,
        removed_spaces,
        applied,
        space_id_map,
    }
}

/// Replaces the leading `previous_rule_count` template rules in `existing_rules`
/// with `template_rules` remapped via `space_id_map`, preserving all user rules
/// after them. Returns `(merged_rules, installed_template_rule_count)`.
pub fn merge_template_rules(
    existing_rules: &[ConsolidateRule],
    previous_rule_count: usize,
    template_rules: &[ConsolidateRule],
    space_id_map: &HashMap<SpaceId, SpaceId>,
) -> (Vec<ConsolidateRule>, usize) {
    let remapped: Vec<ConsolidateRule> = template_rules
        .iter()
        .filter_map(|rule| {
            let action = match &rule.action {
                RuleAction::MoveTo { space } => RuleAction::MoveTo {
                    space: *space_id_map.get(space)?,
                },
                RuleAction::NewSpace { title } => RuleAction::NewSpace {
                    title: title.clone(),
                },
                RuleAction::Ignore => RuleAction::Ignore,
            };
            Some(ConsolidateRule {
                condition: rule.condition.clone(),
                action,
            })
        })
        .take(MAX_CONSOLIDATE_RULES)
        .collect();
    let installed_count = remapped.len();
    let user_rules = &existing_rules[previous_rule_count.min(existing_rules.len())..];
    let mut merged = remapped;
    merged.extend(user_rules.iter().cloned());
    let merged = clamp_rules(merged);
    let installed = installed_count.min(merged.len());
    (merged, installed)
}

/// Remaps a layout template's [`SharedCleanupConfig`] through `space_id_map`
/// so a `Space` destination targets the local `SpaceId` created on this user's
/// desktop (dropping to `None` if that template space was removed).
pub fn remap_shared_cleanup(
    cleanup: &SharedCleanupConfig,
    space_id_map: &HashMap<SpaceId, SpaceId>,
) -> SharedCleanupConfig {
    let mut remapped = cleanup.clone().clamped();
    remapped.destination = match remapped.destination {
        Some(SharedCleanupDestination::Space { space }) => space_id_map
            .get(&space)
            .copied()
            .map(|local| SharedCleanupDestination::Space { space: local }),
        other => other,
    };
    remapped
}

fn reconcile_pages(
    desktop: &Desktop,
    template_pages: &[Page],
    previous: Option<&AppliedTemplate>,
    same_source: bool,
    options: ReconcileOptions,
) -> (
    Option<Vec<Page>>,
    Vec<TemplatePageLink>,
    HashMap<PageId, PageId>,
) {
    if template_pages.is_empty() {
        let kept_links = if same_source {
            previous.map(|prev| prev.pages.clone()).unwrap_or_default()
        } else {
            Vec::new()
        };
        return (None, kept_links, HashMap::new());
    }

    let mut next_page_id = desktop.next_page_id_raw();
    let mut merged: Vec<Page> = desktop.pages().to_vec();
    let mut links = Vec::new();
    let mut map = HashMap::new();

    for tpl_page in template_pages {
        let prev_local = if same_source {
            previous.and_then(|prev| prev.local_page(tpl_page.id))
        } else {
            None
        };
        if let Some(local_id) = prev_local
            && let Some(existing) = merged.iter_mut().find(|page| page.id == local_id)
        {
            if options.mode == LayoutTemplateMode::Locked || options.explicit_apply {
                existing.name = tpl_page.name.clone();
                existing.monitor = tpl_page.monitor.clone();
            }
            links.push(TemplatePageLink {
                template: tpl_page.id,
                local: local_id,
            });
            map.insert(tpl_page.id, local_id);
            continue;
        }
        let local_id = PageId(next_page_id);
        next_page_id += 1;
        let has_monitor_pages = merged.iter().any(|page| page.monitor == tpl_page.monitor);
        merged.push(Page {
            id: local_id,
            name: tpl_page.name.clone(),
            monitor: tpl_page.monitor.clone(),
            active: tpl_page.active && !has_monitor_pages,
        });
        links.push(TemplatePageLink {
            template: tpl_page.id,
            local: local_id,
        });
        map.insert(tpl_page.id, local_id);
    }

    (Some(merged), links, map)
}

fn remap_page_and_group(
    space: &mut Space,
    page_id_map: &HashMap<PageId, PageId>,
    group_id_map: &HashMap<GroupId, GroupId>,
) {
    if let Some(page) = space.page {
        space.page = page_id_map.get(&page).copied();
    }
    if let Some(tab) = &mut space.tab
        && let Some(&mapped) = group_id_map.get(&tab.group)
    {
        tab.group = mapped;
    }
}

fn assign_fresh_item_ids(space: &mut Space, next_item: &mut u64) {
    if space.is_lens() {
        space.items.clear();
        return;
    }
    for item in &mut space.items {
        item.id = ItemId(*next_item);
        *next_item += 1;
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

    fn make_space(id: u64, title: &str, rect: crate::Rect) -> Space {
        Space::new(SpaceId(id), title, rect)
    }

    fn make_lens(id: u64, title: &str, rect: crate::Rect, path: &str) -> Space {
        let mut space = Space::new(SpaceId(id), title, rect);
        space.source = crate::SpaceSource::Folder(crate::FolderView {
            path: std::path::PathBuf::from(path),
            ..crate::FolderView::default()
        });
        space
    }

    #[test]
    fn reconcile_preserves_user_spaces_and_honors_locked_flexible_and_unlocked_modes() {
        use crate::{Command, Point, Rect, Size, SpaceIcon, SpaceView};
        const BOUNDS: Rect = Rect::new(0, 0, 1920, 1040);

        let mut desktop = Desktop::new();
        assert!(
            desktop
                .apply(
                    Command::CreateSpace {
                        title: "My Personal".to_owned(),
                        at: Point::new(10, 10),
                        size: Size::new(220, 160),
                        locked: false,
                        icon: SpaceIcon::None,
                        view: SpaceView::default(),
                    },
                    BOUNDS,
                )
                .is_applied()
        );
        let user_id = desktop.spaces()[0].id;
        assert_eq!(user_id, SpaceId(1));

        // Revision 1 has template space ids 1 and 2 (colliding with user's SpaceId(1)!).
        let rev1 = LayoutSnapshot {
            spaces: vec![
                make_space(1, "Company Apps", Rect::new(300, 10, 320, 200)),
                make_lens(
                    2,
                    "Company Docs",
                    Rect::new(650, 10, 320, 200),
                    r"C:\Docs\v1",
                ),
            ],
            ..LayoutSnapshot::default()
        };

        // 1. Apply rev1 in Flexible mode.
        let plan1 = reconcile_template_layout(
            &desktop,
            &rev1,
            None,
            r"\\corp\share\team.plinth-layout.toml",
            1,
            ReconcileOptions {
                mode: LayoutTemplateMode::Flexible,
                explicit_apply: false,
            },
        );
        assert!(
            desktop
                .apply(
                    Command::RestoreSpaces {
                        spaces: plan1.restore_spaces.clone(),
                    },
                    BOUNDS,
                )
                .is_applied()
        );
        assert_eq!(desktop.spaces().len(), 3);
        assert_eq!(desktop.space(user_id).unwrap().title(), "My Personal");
        let local_apps = plan1.applied.local_space(SpaceId(1)).unwrap();
        let local_docs = plan1.applied.local_space(SpaceId(2)).unwrap();
        assert_ne!(local_apps, user_id, "never collides with user space");
        assert_ne!(local_docs, user_id);

        // User moves Company Docs and folds it (allowed in Flexible mode).
        desktop.set_template_locks(LayoutTemplateMode::Flexible, [local_apps, local_docs]);
        assert!(
            desktop
                .apply(
                    Command::SetSpaceRect {
                        id: local_docs,
                        rect: Rect::new(900, 400, 480, 320),
                    },
                    BOUNDS,
                )
                .is_applied()
        );
        assert!(
            desktop
                .apply(Command::ToggleFold { id: local_docs }, BOUNDS)
                .is_applied()
        );
        let moved_rect = desktop.space(local_docs).unwrap().rect();

        // 2. Revision 2 drops template space 1, updates lens 2's folder, and adds space 3.
        let rev2 = LayoutSnapshot {
            spaces: vec![
                make_lens(
                    2,
                    "Company Docs v2",
                    Rect::new(650, 10, 320, 200),
                    r"C:\Docs\v2",
                ),
                make_space(3, "HR Links", Rect::new(100, 400, 280, 180)),
            ],
            ..LayoutSnapshot::default()
        };
        desktop.clear_template_locks();
        let plan2 = reconcile_template_layout(
            &desktop,
            &rev2,
            Some(&plan1.applied),
            r"\\corp\share\team.plinth-layout.toml",
            2,
            ReconcileOptions {
                mode: LayoutTemplateMode::Flexible,
                explicit_apply: false,
            },
        );
        assert_eq!(plan2.removed_spaces, [local_apps]);
        assert!(
            desktop
                .apply(
                    Command::RestoreSpaces {
                        spaces: plan2.restore_spaces,
                    },
                    BOUNDS,
                )
                .is_applied()
        );
        assert!(desktop.space(user_id).is_some(), "user space preserved");
        assert!(
            desktop.space(local_apps).is_none(),
            "dropped template space removed"
        );
        let updated_docs = desktop.space(local_docs).unwrap();
        assert_eq!(updated_docs.title(), "Company Docs v2");
        assert_eq!(
            updated_docs.folder_view().unwrap().path,
            std::path::PathBuf::from(r"C:\Docs\v2")
        );
        assert_eq!(
            updated_docs.rect(),
            moved_rect,
            "Flexible preserves user's arrangement"
        );
        assert!(
            updated_docs.folded(),
            "Flexible preserves user's fold state"
        );
        let local_hr = plan2.applied.local_space(SpaceId(3)).unwrap();
        assert_eq!(desktop.space(local_hr).unwrap().title(), "HR Links");

        // 3. Revision 3 in Locked mode resets Company Docs rect to template geometry.
        let plan3 = reconcile_template_layout(
            &desktop,
            &rev2,
            Some(&plan2.applied),
            r"\\corp\share\team.plinth-layout.toml",
            3,
            ReconcileOptions {
                mode: LayoutTemplateMode::Locked,
                explicit_apply: false,
            },
        );
        assert!(
            desktop
                .apply(
                    Command::RestoreSpaces {
                        spaces: plan3.restore_spaces,
                    },
                    BOUNDS,
                )
                .is_applied()
        );
        assert_eq!(
            desktop.space(local_docs).unwrap().rect(),
            Rect::new(650, 10, 320, 200)
        );
        assert!(!desktop.space(local_docs).unwrap().folded());

        // 4. Unlocked automatic revision bump leaves existing spaces alone and
        // never resurrects a user-deleted seeded space.
        assert!(
            desktop
                .apply(Command::DeleteSpace { id: local_hr }, BOUNDS)
                .is_applied()
        );
        let plan4 = reconcile_template_layout(
            &desktop,
            &rev2,
            Some(&plan3.applied),
            r"\\corp\share\team.plinth-layout.toml",
            4,
            ReconcileOptions {
                mode: LayoutTemplateMode::Unlocked,
                explicit_apply: false,
            },
        );
        assert!(
            plan4.restore_spaces.is_empty(),
            "Unlocked auto update touches neither edited nor deleted spaces"
        );
    }

    #[test]
    fn template_locks_enforce_locked_and_flexible_modes_without_blocking_user_spaces() {
        use crate::{
            Command, CommandOutcome, FolderView, ItemFacts, Point, Rect, Size, SpaceIcon, SpaceView,
        };
        const BOUNDS: Rect = Rect::new(0, 0, 1920, 1040);

        let mut desktop = Desktop::new();
        assert!(
            desktop
                .apply(
                    Command::CreateSpace {
                        title: "User".to_owned(),
                        at: Point::new(16, 16),
                        size: Size::new(200, 160),
                        locked: false,
                        icon: SpaceIcon::None,
                        view: SpaceView::default(),
                    },
                    BOUNDS,
                )
                .is_applied()
        );
        assert!(
            desktop
                .apply(
                    Command::CreateSpace {
                        title: "Template Apps".to_owned(),
                        at: Point::new(260, 16),
                        size: Size::new(200, 160),
                        locked: false,
                        icon: SpaceIcon::None,
                        view: SpaceView::default(),
                    },
                    BOUNDS,
                )
                .is_applied()
        );
        assert!(
            desktop
                .apply(
                    Command::CreateLens {
                        title: "Template Docs".to_owned(),
                        at: Point::new(500, 16),
                        size: Size::new(200, 160),
                        folder: FolderView {
                            path: std::path::PathBuf::from(r"C:\Docs"),
                            ..FolderView::default()
                        },
                        locked: false,
                        view: SpaceView::default(),
                    },
                    BOUNDS,
                )
                .is_applied()
        );

        let user = desktop.spaces()[0].id;
        let tpl_space = desktop.spaces()[1].id;
        let tpl_lens = desktop.spaces()[2].id;
        assert!(
            desktop
                .apply(
                    Command::AddItem {
                        space: tpl_space,
                        path: std::path::PathBuf::from(r"C:\Apps\A.lnk"),
                        facts: ItemFacts::default(),
                    },
                    BOUNDS,
                )
                .is_applied()
        );
        let tpl_item = desktop.space(tpl_space).unwrap().items()[0].id;

        // Locked mode: template spaces refuse move, resize, rename, delete, re-point, and item edits.
        desktop.set_template_locks(LayoutTemplateMode::Locked, [tpl_space, tpl_lens]);
        assert_eq!(desktop.template_locked_spaces().len(), 2);
        assert_eq!(
            desktop.apply(
                Command::MoveSpace {
                    id: tpl_space,
                    delta: Point::new(40, 0),
                },
                BOUNDS,
            ),
            CommandOutcome::Rejected
        );
        assert_eq!(
            desktop.apply(Command::DeleteSpace { id: tpl_space }, BOUNDS),
            CommandOutcome::Rejected
        );
        assert_eq!(
            desktop.apply(
                Command::RenameSpace {
                    id: tpl_space,
                    title: "Hacked".to_owned(),
                },
                BOUNDS,
            ),
            CommandOutcome::Rejected
        );
        assert_eq!(
            desktop.apply(
                Command::SetLensFolder {
                    id: tpl_lens,
                    path: std::path::PathBuf::from(r"C:\Other"),
                    title: "Other".to_owned(),
                },
                BOUNDS,
            ),
            CommandOutcome::Rejected
        );
        assert_eq!(
            desktop.apply(Command::RemoveItem { id: tpl_item }, BOUNDS),
            CommandOutcome::Rejected
        );
        // User's own space remains completely editable!
        assert!(
            desktop
                .apply(
                    Command::MoveSpace {
                        id: user,
                        delta: Point::new(40, 0),
                    },
                    BOUNDS,
                )
                .is_applied()
        );
        // SnapAll leaves Locked template space anchored at its exact rect.
        let before_snap = desktop.space(tpl_space).unwrap().rect();
        assert!(desktop.apply(Command::SnapAll, BOUNDS).is_applied());
        assert_eq!(desktop.space(tpl_space).unwrap().rect(), before_snap);

        // Flexible mode: user can move template space, but still cannot delete,
        // re-point lens, or add/remove/move items in template space.
        desktop.set_template_locks(LayoutTemplateMode::Flexible, [tpl_space, tpl_lens]);
        assert!(
            desktop
                .apply(
                    Command::MoveSpace {
                        id: tpl_space,
                        delta: Point::new(40, 0),
                    },
                    BOUNDS,
                )
                .is_applied()
        );
        assert_eq!(
            desktop.apply(Command::DeleteSpace { id: tpl_space }, BOUNDS),
            CommandOutcome::Rejected
        );
        assert_eq!(
            desktop.apply(
                Command::SetLensFolder {
                    id: tpl_lens,
                    path: std::path::PathBuf::from(r"C:\Other"),
                    title: "Other".to_owned(),
                },
                BOUNDS,
            ),
            CommandOutcome::Rejected
        );
        assert_eq!(
            desktop.apply(
                Command::AddItem {
                    space: tpl_space,
                    path: std::path::PathBuf::from(r"C:\Apps\B.lnk"),
                    facts: ItemFacts::default(),
                },
                BOUNDS,
            ),
            CommandOutcome::Rejected
        );
        assert_eq!(
            desktop.apply(Command::RemoveItem { id: tpl_item }, BOUNDS),
            CommandOutcome::Rejected
        );

        // Clearing template locks restores full editability.
        desktop.clear_template_locks();
        assert!(
            desktop
                .apply(Command::DeleteSpace { id: tpl_space }, BOUNDS)
                .is_applied()
        );
    }

    #[test]
    fn merge_template_rules_remaps_space_ids_and_keeps_user_rules() {
        use crate::consolidate::RuleCondition;
        let existing = vec![
            ConsolidateRule {
                condition: RuleCondition::Extension {
                    extensions: vec!["old".to_owned()],
                },
                action: RuleAction::MoveTo { space: SpaceId(9) },
            },
            ConsolidateRule {
                condition: RuleCondition::Extension {
                    extensions: vec!["txt".to_owned()],
                },
                action: RuleAction::Ignore,
            },
        ];
        let incoming = vec![
            ConsolidateRule {
                condition: RuleCondition::Extension {
                    extensions: vec!["pdf".to_owned()],
                },
                action: RuleAction::MoveTo { space: SpaceId(1) },
            },
            ConsolidateRule {
                condition: RuleCondition::Extension {
                    extensions: vec!["zip".to_owned()],
                },
                action: RuleAction::MoveTo { space: SpaceId(99) },
            },
        ];
        let map = HashMap::from([(SpaceId(1), SpaceId(10))]);
        let (merged, installed) = merge_template_rules(&existing, 1, &incoming, &map);
        assert_eq!(installed, 1);
        assert_eq!(merged.len(), 2);
        assert_eq!(merged[0].action, RuleAction::MoveTo { space: SpaceId(10) });
        assert_eq!(merged[1].action, RuleAction::Ignore);
    }

    #[test]
    fn remap_shared_cleanup_remaps_space_target_and_leaves_archive_or_recycle_bin() {
        let map = HashMap::from([(SpaceId(2), SpaceId(14))]);
        let space_cfg = SharedCleanupConfig {
            enabled: true,
            destination: Some(SharedCleanupDestination::Space { space: SpaceId(2) }),
            ..SharedCleanupConfig::default()
        };
        assert_eq!(
            remap_shared_cleanup(&space_cfg, &map).destination,
            Some(SharedCleanupDestination::Space { space: SpaceId(14) })
        );

        let missing_cfg = SharedCleanupConfig {
            enabled: true,
            destination: Some(SharedCleanupDestination::Space { space: SpaceId(99) }),
            ..SharedCleanupConfig::default()
        };
        assert_eq!(remap_shared_cleanup(&missing_cfg, &map).destination, None);

        let recycle_cfg = SharedCleanupConfig {
            enabled: true,
            destination: Some(SharedCleanupDestination::RecycleBin),
            ..SharedCleanupConfig::default()
        };
        assert_eq!(
            remap_shared_cleanup(&recycle_cfg, &map).destination,
            Some(SharedCleanupDestination::RecycleBin)
        );
    }
}
