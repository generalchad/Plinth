//! A space's settings as one value: what the settings window previews and
//! Cancel puts back, apart from the space's place, items, and icon.

use crate::animation::Animations;
use crate::fold::FoldSettings;
use crate::sort::SortRule;
use crate::source::{FolderView, ItemFilter, SpaceSource};
use crate::space::{Space, SpaceLook};
use crate::tabs::TabSettings;
use crate::view::{ColumnSpec, SpaceView};

/// Everything the settings window can preview on a space. The title is here
/// because a lens's title mode writes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpaceSettings {
    pub title: String,
    /// Whether the space uses its own `look`.
    pub custom: bool,
    pub look: Option<SpaceLook>,
    pub view: SpaceView,
    pub tabs: TabSettings,
    pub fold: Option<FoldSettings>,
    pub animations: Option<Animations>,
    /// A lens's folder view; `None` for a normal space.
    pub folder: Option<FolderView>,
    /// A normal space's non-destructive include/exclude filter (ROADMAP F-22, D65).
    pub filter: ItemFilter,
    /// The space's own Privacy mode (D34).
    pub privacy: bool,
    /// Whether the space is kept out of screen captures (D34).
    pub exclude_capture: bool,
    /// Whether Quick-hide leaves the space visible (D35).
    pub never_hide: bool,
    /// Whether the space stays visible on every page of its monitor (ROADMAP F-12, D40).
    pub pinned: bool,
}

/// Sets each listed field of `$target` that differs between `$from` and `$to`
/// to `$to`'s. The pattern has no `..`, so a new field does not compile until
/// it is listed or handled by name after the `;`.
macro_rules! take_fields {
    ($Type:ident { $($field:ident),* $(,)? ; $($apart:ident),* $(,)? }, $target:expr, $from:expr, $to:expr) => {{
        let $Type { $($field,)* $($apart: _,)* } = $to;
        $(if *$field != $from.$field {
            $target.$field.clone_from($field);
        })*
    }};
}

impl SpaceSettings {
    /// Takes into these settings what changed between `from` and `to`, option
    /// by option, and leaves every other option as it is.
    pub fn take_changes(&mut self, from: &Self, to: &Self) {
        take_fields!(
            SpaceSettings {
                custom, look, fold, animations, privacy, exclude_capture, never_hide, pinned;
                title, view, tabs, folder, filter,
            },
            self, from, to
        );
        take_fields!(
            ItemFilter { include, exclude; },
            self.filter, &from.filter, &to.filter
        );
        take_fields!(
            TabSettings { enabled, size, orientation, paginate; },
            self.tabs, from.tabs, &to.tabs
        );
        take_view_changes(&mut self.view, &from.view, &to.view);
        // A lens's title text follows its mode, so the two go together.
        let mode = |settings: &Self| settings.folder.as_ref().map(|folder| folder.title);
        if from.title != to.title || mode(from) != mode(to) {
            self.title.clone_from(&to.title);
            if let (Some(folder), Some(title)) = (&mut self.folder, mode(to)) {
                folder.title = title;
            }
        }
        if let (Some(folder), Some(from), Some(to)) = (&mut self.folder, &from.folder, &to.folder) {
            take_fields!(
                FolderView {
                    path, show_hidden, show_sync_status, resize_to_fit, include, exclude, limit,
                    modified_within_days;
                    title,
                },
                folder, from, to
            );
        }
    }
}

fn take_view_changes(view: &mut SpaceView, from: &SpaceView, to: &SpaceView) {
    take_fields!(
        SpaceView {
            mode, icon_size, keep_sorted, status_bar, extensions, thumbnails, compact, group,
            fitted_name_width;
            sort, columns,
        },
        view, from, to
    );
    take_fields!(
        SortRule { key, descending, folders_first; },
        view.sort, from.sort, &to.sort
    );
    take_column_changes(&mut view.columns, &from.columns, &to.columns);
}

/// `take_changes` for the Details columns: which are shown, their order, and
/// each one's width are separate choices.
fn take_column_changes(columns: &mut Vec<ColumnSpec>, from: &[ColumnSpec], to: &[ColumnSpec]) {
    let find = |list: &[ColumnSpec], spec: &ColumnSpec| {
        list.iter().find(|other| other.id == spec.id).copied()
    };
    for spec in to {
        match (
            find(from, spec),
            columns.iter_mut().find(|own| own.id == spec.id),
        ) {
            (Some(before), Some(own)) if before.width != spec.width => own.width = spec.width,
            (None, Some(own)) => own.width = spec.width,
            _ => {}
        }
    }
    if from
        .iter()
        .map(|spec| spec.id)
        .eq(to.iter().map(|spec| spec.id))
    {
        return;
    }
    // In `to`'s order, the columns that are shown here or were just added.
    let mut next: Vec<ColumnSpec> = to
        .iter()
        .filter_map(|spec| {
            find(columns, spec).or_else(|| find(from, spec).is_none().then_some(*spec))
        })
        .collect();
    // A column only this list shows stays behind the one it followed.
    for (index, spec) in columns.iter().enumerate() {
        if find(to, spec).is_some() || find(from, spec).is_some() {
            continue;
        }
        let behind = columns[..index]
            .iter()
            .rev()
            .find_map(|before| next.iter().position(|own| own.id == before.id));
        next.insert(behind.map_or(0, |position| position + 1), *spec);
    }
    *columns = ColumnSpec::sanitize(next);
}

impl Space {
    pub fn settings(&self) -> SpaceSettings {
        SpaceSettings {
            title: self.title.clone(),
            custom: self.custom,
            look: self.look.clone(),
            view: self.view.clone(),
            tabs: self.tabs.clone(),
            fold: self.fold,
            animations: self.animations.clone(),
            folder: self.folder_view().cloned(),
            filter: self.filter.clone(),
            privacy: self.privacy,
            exclude_capture: self.exclude_capture,
            never_hide: self.never_hide,
            pinned: self.pinned,
        }
    }

    /// This space with exactly `settings`. Nothing is sorted or laid out. A
    /// normal space stays one, whatever `settings.folder` holds.
    pub fn with_settings(mut self, settings: SpaceSettings) -> Self {
        self.put_settings(settings);
        self
    }

    pub(crate) fn put_settings(&mut self, settings: SpaceSettings) {
        let SpaceSettings {
            title,
            custom,
            look,
            view,
            tabs,
            fold,
            animations,
            folder,
            filter,
            privacy,
            exclude_capture,
            never_hide,
            pinned,
        } = settings;
        self.title = title;
        self.custom = custom;
        self.look = look;
        self.view = view;
        self.tabs = tabs;
        self.fold = fold;
        self.animations = animations;
        if let (SpaceSource::Folder(own), Some(folder)) = (&mut self.source, folder) {
            *own = folder;
        }
        if !self.is_lens() {
            self.filter = filter.clamped();
        }
        self.privacy = privacy;
        self.exclude_capture = exclude_capture;
        self.never_hide = never_hide;
        self.pinned = pinned;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::{Point, Rect, Size};
    use crate::source::LensTitle;
    use crate::view::{Column, ViewMode};
    use crate::{Command, CommandOutcome, Desktop, ItemFacts, SortKey, SpaceId};

    fn bounds() -> Rect {
        Rect::new(0, 0, 1920, 1080)
    }

    fn lens() -> (Desktop, SpaceId) {
        let mut desktop = Desktop::new();
        let id = desktop.next_space_id();
        let create = Command::CreateLens {
            title: "Downloads".into(),
            at: Point::new(0, 0),
            size: Size::new(300, 200),
            folder: FolderView {
                path: "C:/Downloads".into(),
                ..FolderView::default()
            },
            locked: false,
            view: SpaceView::default(),
        };
        assert!(desktop.apply(create, bounds()).is_applied());
        (desktop, id)
    }

    fn settings() -> SpaceSettings {
        let (desktop, id) = lens();
        desktop.space(id).unwrap().settings()
    }

    fn ids(columns: &[ColumnSpec]) -> Vec<Column> {
        columns.iter().map(|spec| spec.id).collect()
    }

    #[test]
    fn only_the_options_that_changed_are_taken() {
        let saved = settings();
        // Previewed: a status bar, descending order, privacy, hidden files.
        let mut live = saved.clone();
        live.view.status_bar = true;
        live.view.sort.descending = true;
        live.privacy = true;
        live.folder.as_mut().unwrap().show_hidden = true;
        // Committed beside them: compact rows, the sort key, tabs, a limit.
        let mut after = live.clone();
        after.view.compact = true;
        after.view.sort.key = SortKey::Size;
        after.tabs.enabled = true;
        after.pinned = true;
        after.folder.as_mut().unwrap().limit = 20;

        let mut merged = saved.clone();
        merged.take_changes(&live, &after);

        let mut expected = saved;
        expected.view.compact = true;
        expected.view.sort.key = SortKey::Size;
        expected.tabs.enabled = true;
        expected.pinned = true;
        expected.folder.as_mut().unwrap().limit = 20;
        assert_eq!(merged, expected);
    }

    #[test]
    fn an_option_changed_on_both_sides_takes_the_new_value() {
        let saved = settings();
        let mut live = saved.clone();
        live.never_hide = true;
        let after = saved.clone();
        let mut merged = saved.clone();
        merged.take_changes(&live, &after);
        assert_eq!(merged, saved, "switched back off");
    }

    #[test]
    fn a_lens_title_and_its_mode_go_together() {
        let saved = settings();
        let mut after = saved.clone();
        after.title = "Inbox".into();
        after.folder.as_mut().unwrap().title = LensTitle::Custom;
        let mut merged = saved.clone();
        merged.take_changes(&saved, &after);
        assert_eq!(merged, after);
    }

    #[test]
    fn column_choices_merge_around_a_previewed_column() {
        let saved = settings();
        // The preview shows Date created, which the saved list does not.
        let mut live = saved.clone();
        live.view = live.view.with_column_toggled(Column::Created);
        let mut after = live.clone();
        after.view = after
            .view
            .with_column_moved(Column::Size, 1)
            .with_column_width(Column::Size, 140);

        let mut merged = saved.clone();
        merged.take_changes(&live, &after);
        assert_eq!(
            ids(&merged.view.columns),
            [Column::Name, Column::Size, Column::Modified, Column::Kind],
            "moved, with the previewed column left out"
        );
        assert_eq!(merged.view.columns[1].width, Some(140));

        // The other way round: the preview hides a column the saved list has.
        let mut live = saved.clone();
        live.view = live.view.with_column_toggled(Column::Kind);
        let mut after = live.clone();
        after.view = after.view.with_column_toggled(Column::Created);
        let mut merged = saved;
        merged.take_changes(&live, &after);
        assert_eq!(
            ids(&merged.view.columns),
            [
                Column::Name,
                Column::Modified,
                Column::Kind,
                Column::Size,
                Column::Created
            ],
            "added, with the hidden column still there"
        );

        // And a column hidden for good goes from both.
        let live = merged.clone();
        let mut after = live.clone();
        after.view = after.view.with_column_toggled(Column::Modified);
        merged.take_changes(&live, &after);
        assert_eq!(
            ids(&merged.view.columns),
            [Column::Name, Column::Kind, Column::Size, Column::Created]
        );
    }

    #[test]
    fn setting_them_exactly_sorts_nothing_and_round_trips() {
        let mut desktop = Desktop::new();
        let id = desktop.next_space_id();
        let create = Command::CreateSpace {
            title: "Work".into(),
            at: Point::new(0, 0),
            size: Size::new(300, 200),
            locked: false,
            icon: crate::SpaceIcon::default(),
            view: SpaceView::default(),
        };
        assert!(desktop.apply(create, bounds()).is_applied());
        for name in ["b.txt", "a.txt"] {
            let add = Command::AddItem {
                space: id,
                path: format!("C:/{name}").into(),
                facts: ItemFacts::default(),
            };
            assert!(desktop.apply(add, bounds()).is_applied());
        }
        let before = desktop.space(id).unwrap().clone();
        let mut next = before.settings();
        next.view.keep_sorted = true;
        next.view.mode = ViewMode::Details;
        next.never_hide = true;
        let set = |settings: &SpaceSettings| Command::SetSpaceSettings {
            id,
            settings: Box::new(settings.clone()),
        };
        assert!(desktop.apply(set(&next), bounds()).is_applied());
        let space = desktop.space(id).unwrap();
        assert_eq!(space.settings(), next);
        assert_eq!(space.items(), before.items(), "left in the order they had");
        assert_eq!(before.clone().with_settings(next), *space);

        assert!(
            desktop
                .apply(set(&before.settings()), bounds())
                .is_applied()
        );
        assert_eq!(*desktop.space(id).unwrap(), before);
        let gone = Command::SetSpaceSettings {
            id: SpaceId(99),
            settings: Box::new(before.settings()),
        };
        assert_eq!(desktop.apply(gone, bounds()), CommandOutcome::NotFound);
    }
}
