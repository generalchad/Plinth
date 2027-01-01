//! Pure tab strip slot geometry and hit-testing for `SpaceScene` (D45).

use std::sync::Arc;

use plinth_core::geometry::{Point, Rect};
use plinth_core::{Space, TabOrientation};
#[cfg(test)]
use plinth_platform::TabStripVisual;
use plinth_platform::TabVisual;

/// Maximum logical tab width for horizontal strips (`Top` / `Bottom`) at 96 DPI.
const MAX_HORIZONTAL_TAB_WIDTH: i32 = 120;
/// Minimum logical tab width when fitting many tabs in horizontal strips.
const MIN_HORIZONTAL_TAB_WIDTH: i32 = 24;
/// Maximum logical tab height for vertical strips (`Left` / `Right`) at 96 DPI.
const MAX_VERTICAL_TAB_HEIGHT: i32 = 32;
/// Minimum logical tab height when fitting many tabs in vertical strips.
const MIN_VERTICAL_TAB_HEIGHT: i32 = 20;

/// Tab strip rect in window-local coordinates, or `None` when disabled/folded.
pub(crate) fn tab_strip_local_rect(
    space: &Space,
    folded: bool,
    title_hidden: bool,
) -> Option<Rect> {
    let strip = space.tab_strip_rect_when_title(folded, title_hidden)?;
    let origin = space.rect().origin();
    Some(Rect::new(
        strip.x - origin.x,
        strip.y - origin.y,
        strip.width,
        strip.height,
    ))
}

/// Shared layout parameters for one strip, so building every button rect and
/// hit-testing a single point follow the exact same arithmetic without
/// allocating a `Vec<Rect>` during hit tests.
#[derive(Debug, Clone, Copy)]
struct TabStripMetrics {
    strip: Rect,
    orientation: TabOrientation,
    count: usize,
    slot_step: i32,
    fits_evenly: bool,
}

impl TabStripMetrics {
    fn new(strip: Rect, orientation: TabOrientation, count: usize, scale: f32) -> Self {
        let count = count.max(1);
        let scale = scale.max(0.1);
        let scaled = |px: i32| ((px as f32 * scale).round() as i32).max(1);
        let span = match orientation {
            TabOrientation::Top | TabOrientation::Bottom => strip.width,
            TabOrientation::Left | TabOrientation::Right => strip.height,
        };
        if strip.width <= 0 || strip.height <= 0 {
            return Self {
                strip,
                orientation,
                count,
                slot_step: 1,
                fits_evenly: false,
            };
        }
        let (min_px, max_px) = match orientation {
            TabOrientation::Top | TabOrientation::Bottom => {
                (MIN_HORIZONTAL_TAB_WIDTH, MAX_HORIZONTAL_TAB_WIDTH)
            }
            TabOrientation::Left | TabOrientation::Right => {
                (MIN_VERTICAL_TAB_HEIGHT, MAX_VERTICAL_TAB_HEIGHT)
            }
        };
        let max_step = scaled(max_px);
        let min_step = scaled(min_px).min(span);
        let n = count as i32;
        let slot_step = (span / n).clamp(min_step.min(max_step), max_step);
        let fits_evenly = i64::from(slot_step) * i64::from(n) > i64::from(span);
        Self {
            strip,
            orientation,
            count,
            slot_step,
            fits_evenly,
        }
    }

    fn rect(&self, index: usize) -> Rect {
        if self.strip.width <= 0 || self.strip.height <= 0 {
            return self.strip;
        }
        let i = index as i64;
        let n = self.count as i64;
        match self.orientation {
            TabOrientation::Top | TabOrientation::Bottom => {
                let x = if self.fits_evenly {
                    self.strip.x + ((i64::from(self.strip.width) * i) / n) as i32
                } else {
                    self.strip.x + (i * i64::from(self.slot_step)) as i32
                };
                let right = if self.fits_evenly {
                    self.strip.x + ((i64::from(self.strip.width) * (i + 1)) / n) as i32
                } else {
                    (x + self.slot_step).min(self.strip.right())
                };
                Rect::new(x, self.strip.y, (right - x).max(1), self.strip.height)
            }
            TabOrientation::Left | TabOrientation::Right => {
                let y = if self.fits_evenly {
                    self.strip.y + ((i64::from(self.strip.height) * i) / n) as i32
                } else {
                    self.strip.y + (i * i64::from(self.slot_step)) as i32
                };
                let bottom = if self.fits_evenly {
                    self.strip.y + ((i64::from(self.strip.height) * (i + 1)) / n) as i32
                } else {
                    (y + self.slot_step).min(self.strip.bottom())
                };
                Rect::new(self.strip.x, y, self.strip.width, (bottom - y).max(1))
            }
        }
    }

    /// First tab index whose rect contains `point`, preserving the exact order
    /// of scanning `tab_rects` even when many tabs crowd into 1 px slots.
    fn hit(&self, point: Point) -> Option<usize> {
        if !self.strip.contains(point) {
            return None;
        }
        let (coord, origin) = match self.orientation {
            TabOrientation::Top | TabOrientation::Bottom => (point.x, self.strip.x),
            TabOrientation::Left | TabOrientation::Right => (point.y, self.strip.y),
        };
        if !self.fits_evenly {
            let index = ((coord - origin) / self.slot_step) as usize;
            return (index < self.count && self.rect(index).contains(point)).then_some(index);
        }
        let mut low = 0usize;
        let mut high = self.count;
        while low < high {
            let mid = low + (high - low) / 2;
            let rect = self.rect(mid);
            let far = match self.orientation {
                TabOrientation::Top | TabOrientation::Bottom => rect.right(),
                TabOrientation::Left | TabOrientation::Right => rect.bottom(),
            };
            if far <= coord {
                low = mid + 1;
            } else {
                high = mid;
            }
        }
        (low < self.count && self.rect(low).contains(point)).then_some(low)
    }
}

/// Computes `count` tab button rects inside `strip` (in `strip`'s coordinate
/// system), capping individual tab size so 1–2 tabs stay compact while still
/// fitting every tab inside `strip` when `count` is large.
#[cfg(test)]
pub(crate) fn tab_rects(
    strip: Rect,
    orientation: TabOrientation,
    count: usize,
    scale: f32,
) -> Vec<Rect> {
    let metrics = TabStripMetrics::new(strip, orientation, count, scale);
    (0..metrics.count).map(|i| metrics.rect(i)).collect()
}

/// Builds the immutable shared tab buttons for a strip in window-local
/// coordinates. Callers cache the returned `Arc` across hover and page changes.
pub(crate) fn tab_strip_tabs(
    strip: Rect,
    orientation: TabOrientation,
    labels: &[String],
    scale: f32,
) -> Arc<[TabVisual]> {
    let metrics = TabStripMetrics::new(strip, orientation, labels.len(), scale);
    (0..metrics.count)
        .map(|index| {
            let label = labels
                .get(index)
                .cloned()
                .unwrap_or_else(|| (index + 1).to_string());
            TabVisual::new(metrics.rect(index), label)
        })
        .collect()
}

/// Builds the window-local tab strip visual for `space`, or `None` while tabs
/// are disabled or folded.
#[cfg(test)]
pub(crate) fn tab_strip_visual(
    space: &Space,
    folded: bool,
    labels: &[String],
    active: usize,
    hovered: Option<usize>,
    scale: f32,
) -> Option<TabStripVisual> {
    let strip = tab_strip_local_rect(space, folded, false)?;
    let orientation = space.tabs().orientation;
    let tabs = tab_strip_tabs(strip, orientation, labels, scale);
    Some(TabStripVisual {
        rect: strip,
        orientation,
        tabs,
        active,
        hovered,
    })
}

/// Index of the tab button containing desktop `point`, or `None`.
pub(crate) fn tab_at(
    space: &Space,
    folded: bool,
    title_hidden: bool,
    page_count: usize,
    point: Point,
    scale: f32,
) -> Option<usize> {
    let strip = space.tab_strip_rect_when_title(folded, title_hidden)?;
    TabStripMetrics::new(strip, space.tabs().orientation, page_count, scale).hit(point)
}

#[cfg(test)]
mod tests {
    use plinth_core::{Command, Desktop, TabSettings};

    use super::*;

    fn tabbed_space(orientation: TabOrientation) -> Space {
        let mut desktop = Desktop::new();
        let id = crate::fixtures::create_space(&mut desktop, "Work", Rect::new(100, 50, 300, 200));
        crate::fixtures::apply(
            &mut desktop,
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
        desktop.space(id).unwrap().clone()
    }

    #[test]
    fn strip_layout_and_hit_test_cover_all_orientations() {
        for orientation in [
            TabOrientation::Top,
            TabOrientation::Bottom,
            TabOrientation::Left,
            TabOrientation::Right,
        ] {
            let space = tabbed_space(orientation);
            let labels = vec!["1".into(), "2".into(), "3".into()];
            let visual = tab_strip_visual(&space, false, &labels, 1, Some(2), 1.0).unwrap();
            assert_eq!(visual.tabs.len(), 3);
            assert_eq!(visual.active, 1);
            assert_eq!(visual.hovered, Some(2));

            let strip_origin = space.rect().origin();
            for (idx, tab) in visual.tabs.iter().enumerate() {
                let desktop_pt = Point::new(
                    strip_origin.x + tab.rect.center().x,
                    strip_origin.y + tab.rect.center().y,
                );
                assert_eq!(tab_at(&space, false, false, 3, desktop_pt, 1.0), Some(idx));
            }
            assert_eq!(
                tab_at(
                    &space,
                    false,
                    false,
                    3,
                    Point::new(110, 50 + plinth_core::space::DEFAULT_TITLE_HEIGHT / 2),
                    1.0
                ),
                None,
                "title bar does not hit tabs"
            );
        }
    }

    #[test]
    fn hit_test_matches_linear_rect_order_across_counts_and_orientations() {
        for orientation in [
            TabOrientation::Top,
            TabOrientation::Bottom,
            TabOrientation::Left,
            TabOrientation::Right,
        ] {
            let space = tabbed_space(orientation);
            let strip = space.tab_strip_rect_when(false).unwrap();
            for scale in [1.0, 1.25, 1.5] {
                for count in [1, 2, 3, 5, 16, 100, 300, 301, 2500] {
                    let rects = tab_rects(strip, orientation, count, scale);
                    match orientation {
                        TabOrientation::Top | TabOrientation::Bottom => {
                            let y = strip.center().y;
                            for x in (strip.x - 1)..=(strip.right()) {
                                let pt = Point::new(x, y);
                                let expected = rects.iter().position(|r| r.contains(pt));
                                assert_eq!(
                                    tab_at(&space, false, false, count, pt, scale),
                                    expected,
                                    "orientation={orientation:?} scale={scale} count={count} pt={pt:?}"
                                );
                            }
                        }
                        TabOrientation::Left | TabOrientation::Right => {
                            let x = strip.center().x;
                            for y in (strip.y - 1)..=(strip.bottom()) {
                                let pt = Point::new(x, y);
                                let expected = rects.iter().position(|r| r.contains(pt));
                                assert_eq!(
                                    tab_at(&space, false, false, count, pt, scale),
                                    expected,
                                    "orientation={orientation:?} scale={scale} count={count} pt={pt:?}"
                                );
                            }
                        }
                    }
                }
            }
        }
    }
}
