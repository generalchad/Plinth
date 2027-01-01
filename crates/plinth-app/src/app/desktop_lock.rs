//! The desktop lock at run time (ROADMAP D57): the switch from the hotkey or
//! the tray, finishing what is under way before it turns on, and the lock
//! glyph that flashes on a title when the lock refuses something.

mod gate;
mod gesture;
mod menu;

use std::collections::HashSet;

use plinth_core::geometry::Point;
use plinth_core::{Command, SpaceId};
use plinth_platform::{MenuEntry, Ui};

use super::drag::Drag;
use super::menus::menu_item;
use super::{App, MenuId, Timer};

pub(super) use gate::LockedAt;
pub(super) use gesture::quiet_while_locked;

/// How long the lock glyph shows on a title after a refusal.
const LOCK_FLASH_MS: u32 = 1_200;

/// The spaces whose title shows the lock glyph now. Session-only: the lock
/// itself is saved with the layout, a flash never is.
#[derive(Debug, Default)]
pub(super) struct DesktopLockRuntime {
    flashed: HashSet<SpaceId>,
}

impl DesktopLockRuntime {
    fn mark(&mut self, id: SpaceId) {
        self.flashed.insert(id);
    }

    /// Ends every flash, returning the spaces that showed one in id order.
    fn clear(&mut self) -> Vec<SpaceId> {
        let mut ended: Vec<SpaceId> = self.flashed.drain().collect();
        ended.sort_unstable();
        ended
    }

    fn is_flashing(&self, id: SpaceId) -> bool {
        self.flashed.contains(&id)
    }

    /// Forgets a space that is gone.
    pub(super) fn forget(&mut self, id: SpaceId) {
        self.flashed.remove(&id);
    }
}

/// What turning the lock on does to a pointer gesture under way. Only a
/// gesture that arranges ends; the others stay allowed while locked.
#[derive(Debug, PartialEq, Eq)]
enum LockStep {
    /// A gesture the lock allows, or none.
    Leave,
    /// A press on an item that never became a drag. It would turn into a
    /// click on release, which could start a rename.
    DropPress,
    /// A drag that moves, resizes, tabs, or reorders: ended where it is, as
    /// when the system takes the mouse capture.
    End,
    /// A press on a Details header, whose click would sort.
    CancelHeader,
}

impl LockStep {
    /// Exhaustive with no wildcard, so a new gesture must say what the lock
    /// does with it.
    fn of(drag: &Drag) -> Self {
        match drag {
            Drag::Item { active: false, .. } => Self::DropPress,
            Drag::Item { active: true, .. }
            | Drag::Space { .. }
            | Drag::Spaces { .. }
            | Drag::Tab { .. }
            | Drag::Resize { .. } => Self::End,
            Drag::HeaderPress(_) => Self::CancelHeader,
            Drag::None
            | Drag::Marquee { .. }
            | Drag::Scroll { .. }
            | Drag::ColumnResize(_)
            | Drag::Refused { .. } => Self::Leave,
        }
    }
}

impl App {
    /// Whether space `id`'s title shows the lock glyph now.
    pub(super) fn is_lock_flashing(&self, id: SpaceId) -> bool {
        self.desktop_lock.is_flashing(id)
    }

    /// The tray's "Lock desktop" check. Disabled while workplace policy locks
    /// spaces so the user cannot turn the lock off.
    pub(super) fn desktop_lock_entry(&self) -> MenuEntry {
        menu_item(MenuId::LockDesktop, "Lock desktop")
            .checked(self.config.desktop.is_locked())
            .enabled(!self.config.desktop.is_policy_locked())
    }

    /// Turns the desktop lock on or off, from the tray or the hotkey. Turning
    /// it on first finishes what is under way, then shows the glyph on every
    /// title. It is no undo step, and spaces and the desktop layer repaint
    /// either way.
    pub(super) fn toggle_desktop_lock(&mut self, ui: &mut Ui) {
        if self.config.desktop.is_policy_locked() {
            self.flash_lock_everywhere(ui);
            return;
        }
        let on = !self.config.desktop.is_locked();
        if on {
            self.settle_for_lock(ui);
        }
        if !self.switch_desktop_lock(on) {
            return;
        }
        self.schedule_save(ui);
        if !on {
            self.desktop_lock.clear();
            Self::clear_timer(ui, Timer::LockFlash);
        }
        // Every window's scene says whether it takes drops, and the drop
        // target reads only that. So each gets the new one now: a tab its
        // group hides, a folded space, and one Quick-hide hid included,
        // since a flash skips them.
        self.repaint_spaces(ui);
        if on {
            self.flash_lock_everywhere(ui);
        }
        self.refresh_desktop_layer(ui);
        // An open settings window greys or ungreys what the lock refuses.
        self.refresh_settings(ui);
    }

    /// The model half of `toggle_desktop_lock`: no undo entry is open, so
    /// the change records none.
    fn switch_desktop_lock(&mut self, on: bool) -> bool {
        self.dispatch(Command::SetDesktopLocked { on }, Point::default())
            .is_applied()
    }

    /// Finishes what the lock would otherwise leave half done: a rename in
    /// progress is committed as a click elsewhere does, and a gesture that
    /// arranges ends (`LockStep`), leaving no open undo entry, drag image, or
    /// snap guide.
    pub(super) fn settle_for_lock(&mut self, ui: &mut Ui) {
        if self.edit.is_active() {
            self.finish_rename(ui, true);
        }
        match LockStep::of(&self.pointer.drag) {
            LockStep::Leave => {}
            LockStep::DropPress => self.drop_item_press(),
            LockStep::End => {
                // A title drag over another title merges only on release.
                self.forget_title_drop(ui);
                self.end_drag(ui);
            }
            LockStep::CancelHeader => {
                self.cancel_column_gesture(ui);
            }
        }
    }

    /// Forgets a press on an item that has not become a drag yet.
    fn drop_item_press(&mut self) {
        self.pointer.drag = Drag::None;
        self.pointer.pending_click = None;
    }

    /// Shows the lock glyph on space `id`'s title for a moment, to say the
    /// lock refused something there.
    pub(super) fn flash_lock(&mut self, ui: &mut Ui, id: SpaceId) {
        self.desktop_lock.mark(id);
        Self::set_timer(ui, Timer::LockFlash, LOCK_FLASH_MS);
        self.refresh_space(ui, id);
    }

    /// `flash_lock` on every title that is on screen: for a refusal that
    /// belongs to no one space, and as the lock turns on. A tab its group
    /// does not show has no title on screen.
    pub(super) fn flash_lock_everywhere(&mut self, ui: &mut Ui) {
        let shown: Vec<SpaceId> = self
            .config
            .desktop
            .spaces()
            .iter()
            .filter(|space| !space.is_hidden_tab())
            .map(|space| space.id)
            .collect();
        for id in shown {
            self.flash_lock(ui, id);
        }
    }

    /// Shows the lock where `Effect::FlashLock` says it refused something.
    pub(super) fn flash_lock_at(&mut self, ui: &mut Ui, at: LockedAt) {
        match at {
            LockedAt::Space(id) => self.flash_lock(ui, id),
            LockedAt::Anywhere => self.flash_lock_everywhere(ui),
            LockedAt::Desktop => {}
        }
    }

    /// `Timer::LockFlash`: takes the glyph off every title.
    pub(super) fn clear_lock_flash(&mut self, ui: &mut Ui) {
        Self::clear_timer(ui, Timer::LockFlash);
        for id in self.desktop_lock.clear() {
            if self.config.desktop.space(id).is_some() {
                self.refresh_space(ui, id);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use plinth_config::{Config, ConfigStore};
    use plinth_core::geometry::Rect;

    use crate::app::Surface;
    use crate::app::pointer::PendingClick;
    use crate::fixtures;

    use super::*;

    fn app_with_space() -> (App, SpaceId) {
        let store = ConfigStore::with_path("C:/nowhere/plinth.toml");
        let mut app = App::new(Config::new(), store, false);
        let id = fixtures::create_space(&mut app.config.desktop, "Work", Rect::new(0, 0, 240, 180));
        (app, id)
    }

    #[test]
    fn a_flash_is_marked_read_and_cleared_in_id_order() {
        let mut runtime = DesktopLockRuntime::default();
        let (a, b) = (SpaceId(3), SpaceId(1));
        assert!(!runtime.is_flashing(a));
        runtime.mark(a);
        runtime.mark(b);
        runtime.mark(a);
        assert!(runtime.is_flashing(a) && runtime.is_flashing(b));
        assert_eq!(runtime.clear(), [b, a]);
        assert!(!runtime.is_flashing(a) && !runtime.is_flashing(b));
        assert!(runtime.clear().is_empty(), "nothing left to end");
    }

    #[test]
    fn a_space_that_is_gone_forgets_its_flash() {
        let mut runtime = DesktopLockRuntime::default();
        runtime.mark(SpaceId(1));
        runtime.mark(SpaceId(2));
        runtime.forget(SpaceId(1));
        assert!(!runtime.is_flashing(SpaceId(1)));
        assert_eq!(runtime.clear(), [SpaceId(2)]);
    }

    #[test]
    fn switching_the_lock_flips_it_and_leaves_the_undo_stack_alone() {
        let (mut app, _id) = app_with_space();
        assert!(app.undo.undo_label().is_none());
        assert!(!app.config.desktop.is_locked());

        assert!(app.switch_desktop_lock(true));
        assert!(app.config.desktop.is_locked());
        assert!(app.undo.undo_label().is_none(), "no undo step");
        assert!(app.undo.redo_label().is_none());
        assert!(!app.undo.is_recording(), "no entry left open");

        assert!(app.switch_desktop_lock(true), "already on is applied");
        assert!(app.switch_desktop_lock(false));
        assert!(!app.config.desktop.is_locked());
        assert!(app.undo.undo_label().is_none());
    }

    #[test]
    fn the_tray_entry_is_checked_while_the_desktop_is_locked() {
        let (mut app, _id) = app_with_space();
        let checked = |app: &App| match app.desktop_lock_entry() {
            MenuEntry::Item {
                id, label, checked, ..
            } => {
                assert_eq!(MenuId::from_id(id), Some(MenuId::LockDesktop));
                assert_eq!(label, "Lock desktop");
                checked
            }
            other => panic!("expected an item, got {other:?}"),
        };
        assert!(!checked(&app));
        assert!(app.switch_desktop_lock(true));
        assert!(checked(&app));
    }

    #[test]
    fn the_scene_asks_for_a_flash_only_on_a_flashing_space() {
        let (mut app, id) = app_with_space();
        let other = fixtures::create_space(
            &mut app.config.desktop,
            "Other",
            Rect::new(300, 0, 240, 180),
        );
        assert!(!app.view_for(Surface::Space(id)).lock_flash);
        app.desktop_lock.mark(id);
        assert!(app.view_for(Surface::Space(id)).lock_flash);
        assert!(!app.view_for(Surface::Space(other)).lock_flash);
        assert!(!app.view_for(Surface::Desktop).lock_flash);
        app.desktop_lock.clear();
        assert!(!app.view_for(Surface::Space(id)).lock_flash);
    }

    #[test]
    fn only_a_gesture_that_arranges_ends_when_the_lock_turns_on() {
        let origin = Point::default();
        let surface = Surface::Space(SpaceId(1));
        let item = |active| Drag::Item {
            surface,
            item: plinth_core::ItemId(1),
            origin,
            active,
        };
        assert_eq!(LockStep::of(&Drag::None), LockStep::Leave);
        assert_eq!(LockStep::of(&item(false)), LockStep::DropPress);
        assert_eq!(LockStep::of(&item(true)), LockStep::End);
        assert_eq!(
            LockStep::of(&Drag::Space {
                id: SpaceId(1),
                grab: origin
            }),
            LockStep::End
        );
        assert_eq!(
            LockStep::of(&Drag::Tab {
                id: SpaceId(1),
                origin,
                grab: origin,
                start: 0,
                active: true
            }),
            LockStep::End
        );
        assert_eq!(
            LockStep::of(&Drag::Marquee {
                surface,
                origin,
                additive: false
            }),
            LockStep::Leave,
            "selecting stays allowed"
        );
        assert_eq!(
            LockStep::of(&Drag::Refused {
                at: LockedAt::Space(SpaceId(1)),
                origin,
                flashed: false
            }),
            LockStep::Leave,
            "a refused press has nothing left to end"
        );
    }

    #[test]
    fn a_press_that_never_became_a_drag_is_forgotten_before_it_can_rename() {
        let (mut app, id) = app_with_space();
        app.pointer.drag = Drag::Item {
            surface: Surface::Space(id),
            item: plinth_core::ItemId(1),
            origin: Point::default(),
            active: false,
        };
        app.pointer.pending_click = Some(PendingClick::Rename(plinth_core::ItemId(1)));
        app.drop_item_press();
        assert!(matches!(app.pointer.drag, Drag::None));
        assert!(app.pointer.pending_click.is_none());
    }
}
