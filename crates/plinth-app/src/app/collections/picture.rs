//! What the review window asks for while it shows apps: their icons, and for
//! New collection the space itself, drawn as its window would draw it.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use plinth_core::review::OpenedSpace;
use plinth_core::{Command, Item, ItemFacts, ItemId, ViewMode};
use plinth_platform::{
    Icon, IconCache, ReviewPictures, SpacePicture, monitor_dpi_at, scale_for, work_area_at,
};

use super::super::files::shortcut_file_name;
use super::super::{App, Surface};
use super::FoundApp;
use crate::scene::{SurfaceLook, space_scene_with_details, view_cells};

/// The icons alone, for a review of apps for a space that is there.
pub(super) struct AppIcons<'a>(pub(super) &'a [FoundApp<'a>]);

impl ReviewPictures for AppIcons<'_> {
    fn icon(&mut self, app: usize) -> Option<Icon> {
        self.0.get(app)?.icon()
    }
}

/// The icons, and the space New collection would open.
pub(super) struct CollectionPictures<'a> {
    app: &'a mut App,
    apps: &'a [FoundApp<'a>],
    /// The icons asked for so far: a game's is read from its file.
    icons: HashMap<usize, Option<Icon>>,
    /// Apart from the app's own, which would look for shortcuts that are not
    /// there yet.
    cache: IconCache,
}

impl<'a> CollectionPictures<'a> {
    pub(super) fn new(app: &'a mut App, apps: &'a [FoundApp<'a>]) -> Self {
        Self {
            app,
            apps,
            icons: HashMap::new(),
            cache: IconCache::new(),
        }
    }
}

impl ReviewPictures for CollectionPictures<'_> {
    fn icon(&mut self, app: usize) -> Option<Icon> {
        let icon = || self.apps.get(app)?.icon();
        self.icons.entry(app).or_insert_with(icon).clone()
    }

    fn space(&mut self, opened: &OpenedSpace) -> Option<SpacePicture> {
        // A folder each keeps two apps of one name apart.
        let shortcut = |(index, &app): (usize, &usize)| {
            let name = shortcut_file_name(self.apps.get(app)?.facts().name, "lnk");
            Some(Path::new(&index.to_string()).join(name))
        };
        let shortcuts: Option<Vec<PathBuf>> =
            opened.apps.iter().enumerate().map(shortcut).collect();
        let shortcuts = shortcuts?;
        let mut picture = self
            .app
            .trial_picture(opened, &shortcuts, &mut self.cache)?;
        for (item, shortcut) in picture.items {
            let icon = self.icon(opened.apps[shortcut]);
            if let Some(icon) = self.cache.shaded(icon, picture.shade) {
                picture.space.scene.items[item].icon = Some(icon);
            }
        }
        Some(picture.space)
    }
}

/// A space drawn before it opens. Its shortcuts are not there yet, so they
/// have only their kind's icon.
struct TrialPicture {
    space: SpacePicture,
    /// Which shortcut each item of the scene is.
    items: Vec<(usize, usize)>,
    /// What the icons are tinted with.
    shade: Option<plinth_core::IconShade>,
}

impl App {
    /// Draws `opened` with `shortcuts` in it, as `open_collection` would leave
    /// it.
    fn trial_picture(
        &mut self,
        opened: &OpenedSpace,
        shortcuts: &[PathBuf],
        cache: &mut IconCache,
    ) -> Option<TrialPicture> {
        let near = opened.placed.rect.center();
        let (dpi, bounds) = (monitor_dpi_at(near), work_area_at(near));
        let scale = scale_for(dpi);
        self.with_trial_space(opened, |app, id| {
            let layout = app.layout_at(id, scale);
            let add = shortcuts.iter().map(|path| Command::AddItem {
                space: id,
                path: path.clone(),
                facts: ItemFacts::default(),
            });
            let fill = std::iter::once(Command::KeepSize { id })
                .chain(add)
                .chain([Command::Reflow { id }]);
            for command in fill {
                app.config
                    .desktop
                    .apply_with_layout(command, layout, bounds);
            }
            app.sync_grouping(id);
            let view = app.view_for(Surface::Space(id));
            let palette = app.palette_for(id);
            let shade = app.icon_shade_for(id);
            let metrics = app.metrics_at(id, scale);
            let space = app.config.desktop.space(id)?;
            let look = SurfaceLook {
                theme: space.theme(&app.config.theme),
                palette: &palette,
                layout,
                metrics,
                scale,
                icon_shade: shade,
            };
            let mut details = |item: &Item| view_cells(space.view(), item, false);
            let row_cells = matches!(
                space.view().mode,
                ViewMode::Details | ViewMode::Tiles | ViewMode::Content
            )
            .then_some(&mut details as &mut dyn FnMut(&Item) -> Vec<String>);
            let title_height = space.title_height;
            let icon = app
                .space_icons
                .space_icon(space, palette.title_text, title_height);
            let (scene, _) = space_scene_with_details(space, look, view, row_cells, cache, icon);
            let shortcut = |id: u64| {
                let path = &space.item(ItemId(id))?.path;
                shortcuts.iter().position(|shortcut| shortcut == path)
            };
            let items = scene.items.iter().enumerate();
            let items = items.filter_map(|(index, item)| Some((index, shortcut(item.id)?)));
            Some(TrialPicture {
                items: items.collect(),
                space: SpacePicture {
                    size: space.rect().size(),
                    scene,
                    dpi,
                },
                shade,
            })
        })?
    }
}
