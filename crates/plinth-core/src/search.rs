//! Global search index across all spaces, tabs, folded spaces, and loaded
//! lens items (ROADMAP F-87).

use crate::desktop::Desktop;
use crate::id::{ItemId, SpaceId};

/// One searchable item snapshot indexed from a `Desktop`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchEntry {
    pub space_id: SpaceId,
    pub space_title: String,
    pub item_id: ItemId,
    pub label: String,
}

/// A ranked match from `GlobalSearchIndex::search`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchMatch {
    pub entry: SearchEntry,
    /// Lower rank is stronger: 0 exact, 1 prefix, 2 word boundary,
    /// 3 substring, 4 space-title match.
    pub rank: u8,
}

/// Case-insensitive ranked search index over every item currently held by a
/// `Desktop`.
#[derive(Debug, Clone, Default)]
pub struct GlobalSearchIndex {
    entries: Vec<SearchEntry>,
}

impl GlobalSearchIndex {
    /// Builds an index from every space in `desktop`, including inactive tabs,
    /// folded spaces, and loaded lens items.
    pub fn from_desktop(desktop: &Desktop) -> Self {
        Self::from_desktop_filtered(desktop, |_| true)
    }

    /// Builds an index over spaces accepted by `include_space`, allowing
    /// Privacy-masked spaces to be excluded from global search results.
    pub fn from_desktop_filtered(
        desktop: &Desktop,
        include_space: impl Fn(SpaceId) -> bool,
    ) -> Self {
        let mut entries = Vec::new();
        for space in desktop.spaces() {
            if !include_space(space.id) {
                continue;
            }
            let space_title = space.title().to_owned();
            for item in space.items() {
                entries.push(SearchEntry {
                    space_id: space.id,
                    space_title: space_title.clone(),
                    item_id: item.id,
                    label: item.label.clone(),
                });
            }
        }
        Self { entries }
    }

    /// Returns up to `limit` matches for `query`, ordered from strongest rank
    /// to weakest with deterministic alphabetical and ID tie-breaking.
    pub fn search(&self, query: &str, limit: usize) -> Vec<SearchMatch> {
        if limit == 0 {
            return Vec::new();
        }
        let needle = query.trim().to_lowercase();
        let mut matches: Vec<(u8, String, String, SearchEntry)> = self
            .entries
            .iter()
            .filter_map(|entry| {
                let label_lower = entry.label.to_lowercase();
                let space_lower = entry.space_title.to_lowercase();
                let rank = if needle.is_empty() {
                    0
                } else {
                    rank_match(&label_lower, &space_lower, &needle)?
                };
                Some((rank, label_lower, space_lower, entry.clone()))
            })
            .collect();
        matches.sort_by(|a, b| {
            a.0.cmp(&b.0)
                .then_with(|| a.1.cmp(&b.1))
                .then_with(|| a.2.cmp(&b.2))
                .then_with(|| a.3.space_id.0.cmp(&b.3.space_id.0))
                .then_with(|| a.3.item_id.0.cmp(&b.3.item_id.0))
        });
        matches.truncate(limit);
        matches
            .into_iter()
            .map(|(rank, _, _, entry)| SearchMatch { entry, rank })
            .collect()
    }
}

/// Computes match rank (lower is better): exact > prefix > word boundary >
/// substring > space title match.
fn rank_match(label_lower: &str, space_lower: &str, needle: &str) -> Option<u8> {
    if label_lower == needle {
        Some(0)
    } else if label_lower.starts_with(needle) {
        Some(1)
    } else if contains_word_prefix(label_lower, needle) {
        Some(2)
    } else if label_lower.contains(needle) {
        Some(3)
    } else if space_lower.contains(needle) {
        Some(4)
    } else {
        None
    }
}

fn contains_word_prefix(text: &str, needle: &str) -> bool {
    let mut at_boundary = true;
    for (idx, ch) in text.char_indices() {
        if at_boundary && text[idx..].starts_with(needle) {
            return true;
        }
        at_boundary = !ch.is_alphanumeric();
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::Rect;
    use crate::item::{Item, ItemFacts};

    fn add_item(desktop: &mut Desktop, space: SpaceId, id: u64, label: &str) {
        let mut item = Item::new(ItemId(id), format!("C:/{label}.lnk"), ItemFacts::default());
        item.label = label.to_owned();
        desktop.space_mut(space).unwrap().push_item(item);
    }

    #[test]
    fn ranks_exact_before_prefix_word_boundary_substring_and_space_title() {
        let mut desktop = Desktop::new();
        let s1 = desktop.add_space("Tools", Rect::new(0, 0, 200, 200));
        let s2 = desktop.add_space("Notes vault", Rect::new(220, 0, 200, 200));
        add_item(&mut desktop, s1, 1, "note");
        add_item(&mut desktop, s1, 2, "notepad");
        add_item(&mut desktop, s1, 3, "my note");
        add_item(&mut desktop, s1, 4, "denote");
        add_item(&mut desktop, s2, 5, "journal");

        let index = GlobalSearchIndex::from_desktop(&desktop);
        let results = index.search("NOTE", 10);
        let labels: Vec<&str> = results.iter().map(|m| m.entry.label.as_str()).collect();
        assert_eq!(
            labels,
            vec!["note", "notepad", "my note", "denote", "journal"]
        );
        let ranks: Vec<u8> = results.iter().map(|m| m.rank).collect();
        assert_eq!(ranks, vec![0, 1, 2, 3, 4]);
    }

    #[test]
    fn empty_query_and_limit_return_sorted_prefix() {
        let mut desktop = Desktop::new();
        let s1 = desktop.add_space("Work", Rect::new(0, 0, 200, 200));
        add_item(&mut desktop, s1, 1, "Zebra");
        add_item(&mut desktop, s1, 2, "Alpha");
        add_item(&mut desktop, s1, 3, "Middle");

        let index = GlobalSearchIndex::from_desktop(&desktop);
        let results = index.search("   ", 2);
        let labels: Vec<&str> = results.iter().map(|m| m.entry.label.as_str()).collect();
        assert_eq!(labels, vec!["Alpha", "Middle"]);
        assert!(index.search("Alpha", 0).is_empty());
    }

    #[test]
    fn filtered_index_excludes_masked_spaces() {
        let mut desktop = Desktop::new();
        let visible = desktop.add_space("Public", Rect::new(0, 0, 200, 200));
        let masked = desktop.add_space("Secret", Rect::new(220, 0, 200, 200));
        add_item(&mut desktop, visible, 1, "readme");
        add_item(&mut desktop, masked, 2, "passwords");

        let index = GlobalSearchIndex::from_desktop_filtered(&desktop, |id| id != masked);
        assert!(index.search("password", 10).is_empty());
        assert_eq!(index.search("read", 10).len(), 1);
    }
}
