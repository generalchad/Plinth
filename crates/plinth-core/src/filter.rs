//! In-memory case-insensitive label filtering and display-index projection.

use std::ops::Range;
use std::sync::Arc;

pub(crate) const NOT_SHOWN: u32 = u32::MAX;

/// Pre-processed case-insensitive substring query for matching displayed item
/// labels without per-item heap allocations on ASCII names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilterQuery {
    ascii_lower: Option<Vec<u8>>,
    lower: String,
}

impl FilterQuery {
    /// Builds a query from the user's raw filter text.
    pub fn new(raw: &str) -> Self {
        let lower = raw.to_lowercase();
        let ascii_lower = raw
            .is_ascii()
            .then(|| raw.bytes().map(|b| b.to_ascii_lowercase()).collect());
        Self { ascii_lower, lower }
    }

    /// Whether the query is empty and matches every item.
    pub fn is_empty(&self) -> bool {
        self.lower.is_empty()
    }

    /// Whether `label` contains this query, ignoring case.
    pub fn matches(&self, label: &str) -> bool {
        if self.lower.is_empty() {
            return true;
        }
        if let Some(needle) = &self.ascii_lower
            && label.is_ascii()
        {
            let hay = label.as_bytes();
            return hay.len() >= needle.len()
                && hay.windows(needle.len()).any(|w| {
                    w.iter()
                        .zip(needle)
                        .all(|(a, b)| a.to_ascii_lowercase() == *b)
                });
        }
        label.to_lowercase().contains(&self.lower)
    }
}

/// Bidirectional mapping between compact display positions and stored item
/// indices for an active inline filter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilterProjection {
    total: usize,
    range: Range<usize>,
    // Unfiltered pages use stored order directly. Other pages borrow the
    // two directions of the existing filter or grouping as one unit.
    index: Option<Arc<DisplayIndex>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct DisplayIndex {
    order: Vec<u32>,
    positions: Vec<u32>,
}

impl FilterProjection {
    /// Builds a projection over `0..item_count` keeping indices where `keep(i)`
    /// returns `true`, preserving stored order.
    pub fn from_matches(item_count: usize, mut keep: impl FnMut(usize) -> bool) -> Self {
        let mut order = Vec::new();
        let mut positions = vec![NOT_SHOWN; item_count];
        for (index, slot) in positions.iter_mut().enumerate() {
            if keep(index) {
                *slot = order.len() as u32;
                order.push(index as u32);
            }
        }
        Self::indexed(order, positions)
    }

    /// Builds a projection over `0..item_count` from an explicit sequence of
    /// stored item indices in display order, ignoring out-of-range or duplicate
    /// entries.
    pub fn from_indices(item_count: usize, indices: impl IntoIterator<Item = usize>) -> Self {
        let mut order = Vec::new();
        let mut positions = vec![NOT_SHOWN; item_count];
        for index in indices {
            if let Some(slot) = positions.get_mut(index)
                && *slot == NOT_SHOWN
            {
                *slot = order.len() as u32;
                order.push(index as u32);
            }
        }
        Self::indexed(order, positions)
    }

    pub(crate) fn indexed(order: Vec<u32>, positions: Vec<u32>) -> Self {
        Self {
            total: positions.len(),
            range: 0..order.len(),
            index: Some(Arc::new(DisplayIndex { order, positions })),
        }
    }

    pub(crate) fn all(total: usize) -> Self {
        Self {
            total,
            range: 0..total,
            index: None,
        }
    }

    /// A window in display order. Both directions stay relative to the page.
    pub(crate) fn window(&self, range: Range<usize>) -> Self {
        let len = self.matched_count();
        let start = range.start.min(len);
        let end = range.end.clamp(start, len);
        Self {
            total: self.total,
            range: self.range.start + start..self.range.start + end,
            index: self.index.clone(),
        }
    }

    /// Number of matched items shown in display order.
    pub fn matched_count(&self) -> usize {
        self.range.len()
    }

    /// Total number of stored items before filtering.
    pub fn total(&self) -> usize {
        self.total
    }

    /// Whether zero items matched the active filter.
    pub fn is_empty(&self) -> bool {
        self.range.is_empty()
    }

    /// Stored item index at compact display `position`, if in range.
    pub fn item_at(&self, position: usize) -> Option<usize> {
        let absolute = self.range.clone().nth(position)?;
        match &self.index {
            Some(index) => index.order.get(absolute).map(|&item| item as usize),
            None => Some(absolute),
        }
    }

    /// Compact display position of stored item `item`, or `None` if filtered out.
    pub fn position_of(&self, item: usize) -> Option<usize> {
        let absolute = match &self.index {
            Some(index) => *index.positions.get(item)? as usize,
            None => item,
        };
        self.range
            .contains(&absolute)
            .then(|| absolute - self.range.start)
    }

    /// Whether stored item `item` matched the filter.
    pub fn contains(&self, item: usize) -> bool {
        self.position_of(item).is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_query_matches_everything() {
        let query = FilterQuery::new("");
        assert!(query.is_empty());
        assert!(query.matches("Report.pdf"));
        assert!(query.matches(""));
    }

    #[test]
    fn query_matches_ascii_and_unicode_case_insensitively() {
        let ascii = FilterQuery::new("ReAd");
        assert!(!ascii.is_empty());
        assert!(ascii.matches("README.md"));
        assert!(ascii.matches("my_readme_v2.txt"));
        assert!(!ascii.matches("notes.txt"));
        assert!(ascii.matches("Café_readme"));

        let unicode = FilterQuery::new("CAFÉ");
        assert!(unicode.matches("Menu (café).pdf"));
        assert!(!unicode.matches("Menu.pdf"));
    }

    #[test]
    fn projection_maps_bidirectional_indices() {
        let labels = ["alpha.txt", "Beta.png", "gamma.pdf", "alphabet.md"];
        let query = FilterQuery::new("alp");
        let proj = FilterProjection::from_matches(labels.len(), |i| query.matches(labels[i]));

        assert_eq!(proj.total(), 4);
        assert_eq!(proj.matched_count(), 2);
        assert!(!proj.is_empty());
        assert_eq!(proj.item_at(0), Some(0));
        assert_eq!(proj.item_at(1), Some(3));
        assert_eq!(proj.item_at(2), None);
        assert_eq!(proj.position_of(0), Some(0));
        assert_eq!(proj.position_of(1), None);
        assert_eq!(proj.position_of(2), None);
        assert_eq!(proj.position_of(3), Some(1));
        assert!(proj.contains(0));
        assert!(!proj.contains(1));
        assert!(proj.contains(3));
    }

    #[test]
    fn zero_match_projection_reports_empty() {
        let proj = FilterProjection::from_matches(3, |_| false);
        assert!(proj.is_empty());
        assert_eq!(proj.matched_count(), 0);
        assert_eq!(proj.total(), 3);
        assert_eq!(proj.item_at(0), None);
        assert_eq!(proj.position_of(0), None);
    }

    #[test]
    fn pages_share_the_index_and_rebase_both_directions() {
        let base = FilterProjection::from_indices(50_000, [400, 5, 17, 2, 7]);
        let page = base.window(1..5).window(1..3);
        assert!(Arc::ptr_eq(
            base.index.as_ref().unwrap(),
            page.index.as_ref().unwrap()
        ));
        for (position, item) in [17, 2].into_iter().enumerate() {
            assert_eq!(page.item_at(position), Some(item));
            assert_eq!(page.position_of(item), Some(position));
        }
        assert_eq!(page.total(), 50_000);
        assert_eq!(page.item_at(2), None);
        assert_eq!(page.position_of(5), None);
        assert_eq!(page.position_of(7), None);
        assert_eq!(page.position_of(9), None);
        assert!(page.window(3..5).is_empty());
        let tail = FilterProjection::all(50_000).window(49_999..50_005);
        assert!(tail.index.is_none());
        assert_eq!(tail.position_of(49_999), Some(0));
        assert_eq!(tail.item_at(1), None);
    }

    #[test]
    fn from_indices_skips_duplicates_and_out_of_range() {
        let proj = FilterProjection::from_indices(5, [3, 1, 3, 99]);
        assert_eq!(proj.matched_count(), 2);
        assert_eq!(proj.total(), 5);
        assert_eq!(proj.item_at(0), Some(3));
        assert_eq!(proj.item_at(1), Some(1));
        assert_eq!(proj.position_of(3), Some(0));
        assert_eq!(proj.position_of(1), Some(1));
        assert_eq!(proj.position_of(2), None);
    }
}
