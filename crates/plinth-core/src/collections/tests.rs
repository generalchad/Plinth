use super::*;
use crate::geometry::Rect;
use crate::review::DesktopScene;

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

fn collection(name: &str) -> Collection {
    all_collections()
        .into_iter()
        .find(|collection| collection.name() == name)
        .unwrap_or_else(|| panic!("no collection is called {name}"))
}

fn all_collections() -> Vec<Collection> {
    COLLECTIONS
        .iter()
        .flat_map(|group| group.broad.iter().copied().chain(group.single()))
        .collect()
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

/// Measures an icon space of four columns of 100-pixel cells.
fn fit() -> SpaceFit {
    let mut desktop = crate::Desktop::default();
    let id = desktop.next_space_id();
    let grid = desktop.layout;
    let create = crate::Command::CreateSpace {
        title: String::new(),
        at: crate::Point::ZERO,
        size: crate::geometry::Size::new(100, 100),
        locked: false,
        icon: crate::SpaceIcon::None,
        view: crate::SpaceView::default(),
    };
    desktop.apply(create, stage().scene.work);
    SpaceFit {
        like: desktop.space(id).unwrap().clone(),
        grid,
        metrics: crate::view_layout::ViewMetrics::for_view(
            &crate::SpaceView::default(),
            grid,
            1.0,
            100,
        ),
    }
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
    let mut names: Vec<&str> = all_collections().iter().map(|one| one.name()).collect();
    let count = names.len();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), count);
}

#[test]
fn a_menu_offers_only_the_collections_with_something_installed() {
    let installed = InstalledKinds::of(LIBRARY);
    let filled: Vec<&str> = all_collections()
        .into_iter()
        .filter(|&one| installed.fill(one))
        .map(Collection::name)
        .collect();
    assert_eq!(
        filled,
        ["Gaming", "Games", "Stores and launchers", "Web browsers"]
    );
    assert!(!InstalledKinds::of([]).fill(collection("Gaming")));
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
    let games = CollectionReview::new(collection("Games"), LIBRARY, stage(), fit());
    assert_eq!(games.selected(), [3, 0], "by name, without the twin");
    let gaming = CollectionReview::new(collection("Gaming"), LIBRARY, stage(), fit());
    assert_eq!(gaming.selected(), [3, 0, 2]);
    assert_eq!(gaming.row_apps(), [None, Some(3), Some(0), None, Some(2)]);
    let rows = gaming.rows();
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
    let review = CollectionReview::new(collection("Games"), apps, stage(), fit());
    assert_eq!(review.selected(), [0, 3], "the first listed of each");
}

#[test]
fn checks_decide_the_shortcuts_and_whether_a_space_opens() {
    let mut review = CollectionReview::new(collection("Gaming"), LIBRARY, stage(), fit());
    assert_eq!(review.titles(), ["Gaming"]);
    assert_eq!(review.new_rects().len(), 1);
    review.set_checked(0, false);
    assert_eq!(review.selected(), [2]);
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
    assert_eq!(review.selected(), [3]);
}

#[test]
fn a_new_space_is_as_large_as_its_shortcuts_need() {
    let mut review = CollectionReview::new(collection("Gaming"), LIBRARY, stage(), fit());
    let grid = fit().grid;
    let size = |columns, rows| (grid.width_for_columns(columns), grid.height_for_rows(rows));
    let placed = review.placed().unwrap();
    assert_eq!((placed.rect.width, placed.rect.height), size(3, 1));
    assert_eq!(review.new_rects(), [placed.rect]);
    assert!(placed.sizes_itself);

    review.set_checked(0, false);
    let placed = review.placed().unwrap();
    assert_eq!((placed.rect.width, placed.rect.height), size(1, 1));

    // A Spotlight is large whatever it holds.
    review.stage.layout = crate::review::ReviewLayout::Spotlight;
    let placed = review.placed().unwrap();
    assert_eq!((placed.rect.width, placed.rect.height), (960, 560));
    assert!(!placed.sizes_itself);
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
    let mut review = CollectionReview::for_space("Music & games", apps, stage(), |count| {
        asked = Some(count);
        (0..=count).map(place).collect()
    });
    assert_eq!(asked, Some(2));
    // In the order the title asks.
    assert_eq!(review.selected(), [1, 2]);
    assert_eq!(review.titles(), ["Music & games"]);
    assert_eq!(review.new_rects(), [place(2)]);
    assert_eq!(review.summary(), "The space will get 2 shortcuts");

    // No layout moves it, and the picture shows it at the size it will have.
    review.stage.layout = crate::review::ReviewLayout::Sidebar;
    review.set_checked(0, false);
    assert_eq!(review.selected(), [2]);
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
fn a_title_that_asks_for_no_installed_app_finds_nothing() {
    assert!(title_asks_for_apps("Games"));
    assert!(!title_asks_for_apps("New space"));
    let firefox = app("Firefox", r"C:\Program Files\Mozilla Firefox\firefox.exe");
    for title in ["Games", "New space"] {
        let review = CollectionReview::for_space(title, [firefox], stage(), |_| Vec::new());
        assert!(review.found_nothing(), "{title}");
    }
}

#[test]
fn a_collection_without_apps_says_so() {
    let review = CollectionReview::new(collection("Email"), LIBRARY, stage(), fit());
    assert!(review.found_nothing());
    assert!(review.is_empty());
}
