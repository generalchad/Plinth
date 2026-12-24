//! How the desktop would look after a cleanup, for the review's picture.

use std::collections::HashSet;
use std::path::PathBuf;

use crate::geometry::Rect;

use super::layouts::Ground;
use super::{CleanupLayout, CleanupPlan, folded};

/// The desktop as it is before the cleanup, in virtual-desktop pixels.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DesktopScene {
    pub monitors: Vec<Rect>,
    /// The work area of the monitor the new lenses open on.
    pub work: Rect,
    /// That monitor's scale, where 1.0 is 96 DPI.
    pub scale: f32,
    /// The spaces on show, with their titles.
    pub spaces: Vec<(Rect, String)>,
    /// The loose icons' cells, with their paths.
    pub icons: Vec<(Rect, PathBuf)>,
}

/// One thing the preview draws, bottom to top.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PreviewShape {
    Monitor(Rect),
    Icon(Rect),
    Space { rect: Rect, title: String },
    NewLens { rect: Rect, title: String },
}

/// Everything the user decides in the review: the plan with its selection,
/// and the layout its new lenses open in.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CleanupReview {
    pub plan: CleanupPlan,
    pub scene: DesktopScene,
    pub layout: CleanupLayout,
}

impl CleanupReview {
    /// The loose icons that stay: all but the selected files'.
    fn staying(&self) -> Vec<Rect> {
        let leaving: HashSet<String> = self
            .plan
            .selected_files()
            .map(|file| folded(&file.from))
            .collect();
        self.scene
            .icons
            .iter()
            .filter(|(_, path)| !leaving.contains(&folded(path)))
            .map(|(cell, _)| *cell)
            .collect()
    }

    /// Where the chosen layout opens each of the plan's selected lenses, in
    /// the same order. The preview draws these, and confirming uses them.
    pub fn lens_rects(&self) -> Vec<Rect> {
        self.place(&self.staying())
    }

    fn place(&self, icons: &[Rect]) -> Vec<Rect> {
        let spaces: Vec<Rect> = self.scene.spaces.iter().map(|(rect, _)| *rect).collect();
        let ground = Ground {
            work: self.scene.work,
            scale: self.scene.scale,
            spaces: &spaces,
            icons,
        };
        self.layout
            .place(self.plan.selected_lenses().count(), ground)
    }

    /// The desktop as it would look once the review is confirmed: the
    /// selected files' icons gone, and the selected lenses open.
    pub fn shapes(&self) -> Vec<PreviewShape> {
        let icons = self.staying();
        let lenses = self.plan.selected_lenses().zip(self.place(&icons));
        let lenses = lenses.map(|(group, rect)| PreviewShape::NewLens {
            rect,
            title: group.name.to_owned(),
        });
        let spaces = self.scene.spaces.iter();
        let spaces = spaces.map(|(rect, title)| PreviewShape::Space {
            rect: *rect,
            title: title.clone(),
        });
        let monitors = self.scene.monitors.iter().copied();
        monitors
            .map(PreviewShape::Monitor)
            .chain(icons.iter().copied().map(PreviewShape::Icon))
            .chain(spaces)
            .chain(lenses)
            .collect()
    }
}

impl DesktopScene {
    /// Maps virtual-desktop rects into `area`, all monitors fitted and
    /// centered with their proportions kept. `None` without monitors.
    pub fn fit(&self, area: Rect) -> Option<impl Fn(Rect) -> Rect + use<>> {
        let whole = self.monitors.iter().copied().reduce(Rect::union)?;
        if whole.is_empty() || area.is_empty() {
            return None;
        }
        let scale = (f64::from(area.width) / f64::from(whole.width))
            .min(f64::from(area.height) / f64::from(whole.height));
        let scaled = move |value: i32| (f64::from(value) * scale).round() as i32;
        let left = area.x + (area.width - scaled(whole.width)) / 2;
        let top = area.y + (area.height - scaled(whole.height)) / 2;
        // Both edges are mapped, so neighbors that touch still do.
        Some(move |rect: Rect| {
            let (x, y) = (scaled(rect.x - whole.x), scaled(rect.y - whole.y));
            Rect::new(
                left + x,
                top + y,
                scaled(rect.right() - whole.x) - x,
                scaled(rect.bottom() - whole.y) - y,
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::super::{CleanupDestination, CleanupKind, CleanupRow};
    use super::*;

    const DESKTOP: &str = r"C:\Users\me\Desktop";

    fn on_desktop(name: &str) -> PathBuf {
        Path::new(DESKTOP).join(name)
    }

    fn review() -> CleanupReview {
        let cell = |y| Rect::new(0, y, 80, 100);
        let destination = |kind, folder: &str| CleanupDestination {
            kind,
            folder: folder.into(),
            lens: None,
        };
        CleanupReview {
            plan: CleanupPlan::new(
                &["a.png", "b.txt"].map(on_desktop),
                &[
                    destination(CleanupKind::Pictures, r"D:\Pictures"),
                    destination(CleanupKind::Documents, r"D:\Plinth Bin"),
                ],
                |_| false,
            ),
            scene: DesktopScene {
                monitors: vec![Rect::new(-2000, 0, 2000, 1000), Rect::new(0, 0, 2000, 1000)],
                work: Rect::new(0, 0, 2000, 960),
                scale: 1.0,
                spaces: vec![(Rect::new(300, 0, 200, 100), "Work".into())],
                icons: vec![
                    (cell(0), on_desktop("A.png")),
                    (cell(100), on_desktop("b.txt")),
                    (cell(200), on_desktop("Work.lnk")),
                ],
            },
            layout: CleanupLayout::Shelf,
        }
    }

    fn icons(review: &CleanupReview) -> usize {
        let shapes = review.shapes();
        let icons = shapes
            .iter()
            .filter(|shape| matches!(shape, PreviewShape::Icon(_)));
        icons.count()
    }

    fn lenses(review: &CleanupReview) -> Vec<(Rect, String)> {
        let shapes = review.shapes();
        let lenses = shapes.into_iter().filter_map(|shape| match shape {
            PreviewShape::NewLens { rect, title } => Some((rect, title)),
            _ => None,
        });
        lenses.collect()
    }

    #[test]
    fn the_preview_follows_the_selection_and_the_layout() {
        let mut review = review();
        assert_eq!(icons(&review), 1);
        let shelf = lenses(&review);
        let titles: Vec<&str> = shelf.iter().map(|(_, title)| title.as_str()).collect();
        assert_eq!(titles, ["Pictures", "Documents"]);

        review.layout = CleanupLayout::Sidebar;
        assert_ne!(lenses(&review), shelf);
        // What is drawn is what confirming creates.
        let rects: Vec<Rect> = lenses(&review).iter().map(|(rect, _)| *rect).collect();
        assert_eq!(review.lens_rects(), rects);

        review.plan.set_checked(CleanupRow::Group(0), false);
        review.plan.set_checked(CleanupRow::Lens(0), false);
        assert_eq!(icons(&review), 2);
        assert_eq!(lenses(&review).len(), 1);
        assert_eq!(lenses(&review)[0].1, "Documents");
    }

    #[test]
    fn the_preview_fits_every_monitor_and_keeps_the_proportions() {
        let scene = review().scene;
        let map = scene.fit(Rect::new(10, 10, 200, 100)).unwrap();
        assert_eq!(map(scene.monitors[0]), Rect::new(10, 35, 100, 50));
        assert_eq!(map(scene.monitors[1]), Rect::new(110, 35, 100, 50));
        assert_eq!(map(scene.spaces[0].0), Rect::new(125, 35, 10, 5));
        assert!(scene.fit(Rect::new(0, 0, 0, 100)).is_none());
        let none = DesktopScene::default();
        assert!(none.fit(Rect::new(0, 0, 200, 100)).is_none());
    }
}
