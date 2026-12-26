//! "New collection" (ROADMAP F-107, D58): finds the installed apps of a kind
//! in the Start menu's list and the user's Steam libraries, shows them in the
//! review window, and opens a space with a shortcut to each one the user kept.
//! The apps themselves are never touched. App suggestions (F-108, D60) do the
//! same for a new space once its title says what it is for.

use std::collections::HashSet;
use std::sync::Arc;

use plinth_config::NewSpaceIcon;
use plinth_core::collections::{
    AppFacts, Collection, CollectionReview, InstalledKinds, title_asks_for_apps,
};
use plinth_core::geometry::{Point, Rect};
use plinth_core::review::{Placed, Review, SpaceFit, counted};
use plinth_core::{Command, ItemFacts, Space, SpaceId};
use plinth_platform::{
    CustomShortcut, Icon, InstalledApp, ReviewText, ShortcutTarget, SteamGame, Ui, monitor_dpi_at,
    scale_for, steam_games, work_area_at,
};

use super::App;
use super::Timer;
use super::desktop_lock::LockedAt;
use super::drag::Drag;
use super::files::ShortcutSource;
use super::menus::new_space_command;

/// How long after a space is made or named its apps are suggested, so the
/// window does not open in the middle of the click or key that did it.
const SUGGEST_DELAY_MS: u32 = 250;

/// How long after the last change in the Start menu's folders the installed
/// apps are listed again. An installer makes its shortcuts one by one, and
/// Windows may take a moment to add each to its own list of apps.
const LIST_APPS_DELAY_MS: u32 = 5_000;

/// The new spaces that may still have apps suggested. Session-only.
#[derive(Debug, Default)]
pub(super) struct AppSuggestions {
    /// The spaces New space made that have had none yet.
    fresh: HashSet<SpaceId>,
    /// The one to suggest apps for when `Timer::AppSuggestions` fires.
    due: Option<SpaceId>,
}

impl AppSuggestions {
    /// Notes a space New space made.
    pub(super) fn space_made(&mut self, id: SpaceId) {
        self.fresh.insert(id);
    }
}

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

/// The installed apps, listed for a review.
struct Installed {
    listed: Arc<Vec<InstalledApp>>,
    games: Vec<SteamGame>,
}

impl Installed {
    fn list(ui: &mut Ui) -> Self {
        let games = steam_games().into_iter();
        Self {
            listed: ui.installed_apps(),
            games: games.filter_map(SteamGame::if_present).collect(),
        }
    }

    fn apps(&self) -> Vec<FoundApp<'_>> {
        found_apps(&self.listed, &self.games)
    }
}

/// Shows `review` of `apps`, each with its icon. Returns it as the user left
/// it with what the kept shortcuts are made from, or `None` when they cancel.
fn choose_apps(
    ui: &mut Ui,
    (title, intro): (&str, &str),
    review: CollectionReview,
    apps: &[FoundApp<'_>],
) -> Option<(CollectionReview, Vec<ShortcutSource>)> {
    let icons: Vec<Option<Icon>> = review
        .row_apps()
        .into_iter()
        .map(|app| apps[app?].icon())
        .collect();
    let text = ReviewText {
        title,
        intro,
        icons: &icons,
    };
    let review = ui.review(text, review);
    // A Store app installed since the last listing shows up the next time.
    ui.prefetch_apps();
    let review = review?;
    let selected = review.selected();
    let sources = selected.iter().map(|&app| apps[app].source()).collect();
    Some((review, sources))
}

/// Says that only `made` of the `chosen` shortcuts were created, if so.
fn report_missing(ui: &mut Ui, title: &str, chosen: usize, made: usize) {
    if made < chosen {
        let missing = counted(chosen - made, "shortcut");
        ui.alert(title, &format!("Plinth could not create {missing}."));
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
    /// Arms a new listing of the installed apps, putting off one already due.
    pub(super) fn on_start_menu_change(ui: &mut Ui) {
        Self::set_timer(ui, Timer::AppList, LIST_APPS_DELAY_MS);
    }

    /// Lists the installed apps again, so one just installed is offered and
    /// one just removed is not.
    pub(super) fn list_apps_again(ui: &mut Ui) {
        Self::clear_timer(ui, Timer::AppList);
        ui.prefetch_apps();
    }

    /// Suggests the installed apps of `collection` and opens a space with
    /// the ones the user confirms, on the monitor at `at`.
    pub(super) fn new_collection(&mut self, ui: &mut Ui, collection: Collection, at: Point) {
        if self.lock_refuses(ui, LockedAt::Anywhere) {
            return;
        }
        let title = format!("New collection: {}", collection.name());
        let Some(fit) = self.collection_fit(at) else {
            ui.alert(&title, NOT_OPENED);
            return;
        };
        let installed = Installed::list(ui);
        let apps = installed.apps();
        let review = CollectionReview::new(
            collection,
            apps.iter().map(FoundApp::facts),
            self.review_stage(at, None),
            fit,
        );
        if review.found_nothing() {
            ui.prefetch_apps();
            ui.alert(&title, NOTHING_FOUND);
            return;
        }
        let Some((review, sources)) = choose_apps(ui, (&title, INTRO), review, &apps) else {
            return;
        };
        // The window pumps messages, so the lock may have come on meanwhile.
        if self.lock_refuses(ui, LockedAt::Anywhere) {
            return;
        }
        let chosen = sources.len();
        let Some((_, made)) = self.open_collection(&review, sources) else {
            ui.alert(&title, NOT_OPENED);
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
        report_missing(ui, &title, chosen, made);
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
        let placed = review.placed()?;
        let rect = placed.rect;
        let near = rect.center();
        let id = self.config.desktop.next_space_id();
        let command = new_space_command(self.committed_window(), rect.origin(), rect.size(), title);
        self.undo.begin("New collection");
        let opened = self.dispatch(command, near).is_applied();
        let made = if opened {
            self.dispatch(Command::KeepSize { id }, near);
            let made = self.create_shortcuts(id, near, sources).unwrap_or(0);
            self.settle_collection(id, placed);
            made
        } else {
            0
        };
        self.finish_undo();
        opened.then_some((id, made))
    }

    /// Lays a filled space out for the monitor it opens on, which it has no
    /// window on yet, and lets it size itself from now on if it may.
    fn settle_collection(&mut self, id: SpaceId, placed: Placed) {
        let near = placed.rect.center();
        let dpi = scale_for(monitor_dpi_at(near));
        let (layout, bounds) = (self.layout_at(id, dpi), work_area_at(near));
        let fits = placed.sizes_itself && {
            self.sync_grouping(id);
            let space = self.config.desktop.space(id);
            let fit = Command::FitToContents {
                id,
                metrics: self.view_metrics_at(id, dpi),
                grouping: space.and_then(|space| self.shown_grouping(space)),
            };
            let desktop = &mut self.config.desktop;
            desktop.apply_with_layout(fit, layout, bounds).is_applied()
        };
        if !fits {
            let reflow = Command::Reflow { id };
            self.config
                .desktop
                .apply_with_layout(reflow, layout, bounds);
        }
    }

    /// What a new collection's space is measured with on the monitor at `at`.
    fn collection_fit(&mut self, at: Point) -> Option<SpaceFit> {
        let work = work_area_at(at);
        let dpi = scale_for(monitor_dpi_at(at));
        self.with_trial_space("", work, |app, id| {
            let grid = app.layout_at(id, dpi);
            let reflow = Command::Reflow { id };
            app.config.desktop.apply_with_layout(reflow, grid, work);
            Some(SpaceFit {
                like: app.config.desktop.space(id)?.clone(),
                grid,
                metrics: app.view_metrics_at(id, dpi),
            })
        })?
    }

    /// Runs `look` while the desktop has one more space, titled `title` and
    /// at `rect`, as New collection would open it, and takes it off again.
    /// `None` when a space cannot be made now.
    fn with_trial_space<R>(
        &mut self,
        title: &str,
        rect: Rect,
        look: impl FnOnce(&mut Self, SpaceId) -> R,
    ) -> Option<R> {
        let window = self.committed_window();
        let command = new_space_command(window, rect.origin(), rect.size(), title.to_owned());
        let mut trial = self.config.desktop.clone();
        let id = trial.next_space_id();
        if !trial
            .apply(command, work_area_at(rect.center()))
            .is_applied()
        {
            return None;
        }
        let desktop = std::mem::replace(&mut self.config.desktop, trial);
        let result = look(self, id);
        self.config.desktop = desktop;
        self.view_cache.forget(id);
        Some(result)
    }

    /// Arms the suggestions for space `id` when they are wanted.
    pub(super) fn plan_app_suggestions(&mut self, ui: &mut Ui, id: SpaceId) {
        if self.wants_app_suggestions(id) {
            self.app_suggestions.due = Some(id);
            Self::set_timer(ui, Timer::AppSuggestions, SUGGEST_DELAY_MS);
        }
    }

    /// Whether to suggest apps for space `id`: the setting is on, New space
    /// made it, it is still empty, and its title says what it is for.
    fn wants_app_suggestions(&self, id: SpaceId) -> bool {
        self.committed_window().suggest_apps
            && !self.config.desktop.is_locked()
            && self.app_suggestions.fresh.contains(&id)
            && self
                .config
                .desktop
                .space(id)
                .is_some_and(|space| space.items().is_empty() && title_asks_for_apps(space.title()))
    }

    /// Suggests the installed apps that fit the title of the space due for it,
    /// once, and adds shortcuts to the ones the user confirms, as one undo
    /// entry. With none installed it says nothing and may ask after the next
    /// rename.
    pub(super) fn suggest_apps(&mut self, ui: &mut Ui) {
        // Typing and dragging come first; the timer comes round again.
        if self.captures_text_input() || !matches!(self.pointer.drag, Drag::None) {
            return;
        }
        Self::clear_timer(ui, Timer::AppSuggestions);
        let due = self.app_suggestions.due.take();
        let Some(id) = due.filter(|&id| self.wants_app_suggestions(id)) else {
            return;
        };
        let Some(space) = self.config.desktop.space(id) else {
            return;
        };
        let near = space.rect().center();
        let installed = Installed::list(ui);
        let apps = installed.apps();
        let review = CollectionReview::for_space(
            space.title(),
            apps.iter().map(FoundApp::facts),
            self.review_stage(near, Some(id)),
            |count| self.places_as_it_fills(id, near, count),
        );
        if review.found_nothing() {
            ui.prefetch_apps();
            return;
        }
        let title = format!("Suggested apps: {}", space.title());
        self.app_suggestions.fresh.remove(&id);
        let Some((_, sources)) = choose_apps(ui, (&title, SUGGESTED_INTRO), review, &apps) else {
            return;
        };
        let chosen = sources.len();
        let made = self.add_shortcuts(ui, id, near, sources);
        report_missing(ui, &title, chosen, made);
    }

    /// The place of space `id` as it is, with one more item, and so on up to
    /// `count` more, added as `create_shortcuts` adds them at `near`.
    fn places_as_it_fills(&self, id: SpaceId, near: Point, count: usize) -> Vec<Rect> {
        let (layout, bounds) = (self.layout_for(id), work_area_at(near));
        let mut desktop = self.config.desktop.clone();
        let mut places: Vec<Rect> = desktop.space(id).map(Space::rect).into_iter().collect();
        for index in 0..count {
            let command = Command::AddItem {
                space: id,
                path: index.to_string().into(),
                facts: ItemFacts::default(),
            };
            desktop.apply_with_layout(command, layout, bounds);
            places.extend(desktop.space(id).map(Space::rect));
        }
        places
    }
}

const INTRO: &str = "Choose the apps for the new space, and a layout for it. Nothing changes \
                     until you choose Apply. The space holds shortcuts, so your apps stay \
                     where they are.";
const SUGGESTED_INTRO: &str = "You have these apps for a space with this name. Choose the ones to \
                               add as shortcuts. Nothing changes until you choose Apply. You can \
                               turn these suggestions off on the New spaces page in Settings.";
const NOT_OPENED: &str = "Plinth could not open the new space.";
const NOTHING_FOUND: &str = "Plinth found no installed apps of this kind.\n\nTo pick apps \
                             yourself, create a space, right-click it, and choose New shortcut, \
                             then From installed apps.";

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use crate::app::undo::StepOutcome;
    use plinth_config::{Config, ConfigStore};
    use plinth_core::collections::COLLECTIONS;
    use plinth_core::geometry::Size;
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

    /// Two games, each with a link of its own: one link is one app.
    const GAMES: [AppFacts<'static>; 2] = [
        AppFacts {
            name: "Alpine",
            id: "",
            target: "steam://rungameid/1",
        },
        AppFacts {
            name: "Zebra Racer",
            id: "",
            target: "steam://rungameid/2",
        },
    ];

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
        let fit = app.collection_fit(work.center()).unwrap();
        assert!(app.config.desktop.spaces().is_empty(), "the trial is over");
        let review = CollectionReview::new(games(), GAMES, stage, fit);
        let sources = GAMES.map(|game| shortcut(game.name)).to_vec();
        let (id, made) = app.open_collection(&review, sources).unwrap();

        assert_eq!(made, 2);
        let space = app.config.desktop.space(id).unwrap();
        assert_eq!(space.title(), "Games");
        assert_eq!(space.rect(), review.new_rects()[0]);
        let grid = app.layout_for(id);
        assert_eq!(
            space.rect().width,
            grid.width_for_columns(2),
            "no room left"
        );
        assert_eq!(space.rect().height, grid.height_for_rows(1));
        assert!(!space.user_sized(), "it goes on fitting what it holds");
        let paths: Vec<PathBuf> = space.items().iter().map(|item| item.path.clone()).collect();
        assert_eq!(paths.len(), 2);
        assert!(paths.iter().all(|path| path.exists()));
        assert_eq!(app.undo.undo_label(), Some("New collection"));

        assert!(matches!(app.apply_undo(), StepOutcome::Applied { .. }));
        assert!(app.config.desktop.spaces().is_empty());
        assert!(paths.iter().all(|path| !path.exists()));
        assert_eq!(app.undo.undo_label(), None);
    }

    /// An app with suggestions on, and an empty space of New space's titled
    /// `title`.
    fn app_with_new_space(store: ConfigStore, title: &str) -> (App, SpaceId) {
        let mut config = Config::new();
        config.window.suggest_apps = true;
        config.window.new_space_title = title.to_owned();
        let mut app = App::new(config, store, false);
        let id = app
            .create_new_space(Point::new(40, 40), Size::new(240, 120))
            .unwrap();
        app.app_suggestions.space_made(id);
        (app, id)
    }

    fn nowhere() -> ConfigStore {
        ConfigStore::with_path("C:/nowhere/plinth.toml")
    }

    #[test]
    fn apps_are_suggested_for_a_new_empty_space_with_a_telling_title() {
        let (mut app, id) = app_with_new_space(nowhere(), "Games");
        assert!(app.wants_app_suggestions(id));

        app.config.window.suggest_apps = false;
        assert!(!app.wants_app_suggestions(id), "the setting is off");
        app.config.window.suggest_apps = true;

        app.dispatch(Command::SetDesktopLocked { on: true }, Point::ZERO);
        assert!(!app.wants_app_suggestions(id), "the desktop is locked");
        app.dispatch(Command::SetDesktopLocked { on: false }, Point::ZERO);

        // A space that did not come from New space, such as one made by a drop.
        let dropped = app
            .create_new_space(Point::new(400, 40), Size::new(240, 120))
            .unwrap();
        assert!(!app.wants_app_suggestions(dropped));

        let add = Command::AddItem {
            space: id,
            path: "C:/a.lnk".into(),
            facts: ItemFacts::default(),
        };
        app.dispatch(add, Point::ZERO);
        assert!(!app.wants_app_suggestions(id), "it holds something");
    }

    #[test]
    fn a_new_space_waits_for_a_telling_title() {
        let (mut app, id) = app_with_new_space(nowhere(), "");
        assert_eq!(app.config.desktop.space(id).unwrap().title(), "New space");
        assert!(!app.wants_app_suggestions(id));

        let command = app.title_command(id, "Photo editing").unwrap();
        app.commit_title(id, command);
        assert!(app.wants_app_suggestions(id));
    }

    #[test]
    fn the_picture_shows_the_size_the_shortcuts_give_the_space() {
        let root = std::env::temp_dir().join(format!("plinth-suggested-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let scratch = Scratch(root);
        let store = ConfigStore::with_path(scratch.0.join("plinth.toml"));
        let (mut app, id) = app_with_new_space(store, "Games");
        let near = app.space_center(id);
        let names: Vec<String> = (0..12).map(|index| format!("Game {index}")).collect();

        let places = app.places_as_it_fills(id, near, names.len());
        assert_eq!(places.len(), names.len() + 1);
        assert_eq!(places[0], app.config.desktop.space(id).unwrap().rect());

        let sources = names.iter().map(|name| shortcut(name)).collect();
        assert_eq!(app.create_shortcuts(id, near, sources), Some(names.len()));
        let space = app.config.desktop.space(id).unwrap();
        assert_eq!(space.rect(), *places.last().unwrap());
        assert_ne!(space.rect(), places[0], "twelve do not fit a new space");
        assert!(matches!(app.apply_undo(), StepOutcome::Applied { .. }));
        assert!(app.config.desktop.space(id).unwrap().items().is_empty());
    }

    #[test]
    fn nothing_opens_when_nothing_is_selected() {
        let store = ConfigStore::with_path("C:/nowhere/plinth.toml");
        let mut app = App::new(Config::new(), store, false);
        let fit = app.collection_fit(Point::ZERO).unwrap();
        let stage = ReviewStage::default();
        let mut review = CollectionReview::new(games(), GAMES, stage, fit);
        review.set_checked(0, false);
        assert!(app.open_collection(&review, Vec::new()).is_none());
        assert!(app.config.desktop.spaces().is_empty());
    }
}
