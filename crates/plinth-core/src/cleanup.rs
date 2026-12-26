//! The one-time desktop cleanup (ROADMAP D54): which loose files it suggests
//! moving and where, what the user chose of that, and how the desktop would
//! look afterwards. Core does no IO, so the caller lists the files, resolves
//! the destinations, and carries out the confirmed plan.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use crate::consolidate::{RuleCondition, RuleEntry};
use crate::file_types;
use crate::review::{Review, ReviewRow, ReviewStage, counted, counted_as, folded};

/// A kind of file the cleanup files away.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CleanupKind {
    Pictures,
    Documents,
    Music,
    Videos,
}

impl CleanupKind {
    /// Every kind, in the order the review lists them.
    pub const ALL: [Self; 4] = [Self::Pictures, Self::Documents, Self::Music, Self::Videos];

    /// The group's heading, and the title suggested for a lens on its folder.
    pub fn name(self) -> &'static str {
        match self {
            Self::Pictures => "Pictures",
            Self::Documents => "Documents",
            Self::Music => "Music",
            Self::Videos => "Videos",
        }
    }

    fn condition(self) -> RuleCondition {
        let patterns = match self {
            Self::Pictures => file_types::PICTURES,
            Self::Documents => file_types::DOCUMENTS,
            Self::Music => file_types::MUSIC,
            Self::Videos => file_types::VIDEOS,
        };
        RuleCondition::Name {
            patterns: patterns.iter().map(|&pattern| pattern.into()).collect(),
        }
    }
}

/// Where files of `kind` go.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CleanupDestination {
    pub kind: CleanupKind,
    pub folder: PathBuf,
    /// The title of the lens that already shows `folder`, if one does.
    pub lens: Option<String>,
}

/// One suggested move. It starts selected; nothing moves until the user
/// confirms the review.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedMove {
    pub from: PathBuf,
    pub to: PathBuf,
    pub selected: bool,
}

/// What the review says about a lens on a group's folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LensOffer {
    /// The lens with this title already shows the folder.
    Shown(String),
    /// A new lens, which the chosen layout places. It starts selected, so the
    /// layouts have something to show.
    Offered { selected: bool },
}

/// The files that go to one folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CleanupGroup {
    pub name: &'static str,
    pub folder: PathBuf,
    pub files: Vec<PlannedMove>,
    pub lens: LensOffer,
}

impl CleanupGroup {
    pub fn wants_lens(&self) -> bool {
        self.lens == LensOffer::Offered { selected: true }
    }
}

/// A line of the review with a check box, by index into the plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CleanupRow {
    /// A whole group; checked while every file in it is.
    Group(usize),
    File {
        group: usize,
        file: usize,
    },
    /// The offer of a lens on a group's folder.
    Lens(usize),
}

/// The suggested moves, by destination, with the user's choices.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CleanupPlan {
    pub groups: Vec<CleanupGroup>,
}

impl CleanupPlan {
    /// Suggests a destination for each of `files`, the visible files directly
    /// in the user's Desktop folder. A file no kind covers, one already in
    /// its destination, and one `is_taken` reports as belonging to a space or
    /// lens stay out of the plan. Two destinations that are the same folder
    /// make one group.
    pub fn new(
        files: &[PathBuf],
        destinations: &[CleanupDestination],
        is_taken: impl Fn(&Path) -> bool,
    ) -> Self {
        let mut seen = HashSet::new();
        let mut files: Vec<(&PathBuf, &str)> = files
            .iter()
            .filter(|path| seen.insert(folded(path)))
            .filter_map(|path| Some((path, path.file_name()?.to_str()?)))
            .filter(|(path, _)| !is_taken(path))
            .collect();
        files.sort_by_cached_key(|(_, name)| name.to_lowercase());
        let mut groups: Vec<CleanupGroup> = Vec::new();
        for destination in destinations {
            let condition = destination.kind.condition();
            let folder = folded(&destination.folder);
            let moves: Vec<PlannedMove> = files
                .iter()
                .filter(|(_, name)| {
                    let entry = RuleEntry {
                        name,
                        created: None,
                    };
                    condition.matches(entry, 0)
                })
                .filter(|(path, _)| path.parent().is_some_and(|from| folded(from) != folder))
                .map(|(path, name)| PlannedMove {
                    from: path.to_path_buf(),
                    to: destination.folder.join(name),
                    selected: true,
                })
                .collect();
            if moves.is_empty() {
                continue;
            }
            match groups
                .iter_mut()
                .find(|group| folded(&group.folder) == folder)
            {
                Some(group) => group.files.extend(moves),
                None => groups.push(CleanupGroup {
                    name: destination.kind.name(),
                    folder: destination.folder.clone(),
                    files: moves,
                    lens: match &destination.lens {
                        Some(title) => LensOffer::Shown(title.clone()),
                        None => LensOffer::Offered { selected: true },
                    },
                }),
            }
        }
        Self { groups }
    }

    /// How many files the plan suggests moving, whatever is selected.
    pub fn file_count(&self) -> usize {
        self.groups.iter().map(|group| group.files.len()).sum()
    }

    pub fn selected_files(&self) -> impl Iterator<Item = &PlannedMove> {
        self.groups
            .iter()
            .flat_map(|group| &group.files)
            .filter(|file| file.selected)
    }

    /// The groups the user asked for a lens on, in order.
    pub fn selected_lenses(&self) -> impl Iterator<Item = &CleanupGroup> {
        self.groups.iter().filter(|group| group.wants_lens())
    }

    /// Whether nothing at all is selected.
    pub fn is_empty(&self) -> bool {
        self.selected_files().next().is_none() && self.selected_lenses().next().is_none()
    }

    /// The review's lines, top to bottom: each group, its files, then its
    /// lens offer.
    pub fn rows(&self) -> Vec<CleanupRow> {
        let mut rows = Vec::new();
        for (group, contents) in self.groups.iter().enumerate() {
            rows.push(CleanupRow::Group(group));
            rows.extend((0..contents.files.len()).map(|file| CleanupRow::File { group, file }));
            if matches!(contents.lens, LensOffer::Offered { .. }) {
                rows.push(CleanupRow::Lens(group));
            }
        }
        rows
    }

    pub fn is_checked(&self, row: CleanupRow) -> bool {
        match row {
            CleanupRow::Group(group) => self
                .groups
                .get(group)
                .is_some_and(|group| group.files.iter().all(|file| file.selected)),
            CleanupRow::File { group, file } => self
                .groups
                .get(group)
                .and_then(|group| group.files.get(file))
                .is_some_and(|file| file.selected),
            CleanupRow::Lens(group) => self.groups.get(group).is_some_and(CleanupGroup::wants_lens),
        }
    }

    /// Checks or clears `row`; a group's check goes to all of its files, and
    /// never to its lens.
    pub fn set_checked(&mut self, row: CleanupRow, checked: bool) {
        let (CleanupRow::Group(index)
        | CleanupRow::File { group: index, .. }
        | CleanupRow::Lens(index)) = row;
        let Some(group) = self.groups.get_mut(index) else {
            return;
        };
        match row {
            CleanupRow::Group(_) => {
                for file in &mut group.files {
                    file.selected = checked;
                }
            }
            CleanupRow::File { file, .. } => {
                if let Some(file) = group.files.get_mut(file) {
                    file.selected = checked;
                }
            }
            CleanupRow::Lens(_) => {
                if let LensOffer::Offered { selected } = &mut group.lens {
                    *selected = checked;
                }
            }
        }
    }
}

/// The cleanup's review: the plan with its selection, over the desktop it
/// would change.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CleanupReview {
    pub plan: CleanupPlan,
    pub stage: ReviewStage,
}

impl Review for CleanupReview {
    fn stage(&self) -> &ReviewStage {
        &self.stage
    }

    fn stage_mut(&mut self) -> &mut ReviewStage {
        &mut self.stage
    }

    fn rows(&self) -> Vec<ReviewRow> {
        let row = |row: CleanupRow| {
            let checked = self.plan.is_checked(row);
            match row {
                CleanupRow::Group(index) => {
                    let group = &self.plan.groups[index];
                    let files = counted(group.files.len(), "file");
                    let text = match &group.lens {
                        LensOffer::Shown(title) => {
                            format!(
                                "{} ({files}, already in lens \u{201C}{title}\u{201D})",
                                group.name
                            )
                        }
                        LensOffer::Offered { .. } => format!("{} ({files})", group.name),
                    };
                    ReviewRow {
                        text,
                        detail: group.folder.display().to_string(),
                        checked,
                        heading: true,
                        app: None,
                    }
                }
                CleanupRow::File { group, file } => {
                    let file = &self.plan.groups[group].files[file];
                    let name = file.from.file_name().unwrap_or_default();
                    ReviewRow {
                        text: name.to_string_lossy().into_owned(),
                        detail: file.to.display().to_string(),
                        checked,
                        heading: false,
                        app: None,
                    }
                }
                CleanupRow::Lens(index) => {
                    let group = &self.plan.groups[index];
                    ReviewRow {
                        text: format!("Create lens \u{201C}{}\u{201D} based on folder", group.name),
                        detail: "Shows the whole folder".into(),
                        checked,
                        heading: false,
                        app: None,
                    }
                }
            }
        };
        self.plan.rows().into_iter().map(row).collect()
    }

    fn set_checked(&mut self, row: usize, checked: bool) {
        if let Some(&row) = self.plan.rows().get(row) {
            self.plan.set_checked(row, checked);
        }
    }

    fn titles(&self) -> Vec<String> {
        self.plan
            .selected_lenses()
            .map(|group| group.name.to_owned())
            .collect()
    }

    fn leaving(&self) -> Vec<&Path> {
        self.plan
            .selected_files()
            .map(|file| file.from.as_path())
            .collect()
    }

    fn summary(&self) -> String {
        let files = self.plan.selected_files().count();
        let lenses = self.plan.selected_lenses().count();
        match (files, lenses) {
            (0, 0) => "Nothing is selected".into(),
            (files, 0) => format!("{} will move", counted(files, "file")),
            (0, lenses) => format!("{} will open", counted_as(lenses, "new lens", "new lenses")),
            (files, lenses) => format!(
                "{} will move and {} will open",
                counted(files, "file"),
                counted_as(lenses, "new lens", "new lenses")
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DESKTOP: &str = r"C:\Users\me\Desktop";

    fn destination(kind: CleanupKind, folder: &str) -> CleanupDestination {
        CleanupDestination {
            kind,
            folder: folder.into(),
            lens: None,
        }
    }

    fn destinations() -> Vec<CleanupDestination> {
        vec![
            destination(CleanupKind::Pictures, r"D:\Pictures"),
            destination(CleanupKind::Documents, r"C:\Users\me\Documents\Plinth Bin"),
            destination(CleanupKind::Music, r"C:\Users\me\Music"),
            destination(CleanupKind::Videos, r"C:\Users\me\Videos"),
        ]
    }

    fn on_desktop(names: &[&str]) -> Vec<PathBuf> {
        names
            .iter()
            .map(|name| Path::new(DESKTOP).join(name))
            .collect()
    }

    fn plan(names: &[&str]) -> CleanupPlan {
        CleanupPlan::new(&on_desktop(names), &destinations(), |_| false)
    }

    fn moves(plan: &CleanupPlan) -> Vec<(&'static str, String)> {
        plan.groups
            .iter()
            .flat_map(|group| {
                group
                    .files
                    .iter()
                    .map(|file| (group.name, file.to.display().to_string()))
            })
            .collect()
    }

    #[test]
    fn files_go_to_the_folder_for_their_type_and_the_rest_stay() {
        let plan = plan(&[
            "trip.JPG",
            "song.mp3",
            "notes.txt",
            "clip.mp4",
            "setup.exe",
            "Work.lnk",
            "photo.png.lnk",
            "old.zip",
            "README",
        ]);
        assert_eq!(
            moves(&plan),
            [
                ("Pictures", r"D:\Pictures\trip.JPG".to_owned()),
                (
                    "Documents",
                    r"C:\Users\me\Documents\Plinth Bin\notes.txt".to_owned()
                ),
                ("Music", r"C:\Users\me\Music\song.mp3".to_owned()),
                ("Videos", r"C:\Users\me\Videos\clip.mp4".to_owned()),
            ]
        );
        assert_eq!(
            plan.groups[0].files[0].from,
            Path::new(DESKTOP).join("trip.JPG")
        );
        assert_eq!(plan.file_count(), 4);
    }

    #[test]
    fn the_review_shows_the_source_the_destination_and_what_will_happen() {
        let mut destinations = destinations();
        destinations[1].lens = Some("Papers".into());
        let mut review = CleanupReview {
            plan: CleanupPlan::new(&on_desktop(&["a.png", "b.txt"]), &destinations, |_| false),
            stage: ReviewStage::default(),
        };
        let rows: Vec<(String, String)> = review
            .rows()
            .into_iter()
            .map(|row| (row.text, row.detail))
            .collect();
        let expected = [
            ("Pictures (1 file)", r"D:\Pictures"),
            ("a.png", r"D:\Pictures\a.png"),
            (
                "Create lens \u{201C}Pictures\u{201D} based on folder",
                "Shows the whole folder",
            ),
            (
                "Documents (1 file, already in lens \u{201C}Papers\u{201D})",
                r"C:\Users\me\Documents\Plinth Bin",
            ),
            ("b.txt", r"C:\Users\me\Documents\Plinth Bin\b.txt"),
        ];
        assert_eq!(
            rows,
            expected.map(|(text, detail)| (text.to_owned(), detail.to_owned()))
        );
        assert_eq!(review.titles(), ["Pictures"]);
        assert_eq!(
            review.summary(),
            "2 files will move and 1 new lens will open"
        );

        review.set_checked(2, false);
        review.set_checked(0, false);
        assert_eq!(review.summary(), "1 file will move");
        assert_eq!(review.leaving(), [Path::new(DESKTOP).join("b.txt")]);
        review.set_checked(4, false);
        review.set_checked(99, true);
        assert!(review.is_empty());
        assert_eq!(review.summary(), "Nothing is selected");
        review.set_checked(2, true);
        assert_eq!(review.summary(), "1 new lens will open");
        assert!(!review.is_empty());
    }

    #[test]
    fn a_file_listed_twice_is_moved_once() {
        assert_eq!(plan(&["a.png", "A.PNG"]).file_count(), 1);
    }

    #[test]
    fn a_file_in_a_space_or_already_in_place_is_left_out() {
        let files = on_desktop(&["a.png", "b.png"]);
        let taken = files[0].clone();
        let plan = CleanupPlan::new(&files, &destinations(), |path| path == taken);
        assert_eq!(moves(&plan).len(), 1);

        // Pictures redirected to the Desktop itself.
        let here = [destination(CleanupKind::Pictures, r"c:/users/ME/desktop/")];
        let plan = CleanupPlan::new(&files, &here, |_| false);
        assert!(plan.groups.is_empty());
        assert!(plan.is_empty());
    }

    #[test]
    fn destinations_on_one_folder_share_a_group() {
        let shared = [
            destination(CleanupKind::Pictures, r"D:\Media"),
            destination(CleanupKind::Videos, r"d:\media\"),
        ];
        let plan = CleanupPlan::new(&on_desktop(&["a.png", "b.mp4"]), &shared, |_| false);
        assert_eq!(plan.groups.len(), 1);
        assert_eq!(plan.groups[0].files.len(), 2);
    }

    #[test]
    fn an_existing_lens_is_named_and_not_offered_again() {
        let mut destinations = destinations();
        destinations[0].lens = Some("Photos".into());
        let mut plan = CleanupPlan::new(&on_desktop(&["a.png", "b.txt"]), &destinations, |_| false);
        assert_eq!(plan.groups[0].lens, LensOffer::Shown("Photos".into()));
        assert_eq!(
            plan.rows(),
            [
                CleanupRow::Group(0),
                CleanupRow::File { group: 0, file: 0 },
                CleanupRow::Group(1),
                CleanupRow::File { group: 1, file: 0 },
                CleanupRow::Lens(1),
            ]
        );
        plan.set_checked(CleanupRow::Lens(0), true);
        assert!(!plan.is_checked(CleanupRow::Lens(0)));
    }

    #[test]
    fn everything_starts_checked_and_a_group_never_touches_its_lens() {
        let mut plan = plan(&["a.png", "b.png"]);
        let (group, first, lens) = (
            CleanupRow::Group(0),
            CleanupRow::File { group: 0, file: 0 },
            CleanupRow::Lens(0),
        );
        assert!([group, first, lens].map(|row| plan.is_checked(row)) == [true; 3]);
        plan.set_checked(lens, false);

        plan.set_checked(first, false);
        assert!(!plan.is_checked(group));
        assert_eq!(plan.selected_files().count(), 1);

        plan.set_checked(group, true);
        assert_eq!(plan.selected_files().count(), 2);
        assert!(!plan.is_checked(lens));

        plan.set_checked(group, false);
        assert!(plan.is_empty());
        plan.set_checked(lens, true);
        assert!(!plan.is_empty());
        assert_eq!(plan.selected_lenses().count(), 1);

        // A row that is not in the plan changes nothing.
        let before = plan.clone();
        plan.set_checked(CleanupRow::File { group: 9, file: 9 }, true);
        plan.set_checked(CleanupRow::File { group: 0, file: 9 }, true);
        assert_eq!(plan, before);
    }
}
