use std::fs;
use std::time::{SystemTime, UNIX_EPOCH};

use plinth_config::{Config, ConfigStore, PackKind, SnapshotFile};
use plinth_core::consolidate::{ConsolidateRule, RuleCondition};
use plinth_core::review::ReviewStage;
use plinth_platform::WatchKey;

use super::*;
use crate::app::undo::StepOutcome;
use crate::fixtures;
use crate::settings::Session;

struct Scratch(PathBuf);

impl Scratch {
    fn new(test: &str) -> Self {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "plinth-rules-{test}-{}-{stamp}",
            std::process::id()
        ));
        fs::create_dir(&path).unwrap();
        let scratch = Self(path);
        fs::create_dir(scratch.desktop()).unwrap();
        fs::create_dir(scratch.0.join("Filed")).unwrap();
        scratch
    }

    fn app(&self) -> App {
        App::new(
            Config::new(),
            ConfigStore::with_path(self.0.join("config/plinth.toml")),
            false,
        )
    }

    fn desktop(&self) -> PathBuf {
        self.0.join("Desktop")
    }

    fn add(&self, name: &str) -> PathBuf {
        let path = self.desktop().join(name);
        fs::write(&path, name).unwrap();
        path
    }

    fn lens(&self, app: &mut App) -> SpaceId {
        let space = fixtures::create_lens(
            &mut app.config.desktop,
            "Filed",
            Rect::new(0, 0, 240, 200),
            self.0.join("Filed").to_str().unwrap(),
        );
        app.config
            .window
            .consolidate_rules
            .push(rule("*", RuleAction::MoveTo { space }));
        space
    }

    fn review(&self, app: &App, files: &[&str]) -> RuleReview {
        let samples = files.iter().map(|name| {
            let path = self.desktop().join(name);
            let file = sample_desktop_file(&path).unwrap();
            (path, file)
        });
        RuleReview {
            stage: ReviewStage::default(),
            routes: app.plan_routes(&self.desktop(), samples),
        }
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn rule(pattern: &str, action: RuleAction) -> ConsolidateRule {
    ConsolidateRule {
        condition: RuleCondition::Name {
            patterns: vec![pattern.into()],
        },
        action,
    }
}

#[test]
fn only_committed_rules_watch_the_personal_desktop_without_takeover() {
    let scratch = Scratch::new("watches");
    let mut app = scratch.app();
    let folders = [
        (WatchKey::Desktop, scratch.desktop()),
        (WatchKey::PublicDesktop, scratch.0.join("Public")),
    ];
    app.config.window.take_over_desktop = false;
    app.settings_ui
        .set_windowless(Some(Session::new(&app.config)));
    app.config.window.rules_enabled = true;
    assert!(app.desired_watches(folders.clone()).is_empty());
    app.settings_ui.set_windowless(None);
    assert_eq!(
        app.desired_watches(folders.clone()),
        HashMap::from([folders[0].clone()])
    );
    app.config.window.take_over_desktop = true;
    assert_eq!(app.desired_watches(folders.clone()), HashMap::from(folders));
}

#[test]
fn a_watch_only_routes_settled_arrivals_and_resets_when_the_desktop_moves() {
    let scratch = Scratch::new("arrivals");
    let mut watch = DesktopRules::default();
    let folder = scratch.desktop();
    let old = scratch.add("old.pdf");
    watch.listing(&folder, [old.clone()].into_iter(), false);
    let mut paths = vec![
        old,
        scratch.add("a.TMP"),
        scratch.add("b.crdownload"),
        scratch.add("c.part"),
    ];
    watch.listing(&folder, paths.clone().into_iter(), false);
    assert!(!watch.waiting());
    let done = folder.join("done.zip");
    fs::rename(paths.pop().unwrap(), &done).unwrap();
    paths.push(done.clone());
    watch.listing(&folder, paths.clone().into_iter(), false);
    assert!(watch.settled().is_empty());
    fs::write(&done, "a larger file").unwrap();
    assert!(watch.settled().is_empty());
    assert_eq!(watch.settled()[0].0, done);
    watch.listing(&folder, paths.into_iter(), false);
    assert!(!watch.waiting());
    watch.listing(&scratch.0, [scratch.0.join("different")].into_iter(), false);
    assert!(!watch.waiting());
}

#[test]
fn locked_returned_and_out_of_scope_paths_stay_loose() {
    let scratch = Scratch::new("excluded");
    let mut watch = DesktopRules::default();
    let folder = scratch.desktop();
    watch.listing(&folder, std::iter::empty(), false);
    let locked = scratch.add("writing.txt");
    let handle = fs::File::open(&locked).unwrap();
    let returned = scratch.add("back.lnk");
    watch.remember_return(&returned);
    let dragged = scratch.add("dragged.txt");
    watch.remember_drag(Path::new("elsewhere/DRAGGED.TXT"));
    let paths = [
        locked.clone(),
        returned,
        dragged,
        scratch.0.join("public.txt"),
    ];
    watch.listing(&folder, paths.into_iter(), false);
    assert!(watch.settled().is_empty());
    assert!(watch.settled().is_empty());
    assert!(watch.waiting());
    drop(handle);
    assert!(watch.settled().is_empty());
    let ready = watch.settled();
    assert_eq!(ready.len(), 1);
    assert_eq!(ready[0].0, locked);
    assert!(!watch.waiting());
    assert!(sample_desktop_file(&folder).is_none());
    assert!(sample_desktop_file(&scratch.add("desktop.ini")).is_none());
    let later = scratch.add("while-locked.txt");
    watch.listing(&folder, [later.clone()].into_iter(), true);
    watch.listing(&folder, [later].into_iter(), false);
    assert!(!watch.waiting());
}

#[test]
fn a_review_preempts_queued_and_late_arrivals() {
    let scratch = Scratch::new("pending");
    let mut watch = DesktopRules::default();
    let folder = scratch.desktop();
    watch.listing(&folder, std::iter::empty(), false);
    let queued = scratch.add("queued.txt");
    let late = scratch.add("late.txt");
    watch.listing(&folder, [queued.clone()].into_iter(), false);
    assert!(watch.waiting());
    watch.reviewed(&queued);
    watch.reviewed(&late);
    watch.listing(&folder, [queued, late].into_iter(), false);
    assert!(!watch.waiting());
}

#[test]
fn a_manual_run_rechecks_files_preserves_collisions_and_undo_does_not_requeue() {
    let scratch = Scratch::new("review");
    let mut app = scratch.app();
    let id = scratch.lens(&mut app);
    app.config
        .window
        .consolidate_rules
        .insert(0, rule("keep*", RuleAction::Ignore));
    let files = [
        "keep.pdf",
        "file.pdf",
        "skip.pdf",
        "changed.pdf",
        "taken.pdf",
        "a.part",
    ];
    for name in files {
        scratch.add(name);
    }
    let mut review = scratch.review(&app, &files);
    assert_eq!(review.rows().len(), 4);
    assert!(review.rows()[0].detail.contains("Filed"));
    review.set_checked(1, false);
    assert_eq!(review.leaving().len(), 3);
    fs::write(scratch.desktop().join("changed.pdf"), "new content").unwrap();
    let taken = scratch.0.join("Filed/taken.pdf");
    fs::write(&taken, "original").unwrap();
    let results = app.apply_review(&mut None, review).unwrap();
    assert_eq!(results.routed, HashMap::from([(id, 1)]));
    assert_eq!(results.skipped, 2);
    assert_eq!(fs::read_to_string(taken).unwrap(), "original");
    for name in files {
        assert_eq!(scratch.desktop().join(name).exists(), name != "file.pdf");
    }
    assert_eq!(
        SnapshotFile::list(&app.store.pack_dir(PackKind::Snapshot)).len(),
        1
    );
    assert_eq!(app.undo.undo_label(), Some(TITLE));
    app.rules
        .listing(&scratch.desktop(), std::iter::empty(), false);
    assert!(matches!(app.apply_undo(), StepOutcome::Applied { .. }));
    let back = scratch.desktop().join("file.pdf");
    assert!(back.exists());
    app.rules
        .listing(&scratch.desktop(), [back.clone()].into_iter(), false);
    assert!(!app.rules.waiting());
    assert!(matches!(app.apply_redo(), StepOutcome::Applied { .. }));
    assert!(!back.exists());
}

#[test]
fn snapshot_failure_and_a_missing_destination_never_move_a_file() {
    let scratch = Scratch::new("snapshot");
    let mut app = scratch.app();
    let id = scratch.lens(&mut app);
    let path = scratch.add("notes.txt");
    let review = scratch.review(&app, &["notes.txt"]);
    fs::write(scratch.0.join("config"), "blocked").unwrap();
    assert!(app.apply_review(&mut None, review).is_err());
    assert!(path.exists());
    fixtures::apply(&mut app.config.desktop, Command::DeleteSpace { id });
    app.config.window.consolidate_rules.push(rule(
        "*",
        RuleAction::NewSpace {
            title: "Other".into(),
        },
    ));
    assert!(scratch.review(&app, &["notes.txt"]).is_empty());
}

#[test]
fn new_space_is_created_once_bound_and_reused_by_later_arrivals() {
    let scratch = Scratch::new("bind");
    let mut app = scratch.app();
    let action = RuleAction::NewSpace {
        title: "Apps".into(),
    };
    app.config.window.consolidate_rules =
        vec![rule("*.lnk", action.clone()), rule("*.url", action.clone())];
    app.settings_ui
        .set_windowless(Some(Session::new(&app.config)));
    let first = scratch.add("one.LNK");
    let second = scratch.add("two.lnk");
    let review = scratch.review(&app, &["one.LNK", "two.lnk"]);
    assert_eq!(review.titles(), ["Apps"]);
    let results = app.apply_review(&mut None, review).unwrap();
    assert_eq!(results.skipped, 0);
    assert!(!first.exists() && !second.exists());
    let space = app.config.desktop.spaces()[0].id;
    assert_eq!(results.routed, HashMap::from([(space, 2)]));
    assert_eq!(
        app.committed_window().consolidate_rules[0].action,
        RuleAction::MoveTo { space }
    );
    assert_eq!(app.config.window.consolidate_rules[1].action, action);
    let third = scratch.add("three.lnk");
    let review = scratch.review(&app, &["three.lnk"]);
    assert!(review.titles().is_empty());
    app.route_files(&mut None, review.routes, &HashMap::new());
    assert_eq!(app.config.desktop.spaces().len(), 1);
    assert_eq!(app.config.desktop.space(space).unwrap().items().len(), 3);
    assert!(matches!(app.apply_undo(), StepOutcome::Applied { .. }));
    assert!(third.exists());
    assert!(matches!(app.apply_undo(), StepOutcome::Applied { .. }));
    assert!(first.exists() && second.exists());
    assert!(app.config.desktop.spaces().is_empty());
}

#[test]
fn link_only_reviews_keep_originals_visible_and_respect_the_desktop_lock() {
    let scratch = Scratch::new("links");
    let mut app = scratch.app();
    let space = fixtures::create_space(&mut app.config.desktop, "Files", Rect::new(0, 0, 240, 200));
    app.config
        .window
        .consolidate_rules
        .push(rule("*", RuleAction::MoveTo { space }));
    let path = scratch.add("notes.txt");
    let review = scratch.review(&app, &["notes.txt"]);
    assert!(review.leaving().is_empty());
    assert!(!review.is_empty());
    assert!(review.rows()[0].detail.contains("keep the original"));
    fixtures::apply(
        &mut app.config.desktop,
        Command::SetDesktopLocked { on: true },
    );
    assert!(
        app.route_files(&mut None, review.routes, &HashMap::new())
            .routed
            .is_empty()
    );
    assert!(path.exists());
    assert!(app.undo.undo_label().is_none());
}
