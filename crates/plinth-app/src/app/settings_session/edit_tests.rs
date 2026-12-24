//! One settings edit from its row to the file and back, without a window:
//! the row, the command, the session, undo, and the configuration store are
//! the real ones, and only the hotkeys, the dialogs, and a failing write are
//! substitutes.

use std::path::PathBuf;

use plinth_config::{Config, ConfigStore, ThemeFile};
use plinth_core::geometry::Point;
use plinth_core::{Backdrop, Rect, Space, SpaceId, Touched};
use plinth_platform::FieldValue;

use super::super::effect::Effect;
use super::super::persist::write_config_to;
use super::super::undo::StepOutcome;
use super::super::{App, Preview, Timer};
use super::{FakeApplyHost, PostApply};
use crate::settings::{Scope, ScopeKind, Session, field};

const AT: Point = Point::new(50, 50);
const NEVER_HIDE: &str = "Keep visible during quick-hide";

struct Edit {
    app: App,
    host: FakeApplyHost,
    id: SpaceId,
    root: PathBuf,
}

impl Edit {
    /// A saved configuration with one space, and the settings window's
    /// session on that space's pages.
    fn new(test: &str) -> Self {
        let root = std::env::temp_dir().join(format!("plinth-edit-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let store = ConfigStore::with_path(root.join("plinth.toml"));
        let mut config = Config::new();
        let rect = Rect::new(0, 0, 240, 180);
        let id = crate::fixtures::create_space(&mut config.desktop, "Work", rect);
        write_config_to(&store, &config).unwrap();
        let mut edit = Self {
            app: App::new(config, store, false),
            host: FakeApplyHost::default(),
            id,
            root,
        };
        edit.open();
        edit
    }

    fn open(&mut self) {
        let mut session = Session::new(&self.app.config);
        session.select_scope(Scope::Space(self.id), ScopeKind::Space);
        self.app.settings_ui.set_windowless(Some(session));
    }

    /// Previews Privacy mode from the View page's row.
    fn preview_privacy(&mut self) -> Vec<Effect> {
        self.app
            .edit_space_field(field::PRIVACY_MODE, FieldValue::Toggle(true))
    }

    /// "Keep visible in Quick-hide" from the space's menu.
    fn menu_never_hide(&mut self) -> Vec<Effect> {
        self.app.toggle_space_never_hide(self.id, AT)
    }

    fn apply(&mut self) -> Option<PostApply> {
        self.app
            .apply_settings_with(&mut self.host, App::back_up_store, write_config_to)
    }

    /// Privacy mode and "Keep visible in Quick-hide", as the desktop shows them.
    fn shown(&self) -> (bool, bool) {
        both(self.app.config.desktop.space(self.id).unwrap())
    }

    /// Privacy mode and "Keep visible in Quick-hide", as the next start would load them.
    fn on_disk(&self) -> (bool, bool) {
        let config = self.app.store.load().unwrap();
        both(config.desktop.space(self.id).unwrap())
    }
}

impl Drop for Edit {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn both(space: &Space) -> (bool, bool) {
    (space.privacy(), space.never_hide())
}

#[test]
fn an_edit_lives_through_a_menu_change_and_a_failed_write_to_the_next_start() {
    let mut edit = Edit::new("apply");
    let id = edit.id;

    assert_eq!(
        edit.preview_privacy(),
        [
            Effect::PreviewSettings(Preview::restyle(id)),
            Effect::RefreshSettings
        ]
    );
    assert_eq!(
        edit.menu_never_hide(),
        [
            Effect::Refresh(Touched {
                spaces: vec![id],
                layer: false
            }),
            Effect::ScheduleSave,
            Effect::SyncQuickHide,
            Effect::RefreshSettings
        ]
    );
    assert_eq!(edit.shown(), (true, true));
    edit.app.write_config().unwrap();
    assert_eq!(
        edit.on_disk(),
        (false, true),
        "the menu edit alone is saved"
    );

    let refused = edit
        .app
        .apply_settings_with(&mut edit.host, App::back_up_store, |_, _| {
            Err("Access is denied.".to_owned())
        });
    assert_eq!(refused, None);
    assert_eq!(edit.host.alerts.len(), 1);
    assert_eq!(edit.shown(), (true, true), "the draft is there to retry");
    assert_eq!(edit.on_disk(), (false, true));
    assert_eq!(
        edit.app.undo.undo_label(),
        Some(NEVER_HIDE),
        "a refused Apply leaves the history alone"
    );

    assert_eq!(edit.apply(), Some(PostApply::default()));
    assert_eq!(edit.on_disk(), (true, true));
    // Apply changed the space since the entry, so undo must not guess (D11).
    assert_eq!(
        edit.app.apply_undo(),
        StepOutcome::Stale(NEVER_HIDE.to_owned())
    );
    assert_eq!(edit.shown(), (true, true));
    let effects = edit.app.revert_settings().unwrap();
    assert_eq!(effects, [Effect::SyncUiLook], "nothing is left to cancel");
    assert_eq!(edit.shown(), (true, true));
}

#[test]
fn cancel_drops_the_edit_and_undo_then_takes_back_the_menu_change() {
    let mut edit = Edit::new("cancel");
    let id = edit.id;
    edit.preview_privacy();
    edit.app.settings_ui.pending_preview = Preview::restyle(id);
    edit.menu_never_hide();

    assert_eq!(
        edit.app.revert_settings().unwrap(),
        [
            Effect::ClearTimer(Timer::Preview),
            Effect::RestyleSpace(id),
            Effect::ReflowSpace(id),
            Effect::SyncQuickHide,
            Effect::ArmFoldTimer,
            Effect::SyncWatches,
            Effect::SyncUiLook,
        ]
    );
    assert_eq!(edit.shown(), (false, true));

    assert_eq!(edit.app.undo.undo_label(), Some(NEVER_HIDE));
    assert!(matches!(edit.app.apply_undo(), StepOutcome::Applied { .. }));
    assert_eq!(edit.shown(), (false, false));
    edit.app.write_config().unwrap();
    assert_eq!(edit.on_disk(), (false, false));
}

#[test]
fn a_locked_desktop_refuses_an_edit_that_arranges_and_leaves_the_session_clean() {
    let mut edit = Edit::new("locked");
    crate::fixtures::apply(
        &mut edit.app.config.desktop,
        plinth_core::Command::SetDesktopLocked { on: true },
    );
    let before = edit.app.config.clone();
    let effects = edit
        .app
        .edit_space_field(field::VIEW_KEEP_SORTED, FieldValue::Toggle(true));
    assert!(matches!(
        effects[..],
        [Effect::FlashLock(_), Effect::RefreshSettings]
    ));
    assert_eq!(edit.app.config, before);
    assert!(!edit.app.settings_ui.session().unwrap().dirty);
}

#[test]
fn a_theme_verb_previews_in_an_open_window_and_applies_at_once_without_one() {
    let mut edit = Edit::new("verb");
    let mut theme = ThemeFile::resolve(std::path::Path::new("Windows 95-98")).unwrap();
    theme.look.theme.backdrop = Backdrop::Solid;
    let before = edit.app.config.theme.clone();
    assert_ne!(theme.look.theme, before);
    let backdrop = |edit: &Edit| edit.app.store.load().unwrap().theme.backdrop;

    // With the window open the verb only previews, beside the space's edit.
    edit.preview_privacy();
    assert_eq!(edit.app.stage_theme_file(&theme), App::staged_effects());
    edit.menu_never_hide();
    edit.app.write_config().unwrap();
    assert_eq!(backdrop(&edit), before.backdrop);
    assert_eq!(edit.on_disk(), (false, true));
    let effects = edit.app.revert_settings().unwrap();
    assert!(effects.contains(&Effect::RestyleAll));
    assert_eq!(edit.app.config.theme, before);

    // The same theme with no window is saved before the verb returns.
    let applied = edit.app.apply_without_window_with(
        &mut edit.host,
        |app, _| {
            app.stage_theme_file(&theme);
        },
        App::back_up_store,
        write_config_to,
        |_, _, post| assert_eq!(post, PostApply::default()),
        |_, _| panic!("nothing refuses it"),
    );
    assert!(applied && !edit.app.settings_ui.is_open());
    assert_eq!(backdrop(&edit), Backdrop::Solid);
    assert_eq!(edit.on_disk(), (false, true), "the space keeps its own");
}
