//! Pure Desktop overview map model, layout, hit-testing, keyboard navigation,
//! and drag-to-desktop mapping (ROADMAP F-47, D67).
//!
//! All coordinates produced by [`OverviewLayout`] are in 96-DPI logical popup
//! pixels; the platform window scales them by its monitor DPI.

use crate::desktop::Desktop;
use crate::geometry::{Point, Rect};
use crate::id::{PageId, SpaceId};
use crate::monitor::{MonitorId, MonitorInfo};
use crate::nav::{CardinalDir, SurfaceTarget, next_surface_cycle, next_surface_in_dir};
use crate::placement::find_monitor_for_rect;
use crate::space::Space;

/// Outer padding inside the overview pop-up, in 96-DPI pixels.
pub const OVERVIEW_PADDING: i32 = 16;
/// Height of the top title/hint header strip inside the pop-up.
pub const OVERVIEW_HEADER_HEIGHT: i32 = 28;
/// Gap below the header strip before the monitor canvas.
pub const OVERVIEW_HEADER_GAP: i32 = 10;
/// Maximum canvas width and height for projected monitors, in 96-DPI pixels.
pub const OVERVIEW_MAX_CANVAS_WIDTH: i32 = 720;
pub const OVERVIEW_MAX_CANVAS_HEIGHT: i32 = 380;
/// Minimum pop-up width so the header title and hint fit cleanly.
pub const OVERVIEW_MIN_WIDTH: i32 = 460;
/// Maximum projection scale so a single monitor does not overwhelm the screen.
const OVERVIEW_MAX_SCALE: f32 = 0.32;
/// Height of each monitor's top bezel bar (display name + page pills).
const MONITOR_HEADER_HEIGHT: i32 = 24;
/// Minimum miniature space dimensions so folded pills stay visible and clickable.
const MIN_MINI_SPACE_WIDTH: i32 = 28;
const MIN_MINI_SPACE_HEIGHT: i32 = 18;
/// Gap between the monitor canvas and the parked-spaces tray.
const PARKED_SECTION_GAP: i32 = 12;
const PARKED_LABEL_HEIGHT: i32 = 20;
const PARKED_CARD_WIDTH: i32 = 136;
const PARKED_CARD_HEIGHT: i32 = 34;
const PARKED_CARD_GAP: i32 = 8;
const PILL_HEIGHT: i32 = 18;
const PILL_GAP: i32 = 4;

/// One clickable desktop page pill in a monitor's header strip.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OverviewPagePill {
    pub id: PageId,
    pub name: String,
    pub active: bool,
}

/// One connected monitor shown on the overview map.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OverviewMonitor {
    pub id: MonitorId,
    pub name: String,
    /// Full monitor bounds in virtual-desktop coordinates.
    pub rect: Rect,
    /// Usable work area (excluding taskbar) in virtual-desktop coordinates.
    pub work: Rect,
    pub dpi: u32,
    pub primary: bool,
    pub pages: Vec<OverviewPagePill>,
    pub active_page: Option<PageId>,
}

/// One space (or active tab of a tab group) shown on the overview map.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OverviewSpace {
    pub id: SpaceId,
    pub title: String,
    /// On-screen desktop rect (effective rect when folded or unfolded).
    pub rect: Rect,
    /// Connected monitor index in [`OverviewMap::monitors`], if not parked.
    pub monitor_index: Option<usize>,
    pub page: Option<PageId>,
    pub pinned: bool,
    pub folded: bool,
    pub locked: bool,
    pub is_lens: bool,
    /// Number of tabs in this space's tab group (`1` when ungrouped).
    pub tab_count: usize,
    /// Whether the space belongs to its monitor's active desktop page.
    pub on_active_page: bool,
    /// Whether the space is parked because its home monitor is disconnected.
    pub parked: bool,
}

/// Snapshot of monitors, pages, and spaces rendered by the overview map.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct OverviewMap {
    pub monitors: Vec<OverviewMonitor>,
    pub spaces: Vec<OverviewSpace>,
}

impl OverviewMap {
    /// Builds an [`OverviewMap`] from `desktop` and the connected `monitors`.
    /// `effective_rect` supplies each space's visible desktop rectangle
    /// (for example folded bar or compact folded pill bounds).
    pub fn from_desktop(
        desktop: &Desktop,
        monitors: &[MonitorInfo],
        effective_rect: impl Fn(&Space) -> Rect,
    ) -> Self {
        let fallback;
        let connected: &[MonitorInfo] = if monitors.is_empty() {
            let bounds = fallback_monitor_rect(desktop);
            fallback = [MonitorInfo {
                id: MonitorId::new("primary"),
                name: "Display 1".to_owned(),
                device_name: String::new(),
                rect: bounds,
                work: bounds,
                dpi: 96,
                primary: true,
            }];
            &fallback
        } else {
            monitors
        };

        let overview_monitors: Vec<OverviewMonitor> = connected
            .iter()
            .enumerate()
            .map(|(index, mon)| {
                let mut raw_pages = desktop.pages_for_monitor(Some(&mon.id));
                if raw_pages.is_empty() && connected.len() == 1 {
                    raw_pages = desktop.pages_for_monitor(None);
                }
                let pages: Vec<OverviewPagePill> = raw_pages
                    .iter()
                    .map(|page| OverviewPagePill {
                        id: page.id,
                        name: page.name.clone(),
                        active: page.active,
                    })
                    .collect();
                let active_page = pages.iter().find(|p| p.active).map(|p| p.id);
                OverviewMonitor {
                    id: mon.id.clone(),
                    name: mon.display_label(index),
                    rect: mon.rect,
                    work: mon.work,
                    dpi: mon.dpi,
                    primary: mon.primary,
                    pages,
                    active_page,
                }
            })
            .collect();

        let spaces = desktop
            .spaces()
            .iter()
            .filter(|space| !space.is_hidden_tab())
            .map(|space| {
                let tab_count = space
                    .tab()
                    .map_or(1, |tab| desktop.tab_members(tab.group).len().max(1));
                let parked = space.parked()
                    || space.monitor().is_some_and(|saved| {
                        !monitors.is_empty() && !monitors.iter().any(|m| m.id == *saved)
                    });
                let monitor_index = if parked {
                    None
                } else {
                    space
                        .monitor()
                        .and_then(|saved| connected.iter().position(|m| m.id == *saved))
                        .or_else(|| {
                            find_monitor_for_rect(space.rect(), connected)
                                .and_then(|found| connected.iter().position(|m| m.id == found.id))
                        })
                        .or(Some(0))
                };
                OverviewSpace {
                    id: space.id,
                    title: space.title().to_owned(),
                    rect: effective_rect(space),
                    monitor_index,
                    page: space.page(),
                    pinned: space.pinned(),
                    folded: space.folded(),
                    locked: space.locked(),
                    is_lens: space.is_lens(),
                    tab_count,
                    on_active_page: !parked && desktop.is_space_on_active_page(space.id),
                    parked,
                }
            })
            .collect();

        Self {
            monitors: overview_monitors,
            spaces,
        }
    }
}

/// Laid-out page pill inside a monitor header strip.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OverviewPagePillLayout {
    pub monitor_index: usize,
    pub page: PageId,
    pub name: String,
    pub active: bool,
    pub rect: Rect,
}

/// Laid-out monitor bezel, header bar, inner canvas, and page pills.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OverviewMonitorLayout {
    pub index: usize,
    pub id: MonitorId,
    pub name: String,
    pub primary: bool,
    /// Full outer monitor frame in popup coordinates.
    pub frame: Rect,
    /// Top header strip inside `frame` holding monitor label and page pills.
    pub header: Rect,
    /// Inner monitor canvas below `header` onto which desktop rects project.
    pub canvas: Rect,
    /// Real desktop bounds of this monitor.
    pub desktop_rect: Rect,
    /// Real desktop work area of this monitor.
    pub desktop_work: Rect,
    pub page_pills: Vec<OverviewPagePillLayout>,
}

/// Laid-out miniature space card (either on a monitor canvas or in the parked tray).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OverviewSpaceLayout {
    pub id: SpaceId,
    /// Index into [`OverviewMap::spaces`].
    pub space_index: usize,
    /// Miniature rectangle in 96-DPI popup coordinates.
    pub rect: Rect,
    /// Whether this miniature lives in the parked-spaces tray.
    pub parked: bool,
    /// Whether dragging this space is refused (`locked` or desktop-locked).
    pub locked: bool,
}

/// Hit-test target at a 96-DPI popup coordinate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverviewHit {
    Space(SpaceId),
    PagePill { monitor_index: usize, page: PageId },
    None,
}

/// Desktop coordinates and monitor target resolved from dragging a miniature.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OverviewDrop {
    pub rect: Rect,
    pub monitor: Option<MonitorId>,
}

/// Computed 96-DPI popup geometry for an [`OverviewMap`].
#[derive(Debug, Clone, PartialEq)]
pub struct OverviewLayout {
    pub width: i32,
    pub height: i32,
    pub header: Rect,
    pub monitors: Vec<OverviewMonitorLayout>,
    pub spaces: Vec<OverviewSpaceLayout>,
    pub parked_header: Option<Rect>,
    pub parked_tray: Option<Rect>,
    pub scale: f32,
}

impl OverviewLayout {
    /// Computes the complete 96-DPI layout for `map`.
    pub fn compute(map: &OverviewMap) -> Self {
        let virtual_bounds = virtual_monitor_bounds(&map.monitors);
        let vw = virtual_bounds.width.max(1) as f32;
        let vh = virtual_bounds.height.max(1) as f32;
        let scale = (OVERVIEW_MAX_CANVAS_WIDTH as f32 / vw)
            .min(OVERVIEW_MAX_CANVAS_HEIGHT as f32 / vh)
            .min(OVERVIEW_MAX_SCALE);

        let canvas_w = (vw * scale).round().max(160.0) as i32;
        let canvas_h = (vh * scale).round().max(100.0) as i32;
        let width = (canvas_w + OVERVIEW_PADDING * 2).max(OVERVIEW_MIN_WIDTH);
        let canvas_x = (width - canvas_w) / 2;
        let canvas_y = OVERVIEW_PADDING + OVERVIEW_HEADER_HEIGHT + OVERVIEW_HEADER_GAP;
        let header = Rect::new(
            OVERVIEW_PADDING,
            OVERVIEW_PADDING,
            width - OVERVIEW_PADDING * 2,
            OVERVIEW_HEADER_HEIGHT,
        );

        let mut monitor_layouts = Vec::with_capacity(map.monitors.len());
        for (index, mon) in map.monitors.iter().enumerate() {
            let left = canvas_x + ((mon.rect.x - virtual_bounds.x) as f32 * scale).round() as i32;
            let top = canvas_y + ((mon.rect.y - virtual_bounds.y) as f32 * scale).round() as i32;
            let right =
                canvas_x + ((mon.rect.right() - virtual_bounds.x) as f32 * scale).round() as i32;
            let bottom =
                canvas_y + ((mon.rect.bottom() - virtual_bounds.y) as f32 * scale).round() as i32;
            let frame = Rect::new(
                left,
                top,
                (right - left).max(80),
                (bottom - top).max(MONITOR_HEADER_HEIGHT + 36),
            );
            let mon_header_h = MONITOR_HEADER_HEIGHT.min(frame.height / 3).max(18);
            let mon_header = Rect::new(frame.x, frame.y, frame.width, mon_header_h);
            let mon_canvas = Rect::new(
                frame.x,
                mon_header.bottom(),
                frame.width,
                (frame.height - mon_header_h).max(16),
            );
            let page_pills = layout_page_pills(index, mon_header, &mon.pages);
            monitor_layouts.push(OverviewMonitorLayout {
                index,
                id: mon.id.clone(),
                name: mon.name.clone(),
                primary: mon.primary,
                frame,
                header: mon_header,
                canvas: mon_canvas,
                desktop_rect: mon.rect,
                desktop_work: mon.work,
                page_pills,
            });
        }

        let mut spaces = Vec::with_capacity(map.spaces.len());
        let mut parked_indices = Vec::new();
        for (space_index, space) in map.spaces.iter().enumerate() {
            if space.parked {
                parked_indices.push(space_index);
                continue;
            }
            if !space.on_active_page {
                continue;
            }
            let Some(mon_idx) = space.monitor_index else {
                continue;
            };
            let Some(mon) = monitor_layouts.get(mon_idx) else {
                continue;
            };
            let rect = project_space_rect(space.rect, mon.desktop_rect, mon.canvas);
            spaces.push(OverviewSpaceLayout {
                id: space.id,
                space_index,
                rect,
                parked: false,
                locked: space.locked,
            });
        }

        let monitors_bottom = monitor_layouts
            .iter()
            .map(|m| m.frame.bottom())
            .max()
            .unwrap_or(canvas_y + canvas_h);

        let (parked_header, parked_tray, height) = if parked_indices.is_empty() {
            (None, None, monitors_bottom + OVERVIEW_PADDING)
        } else {
            let tray_x = OVERVIEW_PADDING;
            let tray_w = width - OVERVIEW_PADDING * 2;
            let label_y = monitors_bottom + PARKED_SECTION_GAP;
            let label_rect = Rect::new(tray_x, label_y, tray_w, PARKED_LABEL_HEIGHT);
            let cards_y = label_rect.bottom() + 4;
            let cols = ((tray_w + PARKED_CARD_GAP) / (PARKED_CARD_WIDTH + PARKED_CARD_GAP)).max(1)
                as usize;
            let mut max_bottom = cards_y;
            for (i, &space_index) in parked_indices.iter().enumerate() {
                let col = (i % cols) as i32;
                let row = (i / cols) as i32;
                let card_x = tray_x + col * (PARKED_CARD_WIDTH + PARKED_CARD_GAP);
                let card_y = cards_y + row * (PARKED_CARD_HEIGHT + PARKED_CARD_GAP);
                let card_w = PARKED_CARD_WIDTH.min(tray_w);
                let card = Rect::new(card_x, card_y, card_w, PARKED_CARD_HEIGHT);
                max_bottom = max_bottom.max(card.bottom());
                let space = &map.spaces[space_index];
                spaces.push(OverviewSpaceLayout {
                    id: space.id,
                    space_index,
                    rect: card,
                    parked: true,
                    locked: space.locked,
                });
            }
            let tray = Rect::new(tray_x, cards_y, tray_w, (max_bottom - cards_y).max(0));
            (Some(label_rect), Some(tray), max_bottom + OVERVIEW_PADDING)
        };

        Self {
            width,
            height,
            header,
            monitors: monitor_layouts,
            spaces,
            parked_header,
            parked_tray,
            scale,
        }
    }

    /// Hit-tests `point` (96-DPI popup coordinates) against page pills, then
    /// active-page spaces (topmost first), then parked space cards.
    pub fn hit_test(&self, point: Point) -> OverviewHit {
        for monitor in &self.monitors {
            for pill in &monitor.page_pills {
                if pill.rect.contains(point) {
                    return OverviewHit::PagePill {
                        monitor_index: pill.monitor_index,
                        page: pill.page,
                    };
                }
            }
        }
        for space in self.spaces.iter().rev() {
            if space.rect.contains(point) {
                return OverviewHit::Space(space.id);
            }
        }
        OverviewHit::None
    }

    /// Looks up the laid-out miniature for `id`.
    pub fn space(&self, id: SpaceId) -> Option<&OverviewSpaceLayout> {
        self.spaces.iter().find(|entry| entry.id == id)
    }

    /// Steps keyboard focus across all visible overview spaces in reading order
    /// (`Tab` / `Shift+Tab`).
    pub fn step_focus_tab(&self, current: Option<SpaceId>, forward: bool) -> Option<SpaceId> {
        let rects: Vec<(SpaceId, Rect)> = self.spaces.iter().map(|s| (s.id, s.rect)).collect();
        match next_surface_cycle(&rects, current.map(SurfaceTarget::Space), forward, false) {
            Some(SurfaceTarget::Space(id)) => Some(id),
            _ => None,
        }
    }

    /// Steps keyboard focus spatially across overview spaces (`Arrows`).
    pub fn step_focus_dir(&self, current: Option<SpaceId>, dir: CardinalDir) -> Option<SpaceId> {
        let rects: Vec<(SpaceId, Rect)> = self.spaces.iter().map(|s| (s.id, s.rect)).collect();
        next_surface_in_dir(&rects, current, dir)
    }

    /// Maps a miniature drag of `space_id` by `delta_px` (in 96-DPI popup
    /// coordinates) back into a clamped desktop rectangle and target monitor.
    ///
    /// Preserves `original_desktop_rect`'s size (clamped to the target
    /// monitor's work area) so dragging across monitors or from the parked
    /// tray lands cleanly where the miniature was dropped.
    pub fn map_drag(
        &self,
        space_id: SpaceId,
        original_desktop_rect: Rect,
        delta_px: Point,
    ) -> Option<OverviewDrop> {
        let mini = self.space(space_id)?;
        if self.monitors.is_empty() {
            return None;
        }
        let moved = mini.rect.offset(delta_px.x, delta_px.y);
        let center = moved.center();
        let target = self
            .monitors
            .iter()
            .find(|mon| mon.frame.contains(center))
            .or_else(|| {
                self.monitors
                    .iter()
                    .min_by_key(|mon| squared_distance_to_rect(center, mon.frame))
            })?;

        let canvas_w = target.canvas.width.max(1) as f32;
        let canvas_h = target.canvas.height.max(1) as f32;
        let desktop_w = target.desktop_rect.width.max(1) as f32;
        let desktop_h = target.desktop_rect.height.max(1) as f32;

        // Map the dragged miniature's center when coming from the parked tray
        // (whose card dimensions do not match the monitor scale), or top-left
        // when dragging an already-projected miniature.
        let raw_rect = if mini.parked {
            let nx = (center.x - target.canvas.x) as f32 / canvas_w;
            let ny = (center.y - target.canvas.y) as f32 / canvas_h;
            let cx = target.desktop_rect.x + (nx * desktop_w).round() as i32;
            let cy = target.desktop_rect.y + (ny * desktop_h).round() as i32;
            Rect::new(
                cx - original_desktop_rect.width / 2,
                cy - original_desktop_rect.height / 2,
                original_desktop_rect.width,
                original_desktop_rect.height,
            )
        } else {
            let nx = (moved.x - target.canvas.x) as f32 / canvas_w;
            let ny = (moved.y - target.canvas.y) as f32 / canvas_h;
            let x = target.desktop_rect.x + (nx * desktop_w).round() as i32;
            let y = target.desktop_rect.y + (ny * desktop_h).round() as i32;
            Rect::new(
                x,
                y,
                original_desktop_rect.width,
                original_desktop_rect.height,
            )
        };
        let clamped = clamp_rect_to_work(raw_rect, target.desktop_work);
        Some(OverviewDrop {
            rect: clamped,
            monitor: Some(target.id.clone()),
        })
    }
}

/// Centers the overview pop-up inside `work_area`, clamped to `work_area`.
pub fn overview_popup_origin_for(work_area: Rect, width: i32, height: i32) -> Point {
    let x = work_area.x + (work_area.width - width) / 2;
    let y = work_area.y + (work_area.height - height) / 2;
    let max_x = (work_area.right() - width).max(work_area.x);
    let max_y = (work_area.bottom() - height).max(work_area.y);
    Point::new(x.clamp(work_area.x, max_x), y.clamp(work_area.y, max_y))
}

fn fallback_monitor_rect(desktop: &Desktop) -> Rect {
    let mut bounds = Rect::new(0, 0, 1920, 1080);
    for space in desktop.spaces() {
        bounds = bounds.union(space.rect());
    }
    bounds
}

fn virtual_monitor_bounds(monitors: &[OverviewMonitor]) -> Rect {
    let Some((first, rest)) = monitors.split_first() else {
        return Rect::new(0, 0, 1920, 1080);
    };
    rest.iter().fold(first.rect, |acc, mon| acc.union(mon.rect))
}

fn layout_page_pills(
    monitor_index: usize,
    header: Rect,
    pages: &[OverviewPagePill],
) -> Vec<OverviewPagePillLayout> {
    if pages.len() <= 1 {
        return Vec::new();
    }
    let min_label_room = (header.width / 3).clamp(56, 112);
    let avail = (header.width - min_label_room - 8).max(0);
    if avail < 28 {
        return Vec::new();
    }
    let pill_y = header.y + (header.height - PILL_HEIGHT) / 2;
    let desired: Vec<i32> = pages
        .iter()
        .map(|page| (page.name.chars().count() as i32 * 6 + 14).clamp(32, 78))
        .collect();
    let total_desired: i32 =
        desired.iter().sum::<i32>() + PILL_GAP * (pages.len().saturating_sub(1) as i32);
    let scale = if total_desired > avail {
        avail as f32 / total_desired.max(1) as f32
    } else {
        1.0
    };
    let widths: Vec<i32> = desired
        .iter()
        .map(|&w| ((w as f32 * scale).floor() as i32).max(20))
        .collect();
    let total_w: i32 =
        widths.iter().sum::<i32>() + PILL_GAP * (widths.len().saturating_sub(1) as i32);
    let mut x = (header.right() - 6 - total_w).max(header.x + min_label_room);
    let mut pills = Vec::with_capacity(pages.len());
    for (page, w) in pages.iter().zip(widths) {
        let right_limit = header.right() - 4;
        if x + 16 > right_limit {
            break;
        }
        let clamped_w = w.min(right_limit - x);
        pills.push(OverviewPagePillLayout {
            monitor_index,
            page: page.id,
            name: page.name.clone(),
            active: page.active,
            rect: Rect::new(x, pill_y, clamped_w, PILL_HEIGHT),
        });
        x += clamped_w + PILL_GAP;
    }
    pills
}

fn project_space_rect(space_rect: Rect, monitor_rect: Rect, canvas: Rect) -> Rect {
    let mw = monitor_rect.width.max(1) as f32;
    let mh = monitor_rect.height.max(1) as f32;
    let cw = canvas.width.max(1) as f32;
    let ch = canvas.height.max(1) as f32;

    let raw_x = canvas.x + (((space_rect.x - monitor_rect.x) as f32 / mw) * cw).round() as i32;
    let raw_y = canvas.y + (((space_rect.y - monitor_rect.y) as f32 / mh) * ch).round() as i32;
    let raw_w = ((space_rect.width as f32 / mw) * cw).round() as i32;
    let raw_h = ((space_rect.height as f32 / mh) * ch).round() as i32;

    let w = raw_w
        .max(MIN_MINI_SPACE_WIDTH)
        .min((canvas.width - 4).max(12));
    let h = raw_h
        .max(MIN_MINI_SPACE_HEIGHT)
        .min((canvas.height - 4).max(12));
    let x = raw_x.clamp(canvas.x + 2, (canvas.right() - 2 - w).max(canvas.x + 2));
    let y = raw_y.clamp(canvas.y + 2, (canvas.bottom() - 2 - h).max(canvas.y + 2));
    Rect::new(x, y, w, h)
}

fn squared_distance_to_rect(point: Point, rect: Rect) -> i64 {
    let cx = point.x.clamp(rect.x, rect.right());
    let cy = point.y.clamp(rect.y, rect.bottom());
    let dx = i64::from(point.x - cx);
    let dy = i64::from(point.y - cy);
    dx * dx + dy * dy
}

fn clamp_rect_to_work(rect: Rect, work: Rect) -> Rect {
    let w = rect.width.max(1);
    let h = rect.height.max(1);
    let max_x = (work.right() - w).max(work.x);
    let max_y = (work.bottom() - h).max(work.y);
    Rect::new(
        rect.x.clamp(work.x, max_x),
        rect.y.clamp(work.y, max_y),
        w,
        h,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Command, Size, SpaceIcon, SpaceView};

    fn mon(id: &str, name: &str, rect: Rect, primary: bool) -> MonitorInfo {
        MonitorInfo {
            id: MonitorId::new(id),
            name: name.to_owned(),
            device_name: String::new(),
            rect,
            work: Rect::new(rect.x, rect.y, rect.width, rect.height - 40),
            dpi: 96,
            primary,
        }
    }

    fn make_space(desktop: &mut Desktop, title: &str, rect: Rect) -> SpaceId {
        let id = desktop.next_space_id();
        desktop.apply(
            Command::CreateSpace {
                title: title.into(),
                at: rect.origin(),
                size: Size::new(rect.width, rect.height),
                locked: false,
                icon: SpaceIcon::None,
                view: SpaceView::default(),
            },
            Rect::new(-4000, -4000, 12000, 8000),
        );
        id
    }

    #[test]
    fn projects_dual_monitors_including_negative_coordinates_proportionally() {
        let monitors = vec![
            mon("left", "Left", Rect::new(-1920, 0, 1920, 1080), false),
            mon("main", "Primary", Rect::new(0, 0, 1920, 1080), true),
        ];
        let mut desktop = Desktop::default();
        let s_left = make_space(&mut desktop, "Notes", Rect::new(-1800, 80, 320, 240));
        let s_main = make_space(&mut desktop, "Apps", Rect::new(120, 80, 320, 240));

        let map = OverviewMap::from_desktop(&desktop, &monitors, Space::rect);
        let layout = OverviewLayout::compute(&map);
        assert_eq!(layout.monitors.len(), 2);
        assert!(
            layout.monitors[0].frame.right() <= layout.monitors[1].frame.x + 1,
            "left monitor sits left of primary"
        );
        assert_eq!(layout.spaces.len(), 2);
        let left_mini = layout.space(s_left).unwrap();
        let main_mini = layout.space(s_main).unwrap();
        assert!(layout.monitors[0].canvas.contains(left_mini.rect.center()));
        assert!(layout.monitors[1].canvas.contains(main_mini.rect.center()));
        assert_eq!(
            layout.hit_test(left_mini.rect.center()),
            OverviewHit::Space(s_left)
        );
        assert_eq!(
            layout.hit_test(main_mini.rect.center()),
            OverviewHit::Space(s_main)
        );
    }

    #[test]
    fn page_pills_show_only_for_multi_page_monitors_and_hit_test_cleanly() {
        let monitors = vec![mon("main", "Primary", Rect::new(0, 0, 1920, 1080), true)];
        let mut desktop = Desktop::default();
        let s_work = make_space(&mut desktop, "Work", Rect::new(40, 40, 240, 200));
        let s_game = make_space(&mut desktop, "Games", Rect::new(40, 40, 240, 200));
        desktop.apply(
            Command::ApplyMonitorTopology {
                monitors: monitors.clone(),
            },
            Rect::ZERO,
        );
        desktop.apply(
            Command::CreatePage {
                monitor: Some(MonitorId::new("main")),
                name: "Work".into(),
            },
            monitors[0].work,
        );
        desktop.apply(
            Command::CreatePage {
                monitor: Some(MonitorId::new("main")),
                name: "Gaming".into(),
            },
            monitors[0].work,
        );
        let work_page = desktop.pages()[0].id;
        let gaming_page = desktop.pages()[1].id;
        desktop.apply(
            Command::MoveSpaceToPage {
                id: s_work,
                page: work_page,
            },
            monitors[0].work,
        );
        desktop.apply(
            Command::MoveSpaceToPage {
                id: s_game,
                page: gaming_page,
            },
            monitors[0].work,
        );

        let map = OverviewMap::from_desktop(&desktop, &monitors, Space::rect);
        let layout = OverviewLayout::compute(&map);
        assert_eq!(layout.monitors[0].page_pills.len(), 2);
        assert_eq!(layout.spaces.len(), 1);
        assert_eq!(layout.spaces[0].id, s_work);

        let gaming_pill = &layout.monitors[0].page_pills[1];
        assert_eq!(
            layout.hit_test(gaming_pill.rect.center()),
            OverviewHit::PagePill {
                monitor_index: 0,
                page: gaming_page,
            }
        );
    }

    #[test]
    fn parked_spaces_appear_in_bottom_tray_and_drag_onto_connected_monitor() {
        let two = vec![
            mon("main", "Primary", Rect::new(0, 0, 1920, 1080), true),
            mon("ext", "External", Rect::new(1920, 0, 1920, 1080), false),
        ];
        let mut desktop = Desktop::default();
        let s_main = make_space(&mut desktop, "Main", Rect::new(80, 80, 240, 200));
        let s_ext = make_space(&mut desktop, "Ext", Rect::new(2000, 80, 300, 220));
        desktop.apply(
            Command::ApplyMonitorTopology {
                monitors: two.clone(),
            },
            Rect::ZERO,
        );
        // Disconnect the external monitor so `s_ext` becomes parked.
        let one = vec![two[0].clone()];
        desktop.apply(
            Command::ApplyMonitorTopology {
                monitors: one.clone(),
            },
            Rect::ZERO,
        );
        assert!(desktop.space(s_ext).unwrap().parked());

        let map = OverviewMap::from_desktop(&desktop, &one, Space::rect);
        let layout = OverviewLayout::compute(&map);
        assert!(layout.parked_header.is_some());
        assert!(layout.parked_tray.is_some());
        let parked_mini = layout.space(s_ext).unwrap();
        assert!(parked_mini.parked);
        assert!(!layout.space(s_main).unwrap().parked);

        // Dragging the parked card up onto the primary monitor's center resolves to primary work area.
        let target_center = layout.monitors[0].canvas.center();
        let delta = Point::new(
            target_center.x - parked_mini.rect.center().x,
            target_center.y - parked_mini.rect.center().y,
        );
        let drop = layout
            .map_drag(s_ext, Rect::new(0, 0, 300, 220), delta)
            .unwrap();
        assert_eq!(drop.monitor, Some(MonitorId::new("main")));
        assert_eq!(drop.rect.width, 300);
        assert_eq!(drop.rect.height, 220);
        assert!(one[0].work.contains(drop.rect.center()));
    }

    #[test]
    fn dragging_miniature_across_monitors_maps_rect_and_monitor_and_clamps_to_work_area() {
        let monitors = vec![
            mon("left", "Left", Rect::new(-1920, 0, 1920, 1080), false),
            mon("main", "Primary", Rect::new(0, 0, 1920, 1080), true),
        ];
        let mut desktop = Desktop::default();
        let space_rect = Rect::new(100, 100, 320, 240);
        let id = make_space(&mut desktop, "Work", space_rect);

        let map = OverviewMap::from_desktop(&desktop, &monitors, Space::rect);
        let layout = OverviewLayout::compute(&map);
        let mini = layout.space(id).unwrap();

        // Drag from right monitor to the left monitor's canvas center.
        let left_center = layout.monitors[0].canvas.center();
        let delta = Point::new(
            left_center.x - mini.rect.center().x,
            left_center.y - mini.rect.center().y,
        );
        let drop = layout.map_drag(id, space_rect, delta).unwrap();
        assert_eq!(drop.monitor, Some(MonitorId::new("left")));
        assert_eq!(drop.rect.width, 320);
        assert_eq!(drop.rect.height, 240);
        assert!(drop.rect.x >= monitors[0].work.x);
        assert!(drop.rect.right() <= monitors[0].work.right());
        assert!(drop.rect.bottom() <= monitors[0].work.bottom());

        // Dragging past the bottom edge clamps inside the work area (above taskbar).
        let huge_down = Point::new(0, 900);
        let clamped = layout.map_drag(id, space_rect, huge_down).unwrap();
        assert_eq!(clamped.rect.bottom(), monitors[1].work.bottom());
    }

    #[test]
    fn keyboard_navigation_steps_across_overview_spaces_by_tab_and_direction() {
        let monitors = vec![mon("main", "Primary", Rect::new(0, 0, 1920, 1080), true)];
        let mut desktop = Desktop::default();
        let a = make_space(&mut desktop, "A", Rect::new(80, 80, 260, 200));
        let b = make_space(&mut desktop, "B", Rect::new(900, 80, 260, 200));
        let c = make_space(&mut desktop, "C", Rect::new(80, 600, 260, 200));

        let map = OverviewMap::from_desktop(&desktop, &monitors, Space::rect);
        let layout = OverviewLayout::compute(&map);

        assert_eq!(layout.step_focus_tab(None, true), Some(a));
        assert_eq!(layout.step_focus_tab(Some(a), true), Some(b));
        assert_eq!(layout.step_focus_tab(Some(b), true), Some(c));
        assert_eq!(layout.step_focus_tab(Some(c), true), Some(a));
        assert_eq!(layout.step_focus_tab(Some(a), false), Some(c));

        assert_eq!(layout.step_focus_dir(Some(a), CardinalDir::Right), Some(b));
        assert_eq!(layout.step_focus_dir(Some(a), CardinalDir::Down), Some(c));
        assert_eq!(layout.step_focus_dir(Some(b), CardinalDir::Left), Some(a));
        assert_eq!(layout.step_focus_dir(Some(c), CardinalDir::Up), Some(a));
    }

    #[test]
    fn overview_groups_tabs_into_one_card_with_tab_count() {
        let monitors = vec![mon("main", "Primary", Rect::new(0, 0, 1920, 1080), true)];
        let mut desktop = Desktop::default();
        let a = make_space(&mut desktop, "Tab 1", Rect::new(80, 80, 260, 200));
        let b = make_space(&mut desktop, "Tab 2", Rect::new(80, 80, 260, 200));
        desktop.apply(
            Command::MergeSpaces {
                source: b,
                target: a,
                index: 1,
            },
            monitors[0].work,
        );
        desktop.apply(Command::SelectTab { id: a }, monitors[0].work);

        let map = OverviewMap::from_desktop(&desktop, &monitors, Space::rect);
        assert_eq!(map.spaces.len(), 1);
        assert_eq!(map.spaces[0].id, a);
        assert_eq!(map.spaces[0].tab_count, 2);
    }

    #[test]
    fn popup_origin_centers_and_clamps_inside_work_area() {
        let work = Rect::new(100, 40, 1920, 1040);
        assert_eq!(
            overview_popup_origin_for(work, 600, 400),
            Point::new(100 + 660, 40 + 320)
        );
        let tiny = Rect::new(0, 0, 300, 200);
        assert_eq!(overview_popup_origin_for(tiny, 600, 400), Point::new(0, 0));
    }
}
