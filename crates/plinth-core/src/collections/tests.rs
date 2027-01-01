use super::*;
use crate::geometry::{Rect, Size};
use crate::review::{
    Contents, DesktopScene, Placed, Review, ReviewChoice, ReviewLayout, ReviewStage, SpaceFit,
};
use crate::view::SpaceView;

fn app<'a>(name: &'a str, target: &'a str) -> AppFacts<'a> {
    AppFacts {
        name,
        id: target,
        target,
    }
}

fn kinds(app: AppFacts<'_>) -> Vec<AppKind> {
    app.kinds(&Lookup::new())
}

/// The review of `apps` with the collection called `name` chosen.
fn review_of<'a>(name: &str, apps: impl IntoIterator<Item = AppFacts<'a>>) -> CollectionReview {
    let mut review =
        CollectionReview::new(apps, Vec::new(), stage(), views()).expect("something installed");
    choose(&mut review, name);
    review
}

/// Chooses the collection called `name`, in whichever theme it is.
fn choose(review: &mut CollectionReview, name: &str) {
    for theme in 0..review.choices().unwrap().groups.len() {
        review.choose(ReviewChoice::Group(theme));
        let entries = review.choices().unwrap().entries;
        if let Some(entry) = entries.iter().position(|&entry| entry == name) {
            return review.choose(ReviewChoice::Entry(entry));
        }
    }
    panic!("no collection is called {name}");
}

/// The apps `review` would make shortcuts to.
fn selected(review: &impl Review) -> Vec<usize> {
    let rows = review.rows().into_iter().filter(|row| row.checked);
    rows.filter_map(|row| row.app).collect()
}

fn stage() -> ReviewStage {
    let work = Rect::new(0, 0, 1920, 1032);
    ReviewStage {
        scene: DesktopScene {
            monitors: vec![work],
            work,
            scale: 1.0,
            ..DesktopScene::default()
        },
        ..ReviewStage::default()
    }
}

/// Measures a space in `mode` on a grid of four columns.
fn fit(mode: ViewMode) -> SpaceFit {
    fit_like(mode, |view| crate::Command::CreateSpace {
        title: String::new(),
        at: crate::Point::ZERO,
        size: Size::new(100, 100),
        locked: false,
        icon: crate::SpaceIcon::None,
        view,
    })
}

fn lens_fit(mode: ViewMode) -> SpaceFit {
    fit_like(mode, |view| crate::Command::CreateLens {
        title: String::new(),
        at: crate::Point::ZERO,
        size: Size::new(100, 100),
        folder: crate::source::FolderView::default(),
        locked: false,
        view,
    })
}

fn fit_like(mode: ViewMode, create: impl FnOnce(SpaceView) -> crate::Command) -> SpaceFit {
    let mut desktop = crate::Desktop::default();
    let id = desktop.next_space_id();
    let (grid, view) = (desktop.layout, SpaceView::default().with_mode(mode));
    let metrics = crate::view_layout::ViewMetrics::for_view(&view, grid);
    desktop.apply(create(view), stage().scene.work);
    SpaceFit {
        like: desktop.space(id).unwrap().clone(),
        grid,
        metrics,
    }
}

fn views() -> Vec<OfferedView> {
    let views = [
        (ViewMode::Icons, "Icons"),
        (ViewMode::List, "List"),
        (ViewMode::LargeIcons, "Large"),
        (ViewMode::Content, "Content"),
    ];
    let view = |(mode, name)| OfferedView {
        mode,
        name,
        space: fit(mode),
        lens: lens_fit(mode),
    };
    views.map(view).to_vec()
}

/// Where `review` would open its space.
fn placed(review: &CollectionReview) -> Placed {
    review.opened().expect("something is selected").placed
}

#[test]
fn a_store_library_makes_a_game_and_its_launcher_is_not_one() {
    for target in [
        "steam://rungameid/400",
        "com.epicgames.launcher://apps/abc?action=launch",
        r"D:\SteamLibrary\steamapps\common\Some Game\game.exe",
        "D:/GOG Games/Some Game/game.exe",
        r"C:\XboxGames\Some Game\Content\game.exe",
    ] {
        assert_eq!(kinds(app("Some Game", target)), [AppKind::Game], "{target}");
    }
    for (name, target) in [
        ("Steam", r"C:\Program Files (x86)\Steam\steam.exe"),
        (
            "Epic Games Launcher",
            r"C:\Program Files\Epic Games\Launcher\Portal\EpicGamesLauncher.exe",
        ),
        (
            "Riot Client",
            r"C:\Riot Games\Riot Client\RiotClientServices.exe",
        ),
        ("GOG GALAXY", r"C:\GOG Galaxy\GalaxyClient.exe"),
    ] {
        assert_eq!(kinds(app(name, target)), [AppKind::GameLauncher], "{name}");
    }
}

#[test]
fn pages_manuals_and_uninstallers_are_never_suggested() {
    for (name, target) in [
        ("Steam", "http://support.steampowered.com/"),
        ("Some Game", r"C:\GOG Games\Some Game\Manual.pdf"),
        ("Some Game", r"C:\GOG Games\Some Game\unins000.exe"),
        ("Uninstall Some Game", r"C:\GOG Games\Some Game\remove.exe"),
        ("Slack", r"C:\Windows\System32\msiexec.exe"),
    ] {
        assert_eq!(kinds(app(name, target)), [], "{name} {target}");
    }
}

/// A browser's web apps start the browser's own program.
#[test]
fn a_web_app_is_what_its_name_says_and_not_a_browser() {
    let browser = r"C:\Program Files\Mozilla Firefox\firefox.exe";
    assert_eq!(kinds(app("Firefox", browser)), [AppKind::Browser]);
    assert_eq!(kinds(app("Gmail", browser)), [AppKind::Email]);
    assert_eq!(kinds(app("YouTube", browser)), [AppKind::Streaming]);
    assert_eq!(kinds(app("Some Web Page", browser)), []);
}

#[test]
fn office_programs_are_known_whatever_their_version_calls_them() {
    let excel = r"C:\Program Files\Microsoft Office\root\Office16\EXCEL.EXE";
    let outlook = r"C:\Program Files\Microsoft Office\root\Office16\OUTLOOK.EXE";
    assert_eq!(kinds(app("Excel 2016", excel)), [AppKind::Office]);
    assert_eq!(kinds(app("Tabellen", excel)), [AppKind::Office]);
    assert_eq!(kinds(app("Outlook (classic)", outlook)), [AppKind::Email]);
}

#[test]
fn windows_apps_are_known_by_id_in_every_language() {
    let mail = AppFacts {
        name: "Correo",
        id: "microsoft.windowscommunicationsapps_8wekyb3d8bbwe!microsoft.windowslive.mail",
        target: "",
    };
    assert_eq!(kinds(mail), [AppKind::Email]);
    let xbox = AppFacts {
        name: "Xbox",
        id: "Microsoft.GamingApp_8wekyb3d8bbwe!Microsoft.Xbox.App",
        target: "",
    };
    assert_eq!(kinds(xbox), [AppKind::GameLauncher]);
}

#[test]
fn a_common_word_in_a_longer_name_is_not_the_app() {
    for name in ["Signal Generator", "Element 3D", "Zoom Climber", "Steamed"] {
        assert_eq!(kinds(app(name, r"C:\Apps\x.exe")), [], "{name}");
    }
}

/// A store sells games named like other products, and a few other products.
#[test]
fn a_store_app_is_a_game_unless_it_is_known_to_be_sold_beside_them() {
    let link = "steam://rungameid/1";
    assert_eq!(kinds(app("Obsidian", link)), [AppKind::Game]);
    assert_eq!(kinds(app("Origin", link)), [AppKind::Game]);
    let folder = r"D:\SteamLibrary\steamapps\common\Vortex\vortex.exe";
    assert_eq!(kinds(app("Vortex", folder)), [AppKind::Game]);
    let blender = kinds(app("Blender", link));
    assert!(blender.contains(&AppKind::Modeling));
    assert!(!blender.contains(&AppKind::Game));
}

#[test]
fn every_kind_is_offered_once_and_every_name_stands_for_one_collection() {
    let offered: Vec<AppKind> = COLLECTIONS
        .iter()
        .flat_map(|group| group.kinds)
        .copied()
        .collect();
    assert_eq!(
        offered,
        AppKind::ALL,
        "in the order the tables are declared"
    );
    let every = COLLECTIONS.iter().flat_map(CollectionGroup::collections);
    let mut names: Vec<&str> = every.map(|one| one.name).collect();
    let count = names.len();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), count);
}

#[test]
fn only_the_collections_with_something_installed_are_offered() {
    let mut review = CollectionReview::new(LIBRARY, Vec::new(), stage(), views()).unwrap();
    let choices = review.choices().unwrap();
    assert_eq!(choices.groups, ["Games", "Internet and communication"]);
    assert_eq!(choices.entries, ["Gaming", "Games", "Stores and launchers"]);
    assert_eq!((choices.group, choices.entry), (0, 0));
    assert_eq!(review.titles(), ["Gaming"]);

    review.choose(ReviewChoice::Group(1));
    let choices = review.choices().unwrap();
    assert_eq!(choices.entries, ["Web browsers"]);
    assert_eq!(choices.group, 1);
    assert_eq!(review.titles(), ["Web browsers"]);
    assert!(CollectionReview::new([], Vec::new(), stage(), views()).is_none());
}

#[test]
fn looking_at_another_collection_keeps_the_choices_made_in_the_first() {
    let mut review = review_of("Games", LIBRARY);
    review.set_checked(1, false);
    assert_eq!(selected(&review), [0]);
    choose(&mut review, "Gaming");
    assert_eq!(selected(&review), [3, 0, 2], "it has checks of its own");
    choose(&mut review, "Web browsers");
    review.choose(ReviewChoice::Group(0));
    assert_eq!(review.titles(), ["Gaming"], "the last one looked at there");
    choose(&mut review, "Games");
    assert_eq!(selected(&review), [0]);

    let before = review.clone();
    review.choose(ReviewChoice::Group(99));
    review.choose(ReviewChoice::Entry(99));
    review.choose(ReviewChoice::View(99));
    assert_eq!(review, before);
}

#[test]
fn games_open_as_a_list_and_other_apps_as_icons_until_the_user_picks_a_view() {
    let mut review = review_of("Games", LIBRARY);
    let view = |review: &CollectionReview| review.opened().unwrap().view;
    let choices = review.choices().unwrap();
    assert_eq!(choices.views, ["Icons", "List", "Large", "Content"]);
    assert_eq!((choices.view, view(&review)), (1, ViewMode::List));
    let list = placed(&review).rect;
    choose(&mut review, "Web browsers");
    assert_eq!(view(&review), ViewMode::Icons);

    // The picked view is that collection's own, and measures its space.
    choose(&mut review, "Games");
    review.choose(ReviewChoice::View(0));
    assert_eq!(view(&review), ViewMode::Icons);
    assert_ne!(placed(&review).rect.size(), list.size());
    choose(&mut review, "Gaming");
    assert_eq!(view(&review), ViewMode::List);
    choose(&mut review, "Games");
    assert_eq!(review.choices().unwrap().view, 0, "it is remembered");

    // A view that is not offered gives way to the first that is.
    let icons_only = views().into_iter().take(1).collect();
    let review = CollectionReview::new(LIBRARY, Vec::new(), stage(), icons_only).unwrap();
    assert_eq!(view(&review), ViewMode::Icons);
    assert!(CollectionReview::new(LIBRARY, Vec::new(), stage(), Vec::new()).is_none());
}

/// The user's folders, Pictures with a lens on it.
fn folders() -> Vec<FolderFacts> {
    let facts = |folder: StandardFolder| FolderFacts {
        folder,
        path: format!(r"C:\Users\me\{}", folder.name()).into(),
        lens: (folder == StandardFolder::Pictures).then(|| "Photos".to_owned()),
    };
    StandardFolder::ALL.map(facts).to_vec()
}

#[test]
fn the_users_folders_come_last_and_open_as_lenses_in_their_own_views() {
    let mut review = CollectionReview::new(LIBRARY, folders(), stage(), views()).unwrap();
    let choices = review.choices().unwrap();
    assert_eq!(
        choices.groups,
        ["Games", "Internet and communication", "Folders"]
    );
    review.choose(ReviewChoice::Group(2));
    assert_eq!(
        review.choices().unwrap().entries,
        ["Downloads", "Documents", "Pictures", "Music", "Videos"]
    );
    use ViewMode::{Content, LargeIcons};
    let mut sizes = Vec::new();
    for (index, view) in [Content, Content, LargeIcons, Content, LargeIcons]
        .into_iter()
        .enumerate()
    {
        review.choose(ReviewChoice::Entry(index));
        let folder = &folders()[index];
        let lens = review.opened().unwrap();
        assert_eq!(
            (lens.title.as_str(), lens.view),
            (folder.folder.name(), view)
        );
        assert_eq!(lens.holds, Contents::Folder(folder.path.clone()));
        assert!(!lens.placed.sizes_itself);
        sizes.push(lens.placed.rect.size());

        let note = review.note().unwrap();
        assert!(note.contains(&folder.path.display().to_string()));
        assert_eq!(note.contains("Photos"), folder.lens.is_some());
    }
    assert_eq!(sizes[0], sizes[1], "whatever the folder holds");

    // There is nothing to check, and it always opens.
    review.set_checked(0, false);
    assert!(review.rows().is_empty() && !review.is_empty());
    assert_eq!(review.titles(), ["Videos"]);
    assert_eq!(review.summary(), "A new lens will open on Videos");
    review.choose(ReviewChoice::Group(0));
    assert_eq!(review.note(), None);
}

#[test]
fn folders_are_offered_without_any_app() {
    let mut review = CollectionReview::new([], folders(), stage(), views()).unwrap();
    assert_eq!(review.choices().unwrap().groups, ["Folders"]);
    let shelf = placed(&review).rect;
    review.stage.layout = ReviewLayout::Spotlight;
    assert!(placed(&review).rect.width > shelf.width);
}

const LIBRARY: [AppFacts<'static>; 5] = [
    AppFacts {
        name: "Zebra Racer",
        id: "",
        target: "steam://rungameid/2",
    },
    AppFacts {
        name: "Firefox",
        id: "",
        target: "firefox.exe",
    },
    AppFacts {
        name: "Steam",
        id: "",
        target: "steam.exe",
    },
    AppFacts {
        name: "Alpine",
        id: "",
        target: "steam://rungameid/1",
    },
    AppFacts {
        name: "Alpine",
        id: "",
        target: "steam://rungameid/1",
    },
];

#[test]
fn gaming_adds_the_launchers_to_the_games_and_lists_each_app_once() {
    let games = review_of("Games", LIBRARY);
    assert_eq!(selected(&games), [3, 0], "by name, without the twin");
    let rows = review_of("Gaming", LIBRARY).rows();
    let apps: Vec<Option<usize>> = rows.iter().map(|row| row.app).collect();
    assert_eq!(apps, [None, Some(3), Some(0), None, Some(2)]);
    assert_eq!(rows[0].text, "Games (2 apps)");
    assert_eq!(rows[1].detail, "Steam");
    assert!(rows.iter().all(|row| row.checked));
}

#[test]
fn a_game_its_store_lists_under_another_name_is_not_suggested_twice() {
    let game = |name, target| AppFacts {
        name,
        id: "",
        target,
    };
    let apps = [
        game("Alpine", "steam://rungameid/1"),
        game("Alpine: Gold Edition", "STEAM://rungameid/1"),
        game("Alpine", "steam://rungameid/12"),
        game("Zebra Racer", "steam://rungameid/2"),
    ];
    let review = review_of("Games", apps);
    assert_eq!(selected(&review), [0, 3], "the first listed of each");
}

#[test]
fn checks_decide_the_shortcuts_and_whether_a_space_opens() {
    let mut review = review_of("Gaming", LIBRARY);
    assert_eq!(review.titles(), ["Gaming"]);
    assert_eq!(review.new_rects().len(), 1);
    review.set_checked(0, false);
    assert_eq!(selected(&review), [2]);
    assert_eq!(review.summary(), "A new space will open with 1 shortcut");
    review.set_checked(4, false);
    review.set_checked(99, true);
    assert!(review.is_empty());
    assert!(review.new_rects().is_empty());
    review.set_checked(1, true);
    assert!(
        !review.rows()[0].checked,
        "the heading waits for all of them"
    );
    assert_eq!(selected(&review), [3]);
}

#[test]
fn a_new_space_is_as_large_as_its_shortcuts_need() {
    let mut review = review_of("Gaming", LIBRARY);
    let rows = placed(&review);
    assert!(rows.sizes_itself);
    assert_eq!(review.new_rects(), [rows.rect]);
    review.choose(ReviewChoice::View(0));
    let grid = fit(ViewMode::Icons).grid;
    let size =
        |columns, rows| Size::new(grid.width_for_columns(columns), grid.height_for_rows(rows));
    let icons = placed(&review);
    assert_eq!(icons.rect.size(), size(3, 1));
    assert!(icons.sizes_itself);

    review.set_checked(0, false);
    assert_eq!(placed(&review).rect.size(), size(1, 1));
    review.choose(ReviewChoice::View(1));
    assert!(placed(&review).rect.height < rows.rect.height, "one row");

    // A Spotlight is large whatever it holds.
    review.stage.layout = ReviewLayout::Spotlight;
    let spotlight = placed(&review);
    assert_eq!(spotlight.rect.size(), Size::new(960, 560));
    assert!(!spotlight.sizes_itself);
}

#[test]
fn a_named_space_is_filled_where_it_is() {
    let place = |count: usize| Rect::new(40, 60, 240, 120 + 80 * count as i32);
    let apps = [
        app("Firefox", r"C:\Program Files\Mozilla Firefox\firefox.exe"),
        app("Spotify", r"C:\Apps\Spotify.exe"),
        app("Some Game", "steam://rungameid/400"),
    ];
    let mut asked = None;
    let mut review = SuggestionReview::new("Music & games", apps, stage(), |count| {
        asked = Some(count);
        (0..=count).map(place).collect()
    })
    .unwrap();
    assert_eq!(asked, Some(2));
    // In the order the title asks.
    assert_eq!(selected(&review), [1, 2]);
    assert_eq!(review.titles(), ["Music & games"]);
    assert_eq!(review.new_rects(), [place(2)]);
    assert_eq!(review.summary(), "The space will get 2 shortcuts");

    // No layout moves it, and the picture shows it at the size it will have.
    review.stage.layout = ReviewLayout::Sidebar;
    review.set_checked(0, false);
    assert_eq!(selected(&review), [2]);
    assert_eq!(review.new_rects(), [place(1)]);
    assert_eq!(review.summary(), "The space will get 1 shortcut");

    // With nothing to add the space is still there, and Apply is off.
    review.set_checked(2, false);
    assert!(review.is_empty());
    assert_eq!(review.new_rects(), [place(0)]);
    let drawn = review.shapes().into_iter().filter(
        |shape| matches!(shape, crate::review::PreviewShape::New { rect, .. } if *rect == place(0)),
    );
    assert_eq!(drawn.count(), 1);
}

#[test]
fn epic_and_gog_store_games_report_their_store_and_deduplicate_against_start_menu() {
    let apps = [
        app(
            "The Witcher 3",
            r"D:\GOG Games\Witcher 3\bin\x64\witcher3.exe",
        ),
        app("The Witcher 3", "goggalaxy://rungame/1207664643"),
        app("Cyberpunk 2077", "goggalaxy://rungame/1423049311"),
        app(
            "Hades",
            "com.epicgames.launcher://apps/min%3Aitem%3AMin?action=launch&silent=true",
        ),
    ];
    let review = review_of("Games", apps);
    assert_eq!(selected(&review), [2, 3, 0]);
    let rows = review.rows();
    let details: Vec<(&str, &str)> = rows
        .iter()
        .filter(|row| !row.heading)
        .map(|row| (row.text.as_str(), row.detail.as_str()))
        .collect();
    assert_eq!(
        details,
        [
            ("Cyberpunk 2077", "GOG"),
            ("Hades", "Epic Games"),
            ("The Witcher 3", "GOG"),
        ]
    );
}

#[test]
fn a_title_that_asks_for_no_installed_app_finds_nothing() {
    assert!(title_asks_for_apps("Games"));
    assert!(!title_asks_for_apps("New space"));
    let firefox = app("Firefox", r"C:\Program Files\Mozilla Firefox\firefox.exe");
    for title in ["Games", "New space"] {
        let review = SuggestionReview::new(title, [firefox], stage(), |_| Vec::new());
        assert!(review.is_none(), "{title}");
    }
}
