use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::geometry::{Point, Rect, Size};
use crate::grouping::Grouping;
use crate::space::{DEFAULT_TITLE_HEIGHT, ResizeEdges, Space};
use crate::view::ViewMode;
use crate::view_layout::{ViewLayout, ViewMetrics};

/// The bounds grid `gap` and `padding` are clamped to, in logical pixels.
pub const GAP_RANGE: (i32, i32) = (0, 24);
/// The bounds grid `snap` is clamped to, in logical pixels.
pub const SNAP_RANGE: (i32, i32) = (0, 64);
/// The bounds a grid cell's width and height are clamped to, in logical
/// pixels. No setting changes them; the range keeps a hand-edited or shared
/// file from overflowing the layout math.
pub const CELL_SIZE_RANGE: (i32, i32) = (16, 512);
/// The bounds a grid's title bar height is clamped to, in logical pixels.
pub const TITLE_HEIGHT_RANGE: (i32, i32) = (16, 96);
/// The bounds a grid's column count is clamped to.
pub const COLUMNS_RANGE: (i32, i32) = (1, 64);
/// Maximum percentage of a monitor's usable work area used by auto-fit
/// operations without prompting (D23) and when fitting a detached tab.
pub const FIT_AREA_LIMIT_PERCENT: i64 = 30;
/// How tall a self-sizing space's cells get in Small icons, List, and Tiles
/// before they take another column, at 96 DPI: about a dozen lines of a list.
const COLUMN_HEIGHT: i32 = 300;
/// Default List column width at 96 DPI when no labels have been measured.
pub(crate) const LIST_DEFAULT_WIDTH: i32 = 200;
/// Narrowest measured List column width at 96 DPI (scaled for display DPI).
pub const LIST_MIN_WIDTH: i32 = 96;
/// Widest measured List column width at 96 DPI, matching Explorer's cap.
pub const LIST_MAX_WIDTH: i32 = 791;
/// How wide a self-sizing space is in a view whose rows fill the width, at
/// 96 DPI: a readable name beside the columns Details starts with.
const ROWS_WIDTH: i32 = 480;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GridSpec {
    /// One item's cell, icon and label, before the gap (`CELL_SIZE_RANGE`).
    pub cell_width: i32,
    /// See `cell_width`.
    pub cell_height: i32,
    /// The icon spacing between cells (`GAP_RANGE`).
    pub gap: i32,
    /// The edge padding inside a space's content area.
    pub padding: i32,
    /// A space's title bar height (`TITLE_HEIGHT_RANGE`).
    pub title_height: i32,
    /// The maximum columns of a space that sizes itself to its items
    /// (`COLUMNS_RANGE`).
    pub columns: i32,
    /// The step that moved and resized spaces snap to (`SNAP_RANGE`).
    pub snap: i32,
    /// Round a user-sized space's width and height to whole grid columns and
    /// rows when it is resized, so its edge padding stays even. Off keeps the
    /// exact dragged size (still snapped to `snap`).
    pub fit_to_grid: bool,
    /// The DPI of the monitor this grid is for. The views that place items by
    /// order scale their cells with it. Part of an effective grid only
    /// (`on_display`), like `label_size`, so neither is stored.
    #[serde(skip)]
    pub dpi: u32,
    /// The look's label size, in percent, which the rows of those views grow
    /// with.
    #[serde(skip)]
    pub label_size: u8,
    /// Measured List column width in physical pixels for this space, if any.
    #[serde(skip)]
    pub list_cell_width: Option<i32>,
}

impl Default for GridSpec {
    fn default() -> Self {
        Self {
            cell_width: 96,
            cell_height: 104,
            gap: 10,
            padding: 12,
            title_height: DEFAULT_TITLE_HEIGHT,
            columns: 4,
            snap: 16,
            fit_to_grid: true,
            dpi: BASE_DPI,
            label_size: 100,
            list_cell_width: None,
        }
    }
}

/// The DPI the lengths of a stored grid are for.
const BASE_DPI: u32 = 96;

impl GridSpec {
    /// This grid scaled by `scale` for a display or icon-size factor. The
    /// stored spec is the logical 96-DPI / 100 % base; the app scales it for
    /// the monitor's DPI and the icon-size setting, so no persisted value has
    /// to carry a scale.
    pub fn scaled(&self, scale: f32) -> Self {
        Self {
            cell_width: scale_length(self.cell_width, scale),
            cell_height: scale_length(self.cell_height, scale),
            gap: scale_length(self.gap, scale),
            padding: scale_length(self.padding, scale),
            title_height: scale_length(self.title_height, scale),
            snap: scale_snap(self.snap, scale),
            ..*self
        }
    }

    /// Like `scaled`, but the title bar and window snap step take
    /// `title_scale` instead. Both belong to window geometry on the monitor
    /// rather than item size, so spaces of different icon sizes or views
    /// align on the same monitor.
    pub fn scaled_with_title(&self, scale: f32, title_scale: f32) -> Self {
        Self {
            title_height: scale_length(self.title_height, title_scale),
            snap: scale_snap(self.snap, title_scale),
            ..self.scaled(scale)
        }
    }

    /// This grid for a display of `scale` (1.0 is 96 DPI) and a look whose
    /// labels are `label_size` percent of their usual size. The grid's own
    /// lengths stay.
    pub fn on_display(self, scale: f32, label_size: u8) -> Self {
        Self {
            dpi: (scale.max(0.1) * BASE_DPI as f32).round() as u32,
            label_size,
            ..self
        }
    }

    /// This grid carrying a measured List column width in physical pixels.
    pub fn with_list_cell_width(self, width: Option<i32>) -> Self {
        Self {
            list_cell_width: width,
            ..self
        }
    }

    /// The scale of the display this grid is for, where 1.0 is 96 DPI.
    pub fn display_scale(&self) -> f32 {
        self.dpi as f32 / BASE_DPI as f32
    }

    pub const fn cell(&self) -> Size {
        Size::new(self.cell_width, self.cell_height)
    }

    /// This grid with every length and count brought into its range, so a
    /// hand-edited config or a shared settings file loads within bounds.
    pub fn clamped(self) -> Self {
        let clamp = |value: i32, range: (i32, i32)| value.clamp(range.0, range.1);
        Self {
            cell_width: clamp(self.cell_width, CELL_SIZE_RANGE),
            cell_height: clamp(self.cell_height, CELL_SIZE_RANGE),
            gap: clamp(self.gap, GAP_RANGE),
            padding: clamp(self.padding, GAP_RANGE),
            title_height: clamp(self.title_height, TITLE_HEIGHT_RANGE),
            columns: clamp(self.columns, COLUMNS_RANGE),
            snap: clamp(self.snap, SNAP_RANGE),
            ..self
        }
    }

    pub fn grid_position(&self, index: usize) -> Point {
        self.grid_position_in(index, self.columns)
    }

    pub fn grid_position_in(&self, index: usize, columns: i32) -> Point {
        let columns = columns.max(1) as usize;
        let column = (index % columns) as i32;
        let row = (index / columns) as i32;
        Point::new(
            self.padding + column * (self.cell_width + self.gap),
            self.padding + row * (self.cell_height + self.gap),
        )
    }

    /// How many cell columns fit in a space `width` pixels wide (at least 1).
    pub fn columns_for(&self, width: i32) -> i32 {
        columns_for(width, self.cell_width, self.gap, self.padding)
    }

    /// The width that holds `columns` whole columns with equal edge padding.
    pub fn width_for_columns(&self, columns: i32) -> i32 {
        let columns = columns.max(1);
        self.padding * 2 + columns * (self.cell_width + self.gap) - self.gap
    }

    /// `width` rounded down to whole columns, so a user-sized space has the
    /// same padding on both sides instead of the remainder on the right.
    pub fn fit_width(&self, width: i32) -> i32 {
        fit_length(width, self.cell_width, self.gap, self.padding)
    }

    /// How many cell rows fit in a space `height` pixels tall, below the title
    /// bar (at least 1).
    pub fn rows_for(&self, height: i32) -> i32 {
        let step = (self.cell_height + self.gap).max(1);
        ((height - self.title_height - self.padding * 2 + self.gap) / step).max(1)
    }

    /// The height that holds `rows` whole rows below the title bar with equal
    /// top and bottom padding.
    pub fn height_for_rows(&self, rows: i32) -> i32 {
        let rows = rows.max(1);
        self.title_height + self.padding * 2 + rows * (self.cell_height + self.gap) - self.gap
    }

    /// `height` rounded down to whole rows, so a user-sized space has the same
    /// padding above and below the grid instead of the remainder at the bottom.
    pub fn fit_height(&self, height: i32) -> i32 {
        self.title_height
            + fit_length(
                height - self.title_height,
                self.cell_height,
                self.gap,
                self.padding,
            )
    }

    /// The smallest space a user can resize to: one cell plus padding.
    pub fn min_space_size(&self) -> Size {
        Size::new(
            self.padding * 2 + self.cell_width,
            self.title_height + self.padding * 2 + self.cell_height,
        )
    }

    /// The pixels one mouse-wheel notch scrolls: one row of cells.
    pub fn scroll_step(&self) -> i32 {
        self.cell_height + self.gap
    }
}

/// `value` scaled by `scale` and rounded, at least 1 pixel.
pub(crate) fn scale_length(value: i32, scale: f32) -> i32 {
    ((value as f32 * scale.max(0.1)).round() as i32).max(1)
}

/// `value` scaled by `scale` and rounded, preserving `0` (snapping off).
fn scale_snap(value: i32, scale: f32) -> i32 {
    if value <= 0 {
        0
    } else {
        scale_length(value, scale)
    }
}

/// Moves the `edges` of `rect` to `point`, snapped to `snap`, keeping the
/// opposite edges fixed. The result is at least `min` and stays inside
/// `bounds`.
pub fn resize_rect(
    rect: Rect,
    edges: ResizeEdges,
    point: Point,
    min: Size,
    snap: i32,
    bounds: Rect,
) -> Rect {
    let mut left = rect.left();
    let mut top = rect.top();
    let mut right = rect.right();
    let mut bottom = rect.bottom();
    if edges.left {
        left = snap_to_grid(point.x, snap)
            .max(bounds.left())
            .min(right - min.width);
    }
    if edges.right {
        right = snap_to_grid(point.x, snap)
            .min(bounds.right())
            .max(left + min.width);
    }
    if edges.top {
        top = snap_to_grid(point.y, snap)
            .max(bounds.top())
            .min(bottom - min.height);
    }
    if edges.bottom {
        bottom = snap_to_grid(point.y, snap)
            .min(bounds.bottom())
            .max(top + min.height);
    }
    Rect::new(left, top, right - left, bottom - top)
}

/// Minimum outer size for interactive resizing of `space`, accounting for tab
/// strip chrome and item cells. For List view, the minimum width is capped at
/// the default single-column width so wide filenames never lock the window open.
pub fn resize_min_size(space: &Space, metrics: ViewMetrics, layout: GridSpec) -> Size {
    let unfolded = space.unfolded_chrome();
    let chrome = unfolded.height + metrics.header;
    let fit_columns = !space.view().mode.rows_fill_width();
    let mut min = metrics.min_size(chrome, fit_columns, layout.min_space_size().width);
    if space.view().mode == ViewMode::List {
        let cap = metrics.padding * 2 + scale_length(LIST_DEFAULT_WIDTH, layout.display_scale());
        min.width = min.width.min(cap);
    }
    min.width += unfolded.width;
    min
}

/// Fits `resized` to the nearest whole columns and rows of `space`'s item
/// cells that `bounds` has room for, keeping side-tab chrome and the edges
/// that are not dragged. When `horizontal_scroll_reserve` is non-zero and an
/// ungrouped `List` overflows horizontally, the bottom bar band is reserved
/// so the last row keeps its padding above the horizontal scroll bar.
pub fn fit_resized_rect(
    space: &Space,
    resized: Rect,
    edges: ResizeEdges,
    metrics: ViewMetrics,
    bounds: Rect,
    horizontal_scroll_reserve: i32,
) -> Rect {
    let unfolded = space.unfolded_chrome();
    let chrome = unfolded.height + metrics.header;
    let tab_w = unfolded.width;
    let content_resized = Rect::new(
        resized.x,
        resized.y,
        (resized.width - tab_w).max(1),
        resized.height,
    );
    let one_column = metrics.padding * 2 + metrics.cell.width;
    let fit_columns = !space.view().mode.rows_fill_width()
        && (space.view().mode != ViewMode::List || content_resized.width >= one_column);
    let room = Size::new(
        if edges.left {
            resized.right() - bounds.x
        } else {
            bounds.right() - resized.x
        } - tab_w,
        if edges.top {
            resized.bottom() - bounds.y
        } else {
            bounds.bottom() - resized.y
        },
    );
    let mut fitted = metrics.fit_rect(content_resized, edges, chrome, fit_columns, room);
    fitted.width += tab_w;
    if edges.left {
        fitted.x = resized.right() - fitted.width;
    }
    if horizontal_scroll_reserve > 0
        && space.view().mode == ViewMode::List
        && space.view().group.is_none()
    {
        let list_overflows = |width: i32, height: i32| {
            let size = Size::new((width - tab_w).max(1), (height - chrome).max(1));
            ViewLayout::new(ViewMode::List, size, space.items().len(), metrics).max_scroll(size) > 0
        };
        if edges.top || edges.bottom {
            if list_overflows(fitted.width, fitted.height) {
                let vertical_edges = ResizeEdges {
                    top: edges.top,
                    bottom: edges.bottom,
                    ..ResizeEdges::NONE
                };
                let vertical_resized = Rect::new(
                    fitted.x,
                    content_resized.y,
                    (fitted.width - tab_w).max(1),
                    content_resized.height,
                );
                let mut refitted = metrics.fit_rect(
                    vertical_resized,
                    vertical_edges,
                    chrome + horizontal_scroll_reserve,
                    false,
                    room,
                );
                refitted.width = fitted.width;
                fitted = refitted;
            }
        } else if edges.left || edges.right {
            let was = list_overflows(space.rect().width, fitted.height);
            let now = list_overflows(fitted.width, fitted.height);
            if !was && now && fitted.height == metrics.fit_height(fitted.height, chrome) {
                let shrunk = metrics.fit_height(fitted.height, chrome + horizontal_scroll_reserve);
                if fitted.bottom() + horizontal_scroll_reserve <= bounds.bottom()
                    || shrunk > fitted.height
                {
                    fitted.height += horizontal_scroll_reserve;
                } else {
                    fitted.height = shrunk;
                }
            } else if was
                && !now
                && fitted.height
                    == metrics.fit_height(fitted.height, chrome + horizontal_scroll_reserve)
                && !list_overflows(fitted.width, fitted.height - horizontal_scroll_reserve)
            {
                fitted.height -= horizontal_scroll_reserve;
            }
        }
    }
    clamp_to_bounds(fitted, bounds)
}

/// How many cells of `cell` px with `gap` and `padding` fit along `length`
/// (at least 1). Shared by the icon grid and the order-placed views, which use
/// it on the width or the height according to their flow.
pub(crate) fn columns_for(length: i32, cell: i32, gap: i32, padding: i32) -> i32 {
    let step = (cell + gap).max(1);
    ((length - padding * 2 + gap) / step).max(1)
}

/// `length` rounded down to whole `cell` steps with `padding` at both ends,
/// the last step without a trailing `gap` (at least one cell).
pub(crate) fn fit_length(length: i32, cell: i32, gap: i32, padding: i32) -> i32 {
    cells_length(columns_for(length, cell, gap, padding), cell, gap, padding)
}

/// The length `count` cells take with `padding` at both ends.
fn cells_length(count: i32, cell: i32, gap: i32, padding: i32) -> i32 {
    padding * 2 + count * (cell + gap) - gap
}

/// `length` rounded to the nearest whole number of `cell` steps that fits in
/// `room`, laid out as `fit_length` does.
pub(crate) fn nearest_length(length: i32, room: i32, cell: i32, gap: i32, padding: i32) -> i32 {
    let nearest = length.saturating_add((cell + gap) / 2);
    fit_length(nearest.min(room), cell, gap, padding)
}

/// Sizes the space to fit its items (unless it keeps its size), stopping at
/// `bounds`, the work area it is on, and lays the items out. Locked spaces are
/// left alone. A view that places items by order keeps `Item.position` (D17),
/// and its size while it holds nothing, since a row alone is too little to
/// drop on.
pub fn arrange_space(space: &mut Space, spec: GridSpec, bounds: Rect) {
    if space.locked {
        return;
    }
    // The title height follows the grid even for user-sized spaces, so an icon
    // or DPI change reaches every space.
    space.title_height = spec.title_height;
    let empty = space.items.is_empty() && space.view().places_by_order();
    if space.sizes_itself() && !empty {
        let metrics = ViewMetrics::for_view(space.view(), spec);
        let size = fit_size(space, metrics, None, spec, bounds);
        let shown = whole_rows_in(bounds.size(), size, space, metrics);
        resize_in_place(space, shown, bounds);
    }
    position_items(space, spec);
}

/// Gives `space` a `size`, moving it back inside `bounds` where growing took
/// it over the edge of the work area it is on.
pub(crate) fn resize_in_place(space: &mut Space, size: Size, bounds: Rect) {
    let before = space.rect;
    space.rect = Rect::from_point_size(before.origin(), size);
    if !bounds.contains(before.center()) {
        return;
    }
    let inside = clamp_to_bounds(space.rect, bounds);
    if size.width > before.width {
        space.rect.x = before.x.min(inside.x);
    }
    if size.height > before.height {
        space.rect.y = before.y.min(inside.y);
    }
}

/// How wide a self-sizing space opens in a view whose rows fill the width.
pub(crate) fn rows_width(grid: GridSpec) -> i32 {
    scale_length(ROWS_WIDTH, grid.display_scale())
}

/// The size a space like `space` takes by itself in a view that places items
/// by order, with every one of `count` items showing. Whole cells, in as few
/// columns as keep it from getting tall and no more than an icon grid's or
/// than `room` holds; rows that fill the width keep the space's width.
fn ordered_size(
    space: &Space,
    count: usize,
    metrics: ViewMetrics,
    grid: GridSpec,
    room: Size,
) -> Size {
    let ViewMetrics {
        cell, gap, padding, ..
    } = metrics;
    let chrome = space.unfolded_chrome();
    let above = chrome.height + metrics.header;
    let count = count.clamp(1, i32::MAX as usize) as i32;
    let height = |rows| above.saturating_add(cells_length(rows, cell.height, gap, padding));
    if space.view().mode.rows_fill_width() {
        return Size::new(space.rect.width.min(room.width), height(count));
    }
    let in_a_column = |height| columns_for(height, cell.height, gap, padding);
    let tall = in_a_column(scale_length(COLUMN_HEIGHT, grid.display_scale()))
        .min(in_a_column(room.height - above));
    let most =
        columns_for(room.width - chrome.width, cell.width, gap, padding).min(grid.columns.max(1));
    let rows = div_up(count, div_up(count, tall).min(most));
    let columns = div_up(count, rows);
    let width = chrome.width + cells_length(columns, cell.width, gap, padding);
    Size::new(width, height(rows))
}

fn div_up(count: i32, parts: i32) -> i32 {
    (count as u32).div_ceil(parts as u32) as i32
}

/// As much of `size` as `room` holds, in whole rows under `space`'s chrome, so
/// the last one shown is not cut through.
pub(crate) fn whole_rows_in(room: Size, size: Size, space: &Space, metrics: ViewMetrics) -> Size {
    let height = if size.height > room.height {
        let above = space.unfolded_chrome().height + metrics.header;
        metrics.fit_height(room.height, above).min(room.height)
    } else {
        size.height
    };
    Size::new(size.width.min(room.width), height)
}

/// The requested size before capping the scrolling axis, shared by the
/// confirmation and the command: the size the space takes by itself. Groups
/// wrap at the monitor's available width, even for a space that came from a
/// larger display.
pub fn fit_size(
    space: &Space,
    metrics: ViewMetrics,
    grouping: Option<Arc<Grouping>>,
    grid: GridSpec,
    bounds: Rect,
) -> Size {
    fit_size_of(space, space.items().len(), metrics, grouping, grid, bounds)
}

/// `fit_size` for a space like `space` that holds `count` items.
pub(crate) fn fit_size_of(
    space: &Space,
    count: usize,
    metrics: ViewMetrics,
    grouping: Option<Arc<Grouping>>,
    grid: GridSpec,
    bounds: Rect,
) -> Size {
    let chrome = space.unfolded_chrome();
    if !space.view().places_by_order() {
        let columns = grid
            .columns
            .min(grid.columns_for(bounds.width - chrome.width));
        return grid_size_of(space, count, GridSpec { columns, ..grid });
    }
    if grouping.is_none() {
        return ordered_size(space, count, metrics, grid, bounds.size());
    }
    // Groups stack downward in every view, so only the height follows them.
    let width = space.rect.width.min(bounds.width);
    let content = Size::new((width - chrome.width).max(0), 0);
    let layout =
        ViewLayout::new(space.view().mode, content, count, metrics).with_grouping(grouping);
    Size::new(width, chrome.height + layout.extent())
}

/// Fits a detached tab to its contents, capped to `bounds` and to
/// `FIT_AREA_LIMIT_PERCENT` of `bounds`'s usable area so a huge folder
/// or large space detaches at a comfortable size and scrolls.
pub fn detach_fit_size(
    space: &Space,
    metrics: ViewMetrics,
    grouping: Option<Arc<Grouping>>,
    grid: GridSpec,
    bounds: Rect,
) -> Size {
    let desired = fit_size(space, metrics, grouping, grid, bounds);
    let min = grid.min_space_size();
    let max_w = bounds.width.max(min.width);
    let max_h = bounds.height.max(min.height);
    let mut width = desired.width.clamp(min.width, max_w);
    let mut height = desired.height.clamp(min.height, max_h);
    let work_area = i64::from(bounds.width.max(1)) * i64::from(bounds.height.max(1));
    let max_area = work_area * FIT_AREA_LIMIT_PERCENT / 100;
    if i64::from(width) * i64::from(height) > max_area {
        if space.view().mode == crate::view::ViewMode::List {
            height = height.min((bounds.height * 60 / 100).max(min.height));
            width = ((max_area / i64::from(height.max(1))) as i32).clamp(min.width, width);
        } else {
            if space.view().places_by_order() {
                width = width.min((bounds.width * 60 / 100).max(min.width));
            }
            height = ((max_area / i64::from(width.max(1))) as i32).clamp(min.height, height);
        }
    }
    Size::new(width, height)
}

/// The size a space like `space` takes on an icon grid when it holds `count`
/// items.
pub(crate) fn grid_size_of(space: &Space, count: usize, spec: GridSpec) -> Size {
    let columns = (spec.columns.max(1) as usize).min(count.max(1));
    let rows = count.div_ceil(columns).max(1) as i32;
    let chrome = space.unfolded_chrome();
    Size::new(
        chrome.width + spec.width_for_columns(columns as i32),
        chrome.height - space.title_height + spec.height_for_rows(rows),
    )
}

/// Places items on the grid, in as many columns as the space's width allows.
/// Positions are relative to the space's content area, so moving the space
/// never has to touch its items. A view that places items by order leaves the
/// positions alone (D17).
pub fn position_items(space: &mut Space, spec: GridSpec) {
    if space.view().places_by_order() {
        return;
    }
    let columns = spec.columns_for((space.rect.width - space.unfolded_tab_chrome_width()).max(1));
    for (index, item) in space.items.iter_mut().enumerate() {
        item.position = spec.grid_position_in(index, columns);
    }
}

pub fn snap_to_grid(value: i32, grid: i32) -> i32 {
    if grid <= 1 {
        return value;
    }
    (value as f32 / grid as f32).round() as i32 * grid
}

pub fn snap_rect(rect: Rect, grid: i32) -> Rect {
    if grid <= 1 {
        return rect;
    }
    Rect::new(
        snap_to_grid(rect.x, grid),
        snap_to_grid(rect.y, grid),
        rect.width,
        rect.height,
    )
}

pub fn clamp_to_bounds(rect: Rect, bounds: Rect) -> Rect {
    let max_x = (bounds.right() - rect.width).max(bounds.x);
    let max_y = (bounds.bottom() - rect.height).max(bounds.y);
    Rect::new(
        rect.x.clamp(bounds.x, max_x),
        rect.y.clamp(bounds.y, max_y),
        rect.width,
        rect.height,
    )
}

pub fn resolve_collisions(spaces: &mut [Space], gap: i32, bounds: Rect) {
    resolve_collisions_where(spaces, gap, bounds, |_| true);
}

pub(crate) fn resolve_collisions_where(
    spaces: &mut [Space],
    gap: i32,
    bounds: Rect,
    include: impl Fn(&Space) -> bool,
) {
    resolve_collisions_pinned(spaces, gap, bounds, include, |space| space.locked);
}

pub(crate) fn resolve_collisions_pinned(
    spaces: &mut [Space],
    gap: i32,
    bounds: Rect,
    include: impl Fn(&Space) -> bool,
    pinned: impl Fn(&Space) -> bool,
) {
    let mut placed: Vec<Rect> = Vec::with_capacity(spaces.len());
    for space in spaces.iter_mut() {
        // A hidden tab sits under its group's shown one; the group follows
        // that one afterwards.
        if space.is_hidden_tab() || !include(space) {
            continue;
        }
        if pinned(space) {
            placed.push(space.rect);
            continue;
        }
        let mut candidate = space.rect;
        let mut attempts = 0;
        while placed.iter().any(|other| other.intersects(candidate)) && attempts < 64 {
            candidate.y += candidate.height + gap;
            candidate = clamp_to_bounds(candidate, bounds);
            attempts += 1;
        }
        space.rect = candidate;
        placed.push(candidate);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::id::{ItemId, SpaceId};
    use crate::item::Item;
    use crate::item::ItemFacts;

    const WORK: Rect = Rect::new(0, 0, 1920, 1080);

    fn space_with_items(count: usize) -> Space {
        let mut space = Space::new(SpaceId(1), "Test", Rect::new(0, 0, 10, 10));
        for index in 0..count {
            space.push_item(Item::new(
                ItemId(index as u64 + 1),
                format!("item{index}"),
                ItemFacts::default(),
            ));
        }
        space
    }

    #[test]
    fn arrange_positions_items_inside_content() {
        let spec = GridSpec::default();
        let mut space = space_with_items(5);
        space.rect.x = 100;
        space.rect.y = 200;
        arrange_space(&mut space, spec, WORK);

        let content = space.content_rect();
        let local_content = Rect::new(0, 0, content.width, content.height);
        assert_eq!(space.items.len(), 5);
        for item in &space.items {
            assert!(local_content.contains(item.position));
        }
    }

    #[test]
    fn moving_a_space_keeps_item_positions() {
        let spec = GridSpec::default();
        let mut space = space_with_items(3);
        arrange_space(&mut space, spec, WORK);
        let before: Vec<Point> = space.items.iter().map(|item| item.position).collect();
        space.set_position(Point::new(500, 400));
        let after: Vec<Point> = space.items.iter().map(|item| item.position).collect();
        assert_eq!(before, after);
    }

    #[test]
    fn scaling_grows_the_grid_but_keeps_columns() {
        let base = GridSpec::default();
        let doubled = base.scaled(2.0);
        assert_eq!(doubled.cell_width, base.cell_width * 2);
        assert_eq!(doubled.cell_height, base.cell_height * 2);
        assert_eq!(doubled.gap, base.gap * 2);
        assert_eq!(doubled.padding, base.padding * 2);
        assert_eq!(doubled.title_height, base.title_height * 2);
        assert_eq!(doubled.columns, base.columns);
        // A scale never collapses a dimension to zero.
        assert!(base.scaled(0.0).cell_width >= 1);
        assert_eq!(base.scaled(1.0), base);
    }

    #[test]
    fn the_display_belongs_to_an_effective_grid_and_is_never_stored() {
        let base = GridSpec::default();
        let grid = base.scaled_with_title(2.0, 1.5).on_display(1.5, 120);
        assert_eq!((grid.dpi, grid.label_size), (144, 120));
        assert_eq!(grid.display_scale(), 1.5);
        assert_eq!(grid.scaled(1.0), grid);

        let stored = toml::to_string(&base.on_display(1.5, 120)).unwrap();
        assert_eq!(toml::from_str::<GridSpec>(&stored).unwrap(), base);
    }

    #[test]
    fn the_title_bar_and_snap_take_their_own_scale() {
        let base = GridSpec::default();
        let zoomed = base.scaled_with_title(2.0, 1.0);
        assert_eq!(zoomed.title_height, base.title_height);
        assert_eq!(zoomed.snap, base.snap);
        assert_eq!(zoomed.cell_width, base.cell_width * 2);
        let high_dpi = base.scaled_with_title(2.0, 1.5);
        assert_eq!(
            high_dpi.title_height,
            (base.title_height as f32 * 1.5).round() as i32
        );
        assert_eq!(high_dpi.snap, (base.snap as f32 * 1.5).round() as i32);

        let no_snap = GridSpec { snap: 0, ..base };
        assert_eq!(no_snap.scaled_with_title(2.0, 1.5).snap, 0);
    }

    #[test]
    fn snap_rounds_to_nearest_multiple() {
        assert_eq!(snap_to_grid(23, 16), 16);
        assert_eq!(snap_to_grid(25, 16), 32);
        assert_eq!(snap_to_grid(7, 0), 7);
    }

    #[test]
    fn clamped_brings_the_grid_into_range() {
        let spec = GridSpec {
            gap: 999,
            padding: -4,
            snap: 500,
            ..GridSpec::default()
        }
        .clamped();
        assert_eq!(spec.gap, GAP_RANGE.1);
        assert_eq!(spec.padding, GAP_RANGE.0);
        assert_eq!(spec.snap, SNAP_RANGE.1);
        assert_eq!(GridSpec::default().clamped(), GridSpec::default());
    }

    #[test]
    fn clamped_bounds_the_lengths_no_setting_shows() {
        let huge = GridSpec {
            cell_width: i32::MAX,
            cell_height: i32::MAX,
            title_height: i32::MAX,
            columns: i32::MAX,
            ..GridSpec::default()
        }
        .clamped();
        assert_eq!(huge.cell(), Size::new(CELL_SIZE_RANGE.1, CELL_SIZE_RANGE.1));
        assert_eq!(huge.title_height, TITLE_HEIGHT_RANGE.1);
        assert_eq!(huge.columns, COLUMNS_RANGE.1);

        let tiny = GridSpec {
            cell_width: i32::MIN,
            cell_height: -1,
            title_height: 0,
            columns: 0,
            ..GridSpec::default()
        }
        .clamped();
        assert_eq!(tiny.cell(), Size::new(CELL_SIZE_RANGE.0, CELL_SIZE_RANGE.0));
        assert_eq!(tiny.title_height, TITLE_HEIGHT_RANGE.0);
        assert_eq!(tiny.columns, COLUMNS_RANGE.0);
    }

    #[test]
    fn clamp_keeps_rect_inside_bounds() {
        let bounds = Rect::new(0, 0, 800, 600);
        let rect = Rect::new(900, 700, 100, 100);
        let clamped = clamp_to_bounds(rect, bounds);
        assert_eq!(clamped, Rect::new(700, 500, 100, 100));
    }

    #[test]
    fn columns_follow_width() {
        let spec = GridSpec::default();
        // 12 + 96 + 12 fits one column; each further column needs 106.
        assert_eq!(spec.columns_for(120), 1);
        assert_eq!(spec.columns_for(225), 1);
        assert_eq!(spec.columns_for(226), 2);
        assert_eq!(spec.columns_for(0), 1);
    }

    #[test]
    fn width_fits_whole_columns() {
        let spec = GridSpec::default();
        // One column is padding + cell + padding; each further column adds 106.
        assert_eq!(spec.width_for_columns(1), 120);
        assert_eq!(spec.width_for_columns(4), 438);
        assert_eq!(spec.fit_width(480), 438);
        assert_eq!(spec.fit_width(438), 438, "already exact");
        assert_eq!(spec.fit_width(437), 332, "rounds down to three columns");
        assert_eq!(spec.fit_width(0), spec.min_space_size().width);
    }

    #[test]
    fn height_fits_whole_rows() {
        let spec = GridSpec::default();
        // Title bar and padding, then rows of 114; the last row has no gap.
        assert_eq!(spec.height_for_rows(1), spec.min_space_size().height);
        assert_eq!(spec.height_for_rows(2), 28 + 24 + 2 * 114 - 10);
        assert_eq!(spec.fit_height(320), 270);
        assert_eq!(spec.fit_height(270), 270, "already exact");
        assert_eq!(spec.fit_height(100), spec.min_space_size().height);
    }

    #[test]
    fn user_sized_spaces_keep_size_and_reflow() {
        let spec = GridSpec::default();
        let mut space = space_with_items(5);
        space.user_sized = true;
        space.rect = Rect::new(0, 0, 226, 150);
        arrange_space(&mut space, spec, WORK);
        assert_eq!(space.rect, Rect::new(0, 0, 226, 150));
        assert_eq!(space.items[2].position, Point::new(12, 12 + 104 + 10));
        assert_eq!(space.items[1].position.y, space.items[0].position.y);
    }

    #[test]
    fn resize_moves_only_grabbed_edges_and_respects_minimum() {
        let bounds = Rect::new(0, 0, 1920, 1080);
        let min = Size::new(120, 160);
        let rect = Rect::new(400, 400, 400, 300);
        let bottom_right = ResizeEdges {
            right: true,
            bottom: true,
            ..ResizeEdges::NONE
        };
        let grown = resize_rect(rect, bottom_right, Point::new(1001, 899), min, 16, bounds);
        assert_eq!(grown, Rect::new(400, 400, 608, 496));

        let left = ResizeEdges {
            left: true,
            ..ResizeEdges::NONE
        };
        let squeezed = resize_rect(rect, left, Point::new(790, 500), min, 16, bounds);
        assert_eq!(squeezed, Rect::new(680, 400, 120, 300));

        let clamped = resize_rect(rect, bottom_right, Point::new(5000, 5000), min, 16, bounds);
        assert_eq!((clamped.right(), clamped.bottom()), (1920, 1080));
    }

    #[test]
    fn collisions_push_spaces_down() {
        let bounds = Rect::new(0, 0, 1920, 1080);
        let mut spaces = vec![
            Space::new(SpaceId(1), "A", Rect::new(0, 0, 200, 200)),
            Space::new(SpaceId(2), "B", Rect::new(0, 0, 200, 200)),
        ];
        resolve_collisions(&mut spaces, 10, bounds);
        assert!(!spaces[0].rect.intersects(spaces[1].rect));
    }

    #[test]
    fn detach_fit_size_shrinks_oversized_spaces_and_caps_at_thirty_percent_area() {
        let grid = GridSpec::default();
        let bounds = Rect::new(0, 0, 1920, 1080);
        let max_area =
            i64::from(bounds.width) * i64::from(bounds.height) * FIT_AREA_LIMIT_PERCENT / 100;

        // Oversized space with 1 item shrinks to fit its contents.
        let mut small = space_with_items(1);
        small.rect = Rect::new(0, 0, 900, 700);
        let small_metrics = ViewMetrics::for_view(small.view(), grid);
        let fitted = detach_fit_size(&small, small_metrics, None, grid, bounds);
        assert!(fitted.width < 900 && fitted.height < 700);

        // Huge icon grid space is capped to <= 30% of the monitor work area.
        let huge = space_with_items(200);
        let huge_metrics = ViewMetrics::for_view(huge.view(), grid);
        let capped_grid = detach_fit_size(&huge, huge_metrics, None, grid, bounds);
        assert!(i64::from(capped_grid.width) * i64::from(capped_grid.height) <= max_area);
        assert!(capped_grid.width <= bounds.width && capped_grid.height <= bounds.height);

        // Huge wide Details space caps both width and area cleanly.
        let mut details = space_with_items(200);
        details.rect = Rect::new(0, 0, 1800, 900);
        details.view.mode = crate::view::ViewMode::Details;
        let details_metrics = ViewMetrics::for_view(details.view(), grid);
        let capped_details = detach_fit_size(&details, details_metrics, None, grid, bounds);
        assert!(i64::from(capped_details.width) * i64::from(capped_details.height) <= max_area);
        assert!(capped_details.width <= bounds.width * 60 / 100);

        // Huge List space caps width/height to <= 30% area as well.
        let mut list = space_with_items(200);
        list.rect = Rect::new(0, 0, 400, 900);
        list.view.mode = crate::view::ViewMode::List;
        let list_metrics = ViewMetrics::for_view(list.view(), grid);
        let capped_list = detach_fit_size(&list, list_metrics, None, grid, bounds);
        assert!(i64::from(capped_list.width) * i64::from(capped_list.height) <= max_area);

        // Empty space never shrinks below min_space_size.
        let empty = Space::new(SpaceId(9), "Empty", Rect::new(0, 0, 500, 500));
        let empty_metrics = ViewMetrics::for_view(empty.view(), grid);
        let empty_fit = detach_fit_size(&empty, empty_metrics, None, grid, bounds);
        let min = grid.min_space_size();
        assert!(empty_fit.width >= min.width && empty_fit.height >= min.height);
    }

    fn list_space(rect: Rect, items: usize) -> Space {
        let mut space = Space::new(SpaceId(1), "Games", rect);
        space.view = crate::SpaceView::default().with_mode(ViewMode::List);
        for i in 0..items {
            space.push_item(Item::new(
                ItemId(i as u64 + 1),
                format!("C:/games/{i}.lnk"),
                ItemFacts::default(),
            ));
        }
        space
    }

    #[test]
    fn fit_resized_rect_reserves_list_horizontal_scroll_band_only_when_overflowing() {
        let bounds = Rect::new(0, 0, 1920, 1040);
        let space = list_space(Rect::new(100, 100, 620, 200), 18);
        let metrics = ViewMetrics::for_view(space.view(), GridSpec::default());
        let edges = ResizeEdges {
            right: true,
            bottom: true,
            ..ResizeEdges::NONE
        };
        let reserve = crate::Theme::default().horizontal_scroll_bar_inset();

        // Resized narrow so columns overflow: height reserves `reserve` for the bar.
        let narrow = fit_resized_rect(
            &space,
            Rect::new(100, 100, 412, 200),
            edges,
            metrics,
            bounds,
            reserve,
        );
        let narrow_content_h = narrow.height - space.title_height;
        let narrow_rows = (narrow_content_h - reserve - metrics.padding * 2 + metrics.gap)
            / (metrics.cell.height + metrics.gap);
        let expected_narrow_h = space.title_height
            + reserve
            + metrics.padding * 2
            + narrow_rows * (metrics.cell.height + metrics.gap)
            - metrics.gap;
        assert_eq!(narrow.height, expected_narrow_h);

        // Resized wide enough that all items fit: no extra bar reserve added.
        let wide = fit_resized_rect(
            &space,
            Rect::new(100, 100, 620, 200),
            edges,
            metrics,
            bounds,
            reserve,
        );
        let wide_content_h = wide.height - space.title_height;
        let wide_rows = (wide_content_h - metrics.padding * 2 + metrics.gap)
            / (metrics.cell.height + metrics.gap);
        let expected_wide_h = space.title_height
            + metrics.padding * 2
            + wide_rows * (metrics.cell.height + metrics.gap)
            - metrics.gap;
        assert_eq!(wide.height, expected_wide_h);
    }

    #[test]
    fn fit_resized_rect_refits_list_from_raw_height_without_double_rounding() {
        let bounds = Rect::new(0, 0, 1920, 1040);
        let space = list_space(Rect::new(100, 100, 412, 200), 18);
        let metrics = ViewMetrics::for_view(space.view(), GridSpec::default());
        let reserve = crate::Theme::default().horizontal_scroll_bar_inset();
        let chrome = space.title_height;
        let room = Size::new(bounds.right() - 100, bounds.bottom() - 100);

        // Raw height 195 rounds up without `reserve` (204) but down with `reserve` (187).
        let raw_bottom = Rect::new(100, 100, 412, 195);
        let bottom = ResizeEdges {
            bottom: true,
            ..ResizeEdges::NONE
        };
        let expected_bottom = metrics.fit_rect(raw_bottom, bottom, chrome + reserve, false, room);
        let got_bottom = fit_resized_rect(&space, raw_bottom, bottom, metrics, bounds, reserve);
        assert_eq!(got_bottom, expected_bottom);

        // Same check dragging the top edge with the bottom anchored at y = 300.
        let top = ResizeEdges {
            top: true,
            ..ResizeEdges::NONE
        };
        let raw_top = Rect::new(100, 105, 412, 195);
        let top_room = Size::new(bounds.right() - 100, 300 - bounds.y);
        let expected_top = metrics.fit_rect(raw_top, top, chrome + reserve, false, top_room);
        let got_top = fit_resized_rect(&space, raw_top, top, metrics, bounds, reserve);
        assert_eq!(got_top, expected_top);
        assert_eq!(got_top.bottom(), 300);
    }

    #[test]
    fn fit_resized_rect_adjusts_height_on_horizontal_list_threshold() {
        let bounds = Rect::new(0, 0, 1920, 1040);
        let reserve = crate::Theme::default().horizontal_scroll_bar_inset();
        let right = ResizeEdges {
            right: true,
            ..ResizeEdges::NONE
        };

        // 16 items fit in 3 cols x 6 rows (614x180, no bar), overflow in 2 cols (412 wide).
        let wide = list_space(Rect::new(100, 100, 614, 180), 16);
        let metrics = ViewMetrics::for_view(wide.view(), GridSpec::default());
        assert_eq!(metrics.fit_height(180, wide.title_height), 180);

        let narrowed = fit_resized_rect(
            &wide,
            Rect::new(100, 100, 412, 180),
            right,
            metrics,
            bounds,
            reserve,
        );
        assert_eq!(narrowed.height, 180 + reserve);

        // Flush with the work area bottom: cannot grow by `reserve`, so shrink to whole rows + bar.
        let tight_bounds = Rect::new(0, 0, 1920, 280);
        let clamped = fit_resized_rect(
            &wide,
            Rect::new(100, 100, 412, 180),
            right,
            metrics,
            tight_bounds,
            reserve,
        );
        assert_eq!(
            clamped.height,
            metrics.fit_height(180, wide.title_height + reserve)
        );

        // Widening back from 2 cols (412 x 187) to 3 cols drops the bar reserve.
        let narrow = list_space(Rect::new(100, 100, 412, 180 + reserve), 16);
        let widened = fit_resized_rect(
            &narrow,
            Rect::new(100, 100, 614, 180 + reserve),
            right,
            metrics,
            bounds,
            reserve,
        );
        assert_eq!(widened.height, 180);
    }

    #[test]
    fn fit_resized_rect_reserves_horizontal_scroll_band_for_tabbed_list() {
        let bounds = Rect::new(0, 0, 1920, 1040);
        let mut space = list_space(Rect::new(100, 100, 412, 220), 18);
        space.tabs.enabled = true;
        let metrics = ViewMetrics::for_view(space.view(), GridSpec::default());
        let reserve = crate::Theme::default().horizontal_scroll_bar_inset();
        let chrome = space.unfolded_chrome().height + metrics.header;
        let edges = ResizeEdges {
            bottom: true,
            ..ResizeEdges::NONE
        };

        let fitted = fit_resized_rect(
            &space,
            Rect::new(100, 100, 412, 220),
            edges,
            metrics,
            bounds,
            reserve,
        );
        let expected_h = metrics.fit_height(fitted.height, chrome + reserve);
        assert_eq!(fitted.height, expected_h);
    }

    #[test]
    fn list_resize_min_width_caps_at_default_column_width() {
        let space = list_space(Rect::new(100, 100, 820, 220), 6);

        let wide_96 = GridSpec::default().with_list_cell_width(Some(LIST_MAX_WIDTH));
        let metrics_96 = ViewMetrics::for_view(space.view(), wide_96);
        assert_eq!(
            resize_min_size(&space, metrics_96, wide_96).width,
            metrics_96.padding * 2 + LIST_DEFAULT_WIDTH
        );

        let wide_150 = GridSpec::default()
            .on_display(1.5, 100)
            .with_list_cell_width(Some(1187));
        let metrics_150 = ViewMetrics::for_view(space.view(), wide_150);
        assert_eq!(
            resize_min_size(&space, metrics_150, wide_150).width,
            metrics_150.padding * 2 + scale_length(LIST_DEFAULT_WIDTH, 1.5)
        );

        let short_96 = GridSpec::default().with_list_cell_width(Some(129));
        let short_metrics = ViewMetrics::for_view(space.view(), short_96);
        assert_eq!(
            resize_min_size(&space, short_metrics, short_96).width,
            short_metrics.padding * 2 + 129
        );
    }

    #[test]
    fn wide_list_column_allows_narrower_resize_and_snaps_whole_columns_when_wider() {
        let bounds = Rect::new(0, 0, 1920, 1040);
        let space = list_space(Rect::new(100, 100, 610, 220), 12);
        let grid = GridSpec::default().with_list_cell_width(Some(600));
        let metrics = ViewMetrics::for_view(space.view(), grid);
        let right = ResizeEdges {
            right: true,
            ..ResizeEdges::NONE
        };

        let narrower = fit_resized_rect(
            &space,
            Rect::new(100, 100, 350, 220),
            right,
            metrics,
            bounds,
            0,
        );
        assert_eq!(narrower.width, 350);

        let snapped = fit_resized_rect(
            &space,
            Rect::new(100, 100, 1200, 220),
            right,
            metrics,
            bounds,
            0,
        );
        assert_eq!(snapped.width, 1212);
    }
}
