//! "New collection" (ROADMAP F-107, D58): finds the installed apps of a kind
//! in the Start menu's list and the user's Steam libraries, shows them in the
//! review window, and opens a space with a shortcut to each one the user kept.
//! The apps themselves are never touched.

use plinth_config::NewSpaceIcon;
use plinth_core::collections::{AppFacts, Collection, CollectionReview, InstalledKinds};
use plinth_core::geometry::Point;
use plinth_core::review::{Review, counted};
use plinth_core::{Command, SpaceId};
use plinth_platform::{
    CustomShortcut, Icon, InstalledApp, ReviewText, ShortcutTarget, SteamGame, Ui, steam_games,
};

use super::App;
use super::desktop_lock::LockedAt;
use super::files::ShortcutSource;
use super::menus::new_space_command;

/// An installed app, by where Plinth found it.
enum FoundApp<'a> {
    StartMenu(&'a InstalledApp),
    Steam(&'a SteamGame),
}

impl FoundApp<'_> {
    fn facts(&self) -> AppFacts<'_> {
        match self {
            Self::StartMenu(app) => AppFacts {
                name: &app.item.name,
                id: &app.id,
                target: &app.target,
            },
            Self::Steam(game) => AppFacts {
                name: &game.name,
                id: "",
                target: &game.link,
            },
        }
    }

    fn icon(&self) -> Option<Icon> {
        match self {
            Self::StartMenu(app) => app.icon.clone(),
            Self::Steam(game) => game.icon(),
        }
    }

    fn source(&self) -> ShortcutSource {
        match self {
            Self::StartMenu(app) => ShortcutSource::Shell(app.item.clone()),
            Self::Steam(game) => ShortcutSource::Custom(CustomShortcut {
                target: ShortcutTarget::Url(game.link.clone()),
                arguments: String::new(),
                name: game.name.clone(),
                icon_file: game.icon_file.clone(),
            }),
        }
    }
}

/// The kinds the installed apps are of, or `None` while they are not listed
/// yet: a menu asks, and does not wait for them.
pub(super) fn installed_kinds(ui: &Ui) -> Option<InstalledKinds> {
    let listed = ui.known_apps()?;
    let games = steam_games();
    let apps = found_apps(&listed, &games);
    Some(InstalledKinds::of(apps.iter().map(FoundApp::facts)))
}

/// The Start menu's entry comes first, so it stands for a game both list.
fn found_apps<'a>(listed: &'a [InstalledApp], games: &'a [SteamGame]) -> Vec<FoundApp<'a>> {
    let listed = listed.iter().map(FoundApp::StartMenu);
    listed.chain(games.iter().map(FoundApp::Steam)).collect()
}

impl App {
    /// Suggests the installed apps of `collection` and opens a space with
    /// the ones the user confirms, on the monitor at `at`.
    pub(super) fn new_collection(&mut self, ui: &mut Ui, collection: Collection, at: Point) {
        if self.lock_refuses(ui, LockedAt::Anywhere) {
            return;
        }
        let listed = ui.installed_apps();
        let games = steam_games().into_iter();
        let games: Vec<SteamGame> = games.filter_map(SteamGame::if_present).collect();
        let apps = found_apps(&listed, &games);
        let review = CollectionReview::new(
            collection,
            apps.iter().map(FoundApp::facts),
            self.review_stage(at),
        );
        let title = format!("New collection: {}", collection.name());
        if review.found_nothing() {
            ui.prefetch_apps();
            ui.alert(&title, NOTHING_FOUND);
            return;
        }
        let icons: Vec<Option<Icon>> = review
            .row_apps()
            .into_iter()
            .map(|app| apps[app?].icon())
            .collect();
        let text = ReviewText {
            title: &title,
            intro: INTRO,
            icons: &icons,
        };
        let review = ui.review(text, review);
        // An app installed since the last listing shows up the next time.
        ui.prefetch_apps();
        let Some(review) = review else {
            return;
        };
        // The window pumps messages, so the lock may have come on meanwhile.
        if self.lock_refuses(ui, LockedAt::Anywhere) {
            return;
        }
        let selected = review.selected();
        let sources = selected.iter().map(|&app| apps[app].source()).collect();
        let Some((_, made)) = self.open_collection(&review, sources) else {
            ui.alert(&title, "Plinth could not open the new space.");
            return;
        };
        if self.committed_window().new_space_icon == NewSpaceIcon::Automatic {
            self.need_icon_set(ui, plinth_config::default_set());
        }
        if !self.spaces_visible() {
            self.set_visible(ui, true);
        }
        self.sync_windows(ui);
        self.sync_watches(ui);
        self.refresh_tray(ui);
        self.save(ui);
        self.refresh_settings(ui);
        if made < selected.len() {
            let missing = counted(selected.len() - made, "shortcut");
            ui.alert(&title, &format!("Plinth could not create {missing}."));
        }
    }

    /// Opens the space where the review showed it and fills it with shortcuts
    /// to `sources`, as one undo entry. Returns its id and how many
    /// shortcuts it holds.
    fn open_collection(
        &mut self,
        review: &CollectionReview,
        sources: Vec<ShortcutSource>,
    ) -> Option<(SpaceId, usize)> {
        let title = review.titles().pop()?;
        let rect = review.new_rects().pop()?;
        let near = rect.center();
        let id = self.config.desktop.next_space_id();
        let command = new_space_command(self.committed_window(), rect.origin(), rect.size(), title);
        self.undo.begin("New collection");
        let opened = self.dispatch(command, near).is_applied();
        let made = if opened {
            self.dispatch(Command::KeepSize { id }, near);
            self.create_shortcuts(id, near, sources).unwrap_or(0)
        } else {
            0
        };
        self.finish_undo();
        opened.then_some((id, made))
    }
}

const INTRO: &str = "Choose the apps for the new space, and a layout for it. Nothing changes \
                     until you choose Apply. The space holds shortcuts, so your apps stay \
                     where they are.";
const NOTHING_FOUND: &str = "Plinth found no installed apps of this kind.\n\nTo pick apps \
                             yourself, create a space, right-click it, and choose New shortcut, \
                             then From installed apps.";

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use crate::app::undo::StepOutcome;
    use plinth_config::{Config, ConfigStore};
    use plinth_core::collections::COLLECTIONS;
    use plinth_core::geometry::Rect;
    use plinth_core::review::{DesktopScene, ReviewStage};

    use super::*;

    struct Scratch(PathBuf);

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn games() -> Collection {
        let games = COLLECTIONS[0].single().next().unwrap();
        assert_eq!(games.name(), "Games");
        games
    }

    fn game(name: &str) -> AppFacts<'_> {
        AppFacts {
            name,
            id: "",
            target: "steam://rungameid/1",
        }
    }

    fn shortcut(name: &str) -> ShortcutSource {
        let game = SteamGame {
            name: name.to_owned(),
            link: "steam://rungameid/1".into(),
            icon_file: None,
            folder: None,
        };
        FoundApp::Steam(&game).source()
    }

    #[test]
    fn a_collection_opens_one_space_of_shortcuts_and_undoes_in_one_step() {
        let root = std::env::temp_dir().join(format!("plinth-collection-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let scratch = Scratch(root);
        let store = ConfigStore::with_path(scratch.0.join("plinth.toml"));
        let mut app = App::new(Config::new(), store, false);
        let work = Rect::new(0, 0, 1536, 816);
        let stage = ReviewStage {
            scene: DesktopScene {
                monitors: vec![work],
                work,
                scale: 1.0,
                ..DesktopScene::default()
            },
            ..ReviewStage::default()
        };
        let names = ["Alpine", "Zebra Racer"];
        let review = CollectionReview::new(games(), names.map(game), stage);
        let sources = names.map(shortcut).to_vec();
        let (id, made) = app.open_collection(&review, sources).unwrap();

        assert_eq!(made, 2);
        let space = app.config.desktop.space(id).unwrap();
        assert_eq!(space.title(), "Games");
        assert_eq!(space.rect(), review.new_rects()[0]);
        let paths: Vec<PathBuf> = space.items().iter().map(|item| item.path.clone()).collect();
        assert_eq!(paths.len(), 2);
        assert!(paths.iter().all(|path| path.exists()));
        assert_eq!(app.undo.undo_label(), Some("New collection"));

        assert!(matches!(app.apply_undo(), StepOutcome::Applied { .. }));
        assert!(app.config.desktop.spaces().is_empty());
        assert!(paths.iter().all(|path| !path.exists()));
        assert_eq!(app.undo.undo_label(), None);
    }

    #[test]
    fn nothing_opens_when_nothing_is_selected() {
        let store = ConfigStore::with_path("C:/nowhere/plinth.toml");
        let mut app = App::new(Config::new(), store, false);
        let mut review = CollectionReview::new(games(), [game("Alpine")], ReviewStage::default());
        review.set_checked(0, false);
        assert!(app.open_collection(&review, Vec::new()).is_none());
        assert!(app.config.desktop.spaces().is_empty());
    }
}
