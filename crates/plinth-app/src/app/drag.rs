//! App dragging: the in-progress `Drag` gesture, the drag image, and
//! dropping items within, between, and out of surfaces.

use std::path::PathBuf;

use plinth_core::geometry::{Point, Rect};
use plinth_core::{Color, Command, ItemId, ResizeEdges, Space, SpaceId};

use plinth_platform::{
    DragImage, GuidesVisual, Ui, alt_key_down, drag_threshold, space_dpi, system_accent_color,
    virtual_desktop_rect,
};

use crate::scene::{SurfaceLook, desktop_layer_drag_scene, drag_scene};

use super::columns::{ColumnResize, HeaderPress};
use super::desktop_lock::{LockedAt, quiet_while_locked};
use super::pointer::{
    PendingClickOutcome, alignment_dead_zone, resize_dead_zone, resize_edges_now,
    resolve_pending_click,
};
use super::snap::SnappedPlacement;
use super::undo::move_items_label;
use super::{App, Surface, Timer};

/// The in-progress pointer gesture on a surface, if any.
#[derive(Default)]
pub(super) enum Drag {
    #[default]
    None,
    Space {
        id: SpaceId,
        grab: Point,
    },
    /// Several selected spaces dragged together (ROADMAP F-74, D42).
    Spaces {
        ids: Vec<SpaceId>,
        starts: Vec<(SpaceId, Rect)>,
        origin: Point,
    },
    /// The left button went down on the shown tab of a group (D45): along
    /// its bar the drag reorders it, and off the bar it detaches, carrying on
    /// as `Space` (`tab_drag.rs`).
    Tab {
        id: SpaceId,
        /// Where the button went down, for the drag threshold.
        origin: Point,
        /// Where in the space it went down, which stays under the pointer
        /// once the tab detaches.
        grab: Point,
        /// The tab's index when the drag began, which the bar's scroll keeps
        /// in view until it ends.
        start: usize,
        active: bool,
    },
    Resize {
        id: SpaceId,
        edges: ResizeEdges,
        /// Where the button went down. The resize ignores small movements, so
        /// grabbing a border (to move or click the space) never resizes it.
        origin: Point,
        /// The rect the space had then, which it gets back when the pointer
        /// returns there.
        start: Rect,
        /// Whether the horizontal/vertical axes have passed the dead zone.
        /// Set once and kept, so the edge then tracks the pointer back.
        active_x: bool,
        active_y: bool,
    },
    /// The left button went down on an item. Past the drag threshold it
    /// rearranges the item within its surface; once the pointer leaves it the
    /// drag becomes a shell drag, as dragging an icon out of a folder.
    Item {
        surface: Surface,
        item: ItemId,
        origin: Point,
        active: bool,
    },
    /// Rubber-band selection over empty content.
    Marquee {
        surface: Surface,
        origin: Point,
        /// Ctrl/Shift: add to the selection instead of replacing it.
        additive: bool,
    },
    Scroll {
        id: SpaceId,
        bar: crate::scene::ScrollBar,
        origin: Point,
    },
    /// A Details header divider is being dragged.
    ColumnResize(Box<ColumnResize>),
    /// The left button went down on a Details header: a click or a reorder.
    HeaderPress(HeaderPress),
    /// A press that would move, resize, or tab a space while the desktop is
    /// locked (D57). A click still works; once it becomes a drag, the lock
    /// shows once on `at` and nothing else happens until the release.
    Refused {
        at: LockedAt,
        origin: Point,
        flashed: bool,
    },
}

impl Drag {
    /// Whether this in-progress drag belongs to space `id`.
    pub(super) fn touches_space(&self, id: SpaceId) -> bool {
        match self {
            Self::Space { id: target, .. }
            | Self::Tab { id: target, .. }
            | Self::Resize { id: target, .. }
            | Self::Scroll { id: target, .. } => *target == id,
            Self::Spaces { ids, .. } => ids.contains(&id),
            Self::Item { surface, .. } | Self::Marquee { surface, .. } => {
                *surface == Surface::Space(id)
            }
            Self::ColumnResize(resize) => resize.space() == id,
            Self::HeaderPress(press) => press.space() == id,
            Self::Refused {
                at: LockedAt::Space(target),
                ..
            } => *target == id,
            Self::None | Self::Refused { .. } => false,
        }
    }
}

impl App {
    pub(super) fn drag_to(&mut self, ui: &mut Ui, point: Point) -> bool {
        match &self.pointer.drag {
            Drag::None => false,
            Drag::Scroll { id, bar, origin } => {
                let (id, bar, origin) = (*id, *bar, *origin);
                let next = bar.drag_to(origin, point);
                if self.view_cache.scroll_to(id, bar.target, next) {
                    self.refresh_space(ui, id);
                }
                true
            }
            Drag::Item {
                surface,
                item,
                origin,
                active,
            } => {
                let (surface, item, origin, active) = (*surface, *item, *origin, *active);
                if !active {
                    let threshold = drag_threshold();
                    if (point.x - origin.x).abs() < threshold.width
                        && (point.y - origin.y).abs() < threshold.height
                    {
                        return true;
                    }
                    if self.config.desktop.is_locked() || self.template_items_refuses(surface) {
                        self.refuse_item_drag(ui, surface, origin);
                        return true;
                    }
                    self.pointer.drag = Drag::Item {
                        surface,
                        item,
                        origin,
                        active: true,
                    };
                    self.begin_drag_visual(ui, surface, item, origin, point);
                }
                // Still over the surface: rearrange (a space) or reposition (a
                // loose item). Left it: hand off to the shell, which moves the
                // file to another space or app.
                if self.surface_contains(surface, point) {
                    ui.move_drag_ghost(point);
                    match surface {
                        Surface::Space(id) => self.reorder_item_at(ui, id, item, point),
                        Surface::Desktop => self.move_desktop_item(ui, item, origin, point),
                    }
                } else {
                    self.pointer.drag = Drag::None;
                    // The shell draws the same image from here on.
                    ui.hide_drag_ghost();
                    self.drag_item_out(ui, surface, item);
                    self.end_drag_visual(ui);
                }
                true
            }
            Drag::Marquee {
                surface,
                origin,
                additive,
            } => {
                let (surface, origin, additive) = (*surface, *origin, *additive);
                self.update_marquee(ui, surface, origin, additive, point);
                true
            }
            Drag::Space { id, grab } => {
                let (id, grab) = (*id, *grab);
                if self.config.desktop.space(id).is_none() {
                    self.pointer.drag = Drag::None;
                    self.pointer.pending_fold_click = None;
                    self.clear_snap_guides(ui);
                    return false;
                }
                if let Some((pending_id, origin)) = self.pointer.pending_fold_click
                    && pending_id == id
                {
                    let threshold = drag_threshold();
                    if (point.x - origin.x).abs() < threshold.width
                        && (point.y - origin.y).abs() < threshold.height
                    {
                        return true;
                    }
                    self.pointer.pending_fold_click = None;
                }
                let (rect, snapped) = self.drag_space_to(id, grab, point);
                if let Some(rect) = rect {
                    if self.theme_for(id).tint_from_wallpaper {
                        self.refresh_space(ui, id);
                    } else {
                        ui.set_space_rect(id.0, rect);
                    }
                }
                self.update_title_drop(ui, id, point);
                self.update_snap_guides(ui, snapped, self.pointer.title_drop.is_some());
                if self.pointer.shake.feed(point, std::time::Instant::now()) {
                    self.shake_tidy_space(ui, id);
                }
                true
            }
            Drag::Spaces {
                ids,
                starts,
                origin,
            } => {
                let (ids, starts, origin) = (ids.clone(), starts.clone(), *origin);
                if ids
                    .iter()
                    .any(|&id| self.config.desktop.space(id).is_none())
                {
                    self.pointer.drag = Drag::None;
                    self.pointer.pending_fold_click = None;
                    self.clear_snap_guides(ui);
                    return false;
                }
                if self.pointer.pending_fold_click.is_some() {
                    let threshold = drag_threshold();
                    if (point.x - origin.x).abs() < threshold.width
                        && (point.y - origin.y).abs() < threshold.height
                    {
                        return true;
                    }
                    self.pointer.pending_fold_click = None;
                }
                let (moved, snapped) = self.drag_spaces_to(&ids, &starts, origin, point);
                for id in moved {
                    for peer in self.group_and_self(id) {
                        let shown = self
                            .config
                            .desktop
                            .space(peer)
                            .is_some_and(|space| self.space_is_shown(space));
                        if !shown {
                            continue;
                        }
                        if self.theme_for(peer).tint_from_wallpaper {
                            self.refresh_space(ui, peer);
                        } else if let Some(space) = self.config.desktop.space(peer) {
                            ui.set_space_rect(peer.0, self.effective_visible_rect(space));
                        }
                    }
                }
                self.update_snap_guides(ui, snapped, false);
                true
            }
            Drag::Tab { .. } => {
                self.drag_tab_to(ui, point);
                true
            }
            Drag::Resize {
                id,
                edges,
                origin,
                start,
                active_x,
                active_y,
            } => {
                let (id, edges, origin, start, active_x, active_y) =
                    (*id, *edges, *origin, *start, *active_x, *active_y);
                let grab = (origin, start);
                let (changed, snapped) =
                    self.resize_space_to(id, edges, grab, (active_x, active_y), point);
                if changed {
                    self.refresh_space(ui, id);
                }
                self.update_snap_guides(ui, snapped, false);
                true
            }
            Drag::ColumnResize(_) => {
                self.resize_column_to(ui, point);
                true
            }
            Drag::HeaderPress(_) => {
                self.drag_header_to(ui, point);
                true
            }
            Drag::Refused { .. } => {
                self.refused_drag_to(ui, point);
                true
            }
        }
    }

    pub(super) fn drag_space_to(
        &mut self,
        id: SpaceId,
        grab: Point,
        point: Point,
    ) -> (Option<Rect>, Option<SnappedPlacement>) {
        let Some(snapped) = self.snap_drag_space(id, grab, point, alt_key_down()) else {
            return (None, None);
        };
        self.undo.begin_if_none("Move space");
        // Not `commit`: runs on every pointer move; `end_drag` saves once.
        let rect = self
            .dispatch(
                Command::PlaceSpace {
                    id,
                    rect: snapped.rect,
                    resized: false,
                },
                point,
            )
            .is_applied()
            .then(|| {
                self.config
                    .desktop
                    .space(id)
                    .map(|space| self.effective_visible_rect(space))
            })
            .flatten();
        (rect, rect.map(|_| snapped))
    }

    pub(super) fn resize_space_to(
        &mut self,
        id: SpaceId,
        edges: ResizeEdges,
        (origin, start): (Point, Rect),
        active: (bool, bool),
        point: Point,
    ) -> (bool, Option<SnappedPlacement>) {
        let layout = self.layout_for(id);
        if self.config.desktop.space(id).is_none() {
            return (false, None);
        }
        let metrics = self.metrics_of(id);
        let (active_edges, active) = resize_edges_now(
            edges,
            origin,
            point,
            resize_dead_zone(metrics.cell, layout.snap),
            active,
        );
        self.pointer.drag = Drag::Resize {
            id,
            edges,
            origin,
            start,
            active_x: active.0,
            active_y: active.1,
        };
        let bypass = alt_key_down();
        let before = self.config.desktop.space(id).map(Space::rect);
        // Inside the dead zone an edge may still move to line up with another
        // space, but the axis does not join: whole cells wait for the zone.
        let fine_zone = alignment_dead_zone(layout.snap);
        let (away, _) = resize_edges_now(edges, origin, point, fine_zone, (false, false));
        if !away.any() {
            let changed = before != Some(start) && self.resize_to_rect(id, start);
            return (changed, None);
        }
        let (near_edges, _) = resize_edges_now(edges, origin, point, fine_zone, active);
        let active_edges = if near_edges == active_edges {
            active_edges
        } else {
            self.snap_resize_space(id, near_edges, point, metrics, bypass)
                .map_or(active_edges, |near| active_edges.union(near.held_edges))
        };
        if !active_edges.any() {
            return (false, None);
        }
        let Some(snapped) = self.snap_resize_space(id, active_edges, point, metrics, bypass) else {
            return (false, None);
        };
        // Already level with its neighbor, so a nudge must not make the space
        // user-sized or add an undo step.
        if active == (false, false) && before == Some(snapped.rect) {
            return (false, Some(snapped));
        }
        let applied = self.resize_to_rect(id, snapped.rect);
        let changed = applied && self.config.desktop.space(id).map(Space::rect) != before;
        (changed, applied.then_some(snapped))
    }

    /// One step of a resize drag. The space's own monitor bounds it, wherever
    /// the pointer is.
    fn resize_to_rect(&mut self, id: SpaceId, rect: Rect) -> bool {
        self.undo.begin_if_none("Resize space");
        let place = Command::PlaceSpace {
            id,
            rect,
            resized: true,
        };
        // Not `commit`: runs on every pointer move; `end_drag` saves once.
        self.dispatch(place, self.space_center(id)).is_applied()
    }

    pub(super) fn clear_snap_guides(&mut self, ui: &mut Ui) {
        if self.pointer.snap_guides.reset() {
            Self::clear_timer(ui, Timer::SnapGuides);
        }
        ui.set_snap_guides(None);
    }

    pub(super) fn on_snap_guides_timer(&mut self, ui: &mut Ui) {
        Self::clear_timer(ui, Timer::SnapGuides);
        if matches!(
            self.pointer.drag,
            Drag::Space { .. } | Drag::Spaces { .. } | Drag::Resize { .. }
        ) && let Some(visual) = self.pointer.snap_guides.on_timer()
        {
            ui.set_snap_guides(Some(visual));
        } else {
            self.clear_snap_guides(ui);
        }
    }

    /// Whether measuring guides for the active drag should stay out of captures.
    pub(super) fn drag_excludes_capture(&self) -> bool {
        match &self.pointer.drag {
            Drag::Space { id, .. } | Drag::Tab { id, .. } | Drag::Resize { id, .. } => {
                self.surface_excludes_capture(Surface::Space(*id))
            }
            Drag::Spaces { ids, .. } => ids
                .iter()
                .any(|id| self.surface_excludes_capture(Surface::Space(*id))),
            _ => false,
        }
    }

    fn update_snap_guides(
        &mut self,
        ui: &mut Ui,
        snapped: Option<SnappedPlacement>,
        suppress: bool,
    ) {
        let visual = if suppress || !self.committed_window().show_measuring_guides {
            None
        } else {
            snapped.filter(|s| !s.guides.is_empty()).map(|snapped| {
                let accent = system_accent_color().unwrap_or(Color::rgb(0, 120, 212));
                GuidesVisual {
                    bounds: snapped.bounds,
                    guides: snapped.guides,
                    dpi: snapped.dpi,
                    accent,
                    dark: self.ui_dark(),
                    exclude_capture: self.drag_excludes_capture(),
                }
            })
        };
        match self.pointer.snap_guides.update(visual) {
            super::snap::GuidesAction::None => {}
            super::snap::GuidesAction::Arm(ms) => Self::set_timer(ui, Timer::SnapGuides, ms),
            super::snap::GuidesAction::Show(visual) => ui.set_snap_guides(Some(visual)),
            super::snap::GuidesAction::Hide { clear_timer } => {
                if clear_timer {
                    Self::clear_timer(ui, Timer::SnapGuides);
                }
                ui.set_snap_guides(None);
            }
        }
    }

    /// Repositions a loose desktop item as it is dragged, so it follows the
    /// pointer at its absolute virtual-desktop position.
    pub(super) fn move_desktop_item(
        &mut self,
        ui: &mut Ui,
        item: ItemId,
        origin: Point,
        point: Point,
    ) {
        let Some(entry) = self.config.desktop.layer().item(item) else {
            return;
        };
        let start = entry.position;
        let position = Point::new(start.x + point.x - origin.x, start.y + point.y - origin.y);
        // Not `commit`: runs on every pointer move; `end_drag` saves once.
        if self
            .dispatch(Command::SetDesktopItemPosition { item, position }, point)
            .is_applied()
        {
            self.refresh_desktop_layer(ui);
        }
    }

    pub(super) fn end_drag(&mut self, ui: &mut Ui) {
        if self.end_desktop_swipe() {
            return;
        }
        self.pointer.shake.reset();
        let pending = self.pointer.pending_click.take();
        let fold_click = self.pointer.pending_fold_click.take();
        match std::mem::replace(&mut self.pointer.drag, Drag::None) {
            Drag::None | Drag::Scroll { .. } | Drag::Refused { .. } => {}
            Drag::Item {
                surface,
                item,
                active: false,
                ..
            } => {
                // A press on an already-selected item that never became a drag
                // is a plain click: collapse the selection, or start a rename
                // when it was already the only selected item. The lock keeps
                // the rename, silently.
                let outcome =
                    resolve_pending_click(pending, item, self.selection.is_selected(item));
                match quiet_while_locked(outcome, self.config.desktop.is_locked()) {
                    PendingClickOutcome::Rename => self.begin_item_rename(ui, surface, item),
                    PendingClickOutcome::Collapse => {
                        self.selection.select_only(surface, item);
                        self.refresh_surface(ui, surface);
                    }
                    PendingClickOutcome::Open => self.open_item(ui, item),
                    PendingClickOutcome::Nothing => {}
                }
            }
            Drag::Item { active: true, .. } => {
                self.finish_undo();
                self.end_drag_visual(ui);
                self.schedule_save(ui);
            }
            Drag::Marquee { surface, .. } => {
                // The selection already updated live; just drop the rectangle.
                self.pointer.marquee = None;
                self.refresh_surface(ui, surface);
            }
            Drag::Space { id, .. } => {
                self.clear_snap_guides(ui);
                // The window moved without a new scene, and the wallpaper is
                // another one on another monitor.
                if self.theme_for(id).follows_wallpaper() {
                    self.refresh_space(ui, id);
                }
                self.drop_title(ui, id);
                self.finish_undo();
                self.schedule_save(ui);
            }
            Drag::Spaces { ids, .. } => {
                self.clear_snap_guides(ui);
                for id in ids {
                    if self.theme_for(id).follows_wallpaper() {
                        self.refresh_space(ui, id);
                    }
                }
                self.finish_undo();
                self.schedule_save(ui);
            }
            Drag::Tab { active: false, .. } => {}
            Drag::Tab { active: true, .. } | Drag::Resize { .. } => {
                self.clear_snap_guides(ui);
                self.finish_undo();
                self.schedule_save(ui);
            }
            Drag::ColumnResize(resize) => self.finish_column_resize(ui, *resize),
            Drag::HeaderPress(press) => self.finish_header_press(ui, press),
        }
        if let Some((id, _)) = fold_click {
            self.set_temp_unfolded(ui, id, true);
        }
    }

    /// Fades the dragged items' slots and floats their group drag image under
    /// the pointer, as Explorer does once an icon drag starts. `origin` is
    /// where the button went down, so the image keeps the spot that was
    /// grabbed.
    pub(super) fn begin_drag_visual(
        &mut self,
        ui: &mut Ui,
        surface: Surface,
        item: ItemId,
        origin: Point,
        point: Point,
    ) {
        // The whole active set drags, as in Explorer, so the image is that set
        // rendered as it is now, before the slots fade.
        let ids = self.drag_items(item);
        self.pointer.drag_image = self.drag_image_of(surface, &ids, origin);
        self.pointer.dragged = Some((surface, ids));
        self.pointer.pending_click = None;
        if let Some(image) = &self.pointer.drag_image {
            ui.show_drag_ghost(image, point, self.surface_excludes_capture(surface));
        }
        self.refresh_surface(ui, surface);
    }

    /// The group drag image of `ids` on `surface`, grabbed at `origin` (where
    /// the button went down, in screen coordinates). `None` when the surface
    /// has no window or nothing to draw.
    pub(super) fn drag_image_of(
        &mut self,
        surface: Surface,
        ids: &[ItemId],
        origin: Point,
    ) -> Option<DragImage> {
        let id_values: Vec<u64> = ids.iter().map(|id| id.0).collect();
        let view = self.view_for(surface);
        let layout = self.surface_layout(surface);
        let metrics = self.surface_metrics(surface);
        let palette = self.surface_palette(surface);
        let rect = self.surface_window_rect(surface)?;
        let grab = Point::new(origin.x - rect.x, origin.y - rect.y);
        let scene = match surface {
            Surface::Space(id) => {
                let entry = self.config.desktop.space(id)?;
                let look = SurfaceLook {
                    theme: entry.theme(&self.config.theme),
                    palette: &palette,
                    layout,
                    metrics,
                    scale: space_dpi(id.0),
                    icon_shade: self.icon_shade_for(id),
                };
                drag_scene(entry, ids, look, view, &mut self.icons)
            }
            Surface::Desktop => desktop_layer_drag_scene(
                self.config.desktop.layer(),
                virtual_desktop_rect().origin(),
                ids,
                SurfaceLook {
                    theme: &self.config.theme,
                    palette: &palette,
                    layout,
                    metrics,
                    scale: 1.0,
                    icon_shade: None,
                },
                view,
                &mut self.icons,
            ),
        };
        DragImage::of_selection(&scene, &id_values, grab)
    }

    pub(super) fn end_drag_visual(&mut self, ui: &mut Ui) {
        ui.hide_drag_ghost();
        self.pointer.drag_image = None;
        if let Some((surface, _)) = self.pointer.dragged.take() {
            self.refresh_surface(ui, surface);
        }
    }

    /// Places the dragged item in the slot under `point`, reflowing the space.
    /// Used while an item is dragged within its own space. A space that keeps
    /// sorted never rearranges (D17); a drag out still works.
    pub(super) fn reorder_item_at(
        &mut self,
        ui: &mut Ui,
        space: SpaceId,
        item: ItemId,
        point: Point,
    ) {
        if self.reorder_item_step(space, item, point) {
            self.refresh_space(ui, space);
        }
    }

    pub(super) fn reorder_item_step(&mut self, space: SpaceId, item: ItemId, point: Point) -> bool {
        if self.filter.has_active_filter(space)
            || self.config.desktop.space(space).is_some_and(|s| {
                s.order_is_fixed() || (!s.is_lens() && !s.item_filter().is_empty())
            })
        {
            return false;
        }
        let Some(layout) = self.view_layout(space) else {
            return false;
        };
        let moving = self.drag_items(item);
        let target = self.config.desktop.space(space).and_then(|space| {
            let content = self.space_content_rect(space);
            let point = Point::new(point.x - content.x, point.y - content.y);
            let local = layout.layout_point(point, self.scroll_of(space.id));
            let index = layout.drop_index(local)?;
            let current = space.items().iter().position(|entry| entry.id == item)?;
            Some((index, current))
        });
        let Some((index, current)) = target else {
            return false;
        };
        if index == current {
            return false;
        }
        self.undo.begin_if_none(move_items_label(moving.len()));
        let command = if moving.len() > 1 {
            Command::ReorderItems { ids: moving, index }
        } else {
            Command::ReorderItem { id: item, index }
        };
        // Not `commit`: runs on every pointer move; `end_drag` saves once.
        self.dispatch(command, point).is_applied()
    }

    /// Drags an item out like Explorer. Wherever it lands, the drop target
    /// alone decides what happens to the file, and has finished by the time
    /// the drag returns. The item leaves the space only if its file is gone
    /// (moved elsewhere); after a copy, link, or cancel it stays, as in
    /// Explorer. Drops on spaces arrive as `FilesDropped` after this returns
    /// and move the item between spaces.
    ///
    /// Plinth must never move the file itself here. It used to move a
    /// file dropped on the desktop back out of storage even when the desktop
    /// had copied it, which left `- Copy` and ` (2)` duplicates behind.
    pub(super) fn drag_item_out(&mut self, ui: &mut Ui, surface: Surface, item: ItemId) {
        // Dragging an item that is part of the active set drags the whole set,
        // as Explorer does; otherwise just that one item.
        let ids = self.drag_items(item);
        let (paths, positions): (Vec<PathBuf>, Vec<Point>) =
            self.item_cells(surface, &ids).into_iter().unzip();
        if paths.is_empty() {
            self.undo.cancel();
            match surface {
                Surface::Space(id) => self.prune_missing(id),
                Surface::Desktop => self.resync_desktop_layer(ui),
            }
            return;
        }
        let Some(result) = ui.drag_out(&paths, &positions, self.pointer.drag_image.as_ref()) else {
            self.undo.cancel();
            match surface {
                Surface::Space(id) => self.prune_missing(id),
                Surface::Desktop => self.resync_desktop_layer(ui),
            }
            return;
        };
        tracing::debug!(?result, files = paths.len(), "item drag ended");
        if result.effect != plinth_platform::DragEffect::None {
            for path in &paths {
                self.rules.remember_drag(path);
            }
        }
        // A drop on a space already finished the open undo entry; a drag out
        // to Explorer is owned by Explorer's undo (ROADMAP D11).
        self.undo.cancel();
        // The drop target may have moved some dragged files out; verify only
        // matching items in normal spaces off the UI thread, and reconcile the
        // loose desktop layer.
        self.prune_missing_paths(&paths);
        self.resync_desktop_layer(ui);
        self.dismiss_peek(ui, super::visibility::PeekDismiss::DragOut);
    }

    pub(super) fn shake_tidy_space(&mut self, ui: &mut Ui, id: SpaceId) {
        if self.tidy_space(id) {
            self.refresh_space(ui, id);
        }
    }

    pub(super) fn tidy_space(&mut self, id: SpaceId) -> bool {
        if self.config.desktop.is_locked() || self.is_effectively_folded(id) {
            return false;
        }
        let Some(space) = self.config.desktop.space(id) else {
            return false;
        };
        if space.locked() || space.is_lens() || space.items().is_empty() {
            return false;
        }
        if self.undo.is_recording() {
            self.undo.set_label("Tidy space");
        } else {
            self.undo.begin_if_none("Tidy space");
        }
        self.dispatch(Command::Reflow { id }, self.space_center(id))
            .is_applied()
    }
}

#[cfg(test)]
mod tests {
    use plinth_config::ConfigStore;

    use super::*;
    use crate::fixtures;

    fn app_with_scattered_space() -> (App, SpaceId, ItemId, ItemId, Point, Point) {
        let p1 = Point::new(180, 120);
        let p2 = Point::new(50, 90);
        let text = format!(
            r#"
            version = 2
            [[desktop.spaces]]
            id = 1
            title = "Apps"
            rect = {{ x = 0, y = 0, width = 320, height = 240 }}
            [[desktop.spaces.items]]
            id = 1
            path = "C:/a.lnk"
            label = "a"
            position = {{ x = {}, y = {} }}
            [[desktop.spaces.items]]
            id = 2
            path = "C:/b.lnk"
            label = "b"
            position = {{ x = {}, y = {} }}
            "#,
            p1.x, p1.y, p2.x, p2.y
        );
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let seq = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "plinth-drag-test-{}-{seq}.toml",
            std::process::id()
        ));
        std::fs::write(&path, text).unwrap();
        let store = ConfigStore::with_path(&path);
        let config = store.load().unwrap();
        let _ = std::fs::remove_file(&path);
        let app = App::new(config, store, false);
        (app, SpaceId(1), ItemId(1), ItemId(2), p1, p2)
    }

    #[test]
    fn tidy_space_reflows_scattered_items_as_one_undo_entry() {
        let (mut app, id, first, second, p1, p2) = app_with_scattered_space();
        assert_eq!(
            app.config
                .desktop
                .space(id)
                .unwrap()
                .item(first)
                .unwrap()
                .position,
            p1
        );
        assert_eq!(
            app.config
                .desktop
                .space(id)
                .unwrap()
                .item(second)
                .unwrap()
                .position,
            p2
        );

        assert!(app.tidy_space(id));
        app.finish_undo();

        let layout = app.layout_for(id);
        let space = app.config.desktop.space(id).unwrap();
        assert_eq!(space.item(first).unwrap().position, layout.grid_position(0));
        assert_eq!(
            space.item(second).unwrap().position,
            layout.grid_position(1)
        );
        assert_eq!(app.undo.undo_label(), Some("Tidy space"));
        assert!(!app.undo.is_recording());
    }

    #[test]
    fn tidy_space_ignores_locked_folded_lens_and_desktop_locked_spaces() {
        let (mut app, id, _, _, _, _) = app_with_scattered_space();
        fixtures::apply(&mut app.config.desktop, Command::ToggleLock { id });
        assert!(!app.tidy_space(id));
        fixtures::apply(&mut app.config.desktop, Command::ToggleLock { id });

        fixtures::apply(
            &mut app.config.desktop,
            Command::SetFolded { id, folded: true },
        );
        assert!(!app.tidy_space(id));
        fixtures::apply(
            &mut app.config.desktop,
            Command::SetFolded { id, folded: false },
        );

        fixtures::apply(
            &mut app.config.desktop,
            Command::SetDesktopLocked { on: true },
        );
        assert!(!app.tidy_space(id));
        fixtures::apply(
            &mut app.config.desktop,
            Command::SetDesktopLocked { on: false },
        );

        let lens = fixtures::create_lens(
            &mut app.config.desktop,
            "Downloads",
            Rect::new(400, 0, 240, 180),
            "C:/Downloads",
        );
        assert!(!app.tidy_space(lens));
    }

    #[test]
    fn drag_excludes_capture_mirrors_dragged_space_flags() {
        let (mut app, a, _, _, _, _) = app_with_scattered_space();
        let b = fixtures::create_space(&mut app.config.desktop, "B", Rect::new(360, 0, 240, 180));
        assert!(!app.drag_excludes_capture());

        fixtures::apply(
            &mut app.config.desktop,
            Command::SetSpaceExcludeCapture { id: a, on: true },
        );
        app.pointer.drag = Drag::Space {
            id: a,
            grab: Point::ZERO,
        };
        assert!(app.drag_excludes_capture());
        app.pointer.drag = Drag::Space {
            id: b,
            grab: Point::ZERO,
        };
        assert!(!app.drag_excludes_capture());
        app.pointer.drag = Drag::Resize {
            id: a,
            edges: ResizeEdges::default(),
            origin: Point::ZERO,
            start: Rect::new(0, 0, 200, 200),
            active_x: false,
            active_y: false,
        };
        assert!(app.drag_excludes_capture());
        app.pointer.drag = Drag::Tab {
            id: a,
            origin: Point::ZERO,
            grab: Point::ZERO,
            start: 0,
            active: true,
        };
        assert!(app.drag_excludes_capture());
        app.pointer.drag = Drag::Spaces {
            ids: vec![b, a],
            starts: Vec::new(),
            origin: Point::ZERO,
        };
        assert!(app.drag_excludes_capture());
    }
}
