//! What is committed while the settings window previews something else.
//!
//! The model shows the settings window's draft, and the session's saved
//! settings are what Cancel restores and an ordinary save writes. Every
//! change goes through `App::dispatch`, which counts as committed unless the
//! window itself made it, so a menu edit, a rename, or a drag updates both
//! sides without its caller having to know the window is open (ROADMAP D47).

use plinth_core::geometry::{Point, Rect};
use plinth_core::{Command, CommandOutcome, Desktop, Space, SpaceId, SpaceSettings};

use crate::settings::Session;

use super::App;

/// What a dispatched change means to an open settings window's baseline.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Change {
    /// An edit the user made outside the window. The options it changed are
    /// committed, and every other preview stays a preview.
    Committed,
    /// A committed edit of one space that names the option it sets, which may
    /// already show that value as a preview. These are the space's committed
    /// settings with the edit made (`App::choice`).
    Choice(SpaceId, Box<SpaceSettings>),
    /// The command carried whole committed spaces.
    Restored,
    /// The window's own edit: shown now, committed by Apply.
    Preview,
}

/// A space as undo records it: its index and state, or `None` when it does
/// not exist.
pub(super) type SpaceState = Option<(usize, Space)>;

/// The desktop as an ordinary save would write it: the model, with each space
/// holding its committed settings. Undo records and compares these, so a
/// preview neither enters the history nor makes an entry stale.
#[derive(Clone, Copy)]
pub(super) struct Committed<'a> {
    desktop: &'a Desktop,
    session: Option<&'a Session>,
}

impl<'a> Committed<'a> {
    pub(super) fn new(desktop: &'a Desktop, session: Option<&'a Session>) -> Self {
        Self { desktop, session }
    }

    pub(super) fn pages(self) -> &'a [plinth_core::Page] {
        self.desktop.pages()
    }

    pub(super) fn space_state(self, id: SpaceId) -> SpaceState {
        let (index, space) = self
            .desktop
            .spaces()
            .iter()
            .enumerate()
            .find(|(_, space)| space.id == id)?;
        let state = space.undo_snapshot();
        Some((
            index,
            match self.session.and_then(|session| session.saved_snapshot(id)) {
                Some(saved) => state
                    .with_settings(saved.settings.clone())
                    .with_item_order(&saved.item_order),
                None => state,
            },
        ))
    }
}

/// With no settings window, the model is what is committed.
#[cfg(test)]
impl<'a> From<&'a Desktop> for Committed<'a> {
    fn from(desktop: &'a Desktop) -> Self {
        Self::new(desktop, None)
    }
}

/// A space's settings and item order immediately before a command runs.
pub(super) struct SpaceBefore {
    id: SpaceId,
    settings: SpaceSettings,
    item_order: Vec<(plinth_core::ItemId, Point)>,
}

impl App {
    /// The settings window's edit on a space: shown now, committed by Apply.
    pub(super) fn dispatch_preview(&mut self, command: Command, near: Point) -> CommandOutcome {
        self.dispatch_as(command, near, Change::Preview)
    }

    /// The change that makes `choose`'s edit to space `id`'s committed
    /// settings, for an edit that sets an option to a given value. Such a
    /// value may already show as a preview, where the model does not change
    /// but the choice must still outlast Cancel.
    pub(super) fn choice(&self, id: SpaceId, choose: impl FnOnce(&mut SpaceSettings)) -> Change {
        let saved = self
            .settings_ui
            .session()
            .and_then(|session| session.saved(id));
        match saved {
            Some(saved) => {
                let mut settings = saved.clone();
                choose(&mut settings);
                Change::Choice(id, Box::new(settings))
            }
            None => Change::Committed,
        }
    }

    /// The settings and item order `ids` show now, to tell `settle` what a
    /// command changed. Nothing to tell while no settings window is open.
    pub(super) fn shown_settings(&self, ids: &[SpaceId]) -> Vec<SpaceBefore> {
        if !self.settings_ui.is_open() {
            return Vec::new();
        }
        ids.iter()
            .filter_map(|&id| {
                let space = self.config.desktop.space(id)?;
                Some(SpaceBefore {
                    id,
                    settings: space.settings(),
                    item_order: space.item_order(),
                })
            })
            .collect()
    }

    /// Brings the settings window's baseline in line with a `change` that
    /// applied. `before` is what `shown_settings` gave just before it.
    pub(super) fn settle(&mut self, before: Vec<SpaceBefore>, change: Change, commits_order: bool) {
        let Some(session) = self.settings_ui.session_mut() else {
            return;
        };
        for before in before {
            let id = before.id;
            match (self.config.desktop.space(id), &change) {
                (None, _) => session.forget_space(id),
                (Some(_), Change::Preview) => {
                    session.note_saved(id, before.settings, before.item_order);
                }
                (Some(space), Change::Restored) => {
                    session.replace_saved(id, space.settings());
                    session.replace_item_order(id, space.item_order());
                }
                (Some(space), Change::Committed | Change::Choice(..)) => {
                    session.commit_changes(id, &before.settings, &space.settings());
                    if commits_order {
                        session.replace_item_order(id, space.item_order());
                    }
                }
            }
        }
        if let Change::Choice(id, settings) = change {
            session.replace_saved(id, *settings);
        }
    }

    /// Where `ids` are and whether each keeps its size, to tell
    /// `note_resized` what a preview changed. Nothing to tell while no
    /// settings window is open.
    pub(super) fn sizes_shown(&self, ids: &[SpaceId]) -> Vec<(SpaceId, Rect, bool)> {
        if !self.settings_ui.is_open() {
            return Vec::new();
        }
        ids.iter()
            .filter_map(|&id| {
                let space = self.config.desktop.space(id)?;
                Some((id, space.rect(), space.user_sized()))
            })
            .collect()
    }

    /// Has the settings window remember the spaces that changed size by
    /// themselves since `sizes_shown` gave `before`, so Cancel can put them
    /// back.
    pub(super) fn note_resized(&mut self, before: Vec<(SpaceId, Rect, bool)>) {
        for (id, rect, user_sized) in before {
            let Some(space) = self.config.desktop.space(id) else {
                continue;
            };
            let now = space.rect();
            if (now, space.user_sized()) == (rect, user_sized) {
                continue;
            }
            if let Some(session) = self.settings_ui.session_mut() {
                session.note_resized(id, rect, now);
            }
        }
    }

    /// Closes the open undo entry, recording what is committed.
    pub(super) fn finish_undo(&mut self) {
        if !self.monitors.is_empty() && self.config.desktop.has_missing_space_homes() {
            self.config.desktop.record_missing_homes(&self.monitors);
        }
        let committed = Committed::new(&self.config.desktop, self.settings_ui.session());
        self.undo.finish(committed);
    }

    /// Puts back committed `spaces`, as undo and an abandoned drag do, while
    /// the settings window keeps what it previews on them. An option the
    /// restore changes takes the restored value in the window too.
    pub(super) fn restore_committed(&mut self, spaces: Vec<(SpaceId, SpaceState)>) -> bool {
        let drafts: Vec<(SpaceId, SpaceSettings)> = spaces
            .iter()
            .filter_map(|(id, state)| {
                let saved = self.settings_ui.session()?.saved(*id)?;
                let restored = state.as_ref()?.1.settings();
                let mut draft = self.config.desktop.space(*id)?.settings();
                draft.take_changes(saved, &restored);
                (draft != restored).then_some((*id, draft))
            })
            .collect();
        let restore = Command::RestoreSpaces { spaces };
        if !self
            .dispatch_as(restore, Point::default(), Change::Restored)
            .is_applied()
        {
            return false;
        }
        for (id, settings) in drafts {
            let settings = Box::new(settings);
            self.config
                .desktop
                .apply(Command::SetSpaceSettings { id, settings }, Rect::default());
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use plinth_config::{Config, ConfigStore};
    use plinth_core::{Column, LensTitle, SortKey, SortRule, SpaceView, ViewMode};

    use crate::app::persist::write_config_to;
    use crate::app::undo::StepOutcome;
    use crate::fixtures;

    use super::*;

    const AT: Point = Point::new(50, 50);

    /// An app with one space and a settings window open over it.
    fn previewing() -> (App, SpaceId) {
        let store = ConfigStore::with_path("C:/nowhere/plinth.toml");
        let mut app = App::new(Config::new(), store, false);
        let id = fixtures::create_space(&mut app.config.desktop, "Work", Rect::new(0, 0, 240, 180));
        open_settings(&mut app);
        (app, id)
    }

    fn open_settings(app: &mut App) {
        app.settings_ui
            .set_windowless(Some(Session::new(&app.config)));
    }

    fn preview(app: &mut App, command: Command) {
        assert!(app.dispatch_preview(command, AT).is_applied());
    }

    /// Edits space `id`'s view as the settings window does.
    fn preview_view(app: &mut App, id: SpaceId, edit: impl FnOnce(&SpaceView) -> SpaceView) {
        let view = edit(app.config.desktop.space(id).unwrap().view());
        preview(app, Command::SetSpaceView { id, view });
    }

    fn shown(app: &App, id: SpaceId) -> SpaceSettings {
        app.config.desktop.space(id).unwrap().settings()
    }

    fn saved(app: &App, id: SpaceId) -> SpaceSettings {
        let session = app.settings_ui.session().unwrap();
        session.saved(id).unwrap().clone()
    }

    fn cancel(app: &mut App) {
        assert!(app.revert_settings().is_some());
    }

    fn written(app: &mut App) -> Config {
        app.with_committed_config(|_, config| config.clone())
    }

    fn undo(app: &mut App) {
        assert!(matches!(app.apply_undo(), StepOutcome::Applied { .. }));
    }

    fn redo(app: &mut App) {
        assert!(matches!(app.apply_redo(), StepOutcome::Applied { .. }));
    }

    #[test]
    fn a_menu_edit_commits_alone_whichever_side_of_the_preview_it_comes() {
        for menu_first in [true, false] {
            let (mut app, id) = previewing();
            if menu_first {
                app.toggle_space_never_hide(id, AT);
            }
            preview(&mut app, Command::SetSpacePrivacy { id, on: true });
            if !menu_first {
                app.toggle_space_never_hide(id, AT);
            }
            let both = shown(&app, id);
            assert!(both.privacy && both.never_hide, "the desktop shows both");

            let file = written(&mut app);
            let on_disk = file.desktop.space(id).unwrap();
            assert!(on_disk.never_hide() && !on_disk.privacy());
            assert_eq!(shown(&app, id), both, "a save leaves the preview up");

            cancel(&mut app);
            let kept = shown(&app, id);
            assert!(kept.never_hide && !kept.privacy, "menu first: {menu_first}");
            undo(&mut app);
            assert!(!shown(&app, id).never_hide, "undo still knows the edit");
            redo(&mut app);
            assert!(shown(&app, id).never_hide);
        }
    }

    #[test]
    fn undo_and_redo_leave_the_preview_up_and_out_of_the_history() {
        let (mut app, id) = previewing();
        preview(&mut app, Command::SetSpacePrivacy { id, on: true });
        app.toggle_space_never_hide(id, AT);
        preview_view(&mut app, id, |view| SpaceView {
            status_bar: true,
            ..view.clone()
        });

        undo(&mut app);
        let now = shown(&app, id);
        assert!(!now.never_hide);
        assert!(now.privacy && now.view.status_bar, "still previewed");
        assert!(!saved(&app, id).privacy && !saved(&app, id).never_hide);
        redo(&mut app);
        let now = shown(&app, id);
        assert!(now.never_hide && now.privacy && now.view.status_bar);
        assert!(saved(&app, id).never_hide && !saved(&app, id).privacy);
    }

    #[test]
    fn the_menu_wins_for_the_option_both_sides_edit() {
        // The preview turned it on, and the menu turns it back off.
        let (mut app, id) = previewing();
        preview(&mut app, Command::SetSpaceNeverHide { id, on: true });
        app.toggle_space_never_hide(id, AT);
        assert!(!shown(&app, id).never_hide);
        assert!(!saved(&app, id).never_hide);
        assert_eq!(app.undo.undo_label(), None, "nothing committed changed");

        // The preview shows Details, and the menu chooses Details too.
        preview_view(&mut app, id, |view| SpaceView {
            compact: true,
            ..view.with_mode(ViewMode::Details)
        });
        let choose = |view: &SpaceView| view.with_mode(ViewMode::Details);
        let change = app.choice(id, |saved| saved.view = choose(&saved.view));
        let view = choose(&shown(&app, id).view);
        let command = Command::SetSpaceView { id, view };
        app.record_change("Change view", command, AT, Vec::new(), change);
        cancel(&mut app);
        let kept = shown(&app, id);
        assert_eq!(kept.view.mode, ViewMode::Details);
        assert!(!kept.view.compact, "the other view preview went");
        undo(&mut app);
        assert_eq!(shown(&app, id).view.mode, ViewMode::Icons);
    }

    #[test]
    fn two_options_of_one_view_stay_apart() {
        let (mut app, id) = previewing();
        preview_view(&mut app, id, |view| SpaceView {
            status_bar: true,
            sort: SortRule {
                descending: true,
                ..view.sort
            },
            ..view.clone()
        });
        let view = shown(&app, id).view.with_column_toggled(Column::Created);
        app.change_view(id, view, AT, "Choose columns");
        let rule = SortRule {
            key: SortKey::Size,
            ..shown(&app, id).view.sort
        };
        app.sort_space_items(id, rule, AT, Change::Committed);

        let kept = saved(&app, id).view;
        assert!(kept.columns.iter().any(|spec| spec.id == Column::Created));
        assert_eq!(kept.sort.key, SortKey::Size);
        assert!(!kept.sort.descending && !kept.status_bar);
        let now = shown(&app, id).view;
        assert!(now.sort.descending && now.status_bar, "still previewed");
    }

    #[test]
    fn an_applied_preview_makes_the_earlier_entry_stale() {
        let (mut app, id) = previewing();
        app.toggle_space_never_hide(id, AT);
        preview(&mut app, Command::SetSpacePrivacy { id, on: true });
        let config = app.config.clone();
        app.settings_ui.session_mut().unwrap().commit(&config);
        assert_eq!(
            app.apply_undo(),
            StepOutcome::Stale("Keep visible during quick-hide".to_owned()),
            "the space now differs from what the entry left"
        );
        assert!(shown(&app, id).never_hide);
    }

    #[test]
    fn a_space_made_while_the_window_is_open_reverts_to_how_it_was_made() {
        let (mut app, _) = previewing();
        let id = app.config.desktop.next_space_id();
        app.undo.begin("New space");
        let create = Command::CreateSpace {
            title: "New".into(),
            at: Point::new(300, 0),
            size: plinth_core::Size::new(240, 180),
            locked: false,
            icon: plinth_core::SpaceIcon::default(),
            view: SpaceView::default(),
        };
        assert!(app.dispatch(create, AT).is_applied());
        app.finish_undo();
        preview(&mut app, Command::SetSpacePrivacy { id, on: true });
        assert!(!written(&mut app).desktop.space(id).unwrap().privacy());
        let rect = Rect::new(600, 200, 240, 180);
        app.record_effects(
            "Move space",
            Command::PlaceSpace {
                id,
                rect,
                resized: false,
            },
            AT,
            Vec::new(),
        );
        let moved = app.config.desktop.space(id).unwrap().rect();
        cancel(&mut app);
        assert!(!shown(&app, id).privacy);
        assert_eq!(app.config.desktop.space(id).unwrap().rect(), moved);
        undo(&mut app);
        undo(&mut app);
        assert!(app.config.desktop.space(id).is_none(), "made, then unmade");
    }

    #[test]
    fn a_deleted_space_stays_deleted_and_undo_brings_it_back_without_its_preview() {
        let (mut app, id) = previewing();
        preview(&mut app, Command::SetSpacePrivacy { id, on: true });
        app.record_effects("Delete space", Command::DeleteSpace { id }, AT, Vec::new());
        assert!(app.settings_ui.session().unwrap().saved(id).is_none());
        assert!(written(&mut app).desktop.space(id).is_none());

        undo(&mut app);
        assert!(!shown(&app, id).privacy, "its preview went with it");
        redo(&mut app);
        cancel(&mut app);
        assert!(app.config.desktop.space(id).is_none());
    }

    #[test]
    fn an_abandoned_drag_keeps_the_preview() {
        let (mut app, id) = previewing();
        preview(&mut app, Command::SetSpacePrivacy { id, on: true });
        let before = app.config.desktop.space(id).unwrap().clone();
        app.undo.begin("Move space");
        let rect = Rect::new(600, 200, 240, 180);
        app.dispatch(
            Command::PlaceSpace {
                id,
                rect,
                resized: false,
            },
            AT,
        );
        let spaces = app.undo.abort();
        assert!(app.restore_committed(spaces));
        assert_eq!(*app.config.desktop.space(id).unwrap(), before);
        assert!(!saved(&app, id).privacy);
    }

    #[test]
    fn changing_a_lens_folder_commits_the_folder_and_not_a_previewed_title() {
        let (mut app, _) = previewing();
        let lens = fixtures::create_lens(
            &mut app.config.desktop,
            "Old",
            Rect::new(300, 0, 240, 180),
            "C:/Temp/Old",
        );
        open_settings(&mut app);
        preview(
            &mut app,
            Command::SetLensTitle {
                id: lens,
                title: LensTitle::Custom,
                text: "Mine".into(),
            },
        );
        let path = PathBuf::from("C:/Temp/New");
        app.set_lens_folder(lens, path.clone(), "Mine".into(), AT);

        let kept = saved(&app, lens);
        let folder = kept.folder.unwrap();
        assert_eq!(folder.path.as_path(), Path::new("C:/Temp/New"));
        assert_eq!(folder.title, LensTitle::FolderName);
        assert_eq!(kept.title, "New");
        assert_eq!(shown(&app, lens).title, "Mine", "still previewed");
    }

    #[test]
    fn a_preview_reaches_the_file_only_through_apply() {
        let root = std::env::temp_dir().join(format!("plinth-committed-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let (mut app, id) = previewing();
        app.store = ConfigStore::with_path(root.join("plinth.toml"));
        preview_view(&mut app, id, |view| view.with_mode(ViewMode::Details));
        app.toggle_space_never_hide(id, AT);

        app.write_config().unwrap();
        let space = |app: &App| app.store.load().unwrap().desktop.space(id).unwrap().clone();
        assert_eq!(space(&app).view().mode, ViewMode::Icons);
        assert!(space(&app).never_hide());
        write_config_to(&app.store, &app.config).unwrap();
        assert_eq!(space(&app).view().mode, ViewMode::Details);
        let _ = std::fs::remove_dir_all(&root);
    }

    fn previewing_items() -> (App, SpaceId, Vec<(plinth_core::ItemId, Point)>) {
        let store = ConfigStore::with_path("C:/nowhere/plinth.toml");
        let mut app = App::new(Config::new(), store, false);
        let id = fixtures::create_space(&mut app.config.desktop, "Work", Rect::new(0, 0, 320, 240));
        fixtures::add_item(&mut app.config.desktop, id, "C:/items/zeta.txt");
        fixtures::add_item(&mut app.config.desktop, id, "C:/items/alpha.txt");
        fixtures::add_item(&mut app.config.desktop, id, "C:/items/mid.txt");
        let original = app.config.desktop.space(id).unwrap().item_order();
        open_settings(&mut app);
        (app, id, original)
    }

    #[test]
    fn previewing_keep_sorted_and_cancelling_restores_original_order_and_positions() {
        let (mut app, id, original) = previewing_items();
        preview_view(&mut app, id, |view| SpaceView {
            keep_sorted: true,
            sort: SortRule {
                key: SortKey::Name,
                descending: false,
                folders_first: true,
            },
            ..view.clone()
        });
        let sorted = app.config.desktop.space(id).unwrap().item_order();
        assert_ne!(sorted, original);

        // Toggling Keep sorted back off leaves settings equal while item order differs.
        preview_view(&mut app, id, |view| SpaceView {
            keep_sorted: false,
            ..view.clone()
        });
        assert_eq!(app.config.desktop.space(id).unwrap().item_order(), sorted);

        cancel(&mut app);
        assert_eq!(app.config.desktop.space(id).unwrap().item_order(), original);
        assert!(!shown(&app, id).view.keep_sorted);
    }

    #[test]
    fn saving_during_keep_sorted_preview_writes_original_order_and_keeps_preview() {
        let (mut app, id, original) = previewing_items();
        preview_view(&mut app, id, |view| SpaceView {
            keep_sorted: true,
            sort: SortRule {
                key: SortKey::Name,
                descending: true,
                folders_first: true,
            },
            ..view.clone()
        });
        let preview_order = app.config.desktop.space(id).unwrap().item_order();
        assert_ne!(preview_order, original);

        // An unrelated committed fact refresh must not overwrite the saved order.
        let first_id = original[0].0;
        assert!(
            app.dispatch(
                Command::RefreshItemFacts {
                    space: id,
                    facts: vec![(
                        first_id,
                        plinth_core::ItemFacts {
                            size: Some(42),
                            ..Default::default()
                        },
                    )],
                },
                AT,
            )
            .is_applied()
        );

        let on_disk = written(&mut app);
        assert_eq!(on_disk.desktop.space(id).unwrap().item_order(), original);
        assert!(!on_disk.desktop.space(id).unwrap().view().keep_sorted);
        assert_eq!(
            on_disk
                .desktop
                .space(id)
                .unwrap()
                .item(first_id)
                .unwrap()
                .size,
            Some(42)
        );
        assert_eq!(
            app.config.desktop.space(id).unwrap().item_order(),
            preview_order
        );
        assert!(shown(&app, id).view.keep_sorted);

        cancel(&mut app);
        assert_eq!(app.config.desktop.space(id).unwrap().item_order(), original);
    }

    #[test]
    fn applying_keep_sorted_preview_commits_the_new_order() {
        let (mut app, id, original) = previewing_items();
        preview_view(&mut app, id, |view| SpaceView {
            keep_sorted: true,
            sort: SortRule {
                key: SortKey::Name,
                descending: false,
                folders_first: true,
            },
            ..view.clone()
        });
        let sorted = app.config.desktop.space(id).unwrap().item_order();
        assert_ne!(sorted, original);

        let config = app.config.clone();
        app.settings_ui.session_mut().unwrap().commit(&config);
        cancel(&mut app);
        assert_eq!(app.config.desktop.space(id).unwrap().item_order(), sorted);
    }

    #[test]
    fn committed_reorder_outside_settings_survives_cancel() {
        let (mut app, id, original) = previewing_items();
        preview(&mut app, Command::SetSpacePrivacy { id, on: true });
        let last = original[2].0;
        assert!(
            app.dispatch(Command::ReorderItem { id: last, index: 0 }, AT)
                .is_applied()
        );
        let reordered = app.config.desktop.space(id).unwrap().item_order();
        assert_ne!(reordered, original);

        cancel(&mut app);
        assert!(!shown(&app, id).privacy);
        assert_eq!(
            app.config.desktop.space(id).unwrap().item_order(),
            reordered
        );
    }
}
