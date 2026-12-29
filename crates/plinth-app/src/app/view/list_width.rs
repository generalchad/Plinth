//! Cached List view column widths measured via DirectWrite (ROADMAP D25).
//!
//! Scene builds, wheel notches, and resizes read the cached width from
//! `ViewCache` through `App::layout_at` without scanning or measuring labels.

use plinth_core::label::longest_by_chars;
use plinth_core::layout::{LIST_MAX_WIDTH, LIST_MIN_WIDTH};
use plinth_core::typography::Role;
use plinth_core::{CloudStatus, SpaceId, ViewMode};
use plinth_platform::{ItemLayout, ItemMetrics, Ui, space_dpi};

use crate::scene::item_label_str;

use super::super::{App, Surface};
use super::cache::{CachedListWidth, ListWidthKey};

/// Standard Windows baseline DPI for converting a display scale into DPI.
const BASE_DPI: f32 = 96.0;
/// Maximum number of longest labels measured per rebuild (D25).
const LIST_WIDTH_CANDIDATES: usize = 64;
/// Extra width added at 96 DPI so wide short labels do not clip (D25).
const LIST_WIDTH_SLACK: i32 = 8;
/// Inline OneDrive status glyph width (12) plus trailing gap (3) at 96 DPI.
const INLINE_STATUS_PREFIX: f32 = 15.0;

/// Full physical-pixel List cell width for a longest label of `max_label_px`,
/// clamped between Explorer-matched bounds scaled for `scale`.
fn list_cell_width(
    max_label_px: i32,
    metrics: ItemMetrics,
    scale: f32,
    has_cloud_status: bool,
) -> i32 {
    let scale = scale.max(0.1);
    let status_prefix = if has_cloud_status {
        (INLINE_STATUS_PREFIX * scale).round() as i32
    } else {
        0
    };
    let slack = (LIST_WIDTH_SLACK as f32 * scale).round().max(1.0) as i32;
    let overhead = metrics.inline_inset
        + metrics.check_box_size
        + metrics.inline_gap
        + metrics.icon_size
        + metrics.inline_gap
        + status_prefix
        + metrics.inline_inset;
    let min = ((LIST_MIN_WIDTH as f32 * scale).round() as i32).max(1);
    let max = ((LIST_MAX_WIDTH as f32 * scale).round() as i32).max(min);
    (overhead + max_label_px.max(0) + slack).clamp(min, max)
}

impl App {
    /// Updates the cached List cell width for `id` when any input in
    /// `ListWidthKey` changed. Returns `true` when the cached width changed.
    pub(in crate::app) fn sync_list_width(&mut self, ui: &Ui, id: SpaceId) -> bool {
        self.sync_list_width_with(id, |labels, size, dpi| {
            ui.measure_label_widths(labels, ItemLayout::Inline, size, dpi)
        })
    }

    /// Testable core of [`App::sync_list_width`] accepting a measurement seam.
    pub(super) fn sync_list_width_with(
        &mut self,
        id: SpaceId,
        measure: impl FnOnce(&[&str], u8, u32) -> Vec<i32>,
    ) -> bool {
        let Some(space) = self.config.desktop.space(id) else {
            self.view_cache.list_widths.remove(&id);
            return false;
        };
        if space.view().mode != ViewMode::List {
            self.view_cache.list_widths.remove(&id);
            return false;
        }
        let scale = space_dpi(id.0).max(0.1);
        let dpi = (scale * BASE_DPI).round().max(1.0) as u32;
        let show_extensions = self.shows_extensions(Surface::Space(id));
        let show_cloud_status = self.is_onedrive_lens(id)
            && space
                .folder_view()
                .is_some_and(|view| view.show_sync_status);
        let key = ListWidthKey {
            items_revision: space.items_revision(),
            show_extensions,
            show_cloud_status,
            label_size: self.theme_for(id).label_size,
            dpi,
            label_font: self.typography_for(id).font(Role::ItemLabel).clone(),
        };
        if self
            .view_cache
            .list_widths
            .get(&id)
            .is_some_and(|cached| cached.key == key)
        {
            return false;
        }
        let new_width = if space.items().is_empty() {
            None
        } else {
            let all_labels: Vec<&str> = space
                .items()
                .iter()
                .map(|item| item_label_str(item, key.show_extensions))
                .collect();
            let candidates = longest_by_chars(&all_labels, LIST_WIDTH_CANDIDATES);
            let max_label = measure(&candidates, key.label_size, key.dpi)
                .into_iter()
                .max()
                .unwrap_or(0);
            let has_cloud_status = key.show_cloud_status
                && space
                    .items()
                    .iter()
                    .any(|item| item.cloud_status != CloudStatus::None);
            Some(list_cell_width(
                max_label,
                self.metrics_at(id, scale),
                scale,
                has_cloud_status,
            ))
        };
        let prev_width = self
            .view_cache
            .list_widths
            .insert(
                id,
                CachedListWidth {
                    key,
                    width: new_width,
                },
            )
            .and_then(|cached| cached.width);
        prev_width != new_width
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use plinth_config::{Config, ConfigStore};
    use plinth_core::typography::Font;
    use plinth_core::{Command, Extensions, Item, ItemFacts, ItemId, Rect, SpaceView};
    use plinth_platform::IconCache;

    use super::*;
    use crate::fixtures::{add_item, apply, create_lens, create_space};
    use crate::scene::{SurfaceLook, ViewState, space_scene};

    const DEFAULT_LIST_WIDTH: i32 = 200;

    fn app() -> App {
        App::new(
            Config::new(),
            ConfigStore::with_path("C:/nowhere/plinth.toml"),
            false,
        )
    }

    fn list_space(app: &mut App, names: &[&str]) -> SpaceId {
        let id = create_space(&mut app.config.desktop, "List", Rect::new(0, 0, 400, 300));
        apply(
            &mut app.config.desktop,
            Command::SetSpaceView {
                id,
                view: SpaceView::default().with_mode(ViewMode::List),
            },
        );
        for name in names {
            add_item(&mut app.config.desktop, id, &format!("C:/missing/{name}"));
        }
        id
    }

    fn char_widths(labels: &[&str], _size: u8, _dpi: u32) -> Vec<i32> {
        labels
            .iter()
            .map(|s| s.chars().count() as i32 * 8)
            .collect()
    }

    #[test]
    fn empty_list_caches_none_without_measuring_and_keeps_default_width() {
        let mut app = app();
        let id = list_space(&mut app, &[]);
        let calls = Cell::new(0);
        let changed = app.sync_list_width_with(id, |labels, size, dpi| {
            calls.set(calls.get() + 1);
            char_widths(labels, size, dpi)
        });
        assert!(!changed);
        assert_eq!(calls.get(), 0);
        assert_eq!(app.view_cache.list_width_at(id, 1.0), None);
        assert_eq!(app.metrics_of(id).cell.width, DEFAULT_LIST_WIDTH);
    }

    #[test]
    fn short_names_shrink_below_default_and_clamp_at_list_min_width() {
        let mut app = app();
        let id = list_space(&mut app, &["a.txt"]);
        let changed = app.sync_list_width_with(id, |labels, _, _| vec![1; labels.len()]);
        assert!(changed);
        assert_eq!(app.metrics_of(id).cell.width, LIST_MIN_WIDTH);

        add_item(&mut app.config.desktop, id, "C:/missing/medium_name.txt");
        let changed = app.sync_list_width_with(id, char_widths);
        assert!(changed);
        let width = app.metrics_of(id).cell.width;
        assert!(width > LIST_MIN_WIDTH && width < DEFAULT_LIST_WIDTH);
    }

    #[test]
    fn long_names_grow_and_cap_at_scaled_list_max_width() {
        let mut app = app();
        let long = "W".repeat(120);
        let id = list_space(&mut app, &[&long]);
        assert!(app.sync_list_width_with(id, |labels, _, _| vec![2_000; labels.len()]));
        assert_eq!(app.metrics_of(id).cell.width, LIST_MAX_WIDTH);
        assert_eq!(
            app.view_cache.list_width_at(id, 1.5),
            Some((LIST_MAX_WIDTH as f32 * 1.5).round() as i32)
        );
    }

    #[test]
    fn list_width_measures_at_most_64_longest_candidates() {
        let mut app = app();
        let mut names: Vec<String> = (0..100).map(|i| format!("short{i:03}.txt")).collect();
        names.push(format!("{}.txt", "X".repeat(40)));
        let refs: Vec<&str> = names.iter().map(String::as_str).collect();
        let id = list_space(&mut app, &refs);
        let seen = Cell::new(0);
        app.sync_list_width_with(id, |labels, size, dpi| {
            seen.set(labels.len());
            assert!(labels.iter().any(|l| l.len() == 40));
            char_widths(labels, size, dpi)
        });
        assert_eq!(seen.get(), LIST_WIDTH_CANDIDATES);
    }

    #[test]
    fn onedrive_sync_status_adds_and_removes_inline_prefix() {
        let mut app = app();
        let id = create_lens(
            &mut app.config.desktop,
            "OneDrive",
            Rect::new(0, 0, 400, 300),
            "C:/OneDrive",
        );
        apply(
            &mut app.config.desktop,
            Command::SetSpaceView {
                id,
                view: SpaceView::default().with_mode(ViewMode::List),
            },
        );
        apply(
            &mut app.config.desktop,
            Command::SyncLens {
                id,
                items: vec![Item::new(
                    ItemId(1),
                    "C:/OneDrive/report.txt",
                    ItemFacts {
                        cloud_status: CloudStatus::OnlineOnly,
                        ..ItemFacts::default()
                    },
                )],
            },
        );
        app.onedrive_lenses.insert(id);
        assert!(app.sync_list_width_with(id, |labels, _, _| vec![120; labels.len()]));
        let with_status = app.metrics_of(id).cell.width;

        let mut folder = app
            .config
            .desktop
            .space(id)
            .unwrap()
            .folder_view()
            .unwrap()
            .clone();
        folder.show_sync_status = false;
        apply(
            &mut app.config.desktop,
            Command::SetLensView { id, view: folder },
        );
        assert!(app.sync_list_width_with(id, |labels, _, _| vec![120; labels.len()]));
        let without_status = app.metrics_of(id).cell.width;
        assert_eq!(
            with_status - without_status,
            INLINE_STATUS_PREFIX.round() as i32
        );
    }

    #[test]
    fn unchanged_key_skips_measuring_and_mutations_remeasure_once() {
        let mut app = app();
        let id = list_space(&mut app, &["report.txt"]);
        let calls = Cell::new(0);
        let measure = |labels: &[&str], size: u8, dpi: u32| {
            calls.set(calls.get() + 1);
            char_widths(labels, size, dpi)
        };
        assert!(app.sync_list_width_with(id, measure));
        assert_eq!(calls.get(), 1);

        // Scroll, hover, selection, resize do not touch ListWidthKey.
        app.view_cache.set_scroll(id, 40);
        app.selection.select_items(Surface::Space(id), vec![]);
        apply(
            &mut app.config.desktop,
            Command::PlaceSpace {
                id,
                rect: Rect::new(20, 20, 500, 320),
                resized: true,
            },
        );
        assert!(!app.sync_list_width_with(id, measure));
        assert_eq!(calls.get(), 1);

        // Rename item -> re-measures once and updates scene rect width.
        let item_id = app.config.desktop.space(id).unwrap().items()[0].id;
        apply(
            &mut app.config.desktop,
            Command::RenameItem {
                id: item_id,
                path: "C:/missing/much_longer_report_name.txt".into(),
                label: "much_longer_report_name".to_owned(),
            },
        );
        assert!(app.sync_list_width_with(id, measure));
        assert_eq!(calls.get(), 2);
        let expected_w = app.metrics_of(id).cell.width;
        let scene = space_scene(
            app.config.desktop.space(id).unwrap(),
            SurfaceLook {
                theme: app.theme_for(id),
                palette: &app.palette_for(id),
                layout: app.layout_for(id),
                metrics: app.metrics_for(id),
                scale: 1.0,
                icon_shade: None,
            },
            ViewState::default(),
            &mut IconCache::new(),
        );
        assert_eq!(scene.items[0].rect.width, expected_w);

        // Show extensions -> re-measures once.
        apply(
            &mut app.config.desktop,
            Command::SetSpaceView {
                id,
                view: SpaceView {
                    extensions: Extensions::Show,
                    ..SpaceView::default().with_mode(ViewMode::List)
                },
            },
        );
        assert!(app.sync_list_width_with(id, measure));
        assert_eq!(calls.get(), 3);

        // Label size change -> re-measures once.
        app.config.theme.label_size = 125;
        app.sync_list_width_with(id, measure);
        assert_eq!(calls.get(), 4);

        // Item label font change -> re-measures once.
        app.config
            .typography
            .set(Role::ItemLabel, Font::new("Consolas", 14.0, 400));
        app.sync_list_width_with(id, measure);
        assert_eq!(calls.get(), 5);

        // Switching away from List drops cached entry without measuring.
        apply(
            &mut app.config.desktop,
            Command::SetSpaceView {
                id,
                view: SpaceView::default().with_mode(ViewMode::SmallIcons),
            },
        );
        assert!(!app.sync_list_width_with(id, measure));
        assert_eq!(calls.get(), 5);
        assert_eq!(app.view_cache.list_width_at(id, 1.0), None);
    }

    #[test]
    fn sync_lens_and_remove_item_remeasure_list_width() {
        let mut app = app();
        let lens = create_lens(
            &mut app.config.desktop,
            "Downloads",
            Rect::new(0, 0, 400, 300),
            "C:/Downloads",
        );
        apply(
            &mut app.config.desktop,
            Command::SetSpaceView {
                id: lens,
                view: SpaceView::default().with_mode(ViewMode::List),
            },
        );
        apply(
            &mut app.config.desktop,
            Command::SyncLens {
                id: lens,
                items: vec![Item::new(
                    ItemId(1),
                    "C:/Downloads/very_long_filename_here.txt",
                    ItemFacts::default(),
                )],
            },
        );
        assert!(app.sync_list_width_with(lens, char_widths));
        let wide = app.metrics_of(lens).cell.width;

        apply(
            &mut app.config.desktop,
            Command::SyncLens {
                id: lens,
                items: vec![Item::new(
                    ItemId(1),
                    "C:/Downloads/a.txt",
                    ItemFacts::default(),
                )],
            },
        );
        assert!(app.sync_list_width_with(lens, char_widths));
        assert!(app.metrics_of(lens).cell.width < wide);

        let id = list_space(&mut app, &["tiny.txt", "a_much_wider_file_name.txt"]);
        assert!(app.sync_list_width_with(id, char_widths));
        let before = app.metrics_of(id).cell.width;
        let wide_item = app.config.desktop.space(id).unwrap().items()[1].id;
        apply(
            &mut app.config.desktop,
            Command::RemoveItem { id: wide_item },
        );
        assert!(app.sync_list_width_with(id, char_widths));
        assert!(app.metrics_of(id).cell.width < before);
    }
}
