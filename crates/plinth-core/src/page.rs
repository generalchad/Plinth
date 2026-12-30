//! Named desktop pages per monitor and space pinning (ROADMAP F-12, D40).
//!
//! Each monitor keeps its own ordered list of named pages (for example Work,
//! Gaming, Media). Exactly one page per monitor is active while that monitor
//! has pages. Stored items remain in the single shared store so switching
//! pages never moves files on disk.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::desktop::Desktop;
use crate::id::{PageId, SpaceId};
use crate::monitor::MonitorId;

/// Maximum length of a page name in characters.
pub const MAX_PAGE_NAME_CHARS: usize = 64;

/// Maximum number of pages retained for any single monitor.
pub const MAX_PAGES_PER_MONITOR: usize = 32;

/// Default name used when creating a monitor's initial page.
pub const DEFAULT_PAGE_NAME: &str = "Default";

fn is_false(value: &bool) -> bool {
    !*value
}

/// Filters control characters, trims surrounding whitespace, and caps a page
/// name to [`MAX_PAGE_NAME_CHARS`]. Returns `None` when nothing remains.
pub fn clamp_page_name(name: &str) -> Option<String> {
    let cleaned: String = name.chars().filter(|c| !c.is_control()).collect();
    let trimmed: String = cleaned.trim().chars().take(MAX_PAGE_NAME_CHARS).collect();
    (!trimmed.is_empty()).then_some(trimmed)
}

/// A named desktop layout page belonging to one monitor (ROADMAP F-12, D40).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Page {
    pub id: PageId,
    pub name: String,
    /// Monitor this page belongs to, or `None` when unassigned.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub monitor: Option<MonitorId>,
    /// Whether this page is currently active on its monitor.
    #[serde(default, skip_serializing_if = "is_false")]
    pub active: bool,
}

impl Page {
    /// Sanitizes an untrusted page record loaded from disk or a snapshot.
    /// Returns `None` when `id` is zero or the sanitized name is empty.
    pub fn clamped(self) -> Option<Self> {
        if self.id.0 == 0 {
            return None;
        }
        let name = clamp_page_name(&self.name)?;
        let monitor = self.monitor.and_then(MonitorId::clamped);
        Some(Self {
            id: self.id,
            name,
            monitor,
            active: self.active,
        })
    }
}

impl Desktop {
    /// All configured desktop pages across every monitor, in stored order.
    pub fn pages(&self) -> &[Page] {
        &self.pages
    }

    /// Looks up a desktop page by id.
    pub fn page(&self, id: PageId) -> Option<&Page> {
        self.pages.iter().find(|page| page.id == id)
    }

    /// The id the next new page gets: above every id present and every id
    /// handed out this session. A peek; `take_page_id` hands it out.
    pub fn next_page_id(&self) -> PageId {
        let present = self.pages.iter().map(|page| page.id.0).max().unwrap_or(0);
        PageId(present.max(self.page_high_water.0) + 1)
    }

    pub(crate) fn take_page_id(&mut self) -> PageId {
        let id = self.next_page_id();
        self.page_high_water.0 = id.0;
        id
    }

    /// The pages belonging to `monitor`, in stored order.
    pub fn pages_for_monitor(&self, monitor: Option<&MonitorId>) -> Vec<&Page> {
        self.pages
            .iter()
            .filter(|page| page.monitor.as_ref() == monitor)
            .collect()
    }

    /// The active page id on `monitor`, falling back to the first page for
    /// that monitor when none is marked active.
    pub fn active_page_for(&self, monitor: Option<&MonitorId>) -> Option<PageId> {
        let pages = self.pages_for_monitor(monitor);
        pages
            .iter()
            .find(|page| page.active)
            .or_else(|| pages.first())
            .map(|page| page.id)
    }

    /// The effective page id for space `id`: if its monitor has pages, returns
    /// the space's page when it names a page on that same monitor, otherwise
    /// the first page on that monitor. Returns `None` when the space is missing
    /// or its monitor has no pages.
    pub fn effective_page_of(&self, id: SpaceId) -> Option<PageId> {
        let space = self.space(id)?;
        let monitor = space.monitor.as_ref();
        let pages = self.pages_for_monitor(monitor);
        if pages.is_empty() {
            return None;
        }
        if let Some(page_id) = space.page
            && pages.iter().any(|page| page.id == page_id)
        {
            return Some(page_id);
        }
        pages.first().map(|page| page.id)
    }

    /// Whether space `id` belongs to the active page on its monitor (or is
    /// pinned across all pages, or its monitor has no pages). Returns `false`
    /// when `id` does not exist.
    pub fn is_space_on_active_page(&self, id: SpaceId) -> bool {
        let Some(space) = self.space(id) else {
            return false;
        };
        if space.pinned {
            return true;
        }
        let Some(active) = self.active_page_for(space.monitor.as_ref()) else {
            return true;
        };
        self.effective_page_of(id) == Some(active)
    }

    /// Returns the page `delta` steps from the active page on `monitor`,
    /// wrapping around. Returns `None` when fewer than two pages exist there.
    pub fn adjacent_page_for(&self, monitor: Option<&MonitorId>, delta: i32) -> Option<PageId> {
        let pages = self.pages_for_monitor(monitor);
        if pages.len() < 2 {
            return None;
        }
        let current = pages.iter().position(|page| page.active).unwrap_or(0) as isize;
        let len = pages.len() as isize;
        let next = (current + delta as isize).rem_euclid(len) as usize;
        Some(pages[next].id)
    }

    /// Sanitizes all pages loaded from disk or a snapshot:
    /// 1. Filters through [`Page::clamped`], drops duplicate ids, and caps
    ///    each monitor bucket to [`MAX_PAGES_PER_MONITOR`].
    /// 2. Ensures each monitor bucket present has exactly one active page.
    /// 3. Clears any space's page reference that does not name a page on that
    ///    space's monitor.
    pub fn repair_pages(&mut self) {
        let mut seen_ids = HashSet::new();
        let mut counts: HashMap<Option<MonitorId>, usize> = HashMap::new();
        let mut repaired = Vec::with_capacity(self.pages.len());
        for page in std::mem::take(&mut self.pages) {
            let Some(page) = page.clamped() else {
                continue;
            };
            if !seen_ids.insert(page.id) {
                continue;
            }
            let count = counts.entry(page.monitor.clone()).or_default();
            if *count >= MAX_PAGES_PER_MONITOR {
                continue;
            }
            *count += 1;
            repaired.push(page);
        }

        // Collect distinct monitor buckets in first-seen order.
        let mut monitors: Vec<Option<MonitorId>> = Vec::new();
        for page in &repaired {
            if !monitors.contains(&page.monitor) {
                monitors.push(page.monitor.clone());
            }
        }
        for monitor in monitors {
            let active_idx = repaired
                .iter()
                .position(|page| page.monitor == monitor && page.active)
                .or_else(|| repaired.iter().position(|page| page.monitor == monitor));
            for (index, page) in repaired.iter_mut().enumerate() {
                if page.monitor == monitor {
                    page.active = Some(index) == active_idx;
                }
            }
        }

        self.pages = repaired;

        for space in &mut self.spaces {
            if let Some(page_id) = space.page {
                let valid = self
                    .pages
                    .iter()
                    .any(|page| page.id == page_id && page.monitor == space.monitor);
                if !valid {
                    space.page = None;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::Rect;

    fn page(id: u64, name: &str, monitor: Option<&str>, active: bool) -> Page {
        Page {
            id: PageId(id),
            name: name.into(),
            monitor: monitor.map(MonitorId::new),
            active,
        }
    }

    #[test]
    fn clamp_page_name_filters_controls_trims_and_caps() {
        assert_eq!(clamp_page_name(""), None);
        assert_eq!(clamp_page_name("  \n\t  "), None);
        assert_eq!(clamp_page_name("  Wo\x00rk\n "), Some("Work".to_owned()));
        let long = "a".repeat(MAX_PAGE_NAME_CHARS + 10);
        let clamped = clamp_page_name(&long).unwrap();
        assert_eq!(clamped.chars().count(), MAX_PAGE_NAME_CHARS);
        assert_eq!(DEFAULT_PAGE_NAME, "Default");
    }

    #[test]
    fn page_clamped_rejects_zero_id_and_empty_name_and_clamps_monitor() {
        assert_eq!(page(0, "Work", None, false).clamped(), None);
        assert_eq!(page(1, "   ", None, false).clamped(), None);
        let p = page(2, " Gaming ", Some("  mon-a  "), true)
            .clamped()
            .unwrap();
        assert_eq!(p.id, PageId(2));
        assert_eq!(p.name, "Gaming");
        assert_eq!(p.monitor, Some(MonitorId::new("mon-a")));
        assert!(p.active);
        let blank_mon = page(3, "Media", Some("   "), false).clamped().unwrap();
        assert_eq!(blank_mon.monitor, None);
    }

    #[test]
    fn page_id_display_and_next_id_respect_high_water() {
        assert_eq!(PageId(42).to_string(), "page#42");
        let mut desktop = Desktop::new();
        assert_eq!(desktop.next_page_id(), PageId(1));
        assert_eq!(desktop.take_page_id(), PageId(1));
        assert_eq!(desktop.next_page_id(), PageId(2));
        desktop.pages.push(page(5, "Work", None, true));
        assert_eq!(desktop.next_page_id(), PageId(6));
    }

    #[test]
    fn repair_pages_sanitizes_duplicates_caps_active_and_space_refs() {
        let mut desktop = Desktop::new();
        desktop.pages.push(page(0, "Zero", None, true));
        desktop.pages.push(page(1, "   ", None, true));
        desktop.pages.push(page(2, "Work", Some("mon-a"), false));
        desktop.pages.push(page(2, "Dup", Some("mon-a"), true));
        desktop.pages.push(page(3, "Gaming", Some("mon-a"), true));
        desktop.pages.push(page(4, "Media", Some("mon-a"), true));
        desktop.pages.push(page(5, "First", None, false));
        desktop.pages.push(page(6, "Second", None, false));
        for i in 0..(MAX_PAGES_PER_MONITOR + 5) {
            desktop
                .pages
                .push(page(100 + i as u64, &format!("P{i}"), Some("mon-b"), false));
        }

        let s_valid = desktop.add_space("Valid", Rect::new(0, 0, 100, 100));
        desktop.space_mut(s_valid).unwrap().monitor = Some(MonitorId::new("mon-a"));
        desktop.space_mut(s_valid).unwrap().page = Some(PageId(4));

        let s_wrong_mon = desktop.add_space("WrongMon", Rect::new(0, 0, 100, 100));
        desktop.space_mut(s_wrong_mon).unwrap().monitor = Some(MonitorId::new("mon-a"));
        desktop.space_mut(s_wrong_mon).unwrap().page = Some(PageId(5));

        let s_missing = desktop.add_space("Missing", Rect::new(0, 0, 100, 100));
        desktop.space_mut(s_missing).unwrap().page = Some(PageId(999));

        desktop.repair_pages();

        let mon_a = desktop.pages_for_monitor(Some(&MonitorId::new("mon-a")));
        assert_eq!(mon_a.len(), 3);
        assert_eq!(
            mon_a
                .iter()
                .filter(|p| p.active)
                .map(|p| p.id)
                .collect::<Vec<_>>(),
            vec![PageId(3)]
        );
        assert_eq!(
            desktop.active_page_for(Some(&MonitorId::new("mon-a"))),
            Some(PageId(3))
        );

        let unassigned = desktop.pages_for_monitor(None);
        assert_eq!(unassigned.len(), 2);
        assert_eq!(
            unassigned
                .iter()
                .filter(|p| p.active)
                .map(|p| p.id)
                .collect::<Vec<_>>(),
            vec![PageId(5)]
        );

        let mon_b = desktop.pages_for_monitor(Some(&MonitorId::new("mon-b")));
        assert_eq!(mon_b.len(), MAX_PAGES_PER_MONITOR);
        assert_eq!(mon_b.iter().filter(|p| p.active).count(), 1);
        assert_eq!(mon_b[0].id, PageId(100));
        assert!(mon_b[0].active);

        assert_eq!(desktop.space(s_valid).unwrap().page(), Some(PageId(4)));
        assert_eq!(desktop.space(s_wrong_mon).unwrap().page(), None);
        assert_eq!(desktop.space(s_missing).unwrap().page(), None);
    }

    #[test]
    fn visibility_and_effective_page_handle_no_pages_unassigned_and_pinned() {
        let mut desktop = Desktop::new();
        let s = desktop.add_space("A", Rect::new(0, 0, 100, 100));
        assert_eq!(desktop.effective_page_of(s), None);
        assert!(desktop.is_space_on_active_page(s));
        assert!(!desktop.is_space_on_active_page(SpaceId(999)));
        assert_eq!(desktop.effective_page_of(SpaceId(999)), None);

        desktop.pages.push(page(1, "Work", None, false));
        desktop.pages.push(page(2, "Gaming", None, true));
        assert_eq!(desktop.effective_page_of(s), Some(PageId(1)));
        assert!(!desktop.is_space_on_active_page(s));

        desktop.space_mut(s).unwrap().pinned = true;
        assert!(desktop.is_space_on_active_page(s));

        desktop.space_mut(s).unwrap().pinned = false;
        desktop.space_mut(s).unwrap().page = Some(PageId(2));
        assert_eq!(desktop.effective_page_of(s), Some(PageId(2)));
        assert!(desktop.is_space_on_active_page(s));
    }

    #[test]
    fn adjacent_page_wraps_around_and_ignores_single_page_monitors() {
        let mut desktop = Desktop::new();
        let mon = MonitorId::new("mon-a");
        assert_eq!(desktop.adjacent_page_for(Some(&mon), 1), None);
        desktop.pages.push(page(10, "Work", Some("mon-a"), true));
        assert_eq!(desktop.adjacent_page_for(Some(&mon), 1), None);
        desktop.pages.push(page(11, "Gaming", Some("mon-a"), false));
        desktop.pages.push(page(12, "Media", Some("mon-a"), false));

        assert_eq!(desktop.adjacent_page_for(Some(&mon), 1), Some(PageId(11)));
        assert_eq!(desktop.adjacent_page_for(Some(&mon), -1), Some(PageId(12)));
        assert_eq!(desktop.adjacent_page_for(Some(&mon), 3), Some(PageId(10)));
        assert_eq!(desktop.adjacent_page_for(Some(&mon), -4), Some(PageId(12)));
        assert_eq!(desktop.page(PageId(11)).unwrap().name, "Gaming");
        assert_eq!(desktop.pages().len(), 3);
    }
}
