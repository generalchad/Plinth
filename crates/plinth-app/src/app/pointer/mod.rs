//! `App` pointer gestures: selection, drag, resize, and the marquee.

mod hover;
mod math;
mod shake;
mod space_events;

pub(in crate::app) use math::hidden_title_drag_grab;
use math::{DoubleClickTarget, double_click_target};
pub(super) use math::{
    alignment_dead_zone, resize_dead_zone, resize_edges_now, right_drag_started,
};

use plinth_core::fold::FoldOpenMode;
use plinth_core::geometry::{Point, Rect};
use plinth_core::{FoldButtonVisibility, ItemId, ResizeEdges, SpaceId};

use plinth_platform::{CheckBoxMode, DragImage, Ui, drag_threshold};

use crate::settings::STATUS_BUTTONS;

use super::desktop_lock::LockedAt;
use super::drag::Drag;

use super::selection::marquee_selection;
use super::view::CHANGE_VIEW;

use super::{App, RESIZE_BORDER, Surface, Timer};

/// A left press on an already-selected item without Ctrl/Shift, resolved on
/// release if it did not become a drag.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PendingClick {
    /// The item was part of a multi-selection: collapse the selection to it,
    /// so dragging one member moves the whole group but a plain click selects
    /// just this item.
    Collapse(ItemId),
    /// The item was already the only selected one: a second click starts an
    /// inline rename, as a slow double-click does in Explorer.
    Rename(ItemId),
    /// Single-click mode: release opens the item unless dragged past the
    /// threshold (ROADMAP F-81, D44).
    Open(ItemId),
}

/// Classifies a plain (no Ctrl/Shift) press on an already-selected item.
fn pending_click(selected: &[ItemId], item: ItemId) -> PendingClick {
    if selected == [item] {
        PendingClick::Rename(item)
    } else {
        PendingClick::Collapse(item)
    }
}

/// What releasing such a press does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PendingClickOutcome {
    Rename,
    Collapse,
    Open,
    Nothing,
}

pub(super) fn resolve_pending_click(
    pending: Option<PendingClick>,
    item: ItemId,
    still_selected: bool,
) -> PendingClickOutcome {
    match pending {
        Some(PendingClick::Rename(pending_item)) if pending_item == item && still_selected => {
            PendingClickOutcome::Rename
        }
        Some(PendingClick::Collapse(pending_item)) if pending_item == item && still_selected => {
            PendingClickOutcome::Collapse
        }
        Some(PendingClick::Open(pending_item)) if pending_item == item && still_selected => {
            PendingClickOutcome::Open
        }
        _ => PendingClickOutcome::Nothing,
    }
}

/// The transient pointer state: the drag in progress, what is hovered, the
/// rubber-band rectangle, and the drag image. Other modules read it through
/// these methods rather than its fields, so the hover, the drag, and the drag
/// image stay in step.
#[derive(Default)]
pub(super) struct PointerState {
    pub(super) drag: Drag,
    pub(super) pending_click: Option<PendingClick>,
    /// An item pressed with the right button, not yet dragged. Past the drag
    /// threshold it becomes a shell drag, as a right drag does in Explorer.
    pub(super) right_press: Option<(Surface, ItemId, Point)>,
    /// Whether a right drag ran since the last right press. Its release is
    /// consumed by the shell's drag loop, so Plinth must not also open its
    /// own menu on the next right release.
    pub(super) right_dragged: bool,
    /// A right press on empty desktop layer space, and whether it has crossed
    /// the drag threshold to become a lasso selection (ROADMAP D27).
    pub(super) right_lasso: Option<(Point, bool)>,
    /// The space the pointer is over, which shows its scroll bar while it
    /// auto-hides and lifts hover opacity to 100 %.
    pub(super) over: Option<SpaceId>,
    /// The space an external OLE drag is currently hovering over.
    pub(super) drag_over: Option<SpaceId>,
    pub(super) hovered: Option<(Surface, ItemId)>,
    /// The status-bar view button the pointer is over, and its surface.
    pub(super) status_hover: Option<(Surface, usize)>,
    /// The tab strip button `(space, page_index)` the pointer is over.
    pub(super) tab_hover: Option<(SpaceId, usize)>,
    /// The title bar tab `(space, tab_index)` the pointer is over, on a
    /// space that is a tab of a group.
    pub(super) title_tab_hover: Option<(SpaceId, usize)>,
    /// Where releasing the title drag in progress would merge (D45).
    pub(super) title_drop: Option<super::tab_drag::TitleDrop>,
    /// The Details Status cell `(space, item, cell_origin)` the pointer is over
    /// inside a OneDrive lens, for showing the cloud status tooltip.
    pub(super) status_cell_hover: Option<(SpaceId, ItemId, Point)>,
    /// The lens whose title bar the pointer is over, when no item or status
    /// button is: it shows the folder on display as a tip after the usual
    /// delay. A normal space's title shows nothing.
    pub(super) title_hover: Option<SpaceId>,
    /// The space whose title icon button the pointer is over, while its title
    /// is being renamed (D16).
    pub(super) title_icon_hover: Option<SpaceId>,
    pub(super) dragged: Option<(Surface, Vec<ItemId>)>,
    pub(super) marquee: Option<(Surface, Rect)>,
    pub(super) drag_image: Option<DragImage>,
    /// The space whose Back button took the last left press. The press may
    /// have gone back to the lens's own folder, where the button is gone, so
    /// the double-click that follows finds it here instead of folding the
    /// space.
    pub(super) back_press: Option<SpaceId>,
    /// The hovered clickable lens breadcrumb `(space, depth)` (ROADMAP F-75, D43).
    pub(super) breadcrumb_hover: Option<(SpaceId, usize)>,
    /// The space whose clickable breadcrumb took the last left press, so rapid
    /// clicks do not double-click-to-fold the space.
    pub(super) breadcrumb_press: Option<SpaceId>,
    /// Cached per-space breadcrumb measurements.
    pub(super) breadcrumb_cache: super::lens_breadcrumbs::BreadcrumbCache,
    /// The space whose fold button took the last left press, so a rapid second
    /// click on the chevron does not double-toggle via the title bar.
    pub(super) fold_press: Option<SpaceId>,
    /// The space whose inline filter clear (`×`) button took the last left
    /// press, so a rapid second click does not double-click-to-fold the bar.
    pub(super) filter_clear_press: Option<SpaceId>,
    /// Folded title bar pressed in Click open mode; unfolds on mouse-up if not
    /// dragged past the drag threshold.
    pub(super) pending_fold_click: Option<(SpaceId, Point)>,
    /// True when the current `MouseDown` dismissed an active inline rename, so
    /// single-click mode selects instead of launching the clicked item.
    pub(super) rename_dismissed: bool,
    /// Tracks horizontal shakes during a title-bar drag (ROADMAP F-96).
    pub(super) shake: shake::ShakeDetector,
    /// Debounces measuring guides so quick double-clicks never flash them.
    pub(super) snap_guides: super::snap::SnapGuidesState,
}

impl PointerState {
    /// The dragged items on `surface`, empty when another surface is dragged.
    pub(super) fn dragged_on(&self, surface: Surface) -> Vec<ItemId> {
        self.dragged
            .as_ref()
            .filter(|(owner, _)| *owner == surface)
            .map(|(_, items)| items.clone())
            .unwrap_or_default()
    }

    /// The rubber-band rectangle on `surface`, in desktop coordinates.
    pub(super) fn marquee_on(&self, surface: Surface) -> Option<Rect> {
        self.marquee
            .filter(|(owner, _)| *owner == surface)
            .map(|(_, rect)| rect)
    }
}

/// A chrome target that may claim a press on a space.
type SpacePressTarget = fn(&mut App, &mut Ui, SpaceId, Point) -> bool;

/// The chrome targets a press on a space may claim, in the order they are
/// asked. A divider is checked before the header, and the Back button before
/// the title bar can start a move.
const SPACE_PRESS_TARGETS: [SpacePressTarget; 11] = [
    // The tracks overlay rows, group headers and part of the resize border.
    App::scroll_bar_pressed,
    // A click on a browsed lens's Back button shows the parent folder, before
    // the title bar can start a move.
    App::back_button_clicked,
    // A click on a browsed lens's ancestor breadcrumb jumps straight to that
    // folder before a tab switch or drag starts.
    App::breadcrumb_clicked,
    // A click on the title-bar fold chevron toggles or collapses the space
    // before a tab switch or move starts.
    App::fold_button_clicked,
    // A press on another tab of a group shows it; one on the space's own tab
    // falls through, so it can move the group.
    App::title_tab_pressed,
    // A click on a tab switches the active page before any item/drag press.
    App::tab_clicked,
    // A click inside an open inline filter bar focuses it or clears it.
    App::filter_bar_clicked,
    // A click on a status-bar view button switches this space's view.
    App::status_button_clicked,
    // A press on a Details divider resizes its column, so it must not also
    // sort.
    App::begin_column_resize,
    // A press on a Details header waits for its release: a click sorts, and a
    // drag moves the column.
    App::begin_header_press,
    // A press on a group's header folds or opens the group.
    App::group_header_clicked,
];

impl App {
    fn on_capture_lost(&mut self, ui: &mut Ui) {
        Self::clear_timer(ui, Timer::HoverSelect);
        self.pointer.right_press = None;
        self.pointer.right_dragged = false;
        self.pointer.right_lasso = None;
        self.pointer.pending_fold_click = None;
        // A drag the system ended is no drop: it moved, but merges nothing.
        self.forget_title_drop(ui);
        self.end_desktop_swipe();
        self.cancel_column_gesture(ui);
        self.end_drag(ui);
    }

    /// Whether the visible fold button on space `id` contains `point` when
    /// `title_hovered` is the current hover state of the bar.
    pub(super) fn fold_button_hit_with_title(
        &self,
        id: SpaceId,
        point: Point,
        title_hovered: bool,
    ) -> bool {
        if self.is_renaming_title(id) {
            return false;
        }
        let Some(space) = self.config.desktop.space(id) else {
            return false;
        };
        if self.title_bar_collapsed(space) {
            return false;
        }
        let eff_folded = self.is_effectively_folded(id);
        let resize = if eff_folded {
            ResizeEdges::NONE
        } else {
            space.resize_edges_at(point, RESIZE_BORDER)
        };
        if resize != ResizeEdges::NONE {
            return false;
        }
        let theme = space.theme(&self.config.theme);
        let visible_btn = match theme.fold_button {
            FoldButtonVisibility::Always => true,
            FoldButtonVisibility::OnHover => {
                title_hovered || self.fold.fold_button_hovered == Some(id)
            }
            FoldButtonVisibility::Hidden => false,
        };
        crate::scene::fold_button_at(
            self.effective_visible_rect(space),
            space.title_height,
            space.locked(),
            visible_btn,
            point,
        )
    }

    /// Whether space `id`'s currently visible fold button contains `point`.
    pub(super) fn fold_button_hit(&self, id: SpaceId, point: Point) -> bool {
        self.fold_button_hit_with_title(id, point, self.fold.title_hovered == Some(id))
    }

    fn fold_button_clicked(&mut self, ui: &mut Ui, id: SpaceId, point: Point) -> bool {
        if !self.fold_button_hit(id, point) {
            return false;
        }
        self.pointer.fold_press = Some(id);
        self.pointer.pending_fold_click = None;
        if self.fold.is_temp_unfolded(id) {
            self.set_temp_unfolded(ui, id, false);
        } else {
            self.toggle_fold(ui, id);
        }
        true
    }

    /// If `point` is on space `id`'s Back button, makes the lens current,
    /// shows the parent of the subfolder it is browsed into, and returns true
    /// (D18). A resize edge under the button wins, as the cursor shows.
    fn back_button_clicked(&mut self, ui: &mut Ui, id: SpaceId, point: Point) -> bool {
        let shown = self.is_browsed(id) || self.pointer.back_press == Some(id);
        let on_button = self.config.desktop.space(id).is_some_and(|space| {
            !self.title_bar_collapsed(space)
                && space.resize_edges_at(point, RESIZE_BORDER) == ResizeEdges::NONE
                && crate::scene::back_button_at(space, shown, point)
        });
        if !on_button {
            return false;
        }
        self.pointer.back_press = Some(id);
        if let Some(previous) = self.selection.enter(Surface::Space(id)) {
            self.refresh_surface(ui, previous);
        }
        self.browse_up(ui, id);
        true
    }

    fn on_back_button(&mut self, ui: &mut Ui, surface: Surface) {
        if let Surface::Space(id) = surface {
            self.browse_up(ui, id);
        }
    }

    fn scroll_bar_pressed(&mut self, ui: &mut Ui, id: SpaceId, point: Point) -> bool {
        let surface = Surface::Space(id);
        let Some(bar) = self.scroll_bar_at(surface, point) else {
            return false;
        };
        self.unfocus_filter_bar(ui);
        if let Some(previous) = self.selection.enter(surface) {
            self.refresh_surface(ui, previous);
        }
        self.pointer.clear_hover_on(surface);
        if let Some(next) = bar.click_at(point) {
            self.view_cache.scroll_to(id, bar.target, next);
        } else {
            self.pointer.drag = Drag::Scroll {
                id,
                bar,
                origin: point,
            };
        }
        self.refresh_space(ui, id);
        true
    }

    /// If `point` is on a status-bar view button, switches the space to that
    /// view and returns true.
    fn status_button_clicked(&mut self, ui: &mut Ui, id: SpaceId, point: Point) -> bool {
        let Some(space) = self.config.desktop.space(id) else {
            return false;
        };
        let Some(index) =
            crate::scene::status_button_at_when(space, self.is_effectively_folded(id), point)
        else {
            return false;
        };
        let Some(button) = STATUS_BUTTONS.get(index) else {
            return false;
        };
        let at = space.rect().origin();
        self.choose_space_view(ui, id, at, CHANGE_VIEW, |view| view.with_mode(button.mode));
        true
    }

    pub(super) fn begin_interaction(
        &mut self,
        ui: &mut Ui,
        surface: Surface,
        point: Point,
        ctrl: bool,
        shift: bool,
    ) {
        if let Surface::Space(id) = surface {
            self.record_fold_activity(ui, id);
        }
        self.pointer.pending_fold_click = None;
        Self::clear_timer(ui, Timer::HoverSelect);
        if ctrl
            && let Surface::Space(id) = surface
            && self.ctrl_toggle_title_selection(ui, id, point)
        {
            return;
        }
        if let Surface::Space(id) = surface
            && SPACE_PRESS_TARGETS
                .iter()
                .any(|claim| claim(self, ui, id, point))
        {
            return;
        }
        self.unfocus_filter_bar(ui);
        if self.checkbox_pressed(ui, surface, point) {
            return;
        }
        let previous = self.selection.enter(surface);
        self.pointer.pending_click = None;
        let rename_dismissed = std::mem::take(&mut self.pointer.rename_dismissed);
        let single_click = self.single_click_open();
        let item = self.surface_item_at(surface, point);
        match item {
            Some(item) => {
                if shift {
                    self.extend_selection(surface, item);
                    self.selection.focus(item);
                } else if ctrl {
                    self.selection.toggle(item);
                    self.selection.focus(item);
                } else if single_click {
                    if self.selection.is_selected(item) {
                        self.selection.focus(item);
                    } else {
                        self.selection.select_only(surface, item);
                    }
                    if !rename_dismissed {
                        self.pointer.pending_click = Some(PendingClick::Open(item));
                    }
                } else if self.selection.is_selected(item) {
                    // Keep the whole selection so a drag of one member moves
                    // the group. On release, collapse it and maybe rename.
                    self.pointer.pending_click = Some(pending_click(&self.selection.items, item));
                    self.selection.focus(item);
                } else {
                    self.selection.select_only(surface, item);
                }
            }
            None => {
                if !ctrl && !shift {
                    self.selection.deselect();
                }
            }
        }
        match surface {
            Surface::Space(id) => {
                let Some(space) = self.config.desktop.space(id) else {
                    return;
                };
                let eff_folded = self.is_effectively_folded(id);
                let title_bar = self.effective_title_bar(space);
                let on_title = title_bar.contains(point);
                let drag_handle = on_title || self.hidden_title_drag_at(space, point);
                if !ctrl
                    && eff_folded
                    && space
                        .fold()
                        .unwrap_or(self.config.window.new_space_fold)
                        .open_mode
                        == FoldOpenMode::Click
                    && on_title
                {
                    self.pointer.pending_fold_click = Some((id, point));
                }
                let edges = if eff_folded {
                    ResizeEdges::NONE
                } else {
                    space.resize_edges_at(point, RESIZE_BORDER)
                };
                let at = LockedAt::Space(id);
                if edges.any() {
                    let resize = Drag::Resize {
                        id,
                        edges,
                        origin: point,
                        start: space.rect(),
                        active_x: false,
                        active_y: false,
                    };
                    self.clear_selected_spaces(ui);
                    self.pointer.drag = self.arranging_press(at, point, resize);
                    self.selection.clear_selected();
                } else if let Some(item) = item {
                    if !ctrl && !shift {
                        self.clear_selected_spaces(ui);
                    }
                    self.pointer.drag = Drag::Item {
                        surface,
                        item,
                        origin: point,
                        active: false,
                    };
                } else if ctrl && !edges.any() && drag_handle {
                    self.selection.toggle_space(id);
                    self.refresh_space(ui, id);
                    return;
                } else if drag_handle && let Some(drag) = self.multi_space_drag_for(id, point) {
                    self.pointer.shake.reset();
                    self.pointer.drag = drag;
                } else if (!space.locked() || self.config.desktop.is_locked()) && drag_handle {
                    // A space locked in place refuses a title drag too, when
                    // the desktop lock is on, so both show the same lock.
                    let grab = Point::new(point.x - space.rect().x, point.y - space.rect().y);
                    if !ctrl && !self.selection.is_space_selected(id) {
                        self.clear_selected_spaces(ui);
                    }
                    self.pointer.shake.reset();
                    self.pointer.drag = self.arranging_press(at, point, Drag::Space { id, grab });
                } else if !eff_folded && self.space_content_rect(space).contains(point) {
                    if !ctrl {
                        self.clear_selected_spaces(ui);
                    }
                    // Empty content: start a rubber-band selection.
                    self.pointer.drag = Drag::Marquee {
                        surface,
                        origin: point,
                        additive: ctrl || shift,
                    };
                }
            }
            Surface::Desktop => {
                if !ctrl && !shift {
                    self.clear_selected_spaces(ui);
                }
                if item.is_none()
                    && !ctrl
                    && !shift
                    && plinth_platform::alt_key_down()
                    && self.begin_desktop_swipe(point)
                {
                    return;
                }
                self.pointer.drag = match item {
                    Some(item) => Drag::Item {
                        surface,
                        item,
                        origin: point,
                        active: false,
                    },
                    None => Drag::Marquee {
                        surface,
                        origin: point,
                        additive: ctrl || shift,
                    },
                };
            }
        }
        if let Some(previous) = previous {
            self.refresh_surface(ui, previous);
        }
        self.refresh_surface(ui, surface);
    }

    /// A click on an item's check box either toggles that item in the
    /// selection (auto-check-select) or the independent tick set, and moves the
    /// highlight to it.
    fn checkbox_pressed(&mut self, ui: &mut Ui, surface: Surface, point: Point) -> bool {
        let Some(item) = self.checkbox_at(surface, point) else {
            return false;
        };
        self.clear_selected_spaces(ui);
        let previous = self.selection.enter(surface);
        if self.surface_check_box_mode(surface) == CheckBoxMode::Independent {
            self.selection.toggle_checked(item);
            self.selection.select_only(surface, item);
        } else {
            self.selection.toggle(item);
            self.selection.focus(item);
        }
        if let Some(previous) = previous {
            self.refresh_surface(ui, previous);
        }
        self.refresh_surface(ui, surface);
        true
    }

    fn begin_right_press(&mut self, ui: &mut Ui, surface: Surface, point: Point) {
        Self::clear_timer(ui, Timer::HoverSelect);
        if let Surface::Space(id) = surface {
            self.record_fold_activity(ui, id);
        }
        self.unfocus_filter_bar(ui);
        self.pointer.right_dragged = false;
        self.pointer.right_lasso = None;
        // A row can be scrolled under the header, and a press on the
        // header is for the header's menu, so it leaves the selection.
        if self.scroll_bar_at(surface, point).is_none()
            && self.details_header_column(surface, point).is_none()
        {
            self.select_at(ui, surface, point);
            let item = self.surface_item_at(surface, point);
            if surface == Surface::Desktop && item.is_none() {
                self.pointer.right_lasso = Some((point, false));
            }
            self.pointer.right_press = item.map(|item| (surface, item, point));
        }
    }

    /// Selects the item under `point` (or nothing) without starting a drag,
    /// as a right-click does before its menu opens. Right-clicking an item
    /// that is already part of a multi-selection keeps the selection.
    pub(super) fn select_at(&mut self, ui: &mut Ui, surface: Surface, point: Point) {
        if matches!(surface, Surface::Space(id) if !self.selection.is_space_selected(id)) {
            self.clear_selected_spaces(ui);
        }
        let previous = self.selection.enter(surface);
        let item = self.surface_item_at(surface, point);
        match item {
            Some(item) if !self.selection.is_selected(item) => {
                self.selection.select_only(surface, item);
            }
            Some(item) => self.selection.focused = Some(item),
            None => self.selection.deselect(),
        }
        if let Some(previous) = previous {
            self.refresh_surface(ui, previous);
        }
        self.refresh_surface(ui, surface);
    }

    /// Starts a shell drag when the right button has been held down and the
    /// pointer moved past the drag threshold: Explorer's right-drag, which
    /// never rearranges inside the surface, and whose release the shell's own
    /// Move / Copy / Create shortcut menu handles. Returns true once the shell
    /// has taken over the gesture.
    pub(super) fn right_drag_to(&mut self, ui: &mut Ui, point: Point) -> bool {
        let Some((surface, item, press)) = self.pointer.right_press else {
            return false;
        };
        if !right_drag_started(press, point, drag_threshold()) {
            return false;
        }
        if self.refuse_right_drag(ui, surface) {
            return true;
        }
        self.pointer.right_press = None;
        self.pointer.right_dragged = true;
        // Without our image the shell substitutes its own oversized one.
        let ids = self.drag_items(item);
        self.pointer.drag_image = self.drag_image_of(surface, &ids, press);
        self.drag_item_out(ui, surface, item);
        self.pointer.drag_image = None;
        true
    }

    fn end_right_press(&mut self, ui: &mut Ui, surface: Surface, point: Point) {
        self.pointer.right_press = None;
        if self.finish_right_lasso(ui, surface, point) {
            return;
        }
        // A right drag ends in the shell's own Move / Copy / Create shortcut
        // menu, so only a plain right click opens Plinth's.
        if std::mem::take(&mut self.pointer.right_dragged)
            || self.scroll_bar_at(surface, point).is_some()
        {
            return;
        }
        if let (Surface::Space(id), Some(_)) = (surface, self.details_header_column(surface, point))
        {
            self.show_details_header_menu(ui, id, point);
        } else {
            match self.surface_item_at(surface, point) {
                Some(item) => self.show_item_menu(ui, surface, item, point),
                None => self.show_surface_menu(ui, surface, point),
            }
        }
    }

    fn on_pointer_move(&mut self, ui: &mut Ui, surface: Surface, point: Point) {
        if self.move_desktop_swipe(ui, point) {
            return;
        }
        if !self.right_lasso_to(ui, surface, point)
            && !self.right_drag_to(ui, point)
            && !self.drag_to(ui, point)
        {
            self.note_pointer_over(ui, surface);
            match surface {
                Surface::Space(id) => self.update_cursor(ui, id, point),
                Surface::Desktop => self.update_desktop_cursor(ui, point),
            }
            self.update_hover(ui, surface, point);
        }
    }

    /// A double-click's second press arrives as the double-click alone, so on
    /// the Back button it goes up again, as two clicks would, rather than fold
    /// the space.
    fn on_double_click(&mut self, ui: &mut Ui, surface: Surface, point: Point) {
        self.clear_snap_guides(ui);
        // Windows sends the second press without mouse capture. It can
        // page again, but must not start a drag or open the row underneath.
        if let Surface::Space(id) = surface
            && let Some(bar) = self.scroll_bar_at(surface, point)
        {
            if let Some(next) = bar.click_at(point) {
                self.view_cache.scroll_to(id, bar.target, next);
                self.refresh_space(ui, id);
            }
            return;
        }
        if matches!(
            surface,
            Surface::Space(id)
                if self.pointer.filter_clear_press == Some(id)
                    || self.filter_bar_hit_at(id, point).is_some()
        ) {
            return;
        }
        if matches!(surface, Surface::Space(id) if self.pointer.fold_press == Some(id) || self.fold_button_hit(id, point))
        {
            return;
        }
        if matches!(surface, Surface::Space(id) if self.pointer.breadcrumb_press == Some(id)) {
            return;
        }
        let back = matches!(surface, Surface::Space(id) if self.back_button_clicked(ui, id, point));
        if !back {
            self.double_click(ui, surface, point);
        }
    }

    pub(super) fn double_click(&mut self, ui: &mut Ui, surface: Surface, point: Point) {
        let target = match surface {
            Surface::Space(id) => match self.view_layout(id) {
                Some(layout) => {
                    self.config
                        .desktop
                        .space(id)
                        .map_or(DoubleClickTarget::Nothing, |space| {
                            double_click_target(
                                space,
                                self.effective_title_bar(space),
                                self.space_content_rect(space),
                                &layout,
                                self.surface_scroll(surface),
                                point,
                            )
                        })
                }
                None => DoubleClickTarget::Nothing,
            },
            Surface::Desktop => self
                .surface_item_at(surface, point)
                .map_or(DoubleClickTarget::Nothing, DoubleClickTarget::Item),
        };
        tracing::debug!(?surface, ?point, ?target, "double-click");
        match target {
            DoubleClickTarget::TitleBar => {
                if let Surface::Space(id) = surface {
                    if self.fold.is_temp_unfolded(id) {
                        self.set_temp_unfolded(ui, id, false);
                    } else {
                        self.toggle_fold(ui, id);
                    }
                }
            }
            DoubleClickTarget::Item(item) => {
                if !self.single_click_open() {
                    self.open_item(ui, item);
                }
            }
            DoubleClickTarget::Nothing => {
                if surface == Surface::Desktop {
                    self.toggle_quick_hide(ui);
                }
            }
        }
    }

    /// Updates the rubber-band rectangle and the live selection as the pointer
    /// moves over empty content.
    pub(super) fn update_marquee(
        &mut self,
        ui: &mut Ui,
        surface: Surface,
        origin: Point,
        additive: bool,
        point: Point,
    ) {
        let Some(content) = self.surface_content(surface) else {
            return;
        };
        let cells = self.surface_cells(surface);
        let left = origin.x.min(point.x).max(content.x);
        let top = origin.y.min(point.y).max(content.y);
        let right = origin.x.max(point.x).min(content.right());
        let bottom = origin.y.max(point.y).min(content.bottom());
        let rect = Rect::new(left, top, (right - left).max(0), (bottom - top).max(0));
        self.pointer.marquee = Some((surface, rect));

        let items = marquee_selection(&cells, rect, additive, &self.selection.items);
        self.selection.rubber_band(surface, items);
        if surface == Surface::Desktop && self.pointer.right_lasso.is_none() {
            let rects: Vec<(SpaceId, Rect)> = self
                .config
                .desktop
                .spaces()
                .iter()
                .filter(|space| !space.is_hidden_tab())
                .map(|space| (space.id, self.effective_visible_rect(space)))
                .collect();
            let spaces = super::selection::marquee_enclosed_spaces(
                &rects,
                rect,
                additive,
                &self.selection.spaces,
            );
            for id in self.selection.set_selected_spaces(spaces) {
                self.refresh_space(ui, id);
            }
        }
        self.refresh_surface(ui, surface);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use plinth_core::geometry::Size;
    use plinth_core::{GridSpec, ItemFacts, Space, ViewLayout};

    use plinth_core::view_layout::ViewMetrics;

    #[test]
    fn a_second_click_on_the_only_selected_item_renames() {
        assert_eq!(
            pending_click(&[ItemId(1)], ItemId(1)),
            PendingClick::Rename(ItemId(1))
        );
        // Part of a multi-selection (or no selection) collapses instead.
        assert_eq!(
            pending_click(&[ItemId(1), ItemId(2)], ItemId(1)),
            PendingClick::Collapse(ItemId(1))
        );
        assert_eq!(
            pending_click(&[], ItemId(1)),
            PendingClick::Collapse(ItemId(1))
        );
    }

    #[test]
    fn releasing_a_second_click_starts_a_rename() {
        assert_eq!(
            resolve_pending_click(Some(PendingClick::Rename(ItemId(1))), ItemId(1), true),
            PendingClickOutcome::Rename
        );
        assert_eq!(
            resolve_pending_click(Some(PendingClick::Collapse(ItemId(1))), ItemId(1), true),
            PendingClickOutcome::Collapse
        );
        // A press on some other item, or an item that is no longer selected,
        // does nothing.
        assert_eq!(
            resolve_pending_click(Some(PendingClick::Rename(ItemId(1))), ItemId(2), true),
            PendingClickOutcome::Nothing
        );
        assert_eq!(
            resolve_pending_click(Some(PendingClick::Open(ItemId(1))), ItemId(1), true),
            PendingClickOutcome::Open
        );
        assert_eq!(
            resolve_pending_click(Some(PendingClick::Open(ItemId(1))), ItemId(1), false),
            PendingClickOutcome::Nothing
        );
        assert_eq!(
            crate::app::desktop_lock::quiet_while_locked(PendingClickOutcome::Open, true),
            PendingClickOutcome::Open
        );
        assert_eq!(
            resolve_pending_click(Some(PendingClick::Rename(ItemId(1))), ItemId(1), false),
            PendingClickOutcome::Nothing
        );
        assert_eq!(
            resolve_pending_click(None, ItemId(1), true),
            PendingClickOutcome::Nothing
        );
    }

    #[test]
    fn a_right_drag_starts_past_the_threshold_on_either_axis() {
        let threshold = Size::new(4, 4);
        let press = Point::new(100, 100);
        // Inside the threshold: still a click.
        assert!(!right_drag_started(press, Point::new(102, 102), threshold));
        // Reaching the threshold on one axis starts the drag.
        assert!(right_drag_started(press, Point::new(104, 100), threshold));
        assert!(right_drag_started(press, Point::new(100, 104), threshold));
        assert!(right_drag_started(press, Point::new(96, 100), threshold));
        assert!(right_drag_started(press, Point::new(100, 96), threshold));
    }

    #[test]
    fn the_dead_zone_is_half_a_cells_shorter_side_and_at_least_half_the_snap() {
        assert_eq!(resize_dead_zone(Size::new(200, 22), 16), Size::new(11, 11));
        assert_eq!(resize_dead_zone(Size::new(1, 22), 16), Size::new(11, 11));
        assert_eq!(resize_dead_zone(Size::new(96, 104), 16), Size::new(48, 48));
        assert_eq!(resize_dead_zone(Size::new(1, 4), 16), Size::new(8, 8));
        assert_eq!(alignment_dead_zone(16), Size::new(8, 8));
        assert_eq!(alignment_dead_zone(0), Size::new(1, 1));
    }

    #[test]
    fn resize_waits_out_the_dead_zone() {
        let zone = resize_dead_zone(Size::new(80, 100), 16);
        let grabbed = ResizeEdges {
            right: true,
            ..ResizeEdges::NONE
        };
        let origin = Point::new(200, 100);
        // Inside the dead zone (half of 80 is 40): nothing moves.
        let (edges, active) =
            resize_edges_now(grabbed, origin, Point::new(230, 100), zone, (false, false));
        assert_eq!(edges, ResizeEdges::NONE);
        assert_eq!(active, (false, false));
        // Past it, the axis joins.
        let (edges, active) =
            resize_edges_now(grabbed, origin, Point::new(241, 100), zone, (false, false));
        assert!(edges.right);
        assert_eq!(active, (true, false));
    }

    #[test]
    fn a_corner_resizes_only_the_axis_that_moved() {
        let zone = resize_dead_zone(Size::new(80, 100), 16);
        let corner = ResizeEdges {
            right: true,
            bottom: true,
            ..ResizeEdges::NONE
        };
        let origin = Point::new(200, 100);
        // Horizontal movement only: width resizes, height stays.
        let (edges, active) =
            resize_edges_now(corner, origin, Point::new(260, 110), zone, (false, false));
        assert!(edges.right && !edges.bottom);
        assert_eq!(active, (true, false));
        // A vertical move then joins the bottom too.
        let (edges, active) =
            resize_edges_now(corner, origin, Point::new(260, 200), zone, (true, false));
        assert!(edges.right && edges.bottom);
        assert_eq!(active, (true, true));
    }

    #[test]
    fn a_joined_axis_stays_active_inside_the_dead_zone() {
        let zone = resize_dead_zone(Size::new(80, 100), 16);
        let grabbed = ResizeEdges {
            right: true,
            ..ResizeEdges::NONE
        };
        let origin = Point::new(200, 100);
        // Back at the grab point, the edge still tracks rather than stopping.
        let (edges, active) =
            resize_edges_now(grabbed, origin, Point::new(200, 100), zone, (true, false));
        assert!(edges.right);
        assert_eq!(active, (true, false));
    }

    #[test]
    fn double_click_rolls_on_the_title_and_opens_items() {
        let grid = GridSpec::default();
        let mut space = Space::new(SpaceId(1), "S", Rect::new(100, 100, 240, 400));
        let mut item = plinth_core::Item::new(ItemId(7), "C:/a.lnk", ItemFacts::default());
        item.position = Point::new(12, 12);
        space.push_item(item);
        let layout = ViewLayout::for_space(&space, ViewMetrics::for_grid(grid));
        let target = |x, y, scroll| {
            double_click_target(
                &space,
                space.title_bar(),
                space.content_rect(),
                &layout,
                scroll,
                Point::new(x, y),
            )
        };
        let in_item = (100 + 12 + 10, 100 + space.title_height + 12 + 10);

        assert_eq!(target(150, 110, 0), DoubleClickTarget::TitleBar);
        assert_eq!(
            target(in_item.0, in_item.1, 0),
            DoubleClickTarget::Item(ItemId(7))
        );
        assert_eq!(target(300, 450, 0), DoubleClickTarget::Nothing);
        // Scrolled past the item, the same point is empty content.
        assert_eq!(
            target(in_item.0, in_item.1, 200),
            DoubleClickTarget::Nothing
        );
    }
}
