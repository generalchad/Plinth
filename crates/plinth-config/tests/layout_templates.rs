//! Reference layout template packs must keep loading.
//!
//! A shared pack file must keep loading forever: once a format is shared, a
//! renamed field breaks deployed workplace templates. Never edit or delete a
//! reference file; add a new one when the format changes.

use std::path::{Path, PathBuf};

use plinth_config::{
    Config, ConfigError, ConfigStore, KnownFolders, LayoutApplyWhen, LayoutTemplateFile,
    LayoutTemplateMode, MAX_TEMPLATE_PATH_CHARS, PackKind, PathExpandError, layout_template,
};
use plinth_core::consolidate::RuleAction;
use plinth_core::layout::{
    CELL_SIZE_RANGE, COLUMNS_RANGE, GAP_RANGE, SNAP_RANGE, TITLE_HEIGHT_RANGE,
};
use plinth_core::theme::{ICON_SIZE_RANGE, TINT_OPACITY_RANGE, corner};
use plinth_core::{
    AppliedTemplate, Backdrop, ItemId, MAX_TEMPLATE_SOURCE_CHARS, PageId, SpaceId,
    TemplatePageLink, TemplateSpaceLink,
};

fn reference(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/packs/layouts")
        .join(name)
}

fn test_folders() -> KnownFolders {
    KnownFolders {
        documents: Some(PathBuf::from(r"C:\Users\Taylor\Documents")),
        downloads: Some(PathBuf::from(r"C:\Users\Taylor\Downloads")),
        onedrive: Some(PathBuf::from(r"C:\Users\Taylor\OneDrive - Fabrikam")),
        user_profile: Some(PathBuf::from(r"C:\Users\Taylor")),
        desktop: Some(PathBuf::from(r"C:\Users\Taylor\Desktop")),
        pictures: Some(PathBuf::from(r"C:\Users\Taylor\Pictures")),
        music: Some(PathBuf::from(r"C:\Users\Taylor\Music")),
        videos: Some(PathBuf::from(r"C:\Users\Taylor\Videos")),
    }
}

#[test]
fn minimal_loads_as_the_defaults() {
    let loaded = LayoutTemplateFile::load(&reference("minimal.plinth-layout.toml")).unwrap();
    let mut expected = LayoutTemplateFile::default();
    expected.header.format = layout_template::FORMAT;
    expected.header.name = "Minimal".to_owned();
    assert_eq!(loaded, expected);
    assert_eq!(loaded.mode, LayoutTemplateMode::Unlocked);
    assert_eq!(loaded.apply, LayoutApplyWhen::RevisionChange);
}

#[test]
fn hostile_loads_clamped_and_expands_safely() {
    let loaded = LayoutTemplateFile::load(&reference("hostile.plinth-layout.toml")).unwrap();
    assert_eq!(loaded.header.name.chars().count(), 100);
    assert_eq!(
        loaded.header.author.as_deref().unwrap().chars().count(),
        100
    );
    assert_eq!(loaded.revision, 3);
    assert_eq!(
        loaded.mode,
        LayoutTemplateMode::Unlocked,
        "unknown mode word falls back to default"
    );
    assert_eq!(
        loaded.apply,
        LayoutApplyWhen::RevisionChange,
        "unknown apply word falls back to default"
    );

    let theme = loaded.theme.as_ref().unwrap();
    assert_eq!(theme.backdrop, Backdrop::default());
    assert_eq!(theme.corner_radius, corner::MAX);
    assert_eq!(theme.tint_opacity, TINT_OPACITY_RANGE.1);
    assert_eq!(theme.icon_size, ICON_SIZE_RANGE.0);

    let grid = loaded.layout.layout;
    assert_eq!(grid.cell_width, CELL_SIZE_RANGE.1);
    assert_eq!(grid.cell_height, CELL_SIZE_RANGE.0);
    assert_eq!(grid.title_height, TITLE_HEIGHT_RANGE.0);
    assert_eq!(grid.columns, COLUMNS_RANGE.1);
    assert_eq!(grid.gap, GAP_RANGE.1);
    assert_eq!(grid.padding, GAP_RANGE.0);
    assert_eq!(grid.snap, SNAP_RANGE.1);

    // Zero id and duplicate SpaceId(1) were dropped; lens items were stripped.
    assert_eq!(loaded.layout.spaces.len(), 3);
    assert_eq!(loaded.layout.spaces[0].id, SpaceId(1));
    assert_eq!(loaded.layout.spaces[0].rect().width, 1);
    assert_eq!(loaded.layout.spaces[0].rect().height, 1);
    assert_eq!(loaded.layout.spaces[0].title_height, TITLE_HEIGHT_RANGE.1);
    assert!(loaded.layout.spaces[1].items().is_empty());

    let (expanded, report) = loaded.expand(&test_folders());
    assert_eq!(report.dropped_lenses.len(), 1);
    assert_eq!(report.dropped_lenses[0].0, SpaceId(3));
    assert_eq!(report.dropped_lenses[0].2, PathExpandError::Traversal);
    assert_eq!(
        report.dropped_items, 2,
        "traversal and relative items dropped"
    );

    assert_eq!(expanded.layout.spaces.len(), 2);
    let space = &expanded.layout.spaces[0];
    assert_eq!(space.items().len(), 1);
    assert_eq!(space.items()[0].id, ItemId(10));
    assert_eq!(
        space.items()[0].path,
        PathBuf::from(r"C:\Users\Taylor\Apps\Good.lnk")
    );

    let lens = &expanded.layout.spaces[1];
    assert_eq!(lens.id, SpaceId(2));
    assert_eq!(
        lens.folder_view().unwrap().path,
        PathBuf::from(r"C:\Users\Taylor\Downloads\Incoming")
    );

    // Rule targeting dropped SpaceId(3) was removed; future rule became Ignore.
    assert_eq!(expanded.consolidate_rules.len(), 2);
    assert_eq!(
        expanded.consolidate_rules[0].action,
        RuleAction::MoveTo { space: SpaceId(1) }
    );
    assert_eq!(expanded.consolidate_rules[1].action, RuleAction::Ignore);
}

#[test]
fn a_newer_format_still_loads_and_expands_onedrive() {
    let loaded = LayoutTemplateFile::load(&reference("newer.plinth-layout.toml")).unwrap();
    assert_eq!(loaded.header.format, 99);
    assert_eq!(loaded.header.name, "Future template");
    assert_eq!(loaded.revision, 5);
    assert_eq!(loaded.mode, LayoutTemplateMode::Flexible);
    assert_eq!(loaded.apply, LayoutApplyWhen::EveryStart);
    assert_eq!(loaded.layout.layout.gap, 8);
    assert_eq!(loaded.layout.spaces.len(), 1);

    let (expanded, report) = loaded.expand(&test_folders());
    assert!(report.dropped_lenses.is_empty());
    assert_eq!(
        expanded.layout.spaces[0].folder_view().unwrap().path,
        PathBuf::from(r"C:\Users\Taylor\OneDrive - Fabrikam\Team")
    );
}

#[test]
fn a_wrong_type_fails_and_names_layout_template() {
    let error = LayoutTemplateFile::load(&reference("wrong-type.plinth-layout.toml")).unwrap_err();
    let message = error.to_string();
    assert!(
        message.starts_with("layout template file ") && message.contains("is not usable"),
        "{message}"
    );
}

#[test]
fn an_oversized_layout_template_is_refused_before_parsing() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("huge.plinth-layout.toml");
    let limit = PackKind::Layout.max_bytes();
    let padding = " ".repeat(limit as usize);
    std::fs::write(&path, format!("name = \"Huge\"\n{padding}")).unwrap();
    match LayoutTemplateFile::load(&path).unwrap_err() {
        ConfigError::TooLarge { limit: refused, .. } => assert_eq!(refused, limit),
        other => panic!("expected TooLarge, got {other:?}"),
    }
}

#[test]
fn store_pack_dir_lists_layouts_and_isolates_cache_path() {
    let dir = tempfile::tempdir().unwrap();
    let store = ConfigStore::with_path(dir.path().join("plinth.toml"));
    let layouts_dir = store.ensure_pack_dir(PackKind::Layout).unwrap();
    assert_eq!(layouts_dir, store.pack_dir(PackKind::Layout));
    assert_eq!(
        store.layout_cache_path(),
        dir.path().join("layout-template.cache.toml")
    );

    let file = PackKind::Layout.with_extension(&layouts_dir.join("Standard"));
    let mut template = LayoutTemplateFile::default();
    template.header.name = "Standard".to_owned();
    template.save(&file).unwrap();

    // Populate the cache; listing layouts/ must not include the cache file.
    let loaded = layout_template::load_with_cache(&file, &store.layout_cache_path()).unwrap();
    assert!(!loaded.from_cache);
    assert_eq!(LayoutTemplateFile::list(&layouts_dir).len(), 1);
    assert_eq!(
        layout_template::normalized_source_key(Path::new("C:/a/b.plinth-layout.toml")),
        r"C:\a\b.plinth-layout.toml"
    );
    const { assert!(MAX_TEMPLATE_PATH_CHARS >= 1024) };
    const { assert!(MAX_TEMPLATE_SOURCE_CHARS >= 1024) };
}

#[test]
fn config_persists_applied_template_only_when_present() {
    let dir = tempfile::tempdir().unwrap();
    let store = ConfigStore::with_path(dir.path().join("plinth.toml"));

    let plain = Config::new();
    let plain_text = ConfigStore::serialize(&plain).unwrap();
    assert!(
        !plain_text.contains("applied_template"),
        "default config omits applied_template:\n{plain_text}"
    );

    let mut managed = Config::new();
    managed.applied_template = Some(AppliedTemplate {
        source: r"\\corp\share\team.plinth-layout.toml".to_owned(),
        revision: 2,
        spaces: vec![TemplateSpaceLink {
            template: SpaceId(1),
            local: SpaceId(4),
        }],
        pages: vec![TemplatePageLink {
            template: PageId(1),
            local: PageId(2),
        }],
        rule_count: 1,
    });
    store.save(&managed).unwrap();
    let loaded = store.load().unwrap();
    assert_eq!(loaded.applied_template, managed.applied_template);
}

#[test]
fn layout_template_carries_shared_cleanup_expands_tokens_and_rejects_traversal() {
    use plinth_core::{SharedCleanupConfig, SharedCleanupDestination, SharedCleanupTrigger};

    let dir = tempfile::tempdir().unwrap();
    let known = test_folders();
    let cleanup = SharedCleanupConfig {
        enabled: true,
        trigger: SharedCleanupTrigger::Age,
        older_than_days: 7,
        destination: Some(SharedCleanupDestination::Archive {
            folder: PathBuf::from(r"C:\Users\Taylor\Documents\Desktop Archive"),
        }),
        include: vec!["*.pdf".into()],
        exclude: vec!["*.lnk".into()],
        dry_run: true,
    };

    let template = LayoutTemplateFile::from_desktop(
        "Shared Lab",
        &plinth_core::Desktop::new(),
        None,
        Vec::new(),
        &known,
        |_| false,
    )
    .with_shared_cleanup(cleanup, &known);

    let path = dir.path().join("shared-lab.plinth-layout.toml");
    template.save(&path).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains(r"{Documents}\Desktop Archive"), "{text}");

    let loaded = LayoutTemplateFile::load(&path).unwrap();
    let (expanded, report) = loaded.expand(&known);
    assert_eq!(report.dropped_cleanup_archive, None);
    assert_eq!(
        expanded.shared_cleanup.as_ref().unwrap().destination,
        Some(SharedCleanupDestination::Archive {
            folder: PathBuf::from(r"C:\Users\Taylor\Documents\Desktop Archive"),
        })
    );

    // Hostile traversal in archive path is rejected cleanly on expand.
    let hostile_path = dir.path().join("hostile-cleanup.plinth-layout.toml");
    std::fs::write(
        &hostile_path,
        "format = 1\n\
         name = \"Hostile Cleanup\"\n\
         [shared_cleanup]\n\
         enabled = true\n\
         trigger = \"on_logon\"\n\
         destination = { kind = \"archive\", folder = \"{Documents}\\\\..\\\\..\\\\Windows\" }\n",
    )
    .unwrap();
    let hostile = LayoutTemplateFile::load(&hostile_path).unwrap();
    let (expanded, report) = hostile.expand(&known);
    assert_eq!(
        report.dropped_cleanup_archive,
        Some((
            PathBuf::from(r"{Documents}\..\..\Windows"),
            PathExpandError::Traversal
        ))
    );
    assert_eq!(expanded.shared_cleanup.unwrap().destination, None);
}

#[test]
fn deployment_guide_example_and_apply_variants_parse_cleanly() {
    use plinth_core::{SharedCleanupDestination, SharedCleanupTrigger};

    // Guard the documented snake_case wire names for `LayoutApplyWhen`.
    for (word, expected) in [
        ("first_run", LayoutApplyWhen::FirstRun),
        ("revision_change", LayoutApplyWhen::RevisionChange),
        ("every_start", LayoutApplyWhen::EveryStart),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("apply.plinth-layout.toml");
        std::fs::write(
            &path,
            format!("format = 1\nname = \"Apply\"\napply = \"{word}\"\n"),
        )
        .unwrap();
        let loaded = LayoutTemplateFile::load(&path).unwrap();
        assert_eq!(loaded.apply, expected, "{word}");
        loaded.save(&path).unwrap();
        let saved = std::fs::read_to_string(&path).unwrap();
        assert!(saved.contains(&format!("apply = \"{word}\"")), "{saved}");
    }

    // Parse and expand the example `.plinth-layout.toml` directly from `docs/DEPLOYMENT.md`
    // so documentation never drifts from the real template schema.
    let doc_path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join("docs/DEPLOYMENT.md");
    let doc = std::fs::read_to_string(&doc_path)
        .expect("docs/DEPLOYMENT.md should exist")
        .replace("\r\n", "\n");
    let start = doc
        .find("```toml\n")
        .expect("docs/DEPLOYMENT.md should include a ```toml example");
    let rest = &doc[start + "```toml\n".len()..];
    let end = rest
        .find("\n```")
        .expect("docs/DEPLOYMENT.md toml fence should close");
    let example_toml = &rest[..end];

    let dir = tempfile::tempdir().unwrap();
    let example_path = dir.path().join("deployment-example.plinth-layout.toml");
    std::fs::write(&example_path, example_toml).unwrap();

    let loaded = LayoutTemplateFile::load(&example_path).unwrap();
    assert_eq!(loaded.header.name, "Standard Workstation");
    assert_eq!(loaded.revision, 1);
    assert_eq!(loaded.mode, LayoutTemplateMode::Flexible);
    assert_eq!(loaded.apply, LayoutApplyWhen::RevisionChange);
    assert_eq!(loaded.layout.spaces.len(), 2);

    let (expanded, report) = loaded.expand(&test_folders());
    assert!(report.dropped_lenses.is_empty(), "{report:?}");
    assert_eq!(report.dropped_items, 0, "{report:?}");
    assert_eq!(report.dropped_cleanup_archive, None, "{report:?}");
    assert_eq!(
        expanded.layout.spaces[1].folder_view().unwrap().path,
        PathBuf::from(r"C:\Users\Taylor\Documents")
    );
    let cleanup = expanded.shared_cleanup.as_ref().unwrap();
    assert!(cleanup.enabled);
    assert_eq!(cleanup.trigger, SharedCleanupTrigger::Age);
    assert_eq!(cleanup.older_than_days, 7);
    assert!(cleanup.dry_run);
    assert_eq!(
        cleanup.destination,
        Some(SharedCleanupDestination::Archive {
            folder: PathBuf::from(r"C:\Users\Taylor\Documents\Desktop Archive"),
        })
    );
}
