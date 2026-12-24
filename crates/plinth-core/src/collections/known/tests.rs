use std::collections::HashSet;

use super::*;

fn named(name: &str) -> AppFacts<'_> {
    AppFacts {
        name,
        id: "",
        target: "",
    }
}

fn stem(name: &str) -> &str {
    name.strip_suffix('*').unwrap_or(name)
}

#[test]
fn every_listed_name_can_match_and_is_listed_once() {
    for &kind in AppKind::ALL {
        let known = kind.known();
        assert!(!known.heading.is_empty(), "{kind:?}");
        let mut seen = HashSet::new();
        for name in listed(known.names) {
            let stem = stem(name);
            assert!(!stem.is_empty(), "{kind:?} lists an empty name");
            assert_eq!(stem, plain_name(stem), "{kind:?}");
            assert!(!stem.contains(['*', '?']), "{kind:?}: {name}");
            assert!(seen.insert(stem), "{kind:?} lists {name} twice");
        }
        for text in known.ids.iter().chain(known.programs) {
            assert_eq!(*text, text.to_lowercase(), "{kind:?}");
        }
    }
}

#[test]
fn every_listed_name_is_found_under_its_kind() {
    let lookup = Lookup::new();
    for &kind in AppKind::ALL {
        for name in listed(kind.known().names) {
            let kinds = lookup.kinds(&named(stem(name)));
            assert!(kinds.contains(&kind), "{kind:?}: {name}");
        }
    }
}

#[test]
fn what_the_stores_sell_beside_games_has_a_kind_of_its_own() {
    let lookup = Lookup::new();
    for name in listed(games::SOLD_BESIDE_GAMES) {
        let kinds = lookup.kinds(&named(stem(name)));
        assert!(!kinds.is_empty(), "{name}");
        assert!(is_sold_beside_games(stem(name)), "{name}");
    }
    assert!(is_sold_beside_games("Blender 4.2"));
    assert!(!is_sold_beside_games("Blenderman"));
}

#[test]
fn a_name_is_known_without_its_version_and_edition() {
    for (name, plain) in [
        ("krita (x64) 5.2.9", "krita"),
        ("signal beta", "signal"),
        ("word 2016", "word"),
        ("visual studio code (user)", "visual studio code"),
        ("some app v1.2.3 (64-bit)", "some app"),
        ("some app (32 bit, portable)", "some app"),
        ("some app - preview", "some app"),
        ("some app 1.5a", "some app"),
        ("some app 3d", "some app 3d"),
        ("some app (classic)", "some app (classic)"),
        ("7-zip", "7-zip"),
        ("signal generator", "signal generator"),
        ("beta", "beta"),
        ("2048", "2048"),
        ("(x64)", "(x64)"),
        ("", ""),
    ] {
        assert_eq!(without_edition(name), plain);
    }
}

#[test]
fn a_starred_name_allows_more_words_but_not_a_longer_word() {
    let found: Vec<&str> = beginnings("halo: the ring").collect();
    assert_eq!(found, ["halo", "halo:", "halo: the", "halo: the ring"]);
    let lookup = Lookup::new();
    let is_modeling = |name| lookup.kinds(&named(name)).contains(&AppKind::Modeling);
    assert!(is_modeling("Blender"));
    assert!(is_modeling("Blender\u{AE} LTS  Edition"));
    assert!(!is_modeling("Blenderman"));
    assert!(!is_modeling("The Blender"));
}
