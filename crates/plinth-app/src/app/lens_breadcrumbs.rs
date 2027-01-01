//! Clickable lens breadcrumb navigation and cached hit geometry
//! (ROADMAP F-75, D43).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use plinth_core::geometry::{Point, Rect};
use plinth_core::theme::TitleAlignment;
use plinth_core::typography::Typography;
use plinth_core::{FoldButtonVisibility, ResizeEdges, SpaceId};
use plinth_platform::{
    BreadcrumbSegment, Ui, measure_breadcrumb_segments, space_dpi, title_text_rect,
};

use crate::scene::{back_button_rect, browse_title, fold_button_rect, title_icon_rect_of};

use super::{App, RESIZE_BORDER, Surface};

/// The separator between folders in a browsed lens title (matches `BROWSE_SEPARATOR`).
const BREADCRUMB_SEPARATOR: &str = " \u{203A} ";

/// Returns the first `depth` components of `sub` (`0` is the lens root folder).
pub(super) fn ancestor_subfolder(sub: &Path, depth: usize) -> PathBuf {
    sub.components().take(depth).collect()
}

/// Intersects `a` and `b`, returning `None` when they do not overlap.
fn intersect_rect(a: Rect, b: Rect) -> Option<Rect> {
    let left = a.x.max(b.x);
    let top = a.y.max(b.y);
    let right = a.right().min(b.right());
    let bottom = a.bottom().min(b.bottom());
    (right > left && bottom > top).then(|| Rect::new(left, top, right - left, bottom - top))
}

#[derive(Debug, Clone, PartialEq)]
struct BreadcrumbKey {
    title: String,
    text_rect: Rect,
    dpi: u32,
    alignment: TitleAlignment,
    typography: Typography,
}

#[derive(Debug, Clone)]
struct CachedBreadcrumbs {
    key: BreadcrumbKey,
    segments: Vec<BreadcrumbSegment>,
}

/// Per-space cache of measured DirectWrite breadcrumb hit segments so mouse
/// moves do zero layout work once a title has been measured at its current size
/// and scale.
#[derive(Debug, Default)]
pub(super) struct BreadcrumbCache {
    entries: HashMap<SpaceId, CachedBreadcrumbs>,
}

impl BreadcrumbCache {
    fn get(&self, id: SpaceId, key: &BreadcrumbKey) -> Option<&[BreadcrumbSegment]> {
        self.entries
            .get(&id)
            .filter(|entry| &entry.key == key)
            .map(|entry| entry.segments.as_slice())
    }

    fn insert(&mut self, id: SpaceId, key: BreadcrumbKey, segments: Vec<BreadcrumbSegment>) {
        self.entries.insert(id, CachedBreadcrumbs { key, segments });
    }

    pub(super) fn invalidate(&mut self, id: SpaceId) {
        self.entries.remove(&id);
    }
}

impl App {
    /// Navigates browsed lens `id` directly to ancestor `depth` (`0` = root).
    pub(super) fn browse_to_depth(&mut self, ui: &mut Ui, id: SpaceId, depth: usize) {
        let Some(root) = self.browsed_root(id) else {
            return;
        };
        let target = ancestor_subfolder(&self.subfolder_of(id), depth);
        self.pointer.breadcrumb_cache.invalidate(id);
        self.show_subfolder(ui, id, root, target);
    }

    /// Computes the window-local title text rectangle and alignment used
    /// by `title.rs`, or `None` when breadcrumbs are not currently clickable.
    fn breadcrumb_text_rect(&mut self, id: SpaceId) -> Option<(Rect, TitleAlignment)> {
        if !self.is_browsed(id)
            || self.is_effectively_folded(id)
            || self.edit.surface() == Some(Surface::Space(id))
            || self.is_masked(Surface::Space(id))
            || self.is_lock_flashing(id)
        {
            return None;
        }
        let active_filter = self.filter_bar_visual_for(id);
        if active_filter.as_ref().is_some_and(|bar| bar.replaces_title) {
            return None;
        }
        if let Some(tab_layout) = self.title_tab_layout(id) {
            let slot = tab_layout.slots.get(tab_layout.own)?;
            let clipped = intersect_rect(slot.text, tab_layout.bar)?;
            return Some((clipped, TitleAlignment::Left));
        }
        let space = self.config.desktop.space(id)?;
        if self.title_bar_collapsed(space) {
            return None;
        }
        let theme = space.theme(&self.config.theme);
        let bar_width = space.rect().width;
        let title_height = space.title_height;
        let fold_visible = match theme.fold_button {
            FoldButtonVisibility::Always => true,
            FoldButtonVisibility::OnHover => {
                self.fold.title_hovered == Some(id) || self.fold.fold_button_hovered == Some(id)
            }
            FoldButtonVisibility::Hidden => false,
        };
        let fold_left = fold_visible
            .then(|| fold_button_rect(bar_width, title_height, space.locked()).x as f32);
        let back = back_button_rect(title_height);
        let icon_rect = title_icon_rect_of(space, true);
        let folder = self.lens_folder(id);
        let has_title_icon = folder.is_some_and(|path| {
            self.icons
                .folder_icon(
                    &path,
                    icon_rect.width,
                    self.unavailable_lenses.get(&id).copied(),
                )
                .is_some()
        }) || self.space_icons.space_glyph(space).is_some();
        let icon_right = if has_title_icon {
            Some(icon_rect.right().max(back.right()) as f32)
        } else {
            Some(back.right() as f32)
        };
        let filter_left = active_filter.as_ref().map(|bar| bar.rect.x as f32);
        let rect = title_text_rect(
            bar_width as f32,
            title_height as f32,
            space.locked(),
            fold_left,
            icon_right,
            filter_left,
            None,
        );
        let alignment = if active_filter.is_none() {
            theme.title_alignment
        } else {
            TitleAlignment::Left
        };
        Some((rect, alignment))
    }

    /// Returns cached clickable breadcrumb segments for lens `id`.
    pub(super) fn breadcrumb_segments_cached(&mut self, id: SpaceId) -> Vec<BreadcrumbSegment> {
        let Some((text_rect, alignment)) = self.breadcrumb_text_rect(id) else {
            return Vec::new();
        };
        let Some(space) = self.config.desktop.space(id) else {
            return Vec::new();
        };
        let sub = self.subfolder_of(id);
        let title = browse_title(space.title(), &sub);
        let dpi = (space_dpi(id.0) * 96.0).round() as u32;
        let dpi = if dpi == 0 { 96 } else { dpi };
        let typography = space
            .active_look()
            .and_then(|l| l.typography.clone())
            .unwrap_or_else(|| self.config.typography.clone());
        let key = BreadcrumbKey {
            title,
            text_rect,
            dpi,
            alignment,
            typography,
        };
        if let Some(cached) = self.pointer.breadcrumb_cache.get(id, &key) {
            return cached.to_vec();
        }
        let segments = measure_breadcrumb_segments(
            &key.title,
            BREADCRUMB_SEPARATOR,
            key.text_rect,
            key.dpi,
            key.alignment,
            Some(&key.typography),
        );
        self.pointer
            .breadcrumb_cache
            .insert(id, key, segments.clone());
        segments
    }

    /// Returns the clickable breadcrumb ancestor depth under desktop `point`,
    /// ignoring points on a resize border.
    pub(in crate::app) fn breadcrumb_depth_at(
        &mut self,
        id: SpaceId,
        point: Point,
    ) -> Option<usize> {
        self.breadcrumb_depth_at_with_edge(id, point, false)
    }

    /// Like `breadcrumb_depth_at`, but allows the top `RESIZE_BORDER` strip
    /// for OLE file/shortcut drops (which cannot resize a window).
    pub(in crate::app) fn breadcrumb_drop_depth_at(
        &mut self,
        id: SpaceId,
        point: Point,
    ) -> Option<usize> {
        self.breadcrumb_depth_at_with_edge(id, point, true)
    }

    fn breadcrumb_depth_at_with_edge(
        &mut self,
        id: SpaceId,
        point: Point,
        allow_top_edge: bool,
    ) -> Option<usize> {
        let (origin, blocked) = self.config.desktop.space(id).map(|space| {
            let edges = space.resize_edges_at(point, RESIZE_BORDER);
            let blocked = if allow_top_edge {
                edges.left || edges.right || edges.bottom
            } else {
                edges != ResizeEdges::NONE
            };
            (space.rect().origin(), blocked)
        })?;
        if blocked {
            return None;
        }
        let local = Point::new(point.x - origin.x, point.y - origin.y);
        self.breadcrumb_segments_cached(id)
            .into_iter()
            .find(|seg| seg.rect.contains(local))
            .map(|seg| seg.depth)
    }

    /// Press handler in `SPACE_PRESS_TARGETS`: jumps straight to a clicked
    /// ancestor folder when pressing a browsed lens breadcrumb segment.
    pub(super) fn breadcrumb_clicked(&mut self, ui: &mut Ui, id: SpaceId, point: Point) -> bool {
        let Some(depth) = self.breadcrumb_depth_at(id, point) else {
            return false;
        };
        self.pointer.breadcrumb_press = Some(id);
        self.pointer.breadcrumb_hover = None;
        if let Some(previous) = self.selection.enter(Surface::Space(id)) {
            self.refresh_surface(ui, previous);
        }
        self.browse_to_depth(ui, id, depth);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures;
    use plinth_config::{Config, ConfigStore};
    use plinth_core::ItemId;

    #[test]
    fn ancestor_subfolder_takes_first_depth_components() {
        let sub = Path::new(r"2026\Q4\Invoices");
        assert_eq!(ancestor_subfolder(sub, 0), PathBuf::new());
        assert_eq!(ancestor_subfolder(sub, 1), PathBuf::from("2026"));
        assert_eq!(ancestor_subfolder(sub, 2), PathBuf::from(r"2026\Q4"));
        assert_eq!(
            ancestor_subfolder(sub, 5),
            PathBuf::from(r"2026\Q4\Invoices")
        );
        assert_eq!(ancestor_subfolder(Path::new(""), 0), PathBuf::new());
    }

    #[test]
    fn set_subfolder_via_ancestor_updates_browsed_state_and_clears_selection() {
        let store = ConfigStore::with_path("C:/nowhere/plinth.toml");
        let mut app = App::new(Config::new(), store, false);
        let root = PathBuf::from(r"C:\Users\me\Docs");
        let lens = fixtures::create_lens(
            &mut app.config.desktop,
            "Docs",
            Rect::new(0, 0, 320, 240),
            root.to_string_lossy().as_ref(),
        );
        app.set_subfolder_state(lens, root.clone(), PathBuf::from(r"2026\Q4\Invoices"));
        app.selection.surface = Some(Surface::Space(lens));
        app.selection.items = vec![ItemId(9)];

        let target = ancestor_subfolder(&app.subfolder_of(lens), 1);
        assert_eq!(target, PathBuf::from("2026"));
        app.set_subfolder_state(lens, root.clone(), target);
        assert_eq!(app.subfolder_of(lens), PathBuf::from("2026"));
        assert!(app.selection.items.is_empty());

        let root_target = ancestor_subfolder(&app.subfolder_of(lens), 0);
        app.set_subfolder_state(lens, root, root_target);
        assert!(!app.is_browsed(lens));
    }

    #[test]
    fn intersect_rect_clips_scrolled_tab_text() {
        assert_eq!(
            intersect_rect(Rect::new(10, 0, 120, 28), Rect::new(30, 0, 80, 28)),
            Some(Rect::new(30, 0, 80, 28))
        );
        assert_eq!(
            intersect_rect(Rect::new(0, 0, 20, 28), Rect::new(30, 0, 80, 28)),
            None
        );
    }

    #[test]
    fn global_typography_change_invalidates_breadcrumb_cache() {
        let mut cache = BreadcrumbCache::default();
        let id = SpaceId(1);
        let key1 = BreadcrumbKey {
            title: "Docs \u{203A} Sub".to_owned(),
            text_rect: Rect::new(20, 0, 200, 28),
            dpi: 96,
            alignment: TitleAlignment::Left,
            typography: Typography::new(),
        };
        let mut key2 = key1.clone();
        key2.typography.set(
            plinth_core::typography::Role::SpaceTitle,
            plinth_core::typography::Font::new("Consolas", 18.0, 400),
        );
        cache.insert(id, key1.clone(), Vec::new());
        assert!(cache.get(id, &key1).is_some());
        assert!(cache.get(id, &key2).is_none());
    }
}
