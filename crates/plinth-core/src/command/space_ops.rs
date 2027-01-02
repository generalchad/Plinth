//! Commands that create, remove, move, size, and restyle spaces.

use std::collections::HashSet;
use std::sync::Arc;

use super::{CommandOutcome, cap_to_bounds};
use crate::desktop::Desktop;
use crate::fold::FoldSettings;
use crate::geometry::{Point, Rect, Size};
use crate::grouping::Grouping;
use crate::icon::SpaceIcon;
use crate::id::SpaceId;
use crate::item::Item;
use crate::layout::{
    GridSpec, arrange_space, clamp_to_bounds, fit_size, position_items, resize_in_place,
    resize_rect, resolve_collisions_pinned, rows_width, snap_rect, whole_rows_in,
};
use crate::sort::SortRule;
use crate::source::{ItemFilter, LensTitle, SpaceSource};
use crate::space::{ResizeEdges, Space, SpaceLook};
use crate::space_settings::SpaceSettings;
use crate::tabs::TabSettings;
use crate::template::LayoutTemplateMode;
use crate::view::SpaceView;
use crate::view_layout::ViewMetrics;

impl Desktop {
    pub(super) fn apply_create_space(
        &mut self,
        title: String,
        rect: Rect,
        locked: bool,
        icon: SpaceIcon,
        view: SpaceView,
        bounds: Rect,
    ) -> CommandOutcome {
        let rect = clamp_to_bounds(rect, bounds);
        let page = self.active_page_for(None);
        let id = self.add_space(title, rect);
        if let Some(space) = self.space_mut(id) {
            space.locked = locked;
            space.icon = icon;
            space.view = view.clamped();
            space.page = page;
        }
        CommandOutcome::Applied
    }

    pub(super) fn apply_delete_space(&mut self, id: SpaceId) -> CommandOutcome {
        self.hand_off_active_tab(id);
        match self.remove_space(id) {
            Some(_) => CommandOutcome::Applied,
            None => CommandOutcome::NotFound,
        }
    }

    /// Removes every listed space first, then inserts the restored ones in
    /// index order, so each lands at the index it was recorded at while the
    /// spaces around it are as they were.
    pub(super) fn apply_restore_spaces(
        &mut self,
        mut spaces: Vec<(SpaceId, Option<(usize, Space)>)>,
        layout: GridSpec,
    ) -> CommandOutcome {
        if !self.can_restore(&spaces) {
            return CommandOutcome::Rejected;
        }
        for (id, state) in &mut spaces {
            let Some(removed) = self.remove_space(*id) else {
                continue;
            };
            let restored = state.as_mut().map(|(_, space)| space);
            let items = keep_lens_items(removed, restored, layout);
            self.retire_items(items);
        }
        spaces.sort_by_key(|(_, state)| state.as_ref().map(|(index, _)| *index));
        for (index, space) in spaces.into_iter().filter_map(|(_, state)| state) {
            self.note_ids(&space);
            let index = index.min(self.spaces.len());
            self.spaces.insert(index, space);
        }
        CommandOutcome::Applied
    }

    /// Whether `apply_restore_spaces` may apply `spaces`; see
    /// `Command::RestoreSpaces` for the rules.
    fn can_restore(&self, spaces: &[(SpaceId, Option<(usize, Space)>)]) -> bool {
        let listed: Vec<SpaceId> = spaces.iter().map(|(id, _)| *id).collect();
        let unique = listed
            .iter()
            .enumerate()
            .all(|(index, id)| !listed[..index].contains(id));
        let ids_match = spaces
            .iter()
            .all(|(id, state)| state.as_ref().is_none_or(|(_, space)| space.id == *id));
        if !unique || !ids_match {
            return false;
        }
        let mut restored = HashSet::new();
        spaces
            .iter()
            .filter_map(|(_, state)| state.as_ref())
            .flat_map(|(_, space)| space.items())
            .all(|item| {
                let held_elsewhere = self
                    .space_containing(item.id)
                    .is_some_and(|holder| !listed.contains(&holder));
                restored.insert(item.id) && !held_elsewhere && self.layer.item(item.id).is_none()
            })
    }

    pub(super) fn apply_rename_space(&mut self, id: SpaceId, title: String) -> CommandOutcome {
        self.with_space(id, |space| {
            space.title = title;
            if let SpaceSource::Folder(view) = &mut space.source {
                view.title = LensTitle::Custom;
            }
            CommandOutcome::Applied
        })
    }

    pub(super) fn apply_set_space_view(
        &mut self,
        id: SpaceId,
        view: SpaceView,
        layout: GridSpec,
        bounds: Rect,
    ) -> CommandOutcome {
        self.with_space(id, |space| {
            let view = view.clamped();
            let kept = space.keeps_sorted();
            let previous = space.view.sort;
            let had_cells = !space.view.mode.rows_fill_width();
            space.view = view;
            // Its rows are as wide as the space, so a width that hugged a few
            // icons would cut them short.
            if had_cells && space.view.mode.rows_fill_width() && space.sizes_itself() {
                let size = Size::new(rows_width(layout), space.rect.height);
                resize_in_place(space, size, bounds);
            }
            // Turning the choice on, or changing the rule it holds, sorts at
            // once, so a space never claims an order it does not hold. A lens
            // leaves it to the watch worker, which rebuilds the list.
            if space.keeps_sorted() && (space.view.sort != previous || !kept) && !space.is_lens() {
                space.view.sort.sort_items(&mut space.items);
                position_items(space, layout);
            }
            CommandOutcome::Applied
        })
    }

    pub(super) fn apply_set_space_filter(
        &mut self,
        id: SpaceId,
        filter: ItemFilter,
    ) -> CommandOutcome {
        self.with_space(id, |space| {
            if space.is_lens() {
                return CommandOutcome::Rejected;
            }
            space.filter = filter.clamped();
            CommandOutcome::Applied
        })
    }

    pub(super) fn apply_set_space_tabs(
        &mut self,
        id: SpaceId,
        tabs: TabSettings,
    ) -> CommandOutcome {
        self.with_space(id, |space| {
            space.tabs = tabs.clamped();
            CommandOutcome::Applied
        })
    }

    pub(super) fn apply_set_space_page(&mut self, id: SpaceId, page: usize) -> CommandOutcome {
        self.with_space(id, |space| {
            space.current_page = page;
            CommandOutcome::Applied
        })
    }

    pub(super) fn apply_set_space_icon(&mut self, id: SpaceId, icon: SpaceIcon) -> CommandOutcome {
        self.with_space(id, |space| {
            space.icon = icon;
            CommandOutcome::Applied
        })
    }

    pub(super) fn apply_set_space_privacy(&mut self, id: SpaceId, on: bool) -> CommandOutcome {
        self.with_space(id, |space| {
            space.privacy = on;
            CommandOutcome::Applied
        })
    }

    pub(super) fn apply_set_space_exclude_capture(
        &mut self,
        id: SpaceId,
        on: bool,
    ) -> CommandOutcome {
        self.with_space(id, |space| {
            space.exclude_capture = on;
            CommandOutcome::Applied
        })
    }

    pub(super) fn apply_set_space_never_hide(&mut self, id: SpaceId, on: bool) -> CommandOutcome {
        self.with_space(id, |space| {
            space.never_hide = on;
            CommandOutcome::Applied
        })
    }

    pub(super) fn apply_move_space(
        &mut self,
        id: SpaceId,
        delta: Point,
        layout: GridSpec,
        bounds: Rect,
    ) -> CommandOutcome {
        self.with_space(id, |space| {
            if space.locked {
                return CommandOutcome::Rejected;
            }
            let moved = space.rect.offset(delta.x, delta.y);
            space.rect = clamp_to_bounds(snap_rect(moved, layout.snap), bounds);
            space.invalidate_home();
            CommandOutcome::Applied
        })
    }

    pub(super) fn apply_move_spaces(
        &mut self,
        raw_ids: &[SpaceId],
        delta: Point,
        bounds: Rect,
    ) -> CommandOutcome {
        let mut ids = Vec::with_capacity(raw_ids.len());
        for &id in raw_ids {
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
        if ids.is_empty() {
            return CommandOutcome::Rejected;
        }
        let mut union: Option<Rect> = None;
        for &id in &ids {
            let Some(space) = self.space(id) else {
                return CommandOutcome::NotFound;
            };
            if space.locked {
                return CommandOutcome::Rejected;
            }
            union = Some(match union {
                Some(acc) => acc.union(space.rect),
                None => space.rect,
            });
        }
        let Some(union) = union else {
            return CommandOutcome::Rejected;
        };
        let clamped = clamp_to_bounds(union.offset(delta.x, delta.y), bounds);
        let dx = clamped.x - union.x;
        let dy = clamped.y - union.y;
        for id in ids {
            if let Some(space) = self.space_mut(id) {
                space.rect = space.rect.offset(dx, dy);
                space.invalidate_home();
            }
        }
        CommandOutcome::Applied
    }

    pub(super) fn apply_set_space_rect(
        &mut self,
        id: SpaceId,
        rect: Rect,
        layout: GridSpec,
        bounds: Rect,
    ) -> CommandOutcome {
        self.with_space(id, |space| {
            if space.locked {
                return CommandOutcome::Rejected;
            }
            space.rect = clamp_to_bounds(snap_rect(rect, layout.snap), bounds);
            space.invalidate_home();
            CommandOutcome::Applied
        })
    }

    pub(super) fn apply_place_space(
        &mut self,
        id: SpaceId,
        rect: Rect,
        resized: bool,
        layout: GridSpec,
        bounds: Rect,
    ) -> CommandOutcome {
        self.with_space(id, |space| {
            if space.locked || (resized && space.folded) {
                return CommandOutcome::Rejected;
            }
            let valid = if resized {
                Rect::new(rect.x, rect.y, rect.width.max(1), rect.height.max(1))
            } else {
                rect
            };
            space.rect = clamp_to_bounds(valid, bounds);
            if resized {
                space.user_sized = true;
                position_items(space, layout);
            }
            space.invalidate_home();
            CommandOutcome::Applied
        })
    }

    pub(super) fn apply_resize_space(
        &mut self,
        id: SpaceId,
        edges: ResizeEdges,
        to: Point,
        metrics: ViewMetrics,
        layout: GridSpec,
        bounds: Rect,
    ) -> CommandOutcome {
        self.with_space(id, |space| {
            if space.locked || space.folded || !edges.any() {
                return CommandOutcome::Rejected;
            }
            let min = crate::layout::resize_min_size(space, metrics, layout);
            let resized = resize_rect(space.rect, edges, to, min, layout.snap, bounds);
            space.rect = if layout.fit_to_grid {
                crate::layout::fit_resized_rect(space, resized, edges, metrics, bounds, 0)
            } else {
                resized
            };
            space.user_sized = true;
            position_items(space, layout);
            space.invalidate_home();
            CommandOutcome::Applied
        })
    }

    pub(super) fn apply_fit_to_contents(
        &mut self,
        id: SpaceId,
        metrics: ViewMetrics,
        grouping: Option<Arc<Grouping>>,
        layout: GridSpec,
        bounds: Rect,
    ) -> CommandOutcome {
        self.with_space(id, |space| {
            if space.locked || space.is_lens() {
                return CommandOutcome::Rejected;
            }
            space.title_height = layout.title_height;
            space.user_sized = false;
            let size = fit_size(space, metrics, grouping, layout, bounds);
            let shown = if space.sizes_itself() {
                whole_rows_in(bounds.size(), size, space, metrics)
            } else {
                Size::new(size.width.min(bounds.width), size.height.min(bounds.height))
            };
            let rect = Rect::from_point_size(space.rect.origin(), shown);
            space.rect = clamp_to_bounds(rect, bounds);
            position_items(space, layout);
            space.invalidate_home();
            CommandOutcome::Applied
        })
    }

    pub(super) fn apply_resume_auto_size(
        &mut self,
        id: SpaceId,
        layout: GridSpec,
        bounds: Rect,
    ) -> CommandOutcome {
        self.with_space(id, |space| {
            if space.locked {
                return CommandOutcome::Rejected;
            }
            space.user_sized = false;
            arrange_space(space, layout, bounds);
            space.invalidate_home();
            CommandOutcome::Applied
        })
    }

    pub(super) fn apply_keep_size(&mut self, id: SpaceId) -> CommandOutcome {
        self.with_space(id, |space| {
            space.user_sized = true;
            CommandOutcome::Applied
        })
    }

    pub(super) fn apply_reflow(
        &mut self,
        id: SpaceId,
        layout: GridSpec,
        bounds: Rect,
    ) -> CommandOutcome {
        self.with_space(id, |space| {
            if space.locked {
                // A locked space keeps its size; the scale still reaches its
                // title height and item positions.
                space.title_height = layout.title_height;
                position_items(space, layout);
            } else {
                // `arrange_space` resizes auto spaces, reflows user-sized
                // ones, and applies the title height either way.
                arrange_space(space, layout, bounds);
            }
            CommandOutcome::Applied
        })
    }

    pub(super) fn apply_sort_space(
        &mut self,
        id: SpaceId,
        rule: SortRule,
        layout: GridSpec,
    ) -> CommandOutcome {
        self.with_space(id, |space| {
            space.view.sort = rule;
            rule.sort_items(&mut space.items);
            position_items(space, layout);
            CommandOutcome::Applied
        })
    }

    pub(super) fn apply_customize_space(
        &mut self,
        id: SpaceId,
        on: bool,
        seed: SpaceLook,
    ) -> CommandOutcome {
        self.with_space(id, |space| {
            if on && space.look.is_none() {
                space.look = Some(seed.clamped());
            }
            space.custom = on;
            CommandOutcome::Applied
        })
    }

    pub(super) fn apply_set_space_look(
        &mut self,
        id: SpaceId,
        custom: bool,
        look: Option<SpaceLook>,
    ) -> CommandOutcome {
        self.with_space(id, |space| {
            space.look = look.map(SpaceLook::clamped);
            space.custom = custom;
            CommandOutcome::Applied
        })
    }

    pub(super) fn apply_set_space_settings(
        &mut self,
        id: SpaceId,
        settings: SpaceSettings,
    ) -> CommandOutcome {
        self.with_space(id, |space| {
            space.put_settings(settings);
            CommandOutcome::Applied
        })
    }

    pub(super) fn apply_restore_item_order(
        &mut self,
        id: SpaceId,
        order: &[(crate::id::ItemId, Point)],
    ) -> CommandOutcome {
        self.with_space(id, |space| {
            if space.is_lens() {
                return CommandOutcome::Rejected;
            }
            space.apply_item_order(order);
            CommandOutcome::Applied
        })
    }

    pub(super) fn apply_toggle_lock(&mut self, id: SpaceId) -> CommandOutcome {
        self.with_space(id, |space| {
            space.locked = !space.locked;
            CommandOutcome::Applied
        })
    }

    pub(super) fn apply_toggle_fold(&mut self, id: SpaceId) -> CommandOutcome {
        self.with_space(id, |space| {
            space.folded = !space.folded;
            CommandOutcome::Applied
        })
    }

    pub(super) fn apply_set_folded(&mut self, id: SpaceId, folded: bool) -> CommandOutcome {
        self.with_space(id, |space| {
            space.folded = folded;
            CommandOutcome::Applied
        })
    }

    pub(super) fn apply_set_space_fold(
        &mut self,
        id: SpaceId,
        fold: Option<FoldSettings>,
    ) -> CommandOutcome {
        self.with_space(id, |space| {
            space.fold = fold.map(FoldSettings::clamped);
            CommandOutcome::Applied
        })
    }

    pub(super) fn apply_set_space_animations(
        &mut self,
        id: SpaceId,
        animations: Option<crate::animation::Animations>,
    ) -> CommandOutcome {
        self.with_space(id, |space| {
            space.animations = animations.map(crate::animation::Animations::clamped);
            CommandOutcome::Applied
        })
    }

    pub(super) fn apply_auto_arrange(
        &mut self,
        id: SpaceId,
        layout: GridSpec,
        bounds: Rect,
    ) -> CommandOutcome {
        self.with_space(id, |space| {
            arrange_space(space, layout, bounds);
            if !space.locked {
                cap_to_bounds(space, layout, bounds);
            }
            space.invalidate_home();
            CommandOutcome::Applied
        })
    }

    pub(super) fn apply_snap_all(&mut self, layout: GridSpec, bounds: Rect) -> CommandOutcome {
        let active: HashSet<SpaceId> = self
            .spaces
            .iter()
            .filter(|space| self.is_space_on_active_page(space.id))
            .map(|space| space.id)
            .collect();
        let template_locked: HashSet<SpaceId> = self
            .spaces
            .iter()
            .filter(|space| self.template_space_mode(space.id) == LayoutTemplateMode::Locked)
            .map(|space| space.id)
            .collect();
        for space in self.spaces.iter_mut().filter(|space| {
            !space.locked && !template_locked.contains(&space.id) && active.contains(&space.id)
        }) {
            space.rect = clamp_to_bounds(snap_rect(space.rect, layout.snap), bounds);
            space.invalidate_home();
        }
        resolve_collisions_pinned(
            &mut self.spaces,
            layout.gap,
            bounds,
            |space| active.contains(&space.id),
            |space| space.locked || template_locked.contains(&space.id),
        );
        CommandOutcome::Applied
    }

    pub(super) fn apply_set_space_monitor(
        &mut self,
        id: SpaceId,
        monitor: Option<crate::monitor::MonitorId>,
        monitors: &[crate::monitor::MonitorInfo],
    ) -> CommandOutcome {
        let target_page = self.active_page_for(monitor.as_ref());
        self.with_space(id, |space| {
            if space.locked {
                return CommandOutcome::Rejected;
            }
            let Some(target_id) = monitor else {
                space.monitor = None;
                space.home_rect = None;
                space.parked = false;
                space.page = target_page;
                return CommandOutcome::Applied;
            };
            let Some(target) = monitors.iter().find(|candidate| candidate.id == target_id) else {
                return CommandOutcome::Rejected;
            };
            let home = space.home_rect.unwrap_or_else(|| {
                crate::placement::find_monitor_for_rect(space.rect, monitors).map_or_else(
                    || Rect::new(0, 0, space.rect.width.max(1), space.rect.height.max(1)),
                    |current| crate::placement::physical_to_logical_home(space.rect, current),
                )
            });
            let new_rect = crate::placement::logical_home_to_physical(home, target);
            let changed_monitor = space.monitor.as_ref() != Some(&target.id);
            space.rect = new_rect;
            space.monitor = Some(target.id.clone());
            space.home_rect = Some(crate::placement::physical_to_logical_home(new_rect, target));
            space.parked = false;
            if changed_monitor {
                space.page = target_page;
            }
            CommandOutcome::Applied
        })
    }

    pub(super) fn apply_monitor_topology(
        &mut self,
        monitors: &[crate::monitor::MonitorInfo],
    ) -> CommandOutcome {
        if monitors.is_empty() {
            return CommandOutcome::Applied;
        }
        for space in &mut self.spaces {
            let reconciled = crate::placement::reconcile_space_monitor(
                space.rect,
                space.monitor.as_ref(),
                space.home_rect,
                monitors,
            );
            space.rect = reconciled.rect;
            space.monitor = reconciled.monitor;
            space.home_rect = reconciled.home_rect;
            space.parked = reconciled.parked;
            if let Some(page_id) = space.page
                && !self
                    .pages
                    .iter()
                    .any(|page| page.id == page_id && page.monitor == space.monitor)
            {
                space.page = None;
            }
        }
        CommandOutcome::Applied
    }
}

/// Gives `restored`, a lens undo brought back without items, the ones `removed`
/// holds if it shows the same folder, and returns the items nothing keeps: the
/// folder has not changed, so they are still right, and the lens's worker
/// builds a new list if its rules did. They are placed again if the size
/// changed, since a resized space flows them into other columns.
fn keep_lens_items(
    mut removed: Space,
    restored: Option<&mut Space>,
    layout: GridSpec,
) -> Vec<Item> {
    let items = std::mem::take(&mut removed.items);
    let Some(restored) = restored else {
        return if removed.is_lens() { items } else { Vec::new() };
    };
    if !restored.is_lens() {
        return Vec::new();
    }
    if removed.folder_view().map(|view| &view.path) != restored.folder_view().map(|view| &view.path)
    {
        return items;
    }
    restored.items = items;
    if removed.rect.size() != restored.rect.size() {
        position_items(restored, layout);
    }
    Vec::new()
}
