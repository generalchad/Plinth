//! The reviews of installed apps: New collection's (ROADMAP D58), which looks
//! through every collection there is an app for and the user's folders (D62),
//! and app suggestions' (D60), for a space that is there already.

use crate::geometry::Rect;
use crate::review::{
    Contents, OpenedSpace, Review, ReviewChoice, ReviewChoices, ReviewRow, ReviewStage, SpaceFit,
    counted,
};
use crate::view::ViewMode;

use super::known::{AppKind, Lookup};
use super::{AppFacts, COLLECTIONS, Collection, FolderFacts, titles};

/// An app and the kinds it is of.
type KnownApp<'a> = (AppFacts<'a>, Vec<AppKind>);

fn known<'a>(apps: impl IntoIterator<Item = AppFacts<'a>>) -> Vec<KnownApp<'a>> {
    let lookup = Lookup::new();
    let known = |app: AppFacts<'a>| (app, app.kinds(&lookup));
    apps.into_iter().map(known).collect()
}

/// An app a collection suggests. It starts selected.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Suggestion {
    /// Its place in the list the caller gave.
    app: usize,
    name: String,
    target: String,
    detail: String,
    selected: bool,
}

impl Suggestion {
    /// Whether both start the same app: a link starts one thing, whatever
    /// it is called.
    fn is_twin_of(&self, other: &Self) -> bool {
        let same = |a: &str, b: &str| a.eq_ignore_ascii_case(b);
        same(&self.target, &other.target) && self.target.contains("://")
            || same(&self.name, &other.name) && same(&self.detail, &other.detail)
    }
}

/// A line of the review: a kind's heading, or an app under it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Row {
    Kind(usize),
    App { group: usize, app: usize },
}

/// The installed apps of some kinds, with the user's choices.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Found(Vec<(AppKind, Vec<Suggestion>)>);

impl Found {
    /// The apps of each of `kinds` that has any, by name, each app once under
    /// the first of its kinds. Of twins, the first listed stays.
    fn new(kinds: &[AppKind], apps: &[KnownApp<'_>]) -> Self {
        let mut groups: Vec<(AppKind, Vec<Suggestion>)> =
            kinds.iter().map(|&kind| (kind, Vec::new())).collect();
        for (index, (app, kinds)) in apps.iter().enumerate() {
            let Some((_, found)) = groups.iter_mut().find(|(kind, _)| kinds.contains(kind)) else {
                continue;
            };
            let suggestion = Suggestion {
                app: index,
                name: app.name.to_owned(),
                target: app.target.to_owned(),
                detail: app.detail(),
                selected: true,
            };
            if !found.iter().any(|other| suggestion.is_twin_of(other)) {
                found.push(suggestion);
            }
        }
        groups.retain(|(_, found)| !found.is_empty());
        for (_, found) in &mut groups {
            found.sort_by_cached_key(|app| app.name.to_lowercase());
        }
        Self(groups)
    }

    fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    fn suggestions(&self) -> impl Iterator<Item = &Suggestion> {
        self.0.iter().flat_map(|(_, found)| found)
    }

    /// The apps that are selected, by place in the caller's list.
    fn selected(&self) -> Vec<usize> {
        let selected = self.suggestions().filter(|app| app.selected);
        selected.map(|app| app.app).collect()
    }

    fn lines(&self) -> Vec<Row> {
        let mut lines = Vec::new();
        for (group, (_, found)) in self.0.iter().enumerate() {
            lines.push(Row::Kind(group));
            lines.extend((0..found.len()).map(|app| Row::App { group, app }));
        }
        lines
    }

    fn rows(&self) -> Vec<ReviewRow> {
        let row = |row| match row {
            Row::Kind(group) => {
                let (kind, found) = &self.0[group];
                ReviewRow {
                    text: format!("{} ({})", kind.heading(), counted(found.len(), "app")),
                    detail: String::new(),
                    checked: found.iter().all(|app| app.selected),
                    heading: true,
                    app: None,
                }
            }
            Row::App { group, app } => {
                let app = &self.0[group].1[app];
                ReviewRow {
                    text: app.name.clone(),
                    detail: app.detail.clone(),
                    checked: app.selected,
                    heading: false,
                    app: Some(app.app),
                }
            }
        };
        self.lines().into_iter().map(row).collect()
    }

    fn set_checked(&mut self, row: usize, checked: bool) {
        match self.lines().get(row) {
            Some(&Row::Kind(group)) => {
                for app in &mut self.0[group].1 {
                    app.selected = checked;
                }
            }
            Some(&Row::App { group, app }) => self.0[group].1[app].selected = checked,
            None => {}
        }
    }
}

/// A view a new collection can open in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OfferedView {
    pub mode: ViewMode,
    /// What the View menu calls it.
    pub name: &'static str,
    /// What a new space and a new lens in it are measured with.
    pub space: SpaceFit,
    pub lens: SpaceFit,
}

/// What a collection gathers.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Gathers {
    /// Apps, of which there is at least one.
    Apps(Found),
    /// What a folder holds.
    Folder(FolderFacts),
}

/// A collection there is something for.
#[derive(Debug, Clone, PartialEq, Eq)]
struct OfferedCollection {
    /// Its name in the list, and the title of what it opens.
    name: &'static str,
    gathers: Gathers,
    /// The view it opens in, by place in `CollectionReview::views`.
    view: usize,
}

impl OfferedCollection {
    /// `None` with nothing selected.
    fn contents(&self) -> Option<Contents> {
        match &self.gathers {
            Gathers::Apps(found) => {
                let apps = found.selected();
                (!apps.is_empty()).then_some(Contents::Apps(apps))
            }
            Gathers::Folder(folder) => Some(Contents::Folder(folder.path.clone())),
        }
    }
}

/// A theme with at least one collection there is something for.
#[derive(Debug, Clone, PartialEq, Eq)]
struct OfferedTheme {
    name: &'static str,
    /// Broad ones first. Never empty.
    collections: Vec<OfferedCollection>,
    chosen: usize,
}

/// The theme of the user's folders, after those of apps.
const FOLDERS: &str = "Folders";

/// New collection's review: every collection there is an app for, by theme,
/// then the user's folders, and the space or lens the chosen one would open.
/// Each collection keeps its own choices while the user looks at others.
#[derive(Debug, Clone, PartialEq)]
pub struct CollectionReview {
    /// Never empty.
    themes: Vec<OfferedTheme>,
    theme: usize,
    /// Never empty.
    views: Vec<OfferedView>,
    pub stage: ReviewStage,
}

impl CollectionReview {
    /// Offers every collection that gathers one of `apps`, for a new space,
    /// and `folders`, for a new lens, in any of `views`. Each starts in the
    /// view its theme or folder names, or in the first when that is not
    /// offered. `None` when there is nothing to offer or no view.
    pub fn new<'a>(
        apps: impl IntoIterator<Item = AppFacts<'a>>,
        folders: Vec<FolderFacts>,
        stage: ReviewStage,
        views: Vec<OfferedView>,
    ) -> Option<Self> {
        let apps = known(apps);
        let start = |mode| views.iter().position(|view| view.mode == mode).unwrap_or(0);
        let of_apps = COLLECTIONS.iter().map(|group| {
            let offered = |one: Collection| {
                let found = Found::new(one.kinds, &apps);
                (!found.is_empty()).then(|| OfferedCollection {
                    name: one.name,
                    gathers: Gathers::Apps(found),
                    view: start(group.view),
                })
            };
            (
                group.name,
                group.collections().filter_map(offered).collect(),
            )
        });
        let of_folder = |facts: FolderFacts| OfferedCollection {
            name: facts.folder.name(),
            view: start(facts.folder.view()),
            gathers: Gathers::Folder(facts),
        };
        let folders: Vec<_> = folders.into_iter().map(of_folder).collect();
        let every = of_apps.chain([(FOLDERS, folders)]);
        let themes: Vec<_> = every
            .filter(|(_, collections)| !collections.is_empty())
            .map(|(name, collections)| OfferedTheme {
                name,
                collections,
                chosen: 0,
            })
            .collect();
        (!themes.is_empty() && !views.is_empty()).then_some(Self {
            themes,
            theme: 0,
            views,
            stage,
        })
    }

    fn chosen(&self) -> &OfferedCollection {
        let theme = &self.themes[self.theme];
        &theme.collections[theme.chosen]
    }

    fn chosen_mut(&mut self) -> &mut OfferedCollection {
        let theme = &mut self.themes[self.theme];
        &mut theme.collections[theme.chosen]
    }
}

impl Review for CollectionReview {
    fn stage(&self) -> &ReviewStage {
        &self.stage
    }

    fn stage_mut(&mut self) -> &mut ReviewStage {
        &mut self.stage
    }

    fn choices(&self) -> Option<ReviewChoices> {
        let theme = &self.themes[self.theme];
        let names = theme.collections.iter().map(|one| one.name);
        Some(ReviewChoices {
            groups: self.themes.iter().map(|theme| theme.name).collect(),
            group: self.theme,
            entries: names.collect(),
            entry: theme.chosen,
            views: self.views.iter().map(|view| view.name).collect(),
            view: self.chosen().view,
        })
    }

    fn choose(&mut self, choice: ReviewChoice) {
        let theme = &mut self.themes[self.theme];
        match choice {
            ReviewChoice::Entry(index) if index < theme.collections.len() => theme.chosen = index,
            ReviewChoice::Group(index) if index < self.themes.len() => self.theme = index,
            ReviewChoice::View(index) if index < self.views.len() => self.chosen_mut().view = index,
            _ => {}
        }
    }

    /// `None` with nothing selected.
    fn opened(&self) -> Option<OpenedSpace> {
        let chosen = self.chosen();
        let (holds, view) = (chosen.contents()?, &self.views[chosen.view]);
        let (count, fit) = match &holds {
            Contents::Apps(apps) => (apps.len(), &view.space),
            Contents::Folder(_) => (0, &view.lens),
        };
        Some(OpenedSpace {
            title: chosen.name.to_owned(),
            placed: self.stage.place_fitted(count, fit, &self.staying()),
            view: view.mode,
            holds,
        })
    }

    fn note(&self) -> Option<String> {
        match &self.chosen().gathers {
            Gathers::Apps(_) => None,
            Gathers::Folder(folder) => Some(folder.note()),
        }
    }

    fn rows(&self) -> Vec<ReviewRow> {
        match &self.chosen().gathers {
            Gathers::Apps(found) => found.rows(),
            Gathers::Folder(_) => Vec::new(),
        }
    }

    fn set_checked(&mut self, row: usize, checked: bool) {
        if let Gathers::Apps(found) = &mut self.chosen_mut().gathers {
            found.set_checked(row, checked);
        }
    }

    fn titles(&self) -> Vec<String> {
        self.opened().map(|space| space.title).into_iter().collect()
    }

    fn new_rects(&self) -> Vec<Rect> {
        let opened = self.opened().map(|space| space.placed.rect);
        opened.into_iter().collect()
    }

    fn leaving(&self) -> Vec<&std::path::Path> {
        Vec::new()
    }

    fn summary(&self) -> String {
        let chosen = self.chosen();
        match chosen.contents() {
            None => NOTHING_SELECTED.into(),
            Some(Contents::Apps(apps)) => {
                let shortcuts = counted(apps.len(), "shortcut");
                format!("A new space will open with {shortcuts}")
            }
            Some(Contents::Folder(_)) => format!("A new lens will open on {}", chosen.name),
        }
    }
}

/// A review of the apps the title of a space that is there asks for, to add
/// to that space.
#[derive(Debug, Clone, PartialEq)]
pub struct SuggestionReview {
    title: String,
    /// The space's place with no shortcuts, with one, and so on.
    places: Vec<Rect>,
    found: Found,
    pub stage: ReviewStage,
}

impl SuggestionReview {
    /// Suggests those of `apps` that a space titled `title` asks for, or
    /// `None` when none is. `places` gives its place with none of them, with
    /// one, and so on up to as many as it is asked for. `stage` leaves the
    /// space out.
    pub fn new<'a>(
        title: &str,
        apps: impl IntoIterator<Item = AppFacts<'a>>,
        stage: ReviewStage,
        places: impl FnOnce(usize) -> Vec<Rect>,
    ) -> Option<Self> {
        let found = Found::new(&titles::kinds_asked_for(title), &known(apps));
        (!found.is_empty()).then(|| Self {
            title: title.to_owned(),
            places: places(found.selected().len()),
            found,
            stage,
        })
    }
}

impl Review for SuggestionReview {
    fn stage(&self) -> &ReviewStage {
        &self.stage
    }

    fn stage_mut(&mut self) -> &mut ReviewStage {
        &mut self.stage
    }

    fn rows(&self) -> Vec<ReviewRow> {
        self.found.rows()
    }

    fn set_checked(&mut self, row: usize, checked: bool) {
        self.found.set_checked(row, checked);
    }

    fn titles(&self) -> Vec<String> {
        vec![self.title.clone()]
    }

    fn home(&self) -> Option<Rect> {
        let place = self.places.get(self.found.selected().len());
        place.or(self.places.last()).copied()
    }

    fn is_empty(&self) -> bool {
        self.found.selected().is_empty()
    }

    fn leaving(&self) -> Vec<&std::path::Path> {
        Vec::new()
    }

    fn summary(&self) -> String {
        match self.found.selected().len() {
            0 => NOTHING_SELECTED.into(),
            count => format!("The space will get {}", counted(count, "shortcut")),
        }
    }
}

const NOTHING_SELECTED: &str = "Nothing is selected";
