//! The reference effect-pack files and shipped examples must keep loading
//! (ROADMAP D12, D46).

use std::path::{Path, PathBuf};

use plinth_config::{ConfigError, EffectFile, PackKind};
use plinth_core::animation::{
    Curve, EffectOption, MaskMotion, PACE_STRETCH_RANGE, Pace, Ramp, Recipe, RectMotion,
};

fn reference(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/packs/effects")
        .join(name)
}

fn examples_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join("assets/effects")
}

#[test]
fn minimal_loads_as_the_defaults() {
    let effect = EffectFile::load(&reference("minimal.plinth-effect.toml")).unwrap();
    assert_eq!(effect, EffectFile::new("Minimal", Recipe::default()));
}

#[test]
fn full_loads_with_exact_values() {
    let effect = EffectFile::load(&reference("full.plinth-effect.toml")).unwrap();
    assert_eq!(effect.header.format, 1);
    assert_eq!(effect.header.name, "Reference full");
    assert_eq!(effect.header.author.as_deref(), Some("Plinth contributors"));
    assert_eq!(
        effect.pace,
        Pace {
            stretch_percent: 140,
            curve: Curve::Kindle,
        }
    );
    assert_eq!(
        effect.recipe,
        Recipe {
            rect: RectMotion::Fly,
            opacity: Ramp {
                from: 0.0,
                to: 1.0,
                start: 0.1,
                end: 0.8,
                curve: Curve::Smooth,
            },
            mask: MaskMotion::Gradient { feather: 0.35 },
            pixelate: Some(Ramp {
                from: 1.0,
                to: 0.0,
                start: 0.0,
                end: 0.9,
                curve: Curve::Linear,
            }),
        }
    );
}

#[test]
fn hostile_clamps_ranges_and_falls_back_on_unknown_enum_words() {
    let effect = EffectFile::load(&reference("hostile.plinth-effect.toml")).unwrap();
    assert_eq!(effect.header.name.chars().count(), 100);
    assert_eq!(
        effect.header.author.as_deref().unwrap().chars().count(),
        100
    );
    assert_eq!(effect.pace.stretch_percent, PACE_STRETCH_RANGE.1);
    assert_eq!(effect.pace.curve, Curve::Linear);
    assert_eq!(effect.recipe.rect, RectMotion::Rest);
    assert_eq!(effect.recipe.opacity.from, 0.0);
    assert_eq!(effect.recipe.opacity.to, 1.0);
    assert_eq!(
        (effect.recipe.opacity.start, effect.recipe.opacity.end),
        (0.9, 0.9)
    );
    assert_eq!(effect.recipe.opacity.curve, Curve::Linear);
    assert_eq!(effect.recipe.mask, MaskMotion::None);
    let pix = effect.recipe.pixelate.unwrap();
    assert_eq!((pix.from, pix.to, pix.start, pix.end), (1.0, 0.0, 0.0, 1.0));
    assert_eq!(pix.curve, Curve::Linear);
}

#[test]
fn newer_format_still_loads() {
    let effect = EffectFile::load(&reference("newer.plinth-effect.toml")).unwrap();
    assert_eq!(effect.header.format, 99);
    assert_eq!(effect.header.name, "Future format");
    assert_eq!(effect.pace.stretch_percent, 125);
    assert_eq!(effect.recipe.rect, RectMotion::Roll);
}

#[test]
fn wrong_type_fails_cleanly_and_names_the_kind() {
    let message = EffectFile::load(&reference("wrong-type.plinth-effect.toml"))
        .unwrap_err()
        .to_string();
    assert!(
        message.starts_with("effect file ") && message.contains("is not usable"),
        "{message}"
    );
}

#[test]
fn oversized_file_is_refused_before_parsing() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("huge.plinth-effect.toml");
    let limit = PackKind::Effect.max_bytes() as usize;
    std::fs::write(&path, "a".repeat(limit + 1)).unwrap();
    assert!(matches!(
        EffectFile::load(&path).unwrap_err(),
        ConfigError::TooLarge { .. }
    ));
}

#[test]
fn shipped_example_effect_files_load_and_cover_fold_compatibility() {
    let packs = EffectFile::list(&examples_dir());
    assert!(packs.len() >= 2, "expected example effect files: {packs:?}");

    let sweep = packs
        .iter()
        .find(|pack| pack.matches_file("pixel-sweep.plinth-effect.toml"))
        .expect("pixel-sweep example");
    assert_eq!(sweep.name(), "Pixel sweep");
    assert!(sweep.file.recipe.uses(EffectOption::Detail));
    assert!(sweep.file.recipe.uses(EffectOption::Direction));
    assert!(!sweep.file.recipe.is_fold_compatible());

    let roll = packs
        .iter()
        .find(|pack| pack.matches_file("bouncy-roll.plinth-effect.toml"))
        .expect("bouncy-roll example");
    assert_eq!(roll.name(), "Bouncy roll");
    assert!(!roll.file.recipe.uses(EffectOption::Detail));
    assert!(roll.file.recipe.uses(EffectOption::Direction));
    assert!(roll.file.recipe.is_fold_compatible());
}

#[test]
fn extension_and_legacy_helpers_work_for_effects() {
    assert_eq!(
        PackKind::Effect.with_extension(Path::new("C:/effects/sweep")),
        Path::new("C:/effects/sweep.plinth-effect.toml")
    );
    assert_eq!(
        PackKind::Effect.name_from_path(Path::new("C:/effects/sweep.PLINTH-EFFECT.TOML")),
        "sweep"
    );
}
