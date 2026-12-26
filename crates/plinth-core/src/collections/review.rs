//! The reviews of installed apps: New collection's (ROADMAP D58), which looks
//! through every collection there is an app for, and app suggestions' (D60),
//! for a space that is there already.

use crate::geometry::Rect;
use crate::review::{
    Placed, Review, ReviewChoice, ReviewChoices, ReviewRow, ReviewStage, SpaceFit, counted,
};

use super::known::{AppKind, Lookup};
use super::{AppFacts, COLLECTIONS, Collection, titles};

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

    /// How many apps are selected.
    fn selected(&self) -> usize {
        self.suggestions().filter(|app| app.selected).count()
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

/// A theme with an app for at least one of its collections.
#[derive(Debug, Clone, PartialEq, Eq)]
struct OfferedTheme {
    name: &'static str,
    /// Those there is an app for, broad ones first. Never empty.
    collections: Vec<(Collection, Found)>,
    chosen: usize,
}

/// New collection's review: every collection there is an app for, by theme,
/// and the space the chosen one would open. Each collection keeps its own
/// choices while the user looks at others.
#[derive(Debug, Clone, PartialEq)]
pub struct CollectionReview {
    /// Never empty.
    themes: Vec<OfferedTheme>,
    theme: usize,
    fit: SpaceFit,
    pub stage: ReviewStage,
}

impl CollectionReview {
    /// Offers every collection that gathers one of `apps`, for a new space,
    /// which `fit` measures. `None` when no collection does.
    pub fn new<'a>(
        apps: impl IntoIterator<Item = AppFacts<'a>>,
        stage: ReviewStage,
        fit: SpaceFit,
    ) -> Option<Self> {
        let apps = known(apps);
        let mut themes = Vec::new();
        for group in COLLECTIONS {
            let every = group.collections();
            let filled = every.map(|one| (one, Found::new(one.kinds, &apps)));
            let collections: Vec<_> = filled.filter(|(_, found)| !found.is_empty()).collect();
            if !collections.is_empty() {
                themes.push(OfferedTheme {
                    name: group.name,
                    collections,
                    chosen: 0,
                });
            }
        }
        (!themes.is_empty()).then_some(Self {
            themes,
            theme: 0,
            fit,
            stage,
        })
    }

    fn chosen(&self) -> &(Collection, Found) {
        let theme = &self.themes[self.theme];
        &theme.collections[theme.chosen]
    }

    /// Where the space it would open goes; `None` with nothing selected.
    pub fn placed(&self) -> Option<Placed> {
        let count = self.chosen().1.selected();
        (count > 0).then(|| self.stage.place_fitted(count, &self.fit, &self.staying()))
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
        let names = theme.collections.iter().map(|(one, _)| one.name);
        Some(ReviewChoices {
            groups: self.themes.iter().map(|theme| theme.name).collect(),
            group: self.theme,
            entries: names.collect(),
            entry: theme.chosen,
        })
    }

    fn choose(&mut self, choice: ReviewChoice) {
        let theme = &mut self.themes[self.theme];
        match choice {
            ReviewChoice::Entry(index) if index < theme.collections.len() => theme.chosen = index,
            ReviewChoice::Group(index) if index < self.themes.len() => self.theme = index,
            _ => {}
        }
    }

    fn rows(&self) -> Vec<ReviewRow> {
        self.chosen().1.rows()
    }

    fn set_checked(&mut self, row: usize, checked: bool) {
        let theme = &mut self.themes[self.theme];
        theme.collections[theme.chosen].1.set_checked(row, checked);
    }

    fn titles(&self) -> Vec<String> {
        let (collection, found) = self.chosen();
        let opens = found.selected() > 0;
        opens
            .then(|| collection.name.to_owned())
            .into_iter()
            .collect()
    }

    fn new_rects(&self) -> Vec<Rect> {
        let placed = self.placed().map(|placed| placed.rect);
        placed.into_iter().collect()
    }

    fn leaving(&self) -> Vec<&std::path::Path> {
        Vec::new()
    }

    fn summary(&self) -> String {
        match self.chosen().1.selected() {
            0 => NOTHING_SELECTED.into(),
            count => format!("A new space will open with {}", counted(count, "shortcut")),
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
            places: places(found.selected()),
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
        let place = self.places.get(self.found.selected());
        place.or(self.places.last()).copied()
    }

    fn is_empty(&self) -> bool {
        self.found.selected() == 0
    }

    fn leaving(&self) -> Vec<&std::path::Path> {
        Vec::new()
    }

    fn summary(&self) -> String {
        match self.found.selected() {
            0 => NOTHING_SELECTED.into(),
            count => format!("The space will get {}", counted(count, "shortcut")),
        }
    }
}

const NOTHING_SELECTED: &str = "Nothing is selected";
