//! Desktop rules. Both the watch and the one-off review use the same
//! eligibility checks and file operations.

mod arrivals;
mod review;
#[cfg(test)]
mod tests;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use plinth_config::ConfigError;
use plinth_core::cleanup::PlannedMove;
use plinth_core::consolidate::{RuleAction, RuleEntry, evaluate_rules};
use plinth_core::review::{Review, counted};
use plinth_core::{Command, Item, ItemKind, Rect, SpaceId};
use plinth_platform::{
    DesktopFile, ReviewText, Ui, cursor_pos, desktop_directory, item_facts, link_target,
    loose_desktop_files, sample_desktop_file, upper_name,
};

use super::desktop_lock::LockedAt;
use super::files::ShortcutSource;
use super::menus::new_space_command;
use super::update::now_unix;
use super::{App, Timer};
use crate::storage::{path_key, same_folder};

pub(super) use arrivals::DesktopRules;
pub(in crate::app) use arrivals::partial as is_partial_download;
use review::RuleReview;

const TITLE: &str = "Run desktop rules";
const SAMPLE_MS: u32 = 600;

#[derive(Debug, PartialEq, Eq)]
enum Destination {
    Lens(SpaceId, PathBuf),
    Space(SpaceId, String),
    New(String),
}

struct Route {
    path: PathBuf,
    file: DesktopFile,
    rule: usize,
    destination: Destination,
    checked: bool,
}

fn is_link(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("lnk"))
}

impl Route {
    fn moves(&self) -> bool {
        matches!(self.destination, Destination::Lens(..)) || is_link(&self.path)
    }
}

#[derive(Default)]
struct Results {
    routed: HashMap<SpaceId, usize>,
    skipped: usize,
}

impl App {
    pub(super) fn reset_desktop_rules(&mut self, ui: &mut Ui) {
        self.rules = DesktopRules::default();
        Self::clear_timer(ui, Timer::DesktopRules);
    }

    pub(super) fn note_desktop_files(&mut self, ui: &mut Ui, folder: &Path, items: Vec<Item>) {
        let paths = items
            .into_iter()
            .filter(|item| item.kind != ItemKind::Folder)
            .map(|item| item.path);
        let waiting = self.rules.waiting();
        self.rules
            .listing(folder, paths, self.config.desktop.is_locked());
        if !waiting && self.rules.waiting() {
            Self::set_timer(ui, Timer::DesktopRules, SAMPLE_MS);
        } else if !self.rules.waiting() {
            Self::clear_timer(ui, Timer::DesktopRules);
        }
    }

    pub(super) fn settle_desktop_files(&mut self, ui: &mut Ui) {
        let Ok(folder) = desktop_directory() else {
            self.reset_desktop_rules(ui);
            return;
        };
        if !self.rules.watching(&folder) || !self.effective_window().rules_enabled {
            self.reset_desktop_rules(ui);
            return;
        }
        if self.undo.is_recording()
            || self.config.window.consolidate_rules != self.committed_window().consolidate_rules
        {
            return;
        }
        let ready = self.rules.settled();
        if !self.rules.waiting() {
            Self::clear_timer(ui, Timer::DesktopRules);
        }
        if ready.is_empty() || self.config.desktop.is_locked() {
            return;
        }
        let routes = self.plan_routes(&folder, ready);
        if !routes.is_empty() {
            let results = self.route_files(&mut Some(ui), routes, &HashMap::new());
            self.finish_routes(ui, results, false);
        }
    }

    pub(super) fn review_desktop_rules(&mut self, ui: &mut Ui) {
        if self.lock_refuses(ui, LockedAt::Anywhere) || self.undo.is_recording() {
            return;
        }
        let (Ok(folder), Ok(paths)) = (desktop_directory(), loose_desktop_files()) else {
            ui.alert(TITLE, "Plinth could not read your Desktop folder.");
            return;
        };
        let files = paths
            .into_iter()
            .filter_map(|path| sample_desktop_file(&path).map(|file| (path, file)));
        let routes = self.plan_routes(&folder, files);
        if routes.is_empty() {
            ui.alert(TITLE, "No available files match the saved rules. Check that the destinations exist and the files are closed.");
            return;
        }
        for route in &routes {
            self.rules.reviewed(&route.path);
        }
        if !self.rules.waiting() {
            Self::clear_timer(ui, Timer::DesktopRules);
        }
        let review = RuleReview {
            routes,
            stage: self.review_stage(cursor_pos(), None),
        };
        let text = ReviewText {
            title: TITLE,
            intro: "Choose which files to organize. Plinth saves a layout snapshot before applying your choices. You can undo the changes.",
        };
        let Some(review) = ui.review(text, review, None) else {
            return;
        };
        if self.lock_refuses(ui, LockedAt::Anywhere)
            || review.is_empty()
            || self.undo.is_recording()
        {
            return;
        }
        if !desktop_directory().is_ok_and(|current| same_folder(&current, &folder)) {
            ui.alert(
                TITLE,
                "The desktop folder changed. Review your files again.",
            );
            return;
        }
        match self.apply_review(&mut Some(ui), review) {
            Ok(results) => self.finish_routes(ui, results, true),
            Err(error) => {
                tracing::warn!(%error, "could not snapshot before running desktop rules");
                ui.alert(
                    TITLE,
                    "Plinth could not save a layout snapshot. No files changed.",
                );
            }
        }
    }

    fn apply_review(
        &mut self,
        ui: &mut Option<&mut Ui>,
        review: RuleReview,
    ) -> Result<Results, ConfigError> {
        self.take_automatic_snapshot("run desktop rules")?;
        let places = review.placements();
        Ok(self.route_files(ui, review.routes, &places))
    }

    /// An unavailable destination consumes its match just as Ignore does.
    /// Never let a later rule take over for a missing or full destination.
    fn destination(
        &self,
        path: &Path,
        file: DesktopFile,
        now: u64,
    ) -> Option<(usize, Destination)> {
        let entry = RuleEntry {
            name: path.file_name()?.to_str()?,
            created: file.created,
        };
        let (rule, action) =
            evaluate_rules(&self.committed_window().consolidate_rules, entry, now)?;
        let destination = match action {
            RuleAction::Ignore => return None,
            RuleAction::NewSpace { title } if title.trim().is_empty() => return None,
            RuleAction::NewSpace { title } => Destination::New(title.clone()),
            RuleAction::MoveTo { space } => {
                let target = self.config.desktop.space(*space)?;
                if let Some(view) = target.folder_view() {
                    let to = view.path.join(path.file_name()?);
                    if !view.path.is_dir()
                        || !self.storage.allows_lens(&view.path)
                        || to.try_exists().ok()?
                    {
                        return None;
                    }
                    Destination::Lens(*space, to)
                } else {
                    Destination::Space(*space, target.title().to_owned())
                }
            }
        };
        Some((rule, destination))
    }

    fn plan_routes(
        &self,
        folder: &Path,
        files: impl IntoIterator<Item = (PathBuf, DesktopFile)>,
    ) -> Vec<Route> {
        let now = now_unix();
        let mut claimed = None;
        let mut linked = HashMap::new();
        let mut routes = Vec::new();
        for (path, file) in files {
            if !path
                .parent()
                .is_some_and(|parent| same_folder(folder, parent))
                || arrivals::partial(&path)
            {
                continue;
            }
            let Some((rule, destination)) = self.destination(&path, file, now) else {
                continue;
            };
            if self.storage.contains(&path)
                || claimed
                    .get_or_insert_with(|| self.item_index())
                    .contains_key(&path_key(&path))
            {
                continue;
            }
            // Re-running a rule should not add another link to the same file.
            if let Destination::Space(id, _) = destination
                && !is_link(&path)
            {
                let existing = linked.entry(id).or_insert_with(|| {
                    self.config
                        .desktop
                        .space(id)
                        .into_iter()
                        .flat_map(plinth_core::Space::items)
                        .filter(|item| self.storage.contains(&item.path) && is_link(&item.path))
                        .filter_map(|item| link_target(&item.path))
                        .map(|target| upper_name(target.as_os_str()))
                        .collect::<HashSet<_>>()
                });
                if existing.contains(&upper_name(path.as_os_str())) {
                    continue;
                }
            }
            routes.push(Route {
                path,
                file,
                rule,
                destination,
                checked: true,
            });
        }
        routes
    }

    fn route_files(
        &mut self,
        ui: &mut Option<&mut Ui>,
        routes: Vec<Route>,
        places: &HashMap<usize, Rect>,
    ) -> Results {
        let mut results = Results::default();
        if self.config.desktop.is_locked()
            || self.config.window.consolidate_rules != self.committed_window().consolidate_rules
        {
            return results;
        }
        let mut created = HashMap::new();
        let mut other_drives = true;
        let now = now_unix();
        let claimed = self.item_index();
        self.undo.begin(TITLE);
        for route in routes.into_iter().filter(|route| route.checked) {
            let path = &route.path;
            let unchanged = sample_desktop_file(path) == Some(route.file)
                && !claimed.contains_key(&path_key(path))
                && self
                    .destination(path, route.file, now)
                    .is_some_and(|(rule, dest)| rule == route.rule && dest == route.destination);
            if unchanged
                && let Some(id) =
                    self.route_one(ui, &route, places, &mut created, &mut other_drives)
            {
                *results.routed.entry(id).or_default() += 1;
            } else {
                results.skipped += 1;
                tracing::info!(path = %path.display(), "desktop rule skipped a file");
            }
        }
        for (rule, space) in created {
            let Some(space) = space else { continue };
            if results.routed.contains_key(&space) {
                self.update_committed_window(|window| {
                    window.consolidate_rules[rule].action = RuleAction::MoveTo { space };
                });
                if let Some(session) = self.settings_ui.session_mut() {
                    session.bind_rule(rule, space);
                }
            } else {
                self.dispatch(Command::DeleteSpace { id: space }, self.space_center(space));
            }
        }
        self.finish_undo();
        results
    }

    fn route_one(
        &mut self,
        ui: &mut Option<&mut Ui>,
        route: &Route,
        places: &HashMap<usize, Rect>,
        created: &mut HashMap<usize, Option<SpaceId>>,
        other_drives: &mut bool,
    ) -> Option<SpaceId> {
        let id = match &route.destination {
            Destination::Lens(id, to) => {
                let planned = PlannedMove {
                    from: route.path.clone(),
                    to: to.clone(),
                    selected: true,
                };
                self.file_desktop_item(ui, &planned, other_drives).ok()?;
                return Some(*id);
            }
            Destination::Space(id, _) => *id,
            Destination::New(title) => {
                let space = created.entry(route.rule).or_insert_with(|| {
                    let rect = places.get(&route.rule).copied().unwrap_or_else(|| {
                        let (origin, size) = self.new_space_spot(cursor_pos());
                        Rect::from_point_size(origin, size)
                    });
                    let command = new_space_command(
                        self.committed_window(),
                        rect.origin(),
                        rect.size(),
                        title.clone(),
                    );
                    let id = self.config.desktop.next_space_id();
                    self.dispatch(command, rect.center())
                        .is_applied()
                        .then_some(id)
                });
                (*space)?
            }
        };
        self.route_to_space(id, &route.path).then_some(id)
    }

    fn route_to_space(&mut self, id: SpaceId, path: &Path) -> bool {
        let at = self.space_center(id);
        if is_link(path) {
            let Some(stored) = self.place_dropped(path) else {
                return false;
            };
            self.dispatch(
                Command::AddItem {
                    space: id,
                    facts: item_facts(&stored),
                    path: stored,
                },
                at,
            )
            .is_applied()
        } else {
            self.create_shortcuts(id, at, vec![ShortcutSource::LinkTo(path.to_owned())]) == Some(1)
        }
    }

    fn finish_routes(&mut self, ui: &mut Ui, results: Results, manual: bool) {
        if !results.routed.is_empty() {
            self.sync_windows(ui);
            for (id, count) in results.routed {
                self.notices.insert(
                    id,
                    format!("Desktop rules added {}", counted(count, "file")),
                );
                self.refresh_space(ui, id);
            }
            Self::set_timer(ui, Timer::Notice, super::lens::NOTICE_MS);
            self.sync_watches(ui);
            self.resync_desktop_layer(ui);
            self.refresh_tray(ui);
            self.refresh_settings(ui);
            self.save(ui);
        }
        if manual && results.skipped > 0 {
            ui.alert(
                TITLE,
                &format!(
                    "Skipped {}. A file or destination changed or became unavailable.",
                    counted(results.skipped, "file")
                ),
            );
        }
    }
}
