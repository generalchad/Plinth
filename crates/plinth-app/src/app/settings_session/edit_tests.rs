//! One settings edit from its row to the file and back, without a window:
//! the row, the command, the session, undo, and the configuration store are
//! the real ones, and only the hotkeys, the dialogs, and a failing write are
//! substitutes.

use std::path::PathBuf;

use plinth_config::{Config, ConfigStore, ThemeFile};
use plinth_core::geometry::Point;
use plinth_core::{Backdrop, Command, Rect, Space, SpaceId, Touched, ViewMode};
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

    fn space(&self) -> &Space {
        self.app.config.desktop.space(self.id).unwrap()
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
        both(self.space())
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
            Effect::SyncGroups,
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
fn cancel_puts_a_space_back_at_the_size_and_place_previews_took() {
    let modes = [
        ViewMode::Details,
        ViewMode::List,
        ViewMode::ExtraLargeIcons,
        ViewMode::Icons,
    ];
    for first in modes {
        for moved_since in [false, true] {
            let mut edit = Edit::new("sizes");
            let id = edit.id;
            let rect = |edit: &Edit| edit.space().rect();
            for index in 0..5 {
                let path = format!("C:/missing/{index}.txt");
                crate::fixtures::add_item(&mut edit.app.config.desktop, id, &path);
            }
            let show = |edit: &mut Edit, mode| Command::SetSpaceView {
                id,
                view: edit.space().view().with_mode(mode),
            };
            let command = show(&mut edit, first);
            crate::fixtures::apply(&mut edit.app.config.desktop, command);
            edit.app.reflow(id);
            // At the edge, so a larger view moves it.
            let work = plinth_platform::work_area_at(AT);
            let size = rect(&edit).size();
            let corner = Rect::new(
                work.right() - size.width,
                work.bottom() - size.height,
                size.width,
                size.height,
            );
            let place = |rect| Command::PlaceSpace {
                id,
                rect,
                resized: false,
            };
            crate::fixtures::apply(&mut edit.app.config.desktop, place(corner));
            let session = Session::new(&edit.app.config);
            edit.app.settings_ui.set_windowless(Some(session));

            for mode in modes {
                let command = show(&mut edit, mode);
                edit.app.dispatch_preview(command, corner.center());
                edit.app.reflow(id);
            }
            let moved = rect(&edit).offset(-40, -40);
            if moved_since {
                crate::fixtures::apply(&mut edit.app.config.desktop, place(moved));
            }
            for effect in edit.app.revert_settings().unwrap() {
                match effect {
                    Effect::ReflowSpace(id) => edit.app.reflow(id),
                    Effect::RestoreSizes(resized) => {
                        for resized in &resized {
                            edit.app.restore_size(resized);
                        }
                    }
                    _ => {}
                }
            }
            assert_eq!(edit.space().view().mode, first);
            if moved_since {
                assert_ne!(rect(&edit), corner, "{first:?}: where it was put");
            } else {
                assert_eq!(rect(&edit), corner, "{first:?}");
                assert!(edit.space().sizes_itself(), "{first:?}");
            }
        }
    }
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

#[test]
fn loading_a_color_scheme_previews_and_cancel_restores_the_previous_colors() {
    let mut edit = Edit::new("colors-cancel");
    let before_theme = edit.app.config.theme.clone();
    let before_space = edit.space().look().cloned();
    let scheme = plinth_core::ColorScheme {
        tint: plinth_core::Color::rgb(0x10, 0x20, 0x30),
        text: plinth_core::Color::rgb(0xFE, 0xDC, 0xBA),
        marquee_color: plinth_core::Color::rgb(0x44, 0x66, 0x88),
        border_color: plinth_core::Color::rgb(0xAA, 0xBB, 0xCC),
        border_source: plinth_core::BorderSource::Custom,
        use_accent: true,
    };

    // Per-space preview, then Cancel.
    let cmd = {
        let session = edit.app.settings_ui.session_mut().unwrap();
        crate::settings::apply_space_colors(&edit.app.config, session, &scheme)
    }
    .unwrap();
    assert!(edit.app.dispatch_preview(cmd, AT).is_applied());
    assert_eq!(edit.space().look().unwrap().theme.colors(), scheme);
    let effects = edit.app.revert_settings().unwrap();
    assert!(effects.contains(&Effect::RestyleSpace(edit.id)));
    assert_eq!(edit.space().look().cloned(), before_space);

    // Global preview, then Cancel.
    edit.open();
    {
        let session = edit.app.settings_ui.session_mut().unwrap();
        crate::settings::apply_color_scheme(&mut edit.app.config, session, &scheme);
    }
    assert_eq!(edit.app.config.theme.colors(), scheme);
    assert_eq!(edit.app.config.theme.backdrop, before_theme.backdrop);
    let effects = edit.app.revert_settings().unwrap();
    assert!(effects.contains(&Effect::RestyleAll));
    assert_eq!(edit.app.config.theme, before_theme);
}
