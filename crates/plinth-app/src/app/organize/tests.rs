use plinth_config::{Config, ConfigStore};
use plinth_core::cleanup::CleanupRow;
use plinth_core::review::{DesktopScene, ReviewStage};
use plinth_platform::work_area_at;

use crate::app::undo::StepOutcome;
use crate::fixtures;

use super::*;

/// A scratch profile with a `Desktop` holding files, removed when dropped.
struct Scratch(PathBuf);

impl Scratch {
    fn new(test: &str, files: &[&str]) -> Self {
        let root =
            std::env::temp_dir().join(format!("plinth-organize-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let scratch = Self(root);
        for name in files {
            scratch.write(&format!("Desktop/{name}"), name);
        }
        scratch
    }

    fn at(&self, path: &str) -> PathBuf {
        path.split('/')
            .fold(self.0.clone(), |path, part| path.join(part))
    }

    fn write(&self, path: &str, text: &str) {
        let path = self.at(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    /// The file's text, or `None` when it is not there.
    fn read(&self, path: &str) -> Option<String> {
        std::fs::read_to_string(self.at(path)).ok()
    }

    fn app(&self) -> App {
        let store = ConfigStore::with_path(self.at("config/plinth.toml"));
        App::new(Config::new(), store, false)
    }

    fn folder(&self, kind: CleanupKind) -> Option<PathBuf> {
        match kind {
            CleanupKind::Pictures => Some(self.at("Pictures")),
            CleanupKind::Documents => Some(self.at("Documents/Plinth Bin")),
            CleanupKind::Music | CleanupKind::Videos => None,
        }
    }

    /// The review of everything on the scratch desktop, all of it selected.
    fn review(&self, app: &App) -> CleanupReview {
        let mut files: Vec<PathBuf> = std::fs::read_dir(self.at("Desktop"))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .collect();
        files.sort();
        // This machine's own screen, as in the app: applying clamps to it.
        let work = work_area_at(Point::ZERO);
        CleanupReview {
            plan: app.plan_cleanup(&files, |kind| self.folder(kind)),
            stage: ReviewStage {
                scene: DesktopScene {
                    monitors: vec![work],
                    work,
                    scale: 1.0,
                    ..DesktopScene::default()
                },
                ..ReviewStage::default()
            },
        }
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn why(organized: &Organized) -> Vec<(&str, &Stayed)> {
    let stayed = organized.stayed.iter();
    stayed
        .map(|(path, why)| (path.file_name().unwrap().to_str().unwrap(), why))
        .collect()
}

#[test]
fn a_review_that_is_cancelled_leaves_no_trace() {
    let scratch = Scratch::new("cancel", &["trip.jpg", "notes.txt"]);
    let app = scratch.app();
    let review = scratch.review(&app);
    assert_eq!(review.plan.file_count(), 2);
    drop(review);
    assert!(!scratch.at("Pictures").exists());
    assert!(!scratch.at("Documents").exists());
    assert!(app.config.desktop.spaces().is_empty());
    assert_eq!(app.undo.undo_label(), None);
}

#[test]
fn confirmed_files_and_lenses_undo_and_redo_as_one_step() {
    let scratch = Scratch::new("round-trip", &["trip.jpg", "notes.txt", "setup.exe"]);
    let mut app = scratch.app();
    let review = scratch.review(&app);
    let organized = app.carry_out(&mut None, &review).unwrap();

    assert_eq!(organized.moved, 2);
    assert_eq!(report(&organized), None);
    assert_eq!(scratch.read("Pictures/trip.jpg").unwrap(), "trip.jpg");
    assert!(scratch.read("Documents/Plinth Bin/notes.txt").is_some());
    assert!(scratch.read("Desktop/setup.exe").is_some());
    let spaces = app.config.desktop.spaces();
    let titles: Vec<&str> = spaces.iter().map(plinth_core::Space::title).collect();
    assert_eq!(titles, ["Pictures", "Documents"]);
    assert_eq!(app.undo.undo_label(), Some(TITLE));

    assert!(matches!(app.apply_undo(), StepOutcome::Applied { .. }));
    assert!(scratch.read("Desktop/trip.jpg").is_some());
    assert!(scratch.read("Desktop/notes.txt").is_some());
    assert!(scratch.read("Pictures/trip.jpg").is_none());
    assert!(app.config.desktop.spaces().is_empty());
    assert_eq!(app.undo.undo_label(), None, "one step undid all of it");

    assert!(matches!(app.apply_redo(), StepOutcome::Applied { .. }));
    assert!(scratch.read("Pictures/trip.jpg").is_some());
    assert_eq!(app.config.desktop.spaces().len(), 2);
}

#[test]
fn a_name_taken_after_the_preview_keeps_both_files() {
    let scratch = Scratch::new("taken", &["cat.jpg", "trip.jpg"]);
    let mut app = scratch.app();
    let review = scratch.review(&app);
    scratch.write("Pictures/cat.jpg", "another cat");
    let organized = app.carry_out(&mut None, &review).unwrap();

    assert_eq!(why(&organized), [("cat.jpg", &Stayed::NameTaken)]);
    assert_eq!(scratch.read("Pictures/cat.jpg").unwrap(), "another cat");
    assert_eq!(scratch.read("Desktop/cat.jpg").unwrap(), "cat.jpg");
    assert!(scratch.read("Pictures/trip.jpg").is_some());
    let text = report(&organized).unwrap();
    assert!(text.contains("moved 1 file,"), "{text}");
    assert!(text.contains("cat.jpg: the folder already has"), "{text}");

    assert!(matches!(app.apply_undo(), StepOutcome::Applied { .. }));
    assert_eq!(scratch.read("Desktop/trip.jpg").unwrap(), "trip.jpg");
    assert_eq!(scratch.read("Pictures/cat.jpg").unwrap(), "another cat");
}

#[test]
fn files_that_went_or_joined_a_space_during_the_review_are_skipped() {
    let scratch = Scratch::new("recheck", &["gone.jpg", "kept.jpg", "trip.jpg"]);
    let mut app = scratch.app();
    let review = scratch.review(&app);
    std::fs::remove_file(scratch.at("Desktop/gone.jpg")).unwrap();
    let rect = Rect::new(900, 400, 240, 200);
    let space = fixtures::create_space(&mut app.config.desktop, "Mine", rect);
    let kept = scratch.at("Desktop/kept.jpg");
    fixtures::add_item(&mut app.config.desktop, space, kept.to_str().unwrap());
    let organized = app.carry_out(&mut None, &review).unwrap();

    assert_eq!(
        why(&organized),
        [("gone.jpg", &Stayed::Gone), ("kept.jpg", &Stayed::Claimed)]
    );
    assert_eq!(organized.moved, 1);
    assert!(kept.exists());
}

#[test]
fn a_blocked_folder_fails_its_files_and_lens_but_not_the_others() {
    let scratch = Scratch::new("blocked", &["notes.txt", "trip.jpg"]);
    let mut app = scratch.app();
    // A file where the Documents folder would be.
    scratch.write("Documents", "in the way");
    let review = scratch.review(&app);
    let organized = app.carry_out(&mut None, &review).unwrap();

    assert_eq!(why(&organized), [("notes.txt", &Stayed::Failed)]);
    assert_eq!(organized.without_lens, [scratch.at("Documents/Plinth Bin")]);
    assert_eq!(organized.lenses.len(), 1);
    assert!(scratch.read("Pictures/trip.jpg").is_some());
    assert!(report(&organized).unwrap().contains("No lens could be"));

    assert!(matches!(app.apply_undo(), StepOutcome::Applied { .. }));
    assert!(scratch.read("Desktop/trip.jpg").is_some());
    assert!(app.config.desktop.spaces().is_empty());
}

#[test]
fn a_blocked_way_back_makes_the_undo_stale_and_replaces_nothing() {
    let scratch = Scratch::new("way-back", &["notes.txt", "trip.jpg"]);
    let mut app = scratch.app();
    let review = scratch.review(&app);
    app.carry_out(&mut None, &review).unwrap();
    scratch.write("Desktop/trip.jpg", "a new trip");

    assert_eq!(app.apply_undo(), StepOutcome::Stale(TITLE.to_owned()));
    assert_eq!(scratch.read("Desktop/trip.jpg").unwrap(), "a new trip");
    assert_eq!(scratch.read("Pictures/trip.jpg").unwrap(), "trip.jpg");
    assert!(scratch.read("Documents/Plinth Bin/notes.txt").is_some());
}

#[test]
fn nothing_changes_when_the_snapshot_cannot_be_saved() {
    let scratch = Scratch::new("no-snapshot", &["trip.jpg"]);
    // A file where Plinth's own folder would be.
    scratch.write("config", "in the way");
    let mut app = scratch.app();
    let review = scratch.review(&app);

    assert!(app.carry_out(&mut None, &review).is_err());
    assert!(scratch.read("Desktop/trip.jpg").is_some());
    assert!(!scratch.at("Pictures").exists());
    assert!(app.config.desktop.spaces().is_empty());
    assert_eq!(app.undo.undo_label(), None);
}

#[test]
fn only_what_is_checked_happens() {
    let scratch = Scratch::new("choices", &["cat.jpg", "notes.txt", "trip.jpg"]);
    let mut app = scratch.app();
    let mut review = scratch.review(&app);
    review
        .plan
        .set_checked(CleanupRow::File { group: 0, file: 0 }, false);
    review.plan.set_checked(CleanupRow::Group(1), false);
    review.plan.set_checked(CleanupRow::Lens(1), false);
    let organized = app.carry_out(&mut None, &review).unwrap();

    assert_eq!((organized.moved, organized.lenses.len()), (1, 1));
    assert!(scratch.read("Desktop/cat.jpg").is_some());
    assert!(scratch.read("Desktop/notes.txt").is_some());
    assert!(!scratch.at("Documents").exists());
}

#[test]
fn a_lens_opens_where_the_preview_showed_it_and_keeps_its_size() {
    let scratch = Scratch::new("places", &["notes.txt", "trip.jpg"]);
    let mut app = scratch.app();
    let review = scratch.review(&app);
    let organized = app.carry_out(&mut None, &review).unwrap();

    for (id, rect) in organized.lenses.iter().zip(review.new_rects()) {
        let space = app.config.desktop.space(*id).unwrap();
        assert_eq!(space.rect(), rect);
        assert!(space.user_sized());
    }
}

#[test]
fn a_lens_already_on_the_folder_is_reused_and_a_desktop_lens_claims_all() {
    let scratch = Scratch::new("reuse", &["trip.jpg"]);
    let mut app = scratch.app();
    let rect = Rect::new(900, 400, 240, 200);
    let pictures = scratch.at("Pictures");
    let pictures = pictures.to_str().unwrap();
    fixtures::create_lens(&mut app.config.desktop, "Photos", rect, pictures);
    let review = scratch.review(&app);
    assert_eq!(review.plan.file_count(), 1);
    assert_eq!(review.plan.selected_lenses().count(), 0);

    let desktop = scratch.at("Desktop");
    let desktop = desktop.to_str().unwrap();
    fixtures::create_lens(&mut app.config.desktop, "Desktop", rect, desktop);
    assert_eq!(scratch.review(&app).plan.file_count(), 0);
}

#[test]
fn a_long_report_is_cut_short() {
    let stayed = (0..12).map(|n| (PathBuf::from(format!("{n}.jpg")), Stayed::Failed));
    let organized = Organized {
        stayed: stayed.collect(),
        ..Organized::default()
    };
    let text = report(&organized).unwrap();
    assert!(text.ends_with("and 2 more"), "{text}");
    assert_eq!(text.lines().count(), 12);
}

#[test]
fn welcome_leads_to_one_offer_and_only_on_a_crowded_desktop() {
    let names: Vec<String> = (0..11).map(|n| format!("{n}.jpg")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    for (count, asks) in [(10, false), (11, true)] {
        // What stays on the desktop does not count toward the offer.
        let files = [&names[..count], &["setup.exe", "Tool.lnk"]].concat();
        let scratch = Scratch::new(&format!("offer-{count}"), &files);
        let mut app = scratch.app();
        let files = scratch.review(&app).plan.file_count();
        assert_eq!(files, count);
        assert!(!app.take_offer(files), "a launch without welcome");
        app.welcomed = true;
        assert_eq!(app.take_offer(files), asks);
        assert!(!app.take_offer(files), "the offer comes once");
    }
}
