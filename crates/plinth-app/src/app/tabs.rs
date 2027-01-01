//! `App` per-space tab pagination and strip interaction (D45).

use std::cell::{OnceCell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use plinth_core::geometry::{Point, Rect, Size};
use plinth_core::grouping::Grouping;
use plinth_core::{
    Command, FilterProjection, Paginate, ResizeEdges, SpaceId, TabOrientation, ViewMetrics,
    ViewMode, clamp_page, group_page_count, group_page_labels, group_page_projection, page_count,
    page_grouping, page_labels, page_projection, page_range,
};
use plinth_platform::{TabStripVisual, TabVisual, Ui, space_dpi, work_area_at};

use super::{App, RESIZE_BORDER, Surface, WHEEL_DELTA};

/// A filter or grouping is replaced on each change, including folds.
/// Compare their identities, since comparing their contents walks every item.
#[derive(Debug)]
struct PageKey {
    revision: u64,
    total: usize,
    content: Size,
    dpi: f32,
    metrics: ViewMetrics,
    mode: ViewMode,
    rule: Paginate,
    filter: Option<Arc<FilterProjection>>,
    grouping: Option<Arc<Grouping>>,
}

fn same_source<T>(left: &Option<Arc<T>>, right: &Option<Arc<T>>) -> bool {
    match (left, right) {
        (None, None) => true,
        (Some(a), Some(b)) => Arc::ptr_eq(a, b),
        _ => false,
    }
}

impl PageKey {
    fn matches(&self, other: &Self) -> bool {
        self.revision == other.revision
            && self.total == other.total
            && self.content == other.content
            && self.dpi == other.dpi
            && self.metrics == other.metrics
            && self.mode == other.mode
            && self.rule == other.rule
            && same_source(&self.filter, &other.filter)
            && same_source(&self.grouping, &other.grouping)
    }

    fn shown(&self) -> usize {
        if let Some(groups) = &self.grouping {
            groups.shown()
        } else {
            self.filter
                .as_ref()
                .map_or(self.total, |f| f.matched_count())
        }
    }

    fn by_group(&self) -> Option<&Grouping> {
        self.grouping
            .as_deref()
            .filter(|_| self.rule == Paginate::ByGroup)
    }

    fn build(&self, page: usize) -> PageItems {
        let (projection, grouping) = if let Some(groups) = self.by_group() {
            (group_page_projection(groups, page), None)
        } else if let Some(groups) = &self.grouping {
            let range = page_range(
                self.rule,
                self.mode,
                self.content,
                self.metrics,
                self.shown(),
                page,
            );
            let slice = page_grouping(groups, range);
            (slice.projection().clone(), Some(Arc::new(slice)))
        } else {
            (
                page_projection(
                    self.rule,
                    self.mode,
                    self.content,
                    self.metrics,
                    self.total,
                    self.filter.as_deref(),
                    page,
                ),
                None,
            )
        };
        PageItems {
            projection: Arc::new(projection),
            grouping,
        }
    }
}

#[derive(Debug)]
pub(super) struct PageItems {
    pub(super) projection: Arc<FilterProjection>,
    pub(super) grouping: Option<Arc<Grouping>>,
}

#[derive(Debug, Clone, PartialEq)]
struct StripKey {
    rect: Rect,
    orientation: TabOrientation,
    scale: f32,
}

#[derive(Debug)]
struct CachedStrip {
    key: StripKey,
    tabs: Arc<[TabVisual]>,
}

#[derive(Debug)]
pub(super) struct SpacePageInfo {
    key: PageKey,
    pub(super) page_count: usize,
    pub(super) current_page: usize,
    labels: Rc<OnceCell<Vec<String>>>,
    strip: Rc<RefCell<Option<CachedStrip>>>,
    items: OnceCell<PageItems>,
}

impl SpacePageInfo {
    pub(super) fn labels(&self) -> &[String] {
        self.labels.get_or_init(|| {
            self.key
                .by_group()
                .map_or_else(|| page_labels(self.page_count), group_page_labels)
        })
    }

    pub(super) fn strip_tabs(
        &self,
        rect: Rect,
        orientation: TabOrientation,
        scale: f32,
    ) -> Arc<[TabVisual]> {
        let key = StripKey {
            rect,
            orientation,
            scale,
        };
        if let Some(cached) = self.strip.borrow().as_ref()
            && cached.key == key
        {
            return Arc::clone(&cached.tabs);
        }
        let tabs = crate::scene::tab_strip_tabs(rect, orientation, self.labels(), scale);
        *self.strip.borrow_mut() = Some(CachedStrip {
            key,
            tabs: Arc::clone(&tabs),
        });
        tabs
    }

    pub(super) fn items(&self) -> &PageItems {
        self.items.get_or_init(|| self.key.build(self.current_page))
    }

    pub(super) fn page_containing(&self, item_index: usize) -> Option<usize> {
        let count = self.labels().len();
        (0..count).find(|&page| {
            let built = self.key.build(page);
            built.projection.contains(item_index)
        })
    }
}

/// One page per space. Counting pages, building labels, and mapping items
/// are separate because a hit test or a clamped wheel step only needs a count.
#[derive(Debug, Default)]
pub(in crate::app) struct PageCache(RefCell<HashMap<SpaceId, Rc<SpacePageInfo>>>);

impl PageCache {
    pub(in crate::app) fn forget(&self, id: SpaceId) {
        self.0.borrow_mut().remove(&id);
    }

    fn resolve(&self, id: SpaceId, key: PageKey, page: usize) -> Rc<SpacePageInfo> {
        let mut pages = self.0.borrow_mut();
        let previous = pages.get(&id).filter(|info| info.key.matches(&key));
        if let Some(info) = previous
            && info.current_page == clamp_page(page, info.page_count)
        {
            return Rc::clone(info);
        }
        let page_count = group_page_count(key.by_group()).unwrap_or_else(|| {
            page_count(key.rule, key.mode, key.content, key.metrics, key.shown())
        });
        let info = Rc::new(SpacePageInfo {
            key,
            page_count,
            current_page: clamp_page(page, page_count),
            labels: previous.map(|p| Rc::clone(&p.labels)).unwrap_or_default(),
            strip: previous.map(|p| Rc::clone(&p.strip)).unwrap_or_default(),
            items: OnceCell::new(),
        });
        pages.insert(id, Rc::clone(&info));
        info
    }
}

impl App {
    pub(super) fn space_page_info(&self, id: SpaceId) -> Option<Rc<SpacePageInfo>> {
        let space = self.config.desktop.space(id)?;
        let tabs = space.tabs();
        if !tabs.enabled {
            self.view_cache.pages.forget(id);
            return None;
        }
        let key = PageKey {
            revision: space.items_revision(),
            total: space.items().len(),
            content: self.space_content_rect(space).size(),
            dpi: space_dpi(id.0),
            metrics: self.metrics_of(id),
            mode: space.view().mode,
            rule: tabs.paginate,
            filter: self.filter.projection(id),
            grouping: self.shown_grouping(space),
        };
        Some(self.view_cache.pages.resolve(id, key, space.current_page()))
    }

    /// Window-local tab strip visual for `id`, or `None` when tabs are off.
    pub(super) fn tab_strip_for(&self, id: SpaceId) -> Option<TabStripVisual> {
        let space = self.config.desktop.space(id)?;
        let folded = self.is_effectively_folded(id);
        let rect =
            crate::scene::tab_strip_local_rect(space, folded, self.title_bar_collapsed(space))?;
        let info = self.space_page_info(id)?;
        let orientation = space.tabs().orientation;
        let tabs = info.strip_tabs(rect, orientation, space_dpi(id.0));
        let hovered = self
            .pointer
            .tab_hover
            .filter(|(owner, _)| *owner == id)
            .map(|(_, index)| index);
        Some(TabStripVisual {
            rect,
            orientation,
            tabs,
            active: info.current_page,
            hovered,
        })
    }

    /// Hit-tests `point` (desktop coordinates) against `id`'s tab strip,
    /// yielding to any resize border underneath.
    pub(super) fn tab_at_point(&self, id: SpaceId, point: Point) -> Option<usize> {
        let space = self.config.desktop.space(id)?;
        if !space.tabs().enabled
            || (!self.is_effectively_folded(id)
                && space.resize_edges_at(point, RESIZE_BORDER) != ResizeEdges::NONE)
        {
            return None;
        }
        let info = self.space_page_info(id)?;
        crate::scene::tab_at(
            space,
            self.is_effectively_folded(id),
            self.title_bar_collapsed(space),
            info.page_count,
            point,
            space_dpi(id.0),
        )
    }

    /// Clamps `space.current_page` back into bounds when items or geometry shrink
    /// the page count.
    pub(super) fn clamp_space_page_to_fit(&mut self, ui: &mut Ui, id: SpaceId) {
        let Some(info) = self.space_page_info(id) else {
            return;
        };
        let Some(space) = self.config.desktop.space(id) else {
            return;
        };
        if space.current_page() != info.current_page {
            let bounds = work_area_at(space.rect().center());
            self.config.desktop.apply(
                Command::SetSpacePage {
                    id,
                    page: info.current_page,
                },
                bounds,
            );
            self.schedule_save(ui);
        }
    }

    /// Updates `space.current_page` (clamped), resets per-page scroll offsets,
    /// and prunes off-page selection without driving `Ui`.
    pub(super) fn apply_space_page(&mut self, id: SpaceId, page: usize) -> bool {
        let Some(info) = self.space_page_info(id) else {
            return false;
        };
        let target = clamp_page(page, info.page_count);
        let Some(space) = self.config.desktop.space(id) else {
            return false;
        };
        if space.current_page() == target {
            return false;
        }
        let bounds = work_area_at(space.rect().center());
        self.config
            .desktop
            .apply(Command::SetSpacePage { id, page: target }, bounds);
        self.view_cache.set_scroll(id, 0);
        self.view_cache.set_scroll_x(id, 0);
        self.prune_off_page_selection(id);
        true
    }

    /// Switches space `id` to `page` (clamped), resets per-page scroll offsets,
    /// drops selection items that are no longer on the active page, and saves.
    pub(super) fn set_space_page(&mut self, ui: &mut Ui, id: SpaceId, page: usize) {
        if self.apply_space_page(id, page) {
            self.schedule_save(ui);
            self.refresh_space(ui, id);
        }
    }

    /// Drops selected/focused/checked items that are not shown on `id`'s active
    /// page so subsequent keyboard actions only touch visible items.
    fn prune_off_page_selection(&mut self, id: SpaceId) {
        if self.selection.surface != Some(Surface::Space(id)) {
            return;
        }
        let Some(info) = self.space_page_info(id) else {
            return;
        };
        let Some(space) = self.config.desktop.space(id) else {
            return;
        };
        let visible = |item_id| {
            space
                .items()
                .iter()
                .position(|item| item.id == item_id)
                .is_some_and(|index| info.items().projection.contains(index))
        };
        self.selection.items.retain(|item_id| visible(*item_id));
        if let Some(focused) = self.selection.focused
            && !visible(focused)
        {
            self.selection.focused = self.selection.items.last().copied();
        }
        self.selection.checked.retain(|item_id| visible(*item_id));
    }

    /// Steps space `id` forward (`+1`) or backward (`-1`) by `delta` pages.
    pub(super) fn step_space_page_state(&mut self, id: SpaceId, delta: isize) -> bool {
        let Some(info) = self.space_page_info(id) else {
            return false;
        };
        let next = if delta < 0 {
            info.current_page.saturating_sub((-delta) as usize)
        } else {
            info.current_page
                .saturating_add(delta as usize)
                .min(info.page_count.saturating_sub(1))
        };
        self.apply_space_page(id, next)
    }

    /// Steps space `id` forward (`+1`) or backward (`-1`) by one page.
    pub(super) fn step_space_page(&mut self, ui: &mut Ui, id: SpaceId, delta: isize) -> bool {
        if !self.step_space_page_state(id, delta) {
            return false;
        }
        self.schedule_save(ui);
        self.refresh_space(ui, id);
        true
    }

    /// Press handler in `SPACE_PRESS_TARGETS`: switches pages when clicking a
    /// tab button on `id`'s tab strip.
    pub(super) fn tab_clicked(&mut self, ui: &mut Ui, id: SpaceId, point: Point) -> bool {
        let Some(page) = self.tab_at_point(id, point) else {
            return false;
        };
        if let Some(previous) = self.selection.enter(Surface::Space(id)) {
            self.refresh_surface(ui, previous);
        }
        self.set_space_page(ui, id, page);
        true
    }

    /// Returns the page delta if vertical wheel at desktop `point` should
    /// switch pages rather than scroll.
    fn vertical_wheel_page_delta(&self, id: SpaceId, point: Point, delta: i32) -> Option<isize> {
        if delta == 0 {
            return None;
        }
        let space = self.config.desktop.space(id)?;
        if !space.tabs().enabled {
            return None;
        }
        let on_strip = space
            .tab_strip_rect()
            .is_some_and(|strip| strip.contains(point));
        let non_scrolling_fit = self.space_page_info(id).is_some_and(|info| {
            info.key.by_group().is_none()
                && info.page_count > 1
                && self.view_layout(id).is_some_and(|layout| {
                    layout.max_scroll(self.space_content_rect(space).size()) == 0
                })
        });
        if on_strip || non_scrolling_fit {
            let steps = (delta.abs() / WHEEL_DELTA).max(1) as isize;
            Some(if delta > 0 { -steps } else { steps })
        } else {
            None
        }
    }

    /// Handles vertical mouse wheel on space `id`: switches pages when the
    /// pointer is over the tab strip or when the space uses a non-scrolling
    /// `Fit` page; otherwise scrolls items normally.
    pub(super) fn on_space_vertical_wheel(
        &mut self,
        ui: &mut Ui,
        id: SpaceId,
        point: Point,
        delta: i32,
    ) {
        if let Some(dir) = self.vertical_wheel_page_delta(id, point, delta) {
            self.step_space_page(ui, id, dir);
            return;
        }
        self.scroll_by(ui, id, point, delta);
    }
}

#[cfg(test)]
mod tests {
    use plinth_config::{Config, ConfigStore};
    use plinth_core::geometry::Rect;
    use plinth_core::{TabOrientation, TabSettings};

    use crate::fixtures::{add_item, apply, create_space};

    use super::*;

    fn tabbed_app(count: usize, orientation: TabOrientation) -> (App, SpaceId) {
        let store = ConfigStore::with_path("C:/nowhere/plinth.toml");
        let mut app = App::new(Config::new(), store, false);
        let id = create_space(&mut app.config.desktop, "Tabs", Rect::new(0, 0, 260, 260));
        apply(&mut app.config.desktop, Command::KeepSize { id });
        for n in 0..count {
            add_item(
                &mut app.config.desktop,
                id,
                &format!("C:/missing/file{n}.txt"),
            );
        }
        apply(
            &mut app.config.desktop,
            Command::SetSpaceTabs {
                id,
                tabs: TabSettings {
                    enabled: true,
                    size: 28,
                    orientation,
                    ..TabSettings::default()
                },
            },
        );
        (app, id)
    }

    #[test]
    fn counts_need_no_labels_or_items_and_a_page_turn_reuses_labels() {
        let (mut app, id) = tabbed_app(20, TabOrientation::Top);
        let first = app.space_page_info(id).unwrap();
        assert!(!app.step_space_page_state(id, -1));
        assert!(first.labels.get().is_none());
        assert!(first.items.get().is_none());

        let shown = first.items().projection.clone();
        app.view_layout(id).unwrap();
        app.view_for(Surface::Space(id));
        assert!(Arc::ptr_eq(
            &shown,
            &app.space_page_info(id).unwrap().items().projection
        ));
        assert!(app.apply_space_page(id, 1));
        let second = app.space_page_info(id).unwrap();
        assert!(std::ptr::eq(first.labels(), second.labels()));
        assert!(!Arc::ptr_eq(&shown, &second.items().projection));
        assert_eq!(
            second.items().projection.item_at(0),
            Some(shown.matched_count())
        );

        let strip_page1 = app.tab_strip_for(id).unwrap();
        app.pointer.tab_hover = Some((id, 0));
        let strip_hovered = app.tab_strip_for(id).unwrap();
        assert!(Arc::ptr_eq(&strip_page1.tabs, &strip_hovered.tabs));
        assert_eq!(strip_hovered.active, 1);
        assert_eq!(strip_hovered.hovered, Some(0));

        assert!(app.apply_space_page(id, 0));
        let strip_page0 = app.tab_strip_for(id).unwrap();
        assert!(Arc::ptr_eq(&strip_page1.tabs, &strip_page0.tabs));
        assert_eq!(strip_page0.active, 0);

        apply(
            &mut app.config.desktop,
            Command::SetSpaceTabs {
                id,
                tabs: TabSettings {
                    enabled: true,
                    size: 28,
                    orientation: TabOrientation::Bottom,
                    ..TabSettings::default()
                },
            },
        );
        let strip_bottom = app.tab_strip_for(id).unwrap();
        assert!(!Arc::ptr_eq(&strip_page0.tabs, &strip_bottom.tabs));
        assert_eq!(strip_bottom.orientation, TabOrientation::Bottom);

        app.view_cache.forget(id);
        assert!(!Rc::ptr_eq(&second, &app.space_page_info(id).unwrap()));
    }

    #[test]
    fn cached_hits_and_keyboard_order_follow_reorders_and_geometry() {
        let (mut app, id) = tabbed_app(30, TabOrientation::Top);
        let surface = Surface::Space(id);
        let first = app.space_page_info(id).unwrap();
        let original = app.surface_cells(surface)[0].0;
        apply(
            &mut app.config.desktop,
            Command::ReorderItem {
                id: original,
                index: 5,
            },
        );
        let reordered = app.space_page_info(id).unwrap();
        assert!(!Rc::ptr_eq(&first, &reordered));
        assert_ne!(app.surface_cells(surface)[0].0, original);
        apply(
            &mut app.config.desktop,
            Command::SetSpaceRect {
                id,
                rect: Rect::new(0, 0, 480, 360),
            },
        );
        let resized = app.space_page_info(id).unwrap();
        assert!(!Rc::ptr_eq(&reordered, &resized));
        apply(
            &mut app.config.desktop,
            Command::SetSpaceView {
                id,
                view: plinth_core::SpaceView::default().with_mode(ViewMode::Details),
            },
        );
        let details = app.space_page_info(id).unwrap();
        assert!(!Rc::ptr_eq(&resized, &details));
        let key = &details.key;
        let indices = plinth_core::page_items(
            key.rule,
            key.mode,
            key.content,
            key.metrics,
            key.total,
            None,
            0,
        );
        let items = app.surface_items(surface);
        let expected: Vec<_> = indices.iter().map(|&i| items[i].id).collect();
        let cells = app.surface_cells(surface);
        assert_eq!(
            cells.iter().map(|(item, _)| *item).collect::<Vec<_>>(),
            expected
        );
        assert_eq!(
            app.surface_shown_items(surface)
                .iter()
                .map(|item| item.id)
                .collect::<Vec<_>>(),
            expected
        );
        for (item, rect) in cells {
            assert_eq!(app.surface_item_at(surface, rect.center()), Some(item));
        }
    }

    #[test]
    fn page_sources_track_dpi_filters_and_folded_groups() {
        let (app, id) = tabbed_app(10, TabOrientation::Top);
        let original = app.space_page_info(id).unwrap();
        let key = || PageKey {
            revision: original.key.revision,
            total: 10,
            content: original.key.content,
            dpi: original.key.dpi,
            metrics: original.key.metrics,
            mode: original.key.mode,
            rule: Paginate::Fit,
            filter: None,
            grouping: None,
        };
        let cache = &app.view_cache.pages;
        let scaled = cache.resolve(
            id,
            PageKey {
                dpi: original.key.dpi + 0.5,
                ..key()
            },
            0,
        );
        assert!(!Rc::ptr_eq(&original, &scaled));
        let filtered = |item| {
            cache.resolve(
                id,
                PageKey {
                    filter: Some(Arc::new(FilterProjection::from_indices(10, [item]))),
                    ..key()
                },
                0,
            )
        };
        let a = filtered(1);
        let b = filtered(4);
        assert_eq!(a.items().projection.item_at(0), Some(1));
        assert_eq!(b.items().projection.item_at(0), Some(4));
        let groups = |fold| {
            cache.resolve(
                id,
                PageKey {
                    grouping: Some(Arc::new(Grouping::new(
                        vec![("A".into(), vec![1, 2]), ("B".into(), vec![4])],
                        10,
                        |name| fold && name == "A",
                    ))),
                    ..key()
                },
                0,
            )
        };
        let open = groups(false);
        let folded = groups(true);
        assert_eq!(open.items().projection.item_at(0), Some(1));
        assert_eq!(folded.items().projection.item_at(0), Some(4));
        assert_eq!(
            folded.items().grouping.as_ref().unwrap().item_at(0),
            Some(4)
        );
    }

    #[test]
    fn clicking_a_tab_switches_page_and_updates_shown_items_and_selection() {
        let (mut app, id) = tabbed_app(10, TabOrientation::Top);
        let info = app.space_page_info(id).unwrap();
        assert!(info.page_count > 1);
        let page0_items = app.surface_shown_items(Surface::Space(id));
        let first_item = page0_items[0].id;
        app.selection
            .select_items(Surface::Space(id), vec![first_item]);

        let strip_visual = app.tab_strip_for(id).unwrap();
        assert_eq!(strip_visual.tabs.len(), info.page_count);
        let tab2_center = strip_visual.tabs[1].rect.center();
        let hit_page = app.tab_at_point(id, tab2_center).unwrap();
        assert_eq!(hit_page, 1);
        assert!(app.apply_space_page(id, hit_page));

        assert_eq!(app.config.desktop.space(id).unwrap().current_page(), 1);
        assert!(
            app.selection.items.is_empty(),
            "off-page selection is pruned when switching tabs"
        );
        let page1_items = app.surface_shown_items(Surface::Space(id));
        assert_ne!(page1_items[0].id, first_item);
        assert_eq!(
            app.surface_cells(Surface::Space(id)).len(),
            page1_items.len()
        );
    }

    #[test]
    fn wheel_on_strip_or_fit_body_switches_pages() {
        let (mut app, id) = tabbed_app(10, TabOrientation::Bottom);
        let space = app.config.desktop.space(id).unwrap().clone();
        let strip_pt = space.tab_strip_rect().unwrap().center();
        let body_pt = space.content_rect().center();

        let dir = app
            .vertical_wheel_page_delta(id, strip_pt, -WHEEL_DELTA)
            .unwrap();
        assert!(app.step_space_page_state(id, dir));
        assert_eq!(app.config.desktop.space(id).unwrap().current_page(), 1);

        let dir = app
            .vertical_wheel_page_delta(id, body_pt, WHEEL_DELTA)
            .unwrap();
        assert!(app.step_space_page_state(id, dir));
        assert_eq!(app.config.desktop.space(id).unwrap().current_page(), 0);
    }

    #[test]
    fn left_tab_strip_shifts_content_and_filter_bar_without_overlap() {
        let (mut app, id) = tabbed_app(4, TabOrientation::Left);
        let (strip, content) = {
            let space = app.config.desktop.space(id).unwrap();
            let strip = space.tab_strip_rect().unwrap();
            let content = space.content_rect();
            assert_eq!(content.x, strip.right());
            (strip, space.rect().origin())
        };

        app.open_filter_state(id);
        let space = app.config.desktop.space(id).unwrap();
        let filter_rect = app.filter_bar_layout_for(id).unwrap().rect;
        assert!(filter_rect.bottom() <= space.title_height);
        assert!(!filter_rect.intersects(Rect::new(
            strip.x - content.x,
            strip.y - content.y,
            strip.width,
            strip.height,
        )));
    }

    #[test]
    fn by_group_pagination_names_tabs_after_groups_and_scrolls_overflowing_body() {
        let store = ConfigStore::with_path("C:/nowhere/plinth.toml");
        let mut app = App::new(Config::new(), store, false);
        let id = create_space(
            &mut app.config.desktop,
            "Grouped",
            Rect::new(0, 0, 260, 180),
        );
        apply(&mut app.config.desktop, Command::KeepSize { id });
        for name in [
            "apple.txt",
            "apricot.txt",
            "avocado.txt",
            "acorn.txt",
            "zebra.txt",
        ] {
            add_item(&mut app.config.desktop, id, &format!("C:/missing/{name}"));
        }
        apply(
            &mut app.config.desktop,
            Command::SetSpaceView {
                id,
                view: plinth_core::SpaceView {
                    group: Some(plinth_core::GroupBy {
                        key: plinth_core::SortKey::Name,
                        descending: false,
                    }),
                    ..plinth_core::SpaceView::default().with_mode(plinth_core::ViewMode::Details)
                },
            },
        );
        apply(
            &mut app.config.desktop,
            Command::SetSpaceTabs {
                id,
                tabs: TabSettings {
                    enabled: true,
                    size: 28,
                    orientation: TabOrientation::Top,
                    paginate: Paginate::ByGroup,
                },
            },
        );
        app.sync_grouping(id);

        let info = app.space_page_info(id).unwrap();
        assert_eq!(info.labels(), vec!["A - H", "Q - Z"]);
        assert!(info.key.by_group().is_some());
        assert_eq!(app.surface_shown_items(Surface::Space(id)).len(), 4);

        let space = app.config.desktop.space(id).unwrap().clone();
        assert_eq!(
            app.vertical_wheel_page_delta(id, space.content_rect().center(), -WHEEL_DELTA),
            None,
            "ByGroup body wheel scrolls items instead of switching tabs"
        );
        assert_eq!(
            app.vertical_wheel_page_delta(
                id,
                space.tab_strip_rect().unwrap().center(),
                -WHEEL_DELTA
            ),
            Some(1),
            "strip wheel still switches tabs under ByGroup"
        );

        assert!(app.apply_space_page(id, 1));
        let page1_items = app.surface_shown_items(Surface::Space(id));
        assert_eq!(page1_items.len(), 1);
        assert!(page1_items[0].path.ends_with("zebra.txt"));

        // Ungrouping falls back to Fit and clamps current_page cleanly.
        apply(
            &mut app.config.desktop,
            Command::SetSpaceView {
                id,
                view: plinth_core::SpaceView::default().with_mode(plinth_core::ViewMode::Details),
            },
        );
        app.sync_grouping(id);
        let fallback = app.space_page_info(id).unwrap();
        assert!(fallback.key.by_group().is_none());
        assert_eq!(fallback.labels()[0], "1");
    }
}
