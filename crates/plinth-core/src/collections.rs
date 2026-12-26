//! Collections (ROADMAP D58): spaces filled with the installed apps of a
//! kind or several, such as games or web browsers, and the apps a space's own
//! title asks for (D60). Core knows which app is of which kind; the caller
//! lists the installed apps and makes the shortcuts.

use crate::geometry::Rect;
use crate::review::{Placed, Review, ReviewRow, ReviewStage, SpaceFit, counted};

mod known;
mod titles;

use known::{AppKind, Lookup};

/// What Windows says about an installed app.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AppFacts<'a> {
    pub name: &'a str,
    /// Its application id: a path, a package's id, or whatever it registered.
    pub id: &'a str,
    /// The path or link it starts, empty when Windows gives none.
    pub target: &'a str,
}

/// A ready-made kind of space the user picks from a menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Collection {
    /// The title of the space it makes.
    name: &'static str,
    /// The kinds it gathers, in the order the review and the space list them.
    kinds: &'static [AppKind],
}

impl Collection {
    pub const fn name(self) -> &'static str {
        self.name
    }
}

/// Collections of one theme, which share a submenu.
#[derive(Debug, Clone, Copy)]
pub struct CollectionGroup {
    pub name: &'static str,
    /// Collections that gather several kinds.
    pub broad: &'static [Collection],
    /// Kinds that are each a collection of their own.
    kinds: &'static [AppKind],
}

impl CollectionGroup {
    /// The collections of a single kind.
    pub fn single(&self) -> impl Iterator<Item = Collection> + use<> {
        self.kinds.iter().map(|kind| Collection {
            name: kind.heading(),
            kinds: std::slice::from_ref(kind),
        })
    }
}

/// The kinds the broad collections gather, which a title may ask for too.
const GAMING: &[AppKind] = {
    use AppKind::*;
    &[Game, GameLauncher, Emulator, GameTool, GameStreaming, Vr]
};
const PRODUCTIVITY: &[AppKind] = {
    use AppKind::*;
    &[Office, Notes, Tasks, Calendar, Pdf, Diagram, Writing, Focus]
};
const MESSAGES: &[AppKind] = &[AppKind::Email, AppKind::Chat, AppKind::Meeting];
const CREATIVITY: &[AppKind] = {
    use AppKind::*;
    &[
        Photo,
        Draw,
        Design,
        Modeling,
        VideoEditing,
        MusicMaking,
        Recording,
        Font,
    ]
};
const ENTERTAINMENT: &[AppKind] = {
    use AppKind::*;
    &[Music, Streaming, Player, Podcast, Book]
};
const DEVELOPER_TOOLS: &[AppKind] = {
    use AppKind::*;
    &[
        Code, Terminal, Git, Database, Web, Container, GameDev, Mobile, Debugging,
    ]
};
const UTILITIES: &[AppKind] = {
    use AppKind::*;
    &[
        Files, Launcher, Automation, Cleanup, Backup, Hardware, Boot, Network, Windows,
    ]
};
const SECURITY: &[AppKind] = &[AppKind::Security, AppKind::Passwords, AppKind::Vpn];
const STUDY: &[AppKind] = {
    use AppKind::*;
    &[Education, Language, Research, Science]
};
const FINANCE: &[AppKind] = &[AppKind::Money, AppKind::Investing];

/// Every collection, in menu order.
pub const COLLECTIONS: &[CollectionGroup] = {
    use AppKind::*;
    const fn broad(name: &'static str, kinds: &'static [AppKind]) -> Collection {
        Collection { name, kinds }
    }
    &[
        CollectionGroup {
            name: "Games",
            broad: &[broad("Gaming", GAMING)],
            kinds: &[Game, GameLauncher, Emulator, GameTool, GameStreaming, Vr],
        },
        CollectionGroup {
            name: "Work and office",
            broad: &[broad("Productivity", PRODUCTIVITY)],
            kinds: &[
                Office, Notes, Tasks, Calendar, Pdf, Diagram, Writing, Business, Focus, Dictation,
                Printing,
            ],
        },
        CollectionGroup {
            name: "Internet and communication",
            broad: &[
                broad("Communication", &[Chat, Meeting]),
                broad("Email & communication", MESSAGES),
            ],
            kinds: &[
                Browser,
                Email,
                Chat,
                Meeting,
                Social,
                News,
                Ai,
                CloudStorage,
                Download,
                Shopping,
                Travel,
                Vpn,
                Remote,
                FileTransfer,
            ],
        },
        CollectionGroup {
            name: "Creating",
            broad: &[broad("Creativity", CREATIVITY)],
            kinds: &[
                Photo,
                Draw,
                Design,
                Modeling,
                Cad,
                VideoEditing,
                MusicMaking,
                Dj,
                Recording,
                Screenshot,
                Font,
            ],
        },
        CollectionGroup {
            name: "Music, video, and reading",
            broad: &[broad("Entertainment", ENTERTAINMENT)],
            kinds: &[
                Music,
                Streaming,
                Player,
                Podcast,
                Book,
                Photos,
                Converter,
                MediaServer,
            ],
        },
        CollectionGroup {
            name: "Development",
            broad: &[broad("Developer tools", DEVELOPER_TOOLS)],
            kinds: &[
                Code,
                Terminal,
                Git,
                Database,
                Web,
                Container,
                GameDev,
                Mobile,
                Data,
                Electronics,
                Debugging,
            ],
        },
        CollectionGroup {
            name: "System and tools",
            broad: &[
                broad("Utilities", UTILITIES),
                broad("Security & privacy", SECURITY),
            ],
            kinds: &[
                Files,
                Security,
                Passwords,
                Backup,
                Cleanup,
                Hardware,
                Drivers,
                Devices,
                Desktop,
                Launcher,
                Automation,
                Boot,
                Network,
                Windows,
                Accessibility,
                Phone,
            ],
        },
        CollectionGroup {
            name: "Learning and life",
            broad: &[broad("Study", STUDY), broad("Finance", FINANCE)],
            kinds: &[
                Education, Language, Research, Science, Space, Gis, Money, Investing, Health, Home,
                Family, Faith, Radio,
            ],
        },
    ]
};

/// The kinds the installed apps are of, for a menu that offers only the
/// collections with something in them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledKinds(Vec<AppKind>);

impl InstalledKinds {
    pub fn of<'a>(apps: impl IntoIterator<Item = AppFacts<'a>>) -> Self {
        let lookup = Lookup::new();
        let mut installed = Vec::new();
        for kind in apps.into_iter().flat_map(|app| app.kinds(&lookup)) {
            if !installed.contains(&kind) {
                installed.push(kind);
            }
        }
        Self(installed)
    }

    /// Whether `collection` would suggest any app.
    pub fn fill(&self, collection: Collection) -> bool {
        collection.kinds.iter().any(|kind| self.0.contains(kind))
    }
}

/// Whether a space's title says which apps belong in it.
pub fn title_asks_for_apps(title: &str) -> bool {
    !titles::kinds_asked_for(title).is_empty()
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

/// Words that name what the Start menu lists beside a program.
const NOT_PROGRAM_WORDS: &[&str] = &[
    "uninstall",
    "uninstaller",
    "documentation",
    "manual",
    "manuals",
    "readme",
    "website",
    "faq",
    "faqs",
    "changelog",
];

impl AppFacts<'_> {
    /// The kinds it is of. Names decide where a product is known by one; a
    /// browser's web apps start the browser's own program, so what an app
    /// starts says little about what it is. What a game store installed is a
    /// game whatever other product shares its name, unless it is the store's
    /// own launcher or an app the stores sell beside games.
    fn kinds(&self, lookup: &Lookup) -> Vec<AppKind> {
        if !self.is_program() {
            return Vec::new();
        }
        let kinds = lookup.kinds(self);
        let from_library = self.is_a_library_link()
            || (self.is_in_a_library_folder() && !kinds.contains(&AppKind::GameLauncher));
        if from_library && !known::is_sold_beside_games(self.name) {
            return vec![AppKind::Game];
        }
        kinds
    }

    fn is_a_library_link(&self) -> bool {
        let link = self.target.to_lowercase();
        GAME_LINKS.iter().any(|start| link.starts_with(start))
    }

    fn is_in_a_library_folder(&self) -> bool {
        let target = self.target.to_lowercase().replace('/', "\\");
        GAME_FOLDERS.iter().any(|folder| target.contains(folder))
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
        let removes = stem.starts_with("unins") || stem == "msiexec";
        let beside = self.name.split_whitespace().any(|word| {
            let is_word = |other: &&str| word.eq_ignore_ascii_case(other);
            NOT_PROGRAM_WORDS.iter().any(is_word)
        });
        !removes && !beside && !NOT_PROGRAMS.contains(&extension)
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

/// The apps of each of `kinds` that has any, by name, each app once under the
/// first of its kinds. Of twins, the first listed stays.
fn found<'a>(
    kinds: &[AppKind],
    apps: impl IntoIterator<Item = AppFacts<'a>>,
) -> Vec<(AppKind, Vec<Suggestion>)> {
    let lookup = Lookup::new();
    let mut groups: Vec<(AppKind, Vec<Suggestion>)> =
        kinds.iter().map(|&kind| (kind, Vec::new())).collect();
    for (index, app) in apps.into_iter().enumerate() {
        let kinds = app.kinds(&lookup);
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
    groups
}

/// The space the reviewed apps go to.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Destination {
    /// One named after the collection, opened where the layout puts it.
    New {
        collection: Collection,
        fit: Box<SpaceFit>,
    },
    /// One that is there already.
    Existing {
        title: String,
        /// Its place with no shortcuts, with one, and so on.
        places: Vec<Rect>,
    },
}

/// A review of installed apps: those it found, with the user's choices, over
/// the desktop with the space they would go to.
#[derive(Debug, Clone, PartialEq)]
pub struct CollectionReview {
    destination: Destination,
    groups: Vec<(AppKind, Vec<Suggestion>)>,
    pub stage: ReviewStage,
}

impl CollectionReview {
    /// Suggests every one of `apps` that `collection` gathers, for a new
    /// space, which `fit` measures.
    pub fn new<'a>(
        collection: Collection,
        apps: impl IntoIterator<Item = AppFacts<'a>>,
        stage: ReviewStage,
        fit: SpaceFit,
    ) -> Self {
        Self {
            destination: Destination::New {
                collection,
                fit: Box::new(fit),
            },
            groups: found(collection.kinds, apps),
            stage,
        }
    }

    /// Suggests the apps the title of a space asks for, to add to that space.
    /// `places` gives its place with none of them, with one, and so on up to
    /// as many as it is asked for. `stage` leaves the space out.
    pub fn for_space<'a>(
        title: &str,
        apps: impl IntoIterator<Item = AppFacts<'a>>,
        stage: ReviewStage,
        places: impl FnOnce(usize) -> Vec<Rect>,
    ) -> Self {
        let groups = found(&titles::kinds_asked_for(title), apps);
        let count = groups.iter().map(|(_, found)| found.len()).sum();
        Self {
            destination: Destination::Existing {
                title: title.to_owned(),
                places: places(count),
            },
            groups,
            stage,
        }
    }

    /// Where the space it would open goes; `None` with nothing selected, or
    /// for a space that is there already.
    pub fn placed(&self) -> Option<Placed> {
        let Destination::New { fit, .. } = &self.destination else {
            return None;
        };
        let count = self.selected().len();
        (count > 0).then(|| self.stage.place_fitted(count, fit, &self.staying()))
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
        match &self.destination {
            Destination::New { .. } if self.is_empty() => Vec::new(),
            Destination::New { collection, .. } => vec![collection.name().to_owned()],
            Destination::Existing { title, .. } => vec![title.clone()],
        }
    }

    fn home(&self) -> Option<Rect> {
        match &self.destination {
            Destination::New { .. } => None,
            Destination::Existing { places, .. } => {
                places.get(self.selected().len()).or(places.last()).copied()
            }
        }
    }

    fn new_rects(&self) -> Vec<Rect> {
        let placed = self.placed().map(|placed| placed.rect);
        placed.or(self.home()).into_iter().collect()
    }

    fn is_empty(&self) -> bool {
        !self.suggestions().any(|app| app.selected)
    }

    fn leaving(&self) -> Vec<&std::path::Path> {
        Vec::new()
    }

    fn summary(&self) -> String {
        let shortcuts = match self.selected().len() {
            0 => return "Nothing is selected".into(),
            count => counted(count, "shortcut"),
        };
        match &self.destination {
            Destination::New { .. } => format!("A new space will open with {shortcuts}"),
            Destination::Existing { .. } => format!("The space will get {shortcuts}"),
        }
    }
}

#[cfg(test)]
mod tests;
