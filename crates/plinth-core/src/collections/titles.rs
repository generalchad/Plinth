//! The kinds of app a space's title asks for (ROADMAP D60).
//!
//! A title that is a collection's name asks for what that collection gathers.
//! In any other, each word or phrase below asks for its kinds, and the rest
//! of the title is passed over: "Old games" is about games. Left out are words
//! people also give to spaces that hold something else, such as "Apps",
//! "Files", "Projects", "Downloads", and "Space".

use super::known::{AppKind, listed};
use super::{
    COLLECTIONS, CREATIVITY, DEVELOPER_TOOLS, ENTERTAINMENT, FINANCE, GAMING, MESSAGES,
    PRODUCTIVITY, SECURITY, STUDY, UTILITIES,
};
use crate::icon_match::{ing_stems, singular, split_words};

/// The most words in one phrase below.
const LONGEST: usize = 2;

/// Lowercase words and phrases, separated by semicolons, and the kinds they
/// ask for. The last word of each is in the singular and without "-ing",
/// unless that would be another word: a title's own is tried both ways.
const WORDS: &[(&str, &[AppKind])] = {
    use AppKind::*;
    &[
        // Games.
        ("game; play", &[Game]),
        ("gaming; gamer", GAMING),
        ("launcher", &[GameLauncher, Launcher]),
        ("emulator; emulation; retro", &[Emulator]),
        ("mod", &[GameTool]),
        ("vr", &[Vr]),
        // Work and office.
        (
            "work; job",
            &[Office, Email, Chat, Meeting, Calendar, Notes, Tasks],
        ),
        (
            "office; document; doc; spreadsheet; presentation",
            &[Office],
        ),
        ("productive; productivity", PRODUCTIVITY),
        ("note", &[Notes]),
        ("task; todo; to do", &[Tasks]),
        ("plan; planner", &[Tasks, Calendar]),
        ("calendar; schedule", &[Calendar]),
        ("pdf", &[Pdf]),
        ("diagram; whiteboard", &[Diagram]),
        ("write; writer", &[Writing]),
        ("business; accounting", &[Business, Office]),
        ("focus", &[Focus]),
        ("dictation; transcription", &[Dictation]),
        ("print; printer; scan; scanner", &[Printing]),
        // Internet and communication.
        ("web; browser; browse", &[Browser]),
        ("internet", &[Browser, Email, Chat]),
        ("email; mail", &[Email]),
        ("chat; message; messenger", &[Chat]),
        ("communication", MESSAGES),
        ("call; video call; meeting; meet", &[Meeting]),
        ("social media", &[Social]),
        ("social", &[Social, Chat]),
        ("news", &[News]),
        ("ai", &[Ai]),
        ("cloud", &[CloudStorage]),
        ("torrent", &[Download]),
        ("shop; food", &[Shopping]),
        ("travel; trip; weather", &[Travel]),
        ("map", &[Travel, Gis]),
        ("vpn", &[Vpn]),
        ("remote", &[Remote]),
        ("ftp; ssh", &[FileTransfer]),
        // Creating.
        ("photo; photography; picture; image", &[Photo, Photos]),
        ("draw; paint", &[Draw]),
        ("art; artwork", &[Draw, Photo, Design]),
        ("design; designer; graphic", &[Design, Photo, Draw]),
        ("creative; creativity", CREATIVITY),
        ("3d; animation", &[Modeling]),
        ("cad; 3d print", &[Cad]),
        ("video", &[VideoEditing, Player]),
        ("video edit; video editor", &[VideoEditing]),
        ("music production; music maker", &[MusicMaking]),
        ("dj", &[Dj]),
        ("record", &[Recording]),
        ("stream", &[Streaming, Recording]),
        ("screenshot", &[Screenshot]),
        ("font", &[Font]),
        // Music, video, and reading.
        ("music; song", &[Music]),
        ("audio", &[Music, MusicMaking]),
        ("media", &[Music, Streaming, Player, Podcast, Photos]),
        ("movie; film; tv", &[Streaming, Player]),
        ("entertainment; fun", ENTERTAINMENT),
        ("podcast; audiobook", &[Podcast]),
        ("radio", &[Podcast, Radio]),
        ("book; comic; read", &[Book]),
        // Development.
        ("dev; developer; development; software", DEVELOPER_TOOLS),
        (
            "code; coder; programming; programmer",
            &[Code, Terminal, Git],
        ),
        ("web dev; web development; web developer", &[Code, Web, Git]),
        ("terminal; shell", &[Terminal]),
        ("git; github", &[Git]),
        ("database; sql", &[Database]),
        ("api", &[Web]),
        ("container; vm; virtual machine", &[Container]),
        ("game dev; game development", &[GameDev, Code]),
        ("data science", &[Data]),
        ("electronic", &[Electronics]),
        ("debug", &[Debugging]),
        // System and tools.
        ("tool; utility; system", UTILITIES),
        ("security; privacy", SECURITY),
        ("password", &[Passwords]),
        ("backup", &[Backup]),
        ("cleanup", &[Cleanup]),
        ("hardware; benchmark", &[Hardware]),
        ("driver", &[Drivers]),
        ("customization", &[Desktop]),
        ("automation", &[Automation]),
        ("network", &[Network]),
        ("admin", &[Windows, Network, Remote, Terminal]),
        ("accessibility", &[Accessibility]),
        ("phone", &[Phone]),
        // Learning and life.
        (
            "school; student; university; college; class; homework",
            &[Education, Office, Notes, Research, Language],
        ),
        ("study", STUDY),
        ("learn; education", &[Education, Language]),
        ("language", &[Language]),
        ("research", &[Research]),
        ("science", &[Science]),
        ("engineering; engineer", &[Science, Cad, Electronics]),
        ("astronomy", &[Space]),
        ("gis", &[Gis]),
        ("money; budget; bank; tax", &[Money]),
        ("finance; financial", FINANCE),
        (
            "invest; investment; investor; crypto; stock; trade",
            &[Investing],
        ),
        ("health; fitness; workout; exercise", &[Health]),
        ("smart home", &[Home]),
        ("genealogy; family tree", &[Family]),
        ("faith; church; bible; prayer", &[Faith]),
    ]
};

/// The kinds `title` asks for, each once, in the order its words ask.
pub(super) fn kinds_asked_for(title: &str) -> Vec<AppKind> {
    let words = split_words(title);
    if let Some(kinds) = collection_called(&words) {
        return kinds;
    }
    let mut asked = Vec::new();
    let mut rest = &words[..];
    while !rest.is_empty() {
        // The longest phrase first: "web dev" is not about browsers.
        let phrase = (1..=LONGEST.min(rest.len()))
            .rev()
            .find_map(|count| Some((count, kinds_of_phrase(&rest[..count])?)));
        let (used, kinds) = phrase.unwrap_or((1, &[]));
        for kind in kinds {
            if !asked.contains(kind) {
                asked.push(*kind);
            }
        }
        rest = &rest[used..];
    }
    asked
}

/// The kinds of the collection whose name is `words`.
fn collection_called(words: &[String]) -> Option<Vec<AppKind>> {
    COLLECTIONS
        .iter()
        .flat_map(|group| group.broad.iter().copied().chain(group.single()))
        .find(|collection| split_words(collection.name()) == words)
        .map(|collection| collection.kinds.to_vec())
}

fn kinds_of_phrase(words: &[String]) -> Option<&'static [AppKind]> {
    let (last, before) = words.split_last()?;
    let forms = std::iter::once(last.clone())
        .chain(singular(last))
        .chain(ing_stems(last));
    forms.into_iter().find_map(|form| {
        let phrase = [before, &[form]].concat().join(" ");
        WORDS
            .iter()
            .find(|(names, _)| listed(names).any(|name| name == phrase))
            .map(|(_, kinds)| *kinds)
    })
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use AppKind::*;

    use super::*;

    #[test]
    fn a_title_asks_for_the_kinds_its_words_name() {
        for (title, kinds) in [
            ("Games", &[Game][..]),
            ("my old GAMES!", &[Game]),
            ("Gaming", GAMING),
            ("Music & games", &[Music, Game]),
            ("Browsing", &[Browser]),
            ("Coding", &[Code, Terminal, Git]),
            ("Photo editing", &[Photo]),
            ("Photos 2026", &[Photo, Photos]),
            ("Web dev", &[Code, Web, Git]),
            ("Web", &[Browser]),
            ("Video calls", &[Meeting]),
            ("3D printing", &[Cad]),
            ("My utilities", UTILITIES),
            ("Space and astronomy", &[Space]),
            // Asked for twice, listed once.
            ("Pictures and art", &[Photo, Photos, Draw, Design]),
        ] {
            assert_eq!(kinds_asked_for(title), kinds, "{title}");
        }
    }

    #[test]
    fn a_title_that_could_hold_anything_asks_for_nothing() {
        for title in [
            "",
            "New space",
            "Space",
            "Apps",
            "Programs",
            "Files",
            "Projects",
            "Downloads",
            "Data",
            "Home",
            "Desktop",
            "Misc",
            "Gamelan",
            "日本語",
        ] {
            assert_eq!(kinds_asked_for(title), [], "{title}");
        }
    }

    #[test]
    fn every_collections_name_asks_for_what_it_gathers() {
        for group in COLLECTIONS {
            for collection in group.broad.iter().copied().chain(group.single()) {
                assert_eq!(
                    kinds_asked_for(collection.name()),
                    collection.kinds,
                    "{}",
                    collection.name()
                );
            }
        }
    }

    #[test]
    fn every_phrase_is_listed_once_and_can_be_reached() {
        let mut seen = HashSet::new();
        for (names, kinds) in WORDS {
            for name in listed(names) {
                assert!(seen.insert(name), "{name} is listed twice");
                let words = split_words(name);
                assert_eq!(words.join(" "), name, "{name} is not plain words");
                assert!(words.len() <= LONGEST, "{name} is longer than LONGEST");
                assert_eq!(kinds_of_phrase(&words), Some(*kinds), "{name}");
            }
        }
    }
}
