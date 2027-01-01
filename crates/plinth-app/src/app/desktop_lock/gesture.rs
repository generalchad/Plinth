//! Pointer gestures the desktop lock refuses (D57). A press that would move,
//! resize, or reorder is let through as a plain press, so a click still
//! works, but its drag shows the lock once and then does nothing until the
//! button is released.

use plinth_core::geometry::{Point, Size};
use plinth_platform::{Ui, drag_threshold};

use crate::app::drag::Drag;
use crate::app::pointer::{PendingClickOutcome, right_drag_started};
use crate::app::{App, Surface};

use super::LockedAt;

/// What a pointer move does to a refused press.
#[derive(Debug, PartialEq, Eq)]
enum RefusedStep {
    /// Still within the drag threshold, so it may be a click.
    Wait,
    /// Just past the threshold: it is a drag, so the lock shows.
    Flash,
    /// Already refused. Nothing more happens until the release.
    Inert,
}

/// Decides a move of a refused press from `origin` to `point`.
fn refused_step(origin: Point, point: Point, threshold: Size, flashed: bool) -> RefusedStep {
    if flashed {
        RefusedStep::Inert
    } else if right_drag_started(origin, point, threshold) {
        RefusedStep::Flash
    } else {
        RefusedStep::Wait
    }
}

/// What releasing a press on an already selected item does while `locked`:
/// a click that would start a rename only collapses the selection, since a
/// click there has other meanings than an attempt to rename.
pub(in crate::app) fn quiet_while_locked(
    outcome: PendingClickOutcome,
    locked: bool,
) -> PendingClickOutcome {
    match outcome {
        PendingClickOutcome::Rename if locked => PendingClickOutcome::Collapse,
        other => other,
    }
}

impl App {
    /// The gesture a press at `origin` on `at` starts: `drag`, which
    /// arranges, or while the desktop or a `Locked` template space is locked a
    /// refused press that shows the lock only once it becomes a drag.
    pub(in crate::app) fn arranging_press(&self, at: LockedAt, origin: Point, drag: Drag) -> Drag {
        if self.config.desktop.is_locked() || self.template_arranging_refuses(at) {
            Drag::Refused {
                at,
                origin,
                flashed: false,
            }
        } else {
            drag
        }
    }

    /// Follows a refused press to `point`. Passing the drag threshold ends
    /// any pending fold click, as a real title drag does, and shows the lock
    /// once. The hotkey may have turned the lock off since the press: the
    /// gesture still does nothing, and shows nothing.
    pub(in crate::app) fn refused_drag_to(&mut self, ui: &mut Ui, point: Point) {
        let Drag::Refused {
            at,
            origin,
            flashed,
        } = self.pointer.drag
        else {
            return;
        };
        if refused_step(origin, point, drag_threshold(), flashed) != RefusedStep::Flash {
            return;
        }
        self.pointer.drag = Drag::Refused {
            at,
            origin,
            flashed: true,
        };
        self.pointer.pending_fold_click = None;
        if self.config.desktop.is_locked() || self.template_arranging_refuses(at) {
            self.flash_lock_at(ui, at);
        }
    }

    /// An item press on `surface` has become a drag while the desktop or
    /// template space is locked: it never shows a drag image, reorders, or
    /// starts a shell drag, and its release no longer reaches the click it
    /// began as.
    pub(in crate::app) fn refuse_item_drag(
        &mut self,
        ui: &mut Ui,
        surface: Surface,
        origin: Point,
    ) {
        let at = LockedAt::of(surface);
        self.pointer.drag = Drag::Refused {
            at,
            origin,
            flashed: true,
        };
        self.pointer.pending_click = None;
        self.flash_lock_at(ui, at);
    }

    /// A right press on an item has become a drag: refused with its release
    /// consumed, as after a shell right-drag, so no menu opens.
    pub(in crate::app) fn refuse_right_drag(&mut self, ui: &mut Ui, surface: Surface) -> bool {
        if !self.config.desktop.is_locked() && !self.template_items_refuses(surface) {
            return false;
        }
        self.pointer.right_press = None;
        self.pointer.right_dragged = true;
        self.flash_lock_at(ui, LockedAt::of(surface));
        true
    }
}

#[cfg(test)]
mod tests {
    use plinth_config::{Config, ConfigStore};
    use plinth_core::Command;
    use plinth_core::geometry::Rect;

    use crate::fixtures;

    use super::*;

    const THRESHOLD: Size = Size::new(4, 4);

    #[test]
    fn a_refused_press_waits_inside_the_threshold_and_flashes_at_its_edge() {
        let origin = Point::new(100, 100);
        let step = |x, y| refused_step(origin, Point::new(x, y), THRESHOLD, false);
        assert_eq!(step(100, 100), RefusedStep::Wait);
        assert_eq!(step(103, 97), RefusedStep::Wait);
        assert_eq!(step(104, 100), RefusedStep::Flash, "either axis counts");
        assert_eq!(step(100, 96), RefusedStep::Flash);
        assert_eq!(step(400, 400), RefusedStep::Flash);
    }

    #[test]
    fn a_refused_press_flashes_once_and_then_does_nothing_until_the_release() {
        let origin = Point::new(0, 0);
        let mut flashed = false;
        let mut steps = Vec::new();
        // Wander out, further, and back to where it began.
        for (x, y) in [(1, 1), (2, 0), (9, 9), (50, 50), (200, 0), (1, 1), (0, 0)] {
            let step = refused_step(origin, Point::new(x, y), THRESHOLD, flashed);
            flashed |= step == RefusedStep::Flash;
            steps.push(step);
        }
        use RefusedStep::{Flash, Inert, Wait};
        assert_eq!(steps, [Wait, Wait, Flash, Inert, Inert, Inert, Inert]);
    }

    #[test]
    fn a_locked_desktop_keeps_a_click_that_would_rename_as_a_quiet_collapse() {
        use PendingClickOutcome::{Collapse, Nothing, Rename};
        assert_eq!(quiet_while_locked(Rename, true), Collapse);
        assert_eq!(quiet_while_locked(Rename, false), Rename);
        for outcome in [Collapse, Nothing] {
            assert_eq!(quiet_while_locked(outcome, true), outcome);
            assert_eq!(quiet_while_locked(outcome, false), outcome);
        }
    }

    #[test]
    fn a_press_that_arranges_becomes_a_refused_press_only_while_locked() {
        let store = ConfigStore::with_path("C:/nowhere/plinth.toml");
        let mut app = App::new(Config::new(), store, false);
        let id = fixtures::create_space(&mut app.config.desktop, "Work", Rect::new(0, 0, 240, 180));
        let at = LockedAt::Space(id);
        let origin = Point::new(7, 9);
        let title = || Drag::Space {
            id,
            grab: Point::new(1, 1),
        };
        assert!(matches!(
            app.arranging_press(at, origin, title()),
            Drag::Space { .. }
        ));
        fixtures::apply(
            &mut app.config.desktop,
            Command::SetDesktopLocked { on: true },
        );
        match app.arranging_press(at, origin, title()) {
            Drag::Refused {
                at: refused_at,
                origin: refused_origin,
                flashed,
            } => {
                assert_eq!(refused_at, LockedAt::Space(id));
                assert_eq!(refused_origin, origin);
                assert!(!flashed, "a click that never drags shows nothing");
            }
            _ => panic!("a locked desktop refuses the press"),
        }
    }
}
