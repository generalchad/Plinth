//! Collections (ROADMAP D58): spaces filled with the installed apps of one
//! kind, such as games or web browsers. Core knows which app is of which
//! kind; the caller lists the installed apps and makes the shortcuts.

use crate::review::{Review, ReviewRow, ReviewStage, counted, counted_as};

mod known;

/// What Windows says about an installed app.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AppFacts<'a> {
    pub name: &'a str,
    /// Its application id: a path, a package's id, or whatever it registered.
    pub id: &'a str,
    /// The path or link it starts, empty when Windows gives none.
    pub target: &'a str,
}

/// A kind of app. One app may be of several.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppKind {
    Game,
    /// A store, launcher, or emulator.
    GameLauncher,
    Office,
    /// Notes, tasks, calendars, and PDF readers.
    Planning,
    Browser,
    Email,
    Communication,
}

impl AppKind {
    /// The heading of its apps in the review.
    fn heading(self) -> &'static str {
        match self {
            Self::Game => "Games",
            Self::GameLauncher => "Launchers and tools",
            Self::Office => "Office",
            Self::Planning => "Notes, tasks, and reading",
            Self::Browser => "Web browsers",
            Self::Email => "Email",
            Self::Communication => "Communication",
        }
    }
}

/// A ready-made kind of space the user picks from a menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Collection {
    Games,
    Gaming,
    Productivity,
    Office,
    WebBrowsers,
    Email,
    Communication,
    EmailAndCommunication,
}

impl Collection {
    /// Every collection, in menu order.
    pub const ALL: [Self; 8] = [
        Self::Games,
        Self::Gaming,
        Self::Productivity,
        Self::Office,
        Self::WebBrowsers,
        Self::Email,
        Self::Communication,
        Self::EmailAndCommunication,
    ];

    /// The title of the space it makes.
    pub fn name(self) -> &'static str {
        match self {
            Self::Games => "Games",
            Self::Gaming => "Gaming",
            Self::Productivity => "Productivity",
            Self::Office => "Office",
            Self::WebBrowsers => "Web browsers",
            Self::Email => "Email",
            Self::Communication => "Communication",
            Self::EmailAndCommunication => "Email & communication",
        }
    }

    /// The kinds it gathers, in the order the review and the space list them.
    pub fn kinds(self) -> &'static [AppKind] {
        match self {
            Self::Games => &[AppKind::Game],
            Self::Gaming => &[AppKind::Game, AppKind::GameLauncher],
            Self::Productivity => &[AppKind::Office, AppKind::Planning],
            Self::Office => &[AppKind::Office],
            Self::WebBrowsers => &[AppKind::Browser],
            Self::Email => &[AppKind::Email],
            Self::Communication => &[AppKind::Communication],
            Self::EmailAndCommunication => &[AppKind::Email, AppKind::Communication],
        }
    }
}

/// Links that start a game from its store's library.
const GAME_LINKS: &[&str] = &[
    "steam://rungameid/",
    "steam://run/",
    "com.epicgames.launcher://apps/",
    "uplay://launch/",
    "origin://launchgame/",
    "origin2://game/launch",
    "link2ea://launchgame/",
    "goggalaxy://rungame/",
    "heroic://launch",
    "amazon-games://play/",
];

/// Folders the stores install games in, wherever the library is.
const GAME_FOLDERS: &[&str] = &[
    r"\steamapps\common\",
    r"\epic games\",
    r"\gog games\",
    r"\gog galaxy\games\",
    r"\ubisoft game launcher\games\",
    r"\ea games\",
    r"\origin games\",
    r"\riot games\",
    r"\rockstar games\",
    r"\xboxgames\",
    r"\amazon games\library\",
];

/// File types the Start menu lists beside a program that are not programs.
const NOT_PROGRAMS: &[&str] = &[
    "txt", "pdf", "htm", "html", "chm", "url", "rtf", "md", "ico", "ini",
];

impl AppFacts<'_> {
    /// Whether it is of `kind`. Names decide where a product is known by one;
    /// a browser's web apps start the browser's own program, so what an app
    /// starts says little about what it is.
    pub fn is(&self, kind: AppKind) -> bool {
        if !self.is_program() {
            return false;
        }
        match kind {
            AppKind::Game => {
                known::is_listed(self, kind)
                    || (self.is_in_a_game_library()
                        && !known::is_listed(self, AppKind::GameLauncher))
            }
            _ => known::is_listed(self, kind),
        }
    }

    fn is_in_a_game_library(&self) -> bool {
        let target = self.target.to_lowercase().replace('/', "\\");
        let link = self.target.to_lowercase();
        GAME_LINKS.iter().any(|start| link.starts_with(start))
            || GAME_FOLDERS.iter().any(|folder| target.contains(folder))
    }

    /// Whether it is an app at all: the Start menu also lists web pages,
    /// manuals, and uninstallers.
    fn is_program(&self) -> bool {
        let target = self.target.to_lowercase();
        if target.starts_with("http://") || target.starts_with("https://") {
            return false;
        }
        let file = target.rsplit(['\\', '/']).next().unwrap_or_default();
        let (stem, extension) = file.rsplit_once('.').unwrap_or((file, ""));
        let removes = stem.starts_with("unins")
            || stem == "msiexec"
            || self
                .name
                .split_whitespace()
                .any(|word| word.eq_ignore_ascii_case("uninstall"));
        !removes && !NOT_PROGRAMS.contains(&extension)
    }

    /// Where it starts from, for the review.
    fn detail(&self) -> String {
        match self.target.split_once("://") {
            Some((store, _)) if store.eq_ignore_ascii_case("steam") => "Steam".to_owned(),
            Some((store, _)) if store.eq_ignore_ascii_case("com.epicgames.launcher") => {
                "Epic Games".to_owned()
            }
            _ => self.target.to_owned(),
        }
    }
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

/// A collection's review: the apps it found, with the user's choices, over
/// the desktop it would add a space to.
#[derive(Debug, Clone, PartialEq)]
pub struct CollectionReview {
    collection: Collection,
    groups: Vec<(AppKind, Vec<Suggestion>)>,
    pub stage: ReviewStage,
}

impl CollectionReview {
    /// Suggests every one of `apps` that `collection` gathers, each once,
    /// under the first of its kinds. Of twins, the first listed stays.
    pub fn new<'a>(
        collection: Collection,
        apps: impl IntoIterator<Item = AppFacts<'a>>,
        stage: ReviewStage,
    ) -> Self {
        let mut groups: Vec<(AppKind, Vec<Suggestion>)> = collection
            .kinds()
            .iter()
            .map(|&kind| (kind, Vec::new()))
            .collect();
        for (index, app) in apps.into_iter().enumerate() {
            let Some((_, found)) = groups.iter_mut().find(|(kind, _)| app.is(*kind)) else {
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
        Self {
            collection,
            groups,
            stage,
        }
    }

    /// Whether it found nothing to suggest.
    pub fn found_nothing(&self) -> bool {
        self.groups.is_empty()
    }

    /// The selected apps, by their place in the list the caller gave.
    pub fn selected(&self) -> Vec<usize> {
        self.suggestions()
            .filter(|app| app.selected)
            .map(|app| app.app)
            .collect()
    }

    /// The app on each line of the review, by its place in the list the
    /// caller gave; `None` for a heading.
    pub fn row_apps(&self) -> Vec<Option<usize>> {
        let row_app = |row| match row {
            Row::Kind(_) => None,
            Row::App { group, app } => Some(self.groups[group].1[app].app),
        };
        self.lines().into_iter().map(row_app).collect()
    }

    fn suggestions(&self) -> impl Iterator<Item = &Suggestion> {
        self.groups.iter().flat_map(|(_, found)| found)
    }

    fn lines(&self) -> Vec<Row> {
        let mut lines = Vec::new();
        for (group, (_, found)) in self.groups.iter().enumerate() {
            lines.push(Row::Kind(group));
            lines.extend((0..found.len()).map(|app| Row::App { group, app }));
        }
        lines
    }
}

impl Review for CollectionReview {
    fn stage(&self) -> &ReviewStage {
        &self.stage
    }

    fn stage_mut(&mut self) -> &mut ReviewStage {
        &mut self.stage
    }

    fn rows(&self) -> Vec<ReviewRow> {
        let row = |row| match row {
            Row::Kind(group) => {
                let (kind, found) = &self.groups[group];
                ReviewRow {
                    text: format!("{} ({})", kind.heading(), counted(found.len(), "app")),
                    detail: String::new(),
                    checked: found.iter().all(|app| app.selected),
                    heading: true,
                }
            }
            Row::App { group, app } => {
                let app = &self.groups[group].1[app];
                ReviewRow {
                    text: app.name.clone(),
                    detail: app.detail.clone(),
                    checked: app.selected,
                    heading: false,
                }
            }
        };
        self.lines().into_iter().map(row).collect()
    }

    fn set_checked(&mut self, row: usize, checked: bool) {
        match self.lines().get(row) {
            Some(&Row::Kind(group)) => {
                for app in &mut self.groups[group].1 {
                    app.selected = checked;
                }
            }
            Some(&Row::App { group, app }) => self.groups[group].1[app].selected = checked,
            None => {}
        }
    }

    fn titles(&self) -> Vec<String> {
        let any = self.suggestions().any(|app| app.selected);
        any.then(|| self.collection.name().to_owned())
            .into_iter()
            .collect()
    }

    fn leaving(&self) -> Vec<&std::path::Path> {
        Vec::new()
    }

    fn summary(&self) -> String {
        match self.selected().len() {
            0 => "Nothing is selected".into(),
            count => format!(
                "A new space will open with {}",
                counted_as(count, "shortcut", "shortcuts")
            ),
        }
    }
}

#[cfg(test)]
mod tests;
