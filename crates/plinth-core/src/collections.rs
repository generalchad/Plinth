//! Collections (ROADMAP D58): spaces filled with the installed apps of a
//! kind or several, such as games or web browsers, and the apps a space's own
//! title asks for (D60). Core knows which app is of which kind; the caller
//! lists the installed apps and makes the shortcuts. The user's own folders
//! are offered beside them, as lenses (D62).

mod folders;
mod known;
mod review;
mod titles;

pub use folders::{FolderFacts, StandardFolder};
use known::{AppKind, Lookup};
pub use review::{CollectionReview, OfferedView, SuggestionReview};

use crate::view::ViewMode;

/// What Windows says about an installed app.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AppFacts<'a> {
    pub name: &'a str,
    /// Its application id: a path, a package's id, or whatever it registered.
    pub id: &'a str,
    /// The path or link it starts, empty when Windows gives none.
    pub target: &'a str,
}

/// A ready-made kind of space the user picks in the review window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Collection {
    /// The title of the space it makes.
    name: &'static str,
    /// The kinds it gathers, in the order the review and the space list them.
    kinds: &'static [AppKind],
}

/// Collections of one theme, which are listed together.
#[derive(Debug, Clone, Copy)]
struct CollectionGroup {
    name: &'static str,
    /// The view their spaces open in unless the user picks another.
    view: ViewMode,
    /// Collections that gather several kinds.
    broad: &'static [Collection],
    /// Kinds that are each a collection of their own.
    kinds: &'static [AppKind],
}

impl CollectionGroup {
    /// Its collections, the broad ones first and then those of one kind.
    fn collections(&self) -> impl Iterator<Item = Collection> + use<> {
        let single = self.kinds.iter().map(|kind| Collection {
            name: kind.heading(),
            kinds: std::slice::from_ref(kind),
        });
        self.broad.iter().copied().chain(single)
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

/// Every collection, in the order they are listed.
const COLLECTIONS: &[CollectionGroup] = {
    use AppKind::*;
    const fn broad(name: &'static str, kinds: &'static [AppKind]) -> Collection {
        Collection { name, kinds }
    }
    &[
        CollectionGroup {
            name: "Games",
            view: ViewMode::List,
            broad: &[broad("Gaming", GAMING)],
            kinds: &[Game, GameLauncher, Emulator, GameTool, GameStreaming, Vr],
        },
        CollectionGroup {
            name: "Work and office",
            view: ViewMode::Icons,
            broad: &[broad("Productivity", PRODUCTIVITY)],
            kinds: &[
                Office, Notes, Tasks, Calendar, Pdf, Diagram, Writing, Business, Focus, Dictation,
                Printing,
            ],
        },
        CollectionGroup {
            name: "Internet and communication",
            view: ViewMode::Icons,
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
            view: ViewMode::Icons,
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
            view: ViewMode::Icons,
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
            view: ViewMode::Icons,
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
            view: ViewMode::Icons,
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
            view: ViewMode::Icons,
            broad: &[broad("Study", STUDY), broad("Finance", FINANCE)],
            kinds: &[
                Education, Language, Research, Science, Space, Gis, Money, Investing, Health, Home,
                Family, Faith, Radio,
            ],
        },
    ]
};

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
            Some((store, _)) if store.eq_ignore_ascii_case("steam") => return "Steam".to_owned(),
            Some((store, _)) if store.eq_ignore_ascii_case("com.epicgames.launcher") => {
                return "Epic Games".to_owned();
            }
            Some((store, _)) if store.eq_ignore_ascii_case("goggalaxy") => return "GOG".to_owned(),
            _ => {}
        }
        let path = self.target.to_lowercase().replace('/', "\\");
        if path.contains(r"\gog games\") || path.contains(r"\gog galaxy\games\") {
            return "GOG".to_owned();
        }
        self.target.to_owned()
    }
}

#[cfg(test)]
mod tests;
