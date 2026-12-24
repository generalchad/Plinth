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
    use AppKind::*;
    let all = [
        Game,
        GameLauncher,
        Office,
        Planning,
        Browser,
        Email,
        Communication,
    ];
    all.into_iter().filter(|kind| app.is(*kind)).collect()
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
    assert_eq!(kinds(app("YouTube", browser)), []);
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
    for name in ["Signal Generator", "Element 3D", "Zoom Player", "Steamed"] {
        assert_eq!(kinds(app(name, r"C:\Apps\x.exe")), [], "{name}");
    }
}

#[test]
fn every_pattern_is_lowercase_and_can_match() {
    for collection in Collection::ALL {
        for &kind in collection.kinds() {
            for name in known::names(kind) {
                assert_eq!(*name, name.to_lowercase(), "{kind:?}");
                assert!(!name.trim_matches(['*', '?']).is_empty(), "{kind:?}");
            }
        }
    }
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
    let games = CollectionReview::new(Collection::Games, LIBRARY, stage());
    assert_eq!(games.selected(), [3, 0], "by name, without the twin");
    let gaming = CollectionReview::new(Collection::Gaming, LIBRARY, stage());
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
    let review = CollectionReview::new(Collection::Games, apps, stage());
    assert_eq!(review.selected(), [0, 3], "the first listed of each");
}

#[test]
fn checks_decide_the_shortcuts_and_whether_a_space_opens() {
    let mut review = CollectionReview::new(Collection::Gaming, LIBRARY, stage());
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
fn a_collection_without_apps_says_so() {
    let review = CollectionReview::new(Collection::Email, LIBRARY, stage());
    assert!(review.found_nothing());
    assert!(review.is_empty());
}
