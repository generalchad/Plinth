//! The reference colour-scheme files must keep loading (ROADMAP D46).

use std::path::PathBuf;

use plinth_config::{ColorSchemeFile, PackKind};
use plinth_core::{BorderSource, Color, ColorScheme};

fn reference(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/packs/colors")
        .join(name)
}

#[test]
fn minimal_loads_as_the_defaults() {
    let scheme = ColorSchemeFile::load(&reference("minimal.plinth-colors.toml")).unwrap();
    assert_eq!(
        scheme,
        ColorSchemeFile::new("Minimal", ColorScheme::default())
    );
}

#[test]
fn full_loads_with_exact_values() {
    let scheme = ColorSchemeFile::load(&reference("full.plinth-colors.toml")).unwrap();
    assert_eq!(scheme.header.format, 1);
    assert_eq!(scheme.header.name, "Reference full");
    assert_eq!(scheme.header.author.as_deref(), Some("Plinth contributors"));
    assert_eq!(
        scheme.colors,
        ColorScheme {
            tint: Color::rgb(0x20, 0x40, 0x60),
            text: Color::rgb(0xF0, 0xE0, 0xD0),
            marquee_color: Color::rgb(0x33, 0x66, 0x99),
            border_color: Color::rgb(0x11, 0x22, 0x33),
            border_source: BorderSource::Custom,
            use_accent: true,
        }
    );
}

#[test]
fn hostile_clamps_name_and_falls_back_on_unknown_border_source() {
    let scheme = ColorSchemeFile::load(&reference("hostile.plinth-colors.toml")).unwrap();
    assert_eq!(scheme.header.name.chars().count(), 100);
    assert_eq!(scheme.colors.border_source, BorderSource::Mode);
}

#[test]
fn newer_format_still_loads() {
    let scheme = ColorSchemeFile::load(&reference("newer.plinth-colors.toml")).unwrap();
    assert_eq!(scheme.header.format, 99);
    assert_eq!(scheme.header.name, "Future format");
    assert!(scheme.colors.use_accent);
}

#[test]
fn wrong_type_fails_cleanly() {
    assert!(ColorSchemeFile::load(&reference("wrong-type.plinth-colors.toml")).is_err());
}

#[test]
fn save_then_load_round_trips_with_colors_extension() {
    let dir = tempfile::tempdir().unwrap();
    let path = PackKind::Colors.with_extension(&dir.path().join("ocean"));
    assert_eq!(
        path.file_name().unwrap().to_str().unwrap(),
        "ocean.plinth-colors.toml"
    );
    let mut scheme = ColorSchemeFile::new(
        "Ocean",
        ColorScheme {
            tint: Color::rgb(0x11, 0x33, 0x55),
            text: Color::rgb(0xEE, 0xF5, 0xFF),
            marquee_color: Color::rgb(0x22, 0x77, 0xBB),
            border_color: Color::rgb(0x44, 0x88, 0xCC),
            border_source: BorderSource::Custom,
            use_accent: true,
        },
    );
    scheme.header.author = Some("me".to_owned());
    scheme.save(&path).unwrap();
    assert_eq!(ColorSchemeFile::load(&path).unwrap(), scheme);
}

#[test]
fn oversized_file_is_refused_before_parsing() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("huge.plinth-colors.toml");
    let limit = PackKind::Colors.max_bytes() as usize;
    std::fs::write(&path, "a".repeat(limit + 1)).unwrap();
    assert!(matches!(
        ColorSchemeFile::load(&path).unwrap_err(),
        plinth_config::ConfigError::TooLarge { .. }
    ));
}

#[test]
fn legacy_deskspace_colors_extension_is_recognized() {
    assert_eq!(
        PackKind::Colors.name_from_path(std::path::Path::new("C:/old/ocean.DESKSPACE-COLORS.TOML")),
        "ocean"
    );
}
