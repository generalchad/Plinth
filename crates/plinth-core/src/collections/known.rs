//! The apps known by name, id, or program, in one table per kind.
//!
//! A name is lowercase and stands for that whole name; a `*` after it also
//! allows more words, so `blender*` is "Blender 4.2" and "Blender (LTS)" but
//! never "Blenderman". A name a common word could also be has no `*`, so
//! "Signal" is listed and "Signal Generator" is not. Versions and editions
//! need no `*`: a name is also looked up without them. Windows translates its
//! own apps' names, so those are listed by id.

use std::collections::HashMap;

use super::AppFacts;
use crate::wildcard;

mod create;
mod develop;
mod games;
mod internet;
mod life;
mod media;
mod system;
mod work;

/// What the apps of one kind are known by.
struct Known {
    /// The kind's name, for a menu, a space's title, and a review's heading.
    heading: &'static str,
    /// Names separated by semicolons, in order.
    names: &'static str,
    /// Lowercase ids, with `*` as in a file filter.
    ids: &'static [&'static str],
    /// File names of programs that are only ever this app.
    programs: &'static [&'static str],
}

/// Declares the kinds and the table behind each.
macro_rules! kinds {
    ($($kind:ident => $table:path,)*) => {
        /// A kind of app. One app may be of several.
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub(super) enum AppKind {
            $($kind,)*
        }

        impl AppKind {
            pub(super) const ALL: &'static [Self] = &[$(Self::$kind,)*];

            const fn known(self) -> &'static Known {
                match self {
                    $(Self::$kind => &$table,)*
                }
            }
        }
    };
}

kinds! {
    Game => games::GAME,
    GameLauncher => games::GAME_LAUNCHER,
    Emulator => games::EMULATOR,
    GameTool => games::GAME_TOOL,
    GameStreaming => games::GAME_STREAMING,
    Vr => games::VR,
    Office => work::OFFICE,
    Notes => work::NOTES,
    Tasks => work::TASKS,
    Calendar => work::CALENDAR,
    Pdf => work::PDF,
    Diagram => work::DIAGRAM,
    Writing => work::WRITING,
    Business => work::BUSINESS,
    Focus => work::FOCUS,
    Dictation => work::DICTATION,
    Printing => work::PRINTING,
    Browser => internet::BROWSER,
    Email => internet::EMAIL,
    Chat => internet::CHAT,
    Meeting => internet::MEETING,
    Social => internet::SOCIAL,
    News => internet::NEWS,
    Ai => internet::AI,
    CloudStorage => internet::CLOUD_STORAGE,
    Download => internet::DOWNLOAD,
    Shopping => internet::SHOPPING,
    Travel => internet::TRAVEL,
    Vpn => internet::VPN,
    Remote => internet::REMOTE,
    FileTransfer => internet::FILE_TRANSFER,
    Photo => create::PHOTO,
    Draw => create::DRAW,
    Design => create::DESIGN,
    Modeling => create::MODELING,
    Cad => create::CAD,
    VideoEditing => create::VIDEO_EDITING,
    MusicMaking => create::MUSIC_MAKING,
    Dj => create::DJ,
    Recording => create::RECORDING,
    Screenshot => create::SCREENSHOT,
    Font => create::FONT,
    Music => media::MUSIC,
    Streaming => media::STREAMING,
    Player => media::PLAYER,
    Podcast => media::PODCAST,
    Book => media::BOOK,
    Photos => media::PHOTOS,
    Converter => media::CONVERTER,
    MediaServer => media::MEDIA_SERVER,
    Code => develop::CODE,
    Terminal => develop::TERMINAL,
    Git => develop::GIT,
    Database => develop::DATABASE,
    Web => develop::WEB,
    Container => develop::CONTAINER,
    GameDev => develop::GAME_DEV,
    Mobile => develop::MOBILE,
    Data => develop::DATA,
    Electronics => develop::ELECTRONICS,
    Debugging => develop::DEBUGGING,
    Files => system::FILES,
    Security => system::SECURITY,
    Passwords => system::PASSWORDS,
    Backup => system::BACKUP,
    Cleanup => system::CLEANUP,
    Hardware => system::HARDWARE,
    Drivers => system::DRIVERS,
    Devices => system::DEVICES,
    Desktop => system::DESKTOP,
    Launcher => system::LAUNCHER,
    Automation => system::AUTOMATION,
    Boot => system::BOOT,
    Network => system::NETWORK,
    Windows => system::WINDOWS,
    Accessibility => system::ACCESSIBILITY,
    Phone => system::PHONE,
    Education => life::EDUCATION,
    Language => life::LANGUAGE,
    Research => life::RESEARCH,
    Science => life::SCIENCE,
    Space => life::SPACE,
    Gis => life::GIS,
    Money => life::MONEY,
    Investing => life::INVESTING,
    Health => life::HEALTH,
    Home => life::HOME,
    Family => life::FAMILY,
    Faith => life::FAITH,
    Radio => life::RADIO,
}

impl AppKind {
    /// The kind's name, for a menu, a space's title, and a review's heading.
    pub(super) const fn heading(self) -> &'static str {
        self.known().heading
    }
}

/// Every table, arranged to look an app up in all of them at once.
pub(super) struct Lookup {
    /// The kinds a whole name stands for.
    exact: HashMap<&'static str, Vec<AppKind>>,
    /// The kinds of the names that begin with these words.
    starts: HashMap<&'static str, Vec<AppKind>>,
}

impl Lookup {
    pub(super) fn new() -> Self {
        let mut lookup = Self {
            exact: HashMap::new(),
            starts: HashMap::new(),
        };
        for &kind in AppKind::ALL {
            for name in listed(kind.known().names) {
                let (names, name) = match name.strip_suffix('*') {
                    Some(start) => (&mut lookup.starts, start),
                    None => (&mut lookup.exact, name),
                };
                names.entry(name).or_default().push(kind);
            }
        }
        lookup
    }

    /// The kinds the tables list `app` under, in their order.
    pub(super) fn kinds(&self, app: &AppFacts<'_>) -> Vec<AppKind> {
        let name = plain_name(app.name);
        let id = app.id.to_lowercase();
        let target = app.target.to_lowercase();
        let program = target.rsplit(['\\', '/']).next().unwrap_or_default();
        let program = (!is_side_entry(&name)).then_some(program);

        let whole = [name.as_str(), without_edition(&name)];
        let by_name = whole.iter().filter_map(|name| self.exact.get(name));
        let by_start = beginnings(&name).filter_map(|start| self.starts.get(start));
        let by_name: Vec<AppKind> = by_name.chain(by_start).flatten().copied().collect();
        let is_known = |kind: &AppKind| {
            let known = kind.known();
            by_name.contains(kind)
                || known.ids.iter().any(|known| wildcard::matches(known, &id))
                || program.is_some_and(|program| known.programs.contains(&program))
        };
        AppKind::ALL.iter().copied().filter(is_known).collect()
    }
}

/// Whether `name` is an app that is not a game, though game stores sell it.
pub(super) fn is_sold_beside_games(name: &str) -> bool {
    let name = plain_name(name);
    listed(games::SOLD_BESIDE_GAMES).any(|sold| match sold.strip_suffix('*') {
        Some(start) => beginnings(&name).any(|beginning| beginning == start),
        None => sold == name || sold == without_edition(&name),
    })
}

pub(super) fn listed(names: &'static str) -> impl Iterator<Item = &'static str> {
    names.split(';').map(str::trim)
}

/// `name` in lowercase, without trademark signs and doubled spaces.
fn plain_name(name: &str) -> String {
    let name = name.replace(['\u{AE}', '\u{2122}', '\u{A9}'], "");
    let words: Vec<&str> = name.split_whitespace().collect();
    words.join(" ").to_lowercase()
}

/// `name` up to the end of each of its words, and all of it.
fn beginnings(name: &str) -> impl Iterator<Item = &str> {
    name.char_indices()
        .filter(|(_, letter)| !letter.is_alphanumeric())
        .map(|(end, _)| &name[..end])
        .chain([name])
}

/// The plain `name` without the version, processor, and edition at its end:
/// "krita (x64) 5.2.9" is "krita". Never empties a name.
fn without_edition(name: &str) -> &str {
    let mut name = name;
    while let Some((rest, last)) = split_last_part(name) {
        if rest.is_empty() || !is_edition(last) {
            break;
        }
        name = rest;
    }
    name
}

/// Splits off the last word, or the last remark in parentheses.
fn split_last_part(name: &str) -> Option<(&str, &str)> {
    let at = if name.ends_with(')') {
        name.rfind(" (")?
    } else {
        name.rfind(' ')?
    };
    Some((name[..at].trim_end(), &name[at + 1..]))
}

fn is_edition(part: &str) -> bool {
    const EDITIONS: &[&str] = &[
        "-", "x64", "x86", "arm64", "64-bit", "32-bit", "64bit", "32bit", "64", "32", "bit",
        "beta", "preview", "nightly", "canary", "portable", "user", "current", "version",
    ];
    if let Some(remark) = part.strip_prefix('(') {
        let mut words = remark.trim_end_matches(')').split([' ', ',']);
        return words.all(|word| word.is_empty() || is_edition(word));
    }
    let number = part.strip_prefix('v').unwrap_or(part);
    // "1.5a" is a version, but the "3d" of "Element 3D" is not.
    let number = match number.strip_suffix(|last: char| last.is_ascii_lowercase()) {
        Some(before) if before.contains('.') => before,
        _ => number,
    };
    let is_version = number.starts_with(|first: char| first.is_ascii_digit())
        && number
            .chars()
            .all(|letter| letter.is_ascii_digit() || letter == '.');
    is_version || EDITIONS.contains(&part)
}

/// Whether the entry starts a known program for something on the side.
fn is_side_entry(plain_name: &str) -> bool {
    ["safe mode", "sticky notes", "send to", "reset "]
        .iter()
        .any(|side| plain_name.contains(side))
}

#[cfg(test)]
mod tests;
