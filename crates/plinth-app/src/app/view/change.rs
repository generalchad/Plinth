//! What changes a space's view: the menus, the Ctrl+Shift keys, and the
//! status bar.

use plinth_core::geometry::Point;
use plinth_core::{Command, SpaceId, SpaceView};
use plinth_platform::Ui;

use super::super::committed::Change;
use super::super::effect::Effect;
use super::super::{App, Surface};
use crate::settings::view_for_digit;

/// The undo label the menus show for a view change.
pub(in crate::app) const CHANGE_VIEW: &str = "Change view";

impl App {
    /// Applies `view` to space `id` as one undo entry named `label`, and
    /// reflows that space alone. A locked desktop refuses a change that
    /// rearranges (`view_change_arranges`).
    pub(in crate::app) fn set_space_view_labelled(
        &mut self,
        ui: &mut Ui,
        id: SpaceId,
        view: SpaceView,
        at: Point,
        label: &str,
    ) -> bool {
        self.set_space_view_as(ui, id, view, at, label, Change::Committed)
    }

    /// Gives space `id` the view `choose` makes of the one it shows, for a
    /// choice of a given value: the View menu, the Ctrl+Shift keys, the
    /// status bar's buttons. `choose` also edits the committed view, so the
    /// choice holds when the settings window was already previewing it.
    pub(in crate::app) fn choose_space_view(
        &mut self,
        ui: &mut Ui,
        id: SpaceId,
        at: Point,
        label: &str,
        choose: impl Fn(&SpaceView) -> SpaceView,
    ) -> bool {
        let Some(view) = self
            .config
            .desktop
            .space(id)
            .map(|space| choose(space.view()))
        else {
            return false;
        };
        let change = self.choice(id, |saved| saved.view = choose(&saved.view));
        self.set_space_view_as(ui, id, view, at, label, change)
    }

    pub(in crate::app) fn set_space_view_as(
        &mut self,
        ui: &mut Ui,
        id: SpaceId,
        view: SpaceView,
        at: Point,
        label: &str,
        change: Change,
    ) -> bool {
        if self.lock_refuses_view(ui, id, &view) {
            return false;
        }
        let command = Command::SetSpaceView { id, view };
        let (applied, effects) = self.record_resizing(label, id, command, at, change);
        if applied {
            self.view_cache.set_scroll_x(id, 0);
        }
        self.run(ui, effects);
        if applied {
            self.refresh_settings(ui);
        }
        applied
    }

    /// `record_change` for a command that can change the size space `id`
    /// takes by itself: the undo step holds the new size too.
    pub(in crate::app) fn record_resizing(
        &mut self,
        label: &str,
        id: SpaceId,
        command: Command,
        at: Point,
        change: Change,
    ) -> (bool, Vec<Effect>) {
        self.undo.begin(label);
        let (applied, effects) = self.record_change(label, command, at, Vec::new(), change);
        if applied {
            self.reflow(id);
        }
        self.finish_undo();
        (applied, effects)
    }

    /// `set_space_view_labelled` under the name the menus show.
    pub(in crate::app) fn set_space_view(
        &mut self,
        ui: &mut Ui,
        id: SpaceId,
        view: SpaceView,
        at: Point,
    ) {
        self.set_space_view_labelled(ui, id, view, at, CHANGE_VIEW);
    }

    /// The undo-recording half of a view change, without a `Ui`, so tests can
    /// check what an entry captures.
    #[cfg(test)]
    pub(in crate::app) fn change_view(
        &mut self,
        id: SpaceId,
        view: SpaceView,
        at: Point,
        label: &str,
    ) -> (bool, Vec<Effect>) {
        let command = Command::SetSpaceView { id, view };
        self.record_resizing(label, id, command, at, Change::Committed)
    }

    /// Ctrl+Shift+1 through 8: switches the current space to the view
    /// its `VIEW_MODES` digit names. A digit with no view yet, or no space
    /// current, does nothing.
    pub(in crate::app) fn set_view_by_digit(&mut self, ui: &mut Ui, digit: u8) {
        let Some((id, view)) = self.view_by_digit(digit) else {
            return;
        };
        let at = self.space_center(id);
        self.choose_space_view(ui, id, at, CHANGE_VIEW, |shown| shown.with_mode(view.mode));
    }

    /// The current space and the view Ctrl+Shift+`digit` gives it, without a
    /// `Ui`, so tests can check it.
    fn view_by_digit(&self, digit: u8) -> Option<(SpaceId, SpaceView)> {
        let Some(Surface::Space(id)) = self.selection.surface else {
            return None;
        };
        let mode = view_for_digit(digit)?;
        Some((id, self.config.desktop.space(id)?.view().with_mode(mode)))
    }
}

#[cfg(test)]
mod tests {
    use plinth_config::{Config, ConfigStore};
    use plinth_core::{Rect, ViewMode};

    use super::*;
    use crate::app::undo::StepOutcome;
    use crate::fixtures::{add_item, apply, create_space};

    #[test]
    fn undo_puts_back_the_size_a_view_change_gave_up() {
        let store = ConfigStore::with_path("C:/nowhere/plinth.toml");
        let mut app = App::new(Config::new(), store, false);
        let id = create_space(&mut app.config.desktop, "A", Rect::new(0, 0, 100, 100));
        for index in 0..6 {
            let path = format!("C:/missing/{index}.txt");
            add_item(&mut app.config.desktop, id, &path);
        }
        app.reflow(id);
        let rect = |app: &App| app.config.desktop.space(id).unwrap().rect();
        let mut last = rect(&app);
        for mode in [
            ViewMode::List,
            ViewMode::Details,
            ViewMode::Tiles,
            ViewMode::LargeIcons,
        ] {
            let view = SpaceView::default().with_mode(mode);
            assert!(app.change_view(id, view, Point::ZERO, CHANGE_VIEW).0);
            let resized = rect(&app);
            assert_ne!(resized, last, "{mode:?} sizes the space anew");
            assert!(matches!(app.apply_undo(), StepOutcome::Applied { .. }));
            assert_eq!(rect(&app), last, "{mode:?}");
            assert!(matches!(app.apply_redo(), StepOutcome::Applied { .. }));
            assert_eq!(rect(&app), resized, "{mode:?}");
            last = resized;
        }
    }

    #[test]
    fn a_view_key_keeps_the_sort_rule() {
        let store = ConfigStore::with_path("C:/nowhere/plinth.toml");
        let mut app = App::new(Config::new(), store, false);
        let id = create_space(&mut app.config.desktop, "A", Rect::new(0, 0, 100, 100));
        let sorted = SpaceView {
            sort: plinth_core::SortRule {
                key: plinth_core::SortKey::Modified,
                descending: true,
                folders_first: false,
            },
            keep_sorted: false,
            status_bar: true,
            ..SpaceView::default()
        };
        apply(
            &mut app.config.desktop,
            Command::SetSpaceView {
                id,
                view: sorted.clone(),
            },
        );
        assert_eq!(app.view_by_digit(6), None, "no space is current");

        app.selection.surface = Some(Surface::Space(id));
        let (target, view) = app.view_by_digit(6).unwrap();
        assert_eq!(target, id);
        assert_eq!(view, sorted.with_mode(ViewMode::Details));
        assert_eq!(view.sort, sorted.sort);
        assert!(!view.keep_sorted);
        assert!(view.status_bar);
    }
}
