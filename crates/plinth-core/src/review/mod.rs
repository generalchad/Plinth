//! What a review window shows before Plinth changes the desktop (ROADMAP
//! D54): rows to check, a picture of the desktop as it would look, and the
//! layouts to choose between. Pure, so the window only draws and passes on
//! clicks, and what the picture shows is what confirming does.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use crate::geometry::Rect;
use crate::view::ViewMode;

mod fit;
mod layouts;

pub use fit::SpaceFit;
use layouts::Ground;
pub use layouts::{Placed, ReviewLayout};

/// The desktop as it is before the change, in virtual-desktop pixels.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DesktopScene {
    pub monitors: Vec<Rect>,
    /// The work area of the monitor the new spaces open on.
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
    Space {
        rect: Rect,
        title: String,
    },
    /// A space or lens that confirming opens or fills.
    New {
        rect: Rect,
        title: String,
    },
}

/// The desktop a review would change, and the layout chosen for it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ReviewStage {
    pub scene: DesktopScene,
    pub layout: ReviewLayout,
}

/// One line of the review, with a check box.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewRow {
    pub text: String,
    /// What the check does, such as the full path a file moves to.
    pub detail: String,
    pub checked: bool,
    /// Heads the rows after it, whose checks it sets.
    pub heading: bool,
    /// The app it stands for, by its place in the list the review was made
    /// from.
    pub app: Option<usize>,
}

/// What a review offers to look through, in two lists: groups, and the
/// entries of the chosen one. Then the views that entry can open in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewChoices {
    pub groups: Vec<&'static str>,
    pub group: usize,
    pub entries: Vec<&'static str>,
    pub entry: usize,
    pub views: Vec<&'static str>,
    pub view: usize,
}

/// A line picked in one of the lists of `ReviewChoices`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReviewChoice {
    Group(usize),
    Entry(usize),
    View(usize),
}

/// The space or lens a review would open. The picture of it and confirming
/// both go by this.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenedSpace {
    pub title: String,
    pub placed: Placed,
    pub view: ViewMode,
    pub holds: Contents,
}

/// What a space a review opens is for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Contents {
    /// Shortcuts to these apps, by place in the list the review was made from.
    Apps(Vec<usize>),
    /// It is a lens on this folder.
    Folder(PathBuf),
}

/// Something the user looks over, adjusts, and then confirms or cancels.
pub trait Review {
    fn stage(&self) -> &ReviewStage;
    fn stage_mut(&mut self) -> &mut ReviewStage;
    /// The lines, top to bottom. Only a choice changes how many there are.
    fn rows(&self) -> Vec<ReviewRow>;
    /// Checks or clears line `row`; one that is not there changes nothing.
    fn set_checked(&mut self, row: usize, checked: bool);
    /// The titles of the spaces and lenses the selection opens, in order, or
    /// of the one it fills.
    fn titles(&self) -> Vec<String>;
    /// The desktop files the selection takes off the desktop.
    fn leaving(&self) -> Vec<&Path>;
    /// What confirming does, in one line.
    fn summary(&self) -> String;

    /// What there is to look through, when the review holds more than one
    /// thing. The rows and all else are about the chosen entry.
    fn choices(&self) -> Option<ReviewChoices> {
        None
    }

    /// Takes a choice; one that is not there changes nothing.
    fn choose(&mut self, _: ReviewChoice) {}

    /// The space the chosen entry would open as the selection is, for a
    /// review with choices.
    fn opened(&self) -> Option<OpenedSpace> {
        None
    }

    /// What there is to say of the chosen entry when it has no rows to check.
    fn note(&self) -> Option<String> {
        None
    }

    /// The place of the space the review fills, as the selection would leave
    /// it, when that space is there already. It has no layouts to choose from.
    fn home(&self) -> Option<Rect> {
        None
    }

    /// Whether confirming would do nothing.
    fn is_empty(&self) -> bool {
        self.titles().is_empty() && self.leaving().is_empty()
    }

    /// Where each of `titles` is: its `home`, or where the chosen layout opens
    /// it. The preview draws these, and confirming uses them.
    fn new_rects(&self) -> Vec<Rect> {
        match self.home() {
            Some(home) => vec![home],
            None => self.stage().place(self.titles().len(), &self.staying()),
        }
    }

    /// The cells of the loose icons that stay.
    fn staying(&self) -> Vec<Rect> {
        let leaving: HashSet<String> = self.leaving().into_iter().map(folded).collect();
        let icons = self.stage().scene.icons.iter();
        icons
            .filter(|(_, path)| !leaving.contains(&folded(path)))
            .map(|(cell, _)| *cell)
            .collect()
    }

    /// The desktop as it would look once the review is confirmed.
    fn shapes(&self) -> Vec<PreviewShape> {
        let scene = &self.stage().scene;
        let new = self.titles().into_iter().zip(self.new_rects());
        let spaces = scene.spaces.iter();
        let spaces = spaces.map(|(rect, title)| PreviewShape::Space {
            rect: *rect,
            title: title.clone(),
        });
        let monitors = scene.monitors.iter().copied();
        monitors
            .map(PreviewShape::Monitor)
            .chain(self.staying().into_iter().map(PreviewShape::Icon))
            .chain(spaces)
            .chain(new.map(|(title, rect)| PreviewShape::New { rect, title }))
            .collect()
    }
}

impl ReviewStage {
    fn place(&self, count: usize, icons: &[Rect]) -> Vec<Rect> {
        self.on_ground(icons, |ground| self.layout.place(count, ground))
    }

    /// Where the chosen layout opens one space with `count` items, clear of
    /// `icons`, at the size `fit` gives it.
    pub(crate) fn place_fitted(&self, count: usize, fit: &SpaceFit, icons: &[Rect]) -> Placed {
        self.on_ground(icons, |ground| self.layout.place_fitted(count, fit, ground))
    }

    fn on_ground<R>(&self, icons: &[Rect], place: impl FnOnce(Ground<'_>) -> R) -> R {
        let spaces: Vec<Rect> = self.scene.spaces.iter().map(|(rect, _)| *rect).collect();
        place(Ground {
            work: self.scene.work,
            scale: self.scene.scale,
            spaces: &spaces,
            icons,
        })
    }
}

/// A path folded for comparing by text: Windows ignores case, and `/` and `\`
/// are alike. Core cannot resolve links or short names.
pub(crate) fn folded(path: &Path) -> String {
    let text = path.to_string_lossy().replace('/', "\\").to_lowercase();
    text.trim_end_matches('\\').to_owned()
}

/// "1 file", "3 files".
pub fn counted(count: usize, one: &str) -> String {
    counted_as(count, one, &format!("{one}s"))
}

/// Like `counted`, for a word whose plural is not just an "s".
pub fn counted_as(count: usize, one: &str, many: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { many })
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
    use super::*;

    /// Opens `titles` and takes `leaving` off the desktop.
    struct Fake {
        stage: ReviewStage,
        titles: Vec<String>,
        leaving: Vec<PathBuf>,
    }

    impl Review for Fake {
        fn stage(&self) -> &ReviewStage {
            &self.stage
        }
        fn stage_mut(&mut self) -> &mut ReviewStage {
            &mut self.stage
        }
        fn rows(&self) -> Vec<ReviewRow> {
            Vec::new()
        }
        fn set_checked(&mut self, _: usize, _: bool) {}
        fn titles(&self) -> Vec<String> {
            self.titles.clone()
        }
        fn leaving(&self) -> Vec<&Path> {
            self.leaving.iter().map(PathBuf::as_path).collect()
        }
        fn summary(&self) -> String {
            String::new()
        }
    }

    fn scene() -> DesktopScene {
        let cell = |y| Rect::new(0, y, 80, 100);
        let icon = |name: &str| Path::new(r"C:\Users\me\Desktop").join(name);
        DesktopScene {
            monitors: vec![Rect::new(-2000, 0, 2000, 1000), Rect::new(0, 0, 2000, 1000)],
            work: Rect::new(0, 0, 2000, 960),
            scale: 1.0,
            spaces: vec![(Rect::new(300, 0, 200, 100), "Work".into())],
            icons: vec![(cell(0), icon("A.png")), (cell(100), icon("b.txt"))],
        }
    }

    #[test]
    fn the_preview_follows_the_selection_and_the_layout() {
        let mut review = Fake {
            stage: ReviewStage {
                scene: scene(),
                layout: ReviewLayout::Shelf,
            },
            titles: vec!["Pictures".into(), "Documents".into()],
            // Another spelling of the same file still leaves.
            leaving: vec![r"c:/users/me/desktop/a.PNG".into()],
        };
        let opened = |review: &Fake| -> Vec<(Rect, String)> {
            let shapes = review.shapes().into_iter();
            shapes
                .filter_map(|shape| match shape {
                    PreviewShape::New { rect, title } => Some((rect, title)),
                    _ => None,
                })
                .collect()
        };
        assert_eq!(review.staying(), [Rect::new(0, 100, 80, 100)]);
        let shelf = opened(&review);
        assert_eq!(shelf[0].1, "Pictures");
        assert_eq!(shelf[1].1, "Documents");
        let rects: Vec<Rect> = shelf.iter().map(|(rect, _)| *rect).collect();
        assert_eq!(review.new_rects(), rects);

        review.stage_mut().layout = ReviewLayout::Sidebar;
        assert_ne!(opened(&review), shelf);

        review.leaving.clear();
        assert_eq!(review.staying().len(), 2);
        assert!(!review.is_empty());
        review.titles.clear();
        assert!(review.is_empty());
        assert!(opened(&review).is_empty());
    }

    #[test]
    fn the_preview_fits_every_monitor_and_keeps_the_proportions() {
        let scene = scene();
        let map = scene.fit(Rect::new(10, 10, 200, 100)).unwrap();
        assert_eq!(map(scene.monitors[0]), Rect::new(10, 35, 100, 50));
        assert_eq!(map(scene.monitors[1]), Rect::new(110, 35, 100, 50));
        assert_eq!(map(scene.spaces[0].0), Rect::new(125, 35, 10, 5));
        assert!(scene.fit(Rect::new(0, 0, 0, 100)).is_none());
        let none = DesktopScene::default();
        assert!(none.fit(Rect::new(0, 0, 200, 100)).is_none());
    }

    #[test]
    fn counts_take_the_right_plural() {
        assert_eq!(counted(1, "file"), "1 file");
        assert_eq!(counted(0, "file"), "0 files");
        assert_eq!(counted_as(2, "new lens", "new lenses"), "2 new lenses");
    }
}
