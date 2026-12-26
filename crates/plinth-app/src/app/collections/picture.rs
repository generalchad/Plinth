//! What the review window asks for while it shows apps: their icons, and for
//! New collection the space or lens itself, drawn as its window would draw it.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use plinth_core::review::{Contents, OpenedSpace};
use plinth_core::{
    Column, Command, Item, ItemFacts, ItemId, LensBuilder, LensList, SpaceId, ViewMode,
};
use plinth_platform::{
    FolderPeek, Icon, IconCache, IconUser, ItemVisual, ReviewPictures, SpacePicture,
    monitor_dpi_at, scale_for, work_area_at,
};

use super::super::files::shortcut_file_name;
use super::super::update::now_unix;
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

/// The one window `CollectionPictures::cache` draws for.
const PICTURE: IconUser = IconUser::Space(0);

/// A folder the user looked at, and its files once they have been read.
struct Looked {
    peek: FolderPeek,
    list: Option<LensList>,
}

/// The icons, and the space New collection would open.
pub(super) struct CollectionPictures<'a> {
    app: &'a mut App,
    apps: &'a [FoundApp<'a>],
    /// The icons asked for so far: a game's is read from its file.
    icons: HashMap<usize, Option<Icon>>,
    folders: HashMap<PathBuf, Looked>,
    /// Apart from the app's own, which would look for shortcuts that are not
    /// there yet. A folder's files are there, so theirs load as in a lens.
    cache: IconCache,
}

impl<'a> CollectionPictures<'a> {
    pub(super) fn new(app: &'a mut App, apps: &'a [FoundApp<'a>]) -> Self {
        Self {
            app,
            apps,
            icons: HashMap::new(),
            folders: HashMap::new(),
            cache: IconCache::new(),
        }
    }

    /// The space `opened` with shortcuts to `apps`.
    fn of_apps(&mut self, opened: &OpenedSpace, apps: &[usize]) -> Option<SpacePicture> {
        // A folder each keeps two apps of one name apart.
        let shortcut = |(index, &app): (usize, &usize)| {
            let name = shortcut_file_name(self.apps.get(app)?.facts().name, "lnk");
            Some(Path::new(&index.to_string()).join(name))
        };
        let shortcuts: Option<Vec<PathBuf>> = apps.iter().enumerate().map(shortcut).collect();
        let shortcuts = shortcuts?;
        let add = |_: &mut App, space| {
            let add = shortcuts.iter().map(|path| Command::AddItem {
                space,
                path: path.clone(),
                facts: ItemFacts::default(),
            });
            add.collect()
        };
        let mut picture = self.app.trial_picture(opened, add, &mut self.cache)?;
        for (item, path) in picture.space.scene.items.iter_mut().zip(&picture.paths) {
            let shortcut = shortcuts.iter().position(|shortcut| shortcut == path)?;
            let icon = self.icon(apps[shortcut]);
            if let Some(icon) = self.cache.shaded(icon, picture.shade) {
                item.icon = Some(icon);
            }
        }
        Some(picture.space)
    }

    /// The lens `opened` on `folder`: empty until the folder has been read,
    /// which starts the first time it is looked at.
    fn of_folder(&mut self, opened: &OpenedSpace, folder: &Path) -> Option<SpacePicture> {
        if !self.folders.contains_key(folder) {
            let builder = self.app.trial_lens_builder(opened)?;
            let looked = Looked {
                peek: FolderPeek::start(folder.to_path_buf(), builder),
                list: None,
            };
            self.folders.insert(folder.to_path_buf(), looked);
        }
        let list = self.folders.get(folder)?.list.as_ref();
        let fill = |app: &mut App, id| list.map_or_else(Vec::new, |list| app.listed(id, list));
        self.cache.begin_scene(PICTURE);
        let picture = self.app.trial_picture(opened, fill, &mut self.cache);
        self.cache.end_scene();
        Some(picture?.space)
    }
}

impl ReviewPictures for CollectionPictures<'_> {
    fn icon(&mut self, app: usize) -> Option<Icon> {
        let icon = || self.apps.get(app)?.icon();
        self.icons.entry(app).or_insert_with(icon).clone()
    }

    fn changed(&mut self) -> bool {
        let mut changed = !self.cache.take_loaded().is_empty();
        for looked in self.folders.values_mut() {
            if looked.list.is_none() {
                looked.list = looked.peek.take();
                changed |= looked.list.is_some();
            }
        }
        changed
    }

    fn space(&mut self, opened: &OpenedSpace) -> Option<SpacePicture> {
        match &opened.holds {
            Contents::Apps(apps) => self.of_apps(opened, apps),
            Contents::Folder(folder) => self.of_folder(opened, folder),
        }
    }
}

/// A space drawn before it opens. A shortcut that is not there yet has only
/// its kind's icon.
struct TrialPicture {
    space: SpacePicture,
    /// The path of each item of the scene.
    paths: Vec<PathBuf>,
    /// What the icons are tinted with.
    shade: Option<plinth_core::IconShade>,
}

impl App {
    /// What a lens opened as `opened` would build its list with.
    fn trial_lens_builder(&mut self, opened: &OpenedSpace) -> Option<LensBuilder> {
        self.with_trial_space(opened, |app, id| {
            let ids = app.config.desktop.reserve_item_ids();
            let rules = app.config.desktop.space(id)?.lens_rules(now_unix())?;
            Some(LensBuilder::new(rules, ids, &[]))
        })?
    }

    /// The commands that show `list` in the trial lens `id`, as a watch's first
    /// listing would.
    fn listed(&mut self, id: SpaceId, list: &LensList) -> Vec<Command> {
        let items = list.items.clone();
        let mut fill = vec![Command::SyncLens { id, items }];
        if list.in_onedrive
            && let Some(space) = self.config.desktop.space(id)
        {
            let view = space.view().with_column_after_name(Column::Status);
            fill.push(Command::SetSpaceView { id, view });
            self.onedrive_lenses.insert(id);
        }
        fill
    }

    /// Draws `opened` once the commands `fill` gives have filled it, as
    /// `open_collection` would leave it.
    fn trial_picture(
        &mut self,
        opened: &OpenedSpace,
        fill: impl FnOnce(&mut Self, SpaceId) -> Vec<Command>,
        cache: &mut IconCache,
    ) -> Option<TrialPicture> {
        let near = opened.placed.rect.center();
        let (dpi, bounds) = (monitor_dpi_at(near), work_area_at(near));
        let scale = scale_for(dpi);
        self.with_trial_space(opened, |app, id| {
            let layout = app.layout_at(id, scale);
            let fill = fill(app, id);
            let commands = std::iter::once(Command::KeepSize { id })
                .chain(fill)
                .chain([Command::Reflow { id }]);
            for command in commands {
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
            let is_onedrive = view.is_onedrive;
            let mut details = |item: &Item| view_cells(space.view(), item, is_onedrive);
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
            let path = |item: &ItemVisual| Some(space.item(ItemId(item.id))?.path.clone());
            Some(TrialPicture {
                paths: scene.items.iter().map(path).collect::<Option<_>>()?,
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
