//! The gate a user action passes while the desktop lock is on (D57): what
//! the attempt was made on, whether the lock refuses it, and which changes
//! count as arranging.

use plinth_core::{Command, LayoutTemplateMode, Space, SpaceId, SpaceView};
use plinth_platform::Ui;

use crate::app::effect::Effect;
use crate::app::{App, Surface};

/// What a user action was attempted on, which says where a refusal shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::app) enum LockedAt {
    /// A space: its title flashes the lock.
    Space(SpaceId),
    /// The loose desktop layer, which shows nothing.
    Desktop,
    /// No particular space (a new space, undo, redo): every title flashes.
    Anywhere,
}

impl LockedAt {
    /// The place a gesture or key on `surface` is attempted on.
    pub(in crate::app) fn of(surface: Surface) -> Self {
        match surface {
            Surface::Space(id) => Self::Space(id),
            Surface::Desktop => Self::Desktop,
        }
    }

    /// The place an action on the current selection is attempted on.
    pub(in crate::app) fn selected(surface: Option<Surface>) -> Self {
        surface.map_or(Self::Anywhere, Self::of)
    }
}

impl App {
    /// The model half of the gate: `None` while the lock is off, else what
    /// shows the refusal. Every user action that arranges asks it before
    /// anything changes, and before any file is touched. Once is enough, even
    /// when the action then shows a dialog: the shortcut's event waits until
    /// the running handler returns (`runtime::dispatch`).
    pub(in crate::app) fn lock_refusal(&self, at: LockedAt) -> Option<Vec<Effect>> {
        self.config.desktop.is_locked().then(|| match at {
            LockedAt::Desktop => Vec::new(),
            at => vec![Effect::FlashLock(at)],
        })
    }

    /// Refuses the attempt on `at` while the desktop is locked, showing the
    /// lock there. True when it was refused, and the caller does nothing.
    pub(in crate::app) fn lock_refuses(&mut self, ui: &mut Ui, at: LockedAt) -> bool {
        let Some(effects) = self.lock_refusal(at) else {
            return false;
        };
        self.run(ui, effects);
        true
    }

    /// Whether a `Locked` layout template prevents arranging space `at`.
    pub(in crate::app) fn template_arranging_refuses(&self, at: LockedAt) -> bool {
        matches!(at, LockedAt::Space(id)
            if self.config.desktop.template_space_mode(id) == LayoutTemplateMode::Locked)
    }

    /// Whether a `Locked` or `Flexible` layout template owns the items inside
    /// `surface` (true for template-managed normal spaces; lenses mirror real
    /// user folders on disk).
    pub(in crate::app) fn template_items_refuses(&self, surface: Surface) -> bool {
        let Surface::Space(id) = surface else {
            return false;
        };
        self.config
            .desktop
            .space(id)
            .is_some_and(|space| !space.is_lens() && self.config.desktop.is_template_space(id))
    }

    /// Refuses an action on space `id` when `blocked` (for example deleting a
    /// template space or adding items to one), flashing the lock glyph there.
    pub(in crate::app) fn refuse_if_template_blocked(
        &mut self,
        ui: &mut Ui,
        id: SpaceId,
        blocked: bool,
    ) -> bool {
        if !blocked {
            return false;
        }
        self.flash_lock_at(ui, LockedAt::Space(id));
        true
    }

    /// The gate for a view change a user chose: refused when the lock is on
    /// and the change rearranges `id`'s items.
    pub(in crate::app) fn lock_refuses_view(
        &mut self,
        ui: &mut Ui,
        id: SpaceId,
        view: &SpaceView,
    ) -> bool {
        self.config
            .desktop
            .space(id)
            .is_some_and(|space| view_change_arranges(space.view(), view))
            && self.lock_refuses(ui, LockedAt::Space(id))
    }

    /// The gate for an edit on a space's settings pages: the effects that
    /// refuse it, or `None` when it goes ahead. A refused edit also puts back
    /// `was_dirty`, so it leaves the window as it was.
    pub(in crate::app) fn edit_refusal(
        &mut self,
        id: SpaceId,
        command: &Command,
        was_dirty: bool,
    ) -> Option<Vec<Effect>> {
        let template_mode = self.config.desktop.template_space_mode(id);
        let template_refuses = template_edit_refused(command, template_mode);
        let arranges = self
            .config
            .desktop
            .space(id)
            .is_some_and(|space| edit_arranges(command, space));
        let refused = if template_refuses {
            Some(vec![Effect::FlashLock(LockedAt::Space(id))])
        } else {
            arranges
                .then(|| self.lock_refusal(LockedAt::Space(id)))
                .flatten()
        }?;
        if let Some(session) = self.settings_ui.session_mut() {
            session.dirty = was_dirty;
        }
        Some(refused)
    }
}

fn template_edit_refused(command: &Command, mode: LayoutTemplateMode) -> bool {
    match mode {
        LayoutTemplateMode::Unlocked => false,
        LayoutTemplateMode::Flexible => matches!(
            command,
            Command::DeleteSpace { .. }
                | Command::SetLensFolder { .. }
                | Command::SetLensView { .. }
        ),
        LayoutTemplateMode::Locked => matches!(
            command,
            Command::DeleteSpace { .. }
                | Command::RenameSpace { .. }
                | Command::SetLensFolder { .. }
                | Command::SetLensTitle { .. }
                | Command::SetLensView { .. }
                | Command::SetSpaceMonitor { .. }
                | Command::MoveSpaceToPage { .. }
                | Command::SetSpacePinned { .. }
                | Command::FitToContents { .. }
                | Command::FitLensColumns { .. }
                | Command::ToggleLock { .. }
        ),
    }
}

/// Whether choosing `new` for a space showing `old` rearranges its items:
/// a sort rule, its order, folders first, keeping sorted, or a grouping.
/// Mode, icon size, columns, and the rest only change how items look. Names
/// every field, so a new one must be classified here.
fn view_change_arranges(old: &SpaceView, new: &SpaceView) -> bool {
    let SpaceView {
        mode: _,
        icon_size: _,
        sort,
        keep_sorted,
        status_bar: _,
        extensions: _,
        thumbnails: _,
        compact: _,
        group,
        columns: _,
        fitted_name_width: _,
    } = old;
    let SpaceView {
        mode: _,
        icon_size: _,
        sort: new_sort,
        keep_sorted: new_keep_sorted,
        status_bar: _,
        extensions: _,
        thumbnails: _,
        compact: _,
        group: new_group,
        columns: _,
        fitted_name_width: _,
    } = new;
    sort != new_sort || keep_sorted != new_keep_sorted || group != new_group
}

/// Whether `command`, made by an edit in `space`'s settings pages, is one
/// the lock refuses: a new title, a new folder, or anything that arranges.
fn edit_arranges(command: &Command, space: &Space) -> bool {
    match command {
        Command::SetSpaceView { view, .. } => view_change_arranges(space.view(), view),
        Command::RenameSpace { .. }
        | Command::SetLensTitle { .. }
        | Command::SetLensFolder { .. } => true,
        other => other.arranges(),
    }
}

#[cfg(test)]
mod tests {
    use plinth_config::{Config, ConfigStore};
    use plinth_core::geometry::{Point, Rect};
    use plinth_core::{
        Column, GroupBy, LensTitle, SortKey, SortRule, Thumbnails, ViewMode, source::FolderView,
    };

    use crate::app::committed::Change;
    use crate::fixtures;

    use super::*;

    fn app_with_space() -> (App, SpaceId) {
        let store = ConfigStore::with_path("C:/nowhere/plinth.toml");
        let mut app = App::new(Config::new(), store, false);
        let id = fixtures::create_space(&mut app.config.desktop, "Work", Rect::new(0, 0, 240, 180));
        (app, id)
    }

    fn lock(app: &mut App) {
        fixtures::apply(
            &mut app.config.desktop,
            Command::SetDesktopLocked { on: true },
        );
    }

    #[test]
    fn the_gate_is_open_until_the_desktop_locks_and_then_says_where_to_flash() {
        let (mut app, id) = app_with_space();
        for at in [LockedAt::Space(id), LockedAt::Desktop, LockedAt::Anywhere] {
            assert_eq!(app.lock_refusal(at), None, "{at:?}");
        }
        lock(&mut app);
        assert_eq!(
            app.lock_refusal(LockedAt::Space(id)),
            Some(vec![Effect::FlashLock(LockedAt::Space(id))])
        );
        assert_eq!(
            app.lock_refusal(LockedAt::Anywhere),
            Some(vec![Effect::FlashLock(LockedAt::Anywhere)])
        );
        assert_eq!(
            app.lock_refusal(LockedAt::Desktop),
            Some(Vec::new()),
            "refused, but the loose icons show nothing"
        );
    }

    #[test]
    fn an_attempt_is_made_on_the_surface_it_started_on() {
        let id = SpaceId(4);
        assert_eq!(LockedAt::of(Surface::Space(id)), LockedAt::Space(id));
        assert_eq!(LockedAt::of(Surface::Desktop), LockedAt::Desktop);
        assert_eq!(LockedAt::selected(None), LockedAt::Anywhere);
        assert_eq!(
            LockedAt::selected(Some(Surface::Space(id))),
            LockedAt::Space(id)
        );
    }

    fn arranging_views() -> Vec<(&'static str, SpaceView)> {
        let base = SpaceView::default();
        let sort = |edit: fn(&mut SortRule)| {
            let mut view = base.clone();
            edit(&mut view.sort);
            view
        };
        vec![
            ("sort key", sort(|rule| rule.key = SortKey::Size)),
            ("sort direction", sort(|rule| rule.descending = true)),
            ("folders first", sort(|rule| rule.folders_first = true)),
            (
                "keep sorted",
                SpaceView {
                    keep_sorted: true,
                    ..base.clone()
                },
            ),
            (
                "group by",
                SpaceView {
                    group: Some(GroupBy {
                        key: SortKey::Kind,
                        descending: false,
                    }),
                    ..base.clone()
                },
            ),
        ]
    }

    #[test]
    fn a_view_change_arranges_when_sort_keep_sorted_or_group_changes() {
        let base = SpaceView::default();
        for (what, view) in arranging_views() {
            assert!(view_change_arranges(&base, &view), "{what}");
            assert!(view_change_arranges(&view, &base), "{what} back");
        }
        let grouped = SpaceView {
            group: Some(GroupBy {
                key: SortKey::Kind,
                descending: false,
            }),
            ..base.clone()
        };
        let reversed = SpaceView {
            group: Some(GroupBy {
                key: SortKey::Kind,
                descending: true,
            }),
            ..base
        };
        assert!(
            view_change_arranges(&grouped, &reversed),
            "the groups' direction"
        );
    }

    #[test]
    fn a_view_change_that_only_looks_different_does_not_arrange() {
        let base = SpaceView::default();
        let looks = [
            ("mode", base.with_mode(ViewMode::Details)),
            ("icon size", base.with_icon_size(Some(64))),
            (
                "status bar",
                SpaceView {
                    status_bar: true,
                    ..base.clone()
                },
            ),
            (
                "extensions",
                SpaceView {
                    extensions: plinth_core::Extensions::Show,
                    ..base.clone()
                },
            ),
            (
                "thumbnails",
                SpaceView {
                    thumbnails: Thumbnails::Show,
                    ..base.clone()
                },
            ),
            (
                "compact",
                SpaceView {
                    compact: true,
                    ..base.clone()
                },
            ),
            ("columns shown", base.with_column_toggled(Column::Kind)),
            ("column width", base.with_column_width(Column::Kind, 120)),
            (
                "column order",
                base.with_column_toggled(Column::Kind)
                    .with_column_moved(Column::Kind, 1),
            ),
            (
                "fitted name width",
                SpaceView {
                    fitted_name_width: Some(300),
                    ..base.clone()
                },
            ),
        ];
        for (what, view) in looks {
            assert!(!view_change_arranges(&base, &view), "{what}");
            assert!(!view_change_arranges(&view, &base), "{what} back");
        }
        assert!(!view_change_arranges(&base, &base.clone()));
    }

    #[test]
    fn a_settings_edit_is_refused_when_it_arranges_renames_or_changes_the_folder() {
        let (mut app, id) = app_with_space();
        let lens = fixtures::create_lens(
            &mut app.config.desktop,
            "Docs",
            Rect::new(300, 0, 240, 180),
            "C:/Docs",
        );
        let space = app.config.desktop.space(id).unwrap();
        let lens_space = app.config.desktop.space(lens).unwrap();
        let sorted = SpaceView {
            keep_sorted: true,
            ..SpaceView::default()
        };
        let refused = [
            Command::SetSpaceView {
                id,
                view: sorted.clone(),
            },
            Command::RenameSpace {
                id,
                title: "New".into(),
            },
            Command::ToggleLock { id },
        ];
        for command in &refused {
            assert!(edit_arranges(command, space), "{command:?}");
        }
        let lens_refused = [
            Command::SetLensTitle {
                id: lens,
                title: LensTitle::Custom,
                text: "Mine".into(),
            },
            Command::SetLensFolder {
                id: lens,
                path: "C:/Other".into(),
                title: "Other".into(),
            },
        ];
        for command in &lens_refused {
            assert!(edit_arranges(command, lens_space), "{command:?}");
        }
        let allowed = [
            Command::SetSpaceView {
                id,
                view: SpaceView::default().with_mode(ViewMode::List),
            },
            Command::SetLensView {
                id: lens,
                view: FolderView {
                    show_hidden: true,
                    ..FolderView::default()
                },
            },
            Command::SetSpaceNeverHide { id, on: true },
            Command::SetSpacePrivacy { id, on: true },
        ];
        for command in &allowed {
            assert!(!edit_arranges(command, space), "{command:?}");
        }
    }

    #[test]
    fn a_refused_space_menu_action_changes_nothing_and_flashes_the_space() {
        let (mut app, a) = app_with_space();
        let b =
            fixtures::create_space(&mut app.config.desktop, "Play", Rect::new(300, 0, 240, 180));
        let at = Point::new(10, 10);
        app.toggle_space_lock(b, at);
        assert_eq!(app.undo.undo_label(), Some("Lock space"));
        app.toggle_space_lock(b, at);
        lock(&mut app);
        let before = app.config.desktop.clone();
        let depth = app.undo.undo_label().map(str::to_owned);

        let refused = vec![Effect::FlashLock(LockedAt::Space(a))];
        assert_eq!(app.toggle_space_lock(a, at), refused);
        assert_eq!(app.join_group(a, 0), refused);
        assert_eq!(app.detach_tab(a), refused);
        assert_eq!(
            app.sort_space_items(a, SortRule::default(), at, Change::Committed),
            refused
        );

        assert_eq!(app.config.desktop, before, "nothing changed");
        assert_eq!(app.undo.undo_label().map(str::to_owned), depth);
        assert!(app.undo.redo_label().is_none());
        assert!(!app.undo.is_recording(), "no entry left open");
    }
}
