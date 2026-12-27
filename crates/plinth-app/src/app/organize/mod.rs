//! "Organize desktop…" (ROADMAP F-103, D54): suggests a folder for each of
//! the user's loose desktop files, shows the plan in the review window, and
//! carries out what the user confirmed as one undo entry. It never deletes,
//! recycles, or replaces a file; whatever cannot move stays and is reported.

mod stage;

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use plinth_config::ConfigError;
use plinth_core::cleanup::{
    CleanupDestination, CleanupGroup, CleanupKind, CleanupPlan, CleanupReview, PlannedMove,
};
use plinth_core::geometry::{Point, Rect};
use plinth_core::review::{Review, counted};
use plinth_core::{Command, SpaceId};
use plinth_platform::{
    OnCollision, PlatformError, ReviewText, Ui, cleanup_folder, cursor_pos, loose_desktop_files,
    notify_moved,
};

use crate::storage::{StoreError, move_exact, path_key, same_folder};

use super::desktop_lock::LockedAt;
use super::undo::FileChange;
use super::{App, Timer};

const TITLE: &str = "Organize desktop";
const INTRO: &str = "Choose which files to move off your desktop, and a layout for the new \
                     lenses. Nothing changes until you choose Apply, and you can undo it \
                     afterwards.";
const NOTHING_TO_ORGANIZE: &str = "There is nothing to organize. Plinth suggests moving the \
                                   pictures, documents, music, and videos that lie loose on \
                                   your desktop. Folders, shortcuts, and other files stay \
                                   where they are.";
const MAX_REPORTED: usize = 10;
/// Welcome leads to the offer only on a desktop with more files than this
/// to organize.
const TIDY_ENOUGH: usize = 10;
/// Time for the spaces to appear before the offer covers them.
const OFFER_DELAY_MS: u32 = 1_500;

/// Why a confirmed file is still on the desktop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Stayed {
    /// It is no longer there, or no longer a file.
    Gone,
    /// A space or lens took it while the review was open.
    Claimed,
    /// The destination has a file with its name.
    NameTaken,
    /// It was copied to this path on another drive, but the original could
    /// not be removed.
    Copied(PathBuf),
    Failed,
}

/// What carrying out a review did, and what it could not do.
#[derive(Debug, Default)]
struct Organized {
    moved: usize,
    stayed: Vec<(PathBuf, Stayed)>,
    lenses: Vec<SpaceId>,
    /// The folders whose lens could not be created.
    without_lens: Vec<PathBuf>,
}

impl App {
    /// After welcome, arms the offer to organize the desktop.
    pub(super) fn schedule_organize_offer(&self, ui: &mut Ui) {
        if self.welcomed {
            Self::set_timer(ui, Timer::OrganizeOffer, OFFER_DELAY_MS);
        }
    }

    /// Asks once, after welcome, whether to review a cleanup. Declining or
    /// closing the question ends the offer: the profile welcome saved means
    /// no later launch welcomes, and so none asks.
    pub(super) fn offer_organizing(&mut self, ui: &mut Ui) {
        // The spaces are still about to appear; the timer comes round again.
        if self.startup.is_some() {
            return;
        }
        Self::clear_timer(ui, Timer::OrganizeOffer);
        let files = match self.suggested_cleanup() {
            Ok(plan) => plan.file_count(),
            Err(error) => {
                tracing::warn!(%error, "no offer: could not list the desktop's files");
                0
            }
        };
        if self.take_offer(files)
            && ui.confirm(
                "Review suggestions for organizing your desktop?",
                &offer_text(files),
            )
        {
            self.organize_desktop(ui, cursor_pos());
        }
    }

    /// Whether to ask now, with `files` to organize. Never true twice.
    fn take_offer(&mut self, files: usize) -> bool {
        std::mem::take(&mut self.welcomed) && files > TIDY_ENOUGH
    }

    /// Shows the suggestions for the loose desktop files and carries out what
    /// the user confirms, with new lenses on the monitor at `at`.
    pub(super) fn organize_desktop(&mut self, ui: &mut Ui, at: Point) {
        if self.lock_refuses(ui, LockedAt::Anywhere) {
            return;
        }
        let plan = match self.suggested_cleanup() {
            Ok(plan) => plan,
            Err(error) => {
                tracing::warn!(%error, "could not list the desktop's files");
                ui.alert(TITLE, "Plinth could not read your Desktop folder.");
                return;
            }
        };
        if plan.file_count() == 0 {
            ui.alert(TITLE, NOTHING_TO_ORGANIZE);
            return;
        }
        let review = CleanupReview {
            plan,
            stage: self.review_stage(at, None),
        };
        let text = ReviewText {
            title: TITLE,
            intro: INTRO,
        };
        let Some(review) = ui.review(text, review, None) else {
            return;
        };
        // The window pumps messages, so the lock may have come on meanwhile.
        if self.lock_refuses(ui, LockedAt::Anywhere) {
            return;
        }
        match self.carry_out(&mut Some(&mut *ui), &review) {
            Ok(organized) => self.finish_organizing(ui, organized),
            Err(error) => {
                tracing::warn!(%error, "no snapshot, so the desktop was not organized");
                ui.alert(
                    TITLE,
                    "Plinth could not save a snapshot of your layout first, so it changed \
                     nothing.",
                );
            }
        }
    }

    /// The plan for the user's desktop as it is now. Nothing is created.
    fn suggested_cleanup(&self) -> Result<CleanupPlan, PlatformError> {
        Ok(self.plan_cleanup(&loose_desktop_files()?, cleanup_folder))
    }

    fn plan_cleanup(
        &self,
        files: &[PathBuf],
        folder_for: impl Fn(CleanupKind) -> Option<PathBuf>,
    ) -> CleanupPlan {
        let destinations: Vec<CleanupDestination> = CleanupKind::ALL
            .into_iter()
            .filter_map(|kind| {
                let folder = folder_for(kind)?;
                self.storage
                    .allows_lens(&folder)
                    .then(|| CleanupDestination {
                        kind,
                        lens: self.lens_on(&folder),
                        folder,
                    })
            })
            .collect();
        let claimed = self.claimed_files();
        CleanupPlan::new(files, &destinations, |path| {
            claimed.contains(&path_key(path)) || self.is_in_lens_folder(path)
        })
    }

    /// The title of the lens that shows `folder`.
    pub(super) fn lens_on(&self, folder: &Path) -> Option<String> {
        self.config
            .desktop
            .spaces()
            .iter()
            .find(|space| {
                space
                    .folder_view()
                    .is_some_and(|view| same_folder(&view.path, folder))
            })
            .map(|space| space.title().to_owned())
    }

    /// The `path_key`s of the files listed in spaces.
    fn claimed_files(&self) -> HashSet<PathBuf> {
        self.item_index().into_keys().collect()
    }

    fn is_in_lens_folder(&self, path: &Path) -> bool {
        path.parent()
            .is_some_and(|folder| self.lens_on(folder).is_some())
    }

    /// Moves the selected files and creates the selected lenses, recorded as
    /// one undo entry. Fails before the first change when the layout snapshot
    /// cannot be saved. `ui` moves files to other drives; tests have none.
    fn carry_out(
        &mut self,
        ui: &mut Option<&mut Ui>,
        review: &CleanupReview,
    ) -> Result<Organized, ConfigError> {
        self.take_automatic_snapshot("organize desktop")?;
        let mut organized = Organized::default();
        self.undo.begin(TITLE);
        let claimed = self.claimed_files();
        let mut other_drives = true;
        for file in review.plan.selected_files() {
            let landed = if claimed.contains(&path_key(&file.from)) {
                Err(Stayed::Claimed)
            } else {
                self.file_desktop_item(ui, file, &mut other_drives)
            };
            match landed {
                Ok(()) => organized.moved += 1,
                Err(why) => {
                    tracing::info!(path = %file.from.display(), ?why, "stays on the desktop");
                    organized.stayed.push((file.from.clone(), why));
                }
            }
        }
        let places = review.new_rects();
        for (group, rect) in review.plan.selected_lenses().zip(places) {
            match self.open_group_lens(group, rect) {
                Some(id) => organized.lenses.push(id),
                None => organized.without_lens.push(group.folder.clone()),
            }
        }
        self.finish_undo();
        Ok(organized)
    }

    /// Desktop cleanup and rules both record the actual path the shell used.
    pub(super) fn file_desktop_item(
        &mut self,
        ui: &mut Option<&mut Ui>,
        file: &PlannedMove,
        other_drives: &mut bool,
    ) -> Result<(), Stayed> {
        let to = file_away(ui, file, other_drives)?;
        notify_moved(&file.from, &to);
        self.icons.invalidate(&file.from);
        self.icons.invalidate(&to);
        self.undo.note_file(FileChange::Filed {
            from: file.from.clone(),
            to,
        });
        Ok(())
    }

    /// A lens on `group`'s folder at exactly `rect`, as the preview showed it.
    fn open_group_lens(&mut self, group: &CleanupGroup, rect: Rect) -> Option<SpaceId> {
        if let Err(error) = std::fs::create_dir_all(&group.folder) {
            tracing::warn!(%error, folder = %group.folder.display(), "no folder for the lens");
            return None;
        }
        // Creating the folder may have followed a link into the store.
        if !self.storage.allows_lens(&group.folder) {
            return None;
        }
        let command = self.named_lens_command(group.name.into(), group.folder.clone(), rect);
        let id = self.config.desktop.next_space_id();
        if !self.dispatch(command, rect.center()).is_applied() {
            return None;
        }
        self.dispatch(Command::KeepSize { id }, rect.center());
        Some(id)
    }

    fn finish_organizing(&mut self, ui: &mut Ui, organized: Organized) {
        if !organized.lenses.is_empty() && !self.spaces_visible() {
            self.set_visible(ui, true);
        }
        self.sync_windows(ui);
        self.pending_new_lenses.extend(&organized.lenses);
        self.sync_watches(ui);
        self.resync_desktop_layer(ui);
        self.schedule_save(ui);
        if let Some(report) = report(&organized) {
            ui.alert(TITLE, &report);
        }
    }
}

/// Moves one confirmed file to its planned path and returns where it landed.
/// `other_drives` turns off after a move to another drive fails, so that
/// cancelling the shell's progress window is not answered with the next one.
fn file_away(
    ui: &mut Option<&mut Ui>,
    file: &PlannedMove,
    other_drives: &mut bool,
) -> Result<PathBuf, Stayed> {
    if !file.from.is_file() {
        return Err(Stayed::Gone);
    }
    match move_exact(&file.from, &file.to) {
        Ok(()) => Ok(file.to.clone()),
        Err(StoreError::Taken(_)) => Err(Stayed::NameTaken),
        Err(StoreError::OtherVolume(_)) if *other_drives => {
            let landed = file_on_other_drive(ui, file);
            *other_drives = !matches!(landed, Err(Stayed::Failed));
            landed
        }
        Err(error) => {
            tracing::warn!(%error, "could not file away a desktop file");
            Err(Stayed::Failed)
        }
    }
}

/// The shell copies the file and removes the original. It gives a name taken
/// at the last moment a free one, so the path it reports is the one recorded.
fn file_on_other_drive(ui: &mut Option<&mut Ui>, file: &PlannedMove) -> Result<PathBuf, Stayed> {
    if file.to.exists() {
        return Err(Stayed::NameTaken);
    }
    let (Some(ui), Some(folder)) = (ui.as_deref_mut(), file.to.parent()) else {
        return Err(Stayed::Failed);
    };
    let landed = ui
        .transfer_files(
            std::slice::from_ref(&file.from),
            folder,
            true,
            OnCollision::Rename,
        )
        .and_then(|landed| landed.into_iter().next())
        .ok_or(Stayed::Failed)?;
    if file.from.exists() {
        return Err(Stayed::Copied(landed));
    }
    Ok(landed)
}

fn offer_text(files: usize) -> String {
    format!(
        "{files} pictures, documents, and other files on your desktop could go to folders of \
         their own. You see a preview first, and nothing moves until you choose Apply.\n\n\
         You can do this later with Organize desktop\u{2026} in the tray menu."
    )
}

/// What to tell the user, or `None` when everything they chose was done.
fn report(organized: &Organized) -> Option<String> {
    let stayed = organized.stayed.iter().map(|(path, why)| {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        match why {
            Stayed::Gone => format!("{name}: it is no longer on the desktop"),
            Stayed::Claimed => format!("{name}: it is in a space now"),
            Stayed::NameTaken => format!("{name}: the folder already has a file with that name"),
            Stayed::Copied(to) => format!(
                "{name}: it was copied to {}, but the original could not be removed",
                to.display()
            ),
            Stayed::Failed => format!("{name}: it could not be moved"),
        }
    });
    let lenses = organized
        .without_lens
        .iter()
        .map(|folder| format!("No lens could be created for {}", folder.display()));
    let problems: Vec<String> = stayed.chain(lenses).collect();
    if problems.is_empty() {
        return None;
    }
    let mut lines = vec![format!(
        "Plinth moved {}, but could not do everything you chose:",
        counted(organized.moved, "file")
    )];
    let shown = problems.iter().take(MAX_REPORTED);
    lines.extend(shown.map(|problem| format!("\u{2022} {problem}")));
    if problems.len() > MAX_REPORTED {
        lines.push(format!(
            "\u{2022} \u{2026}and {} more",
            problems.len() - MAX_REPORTED
        ));
    }
    Some(lines.join("\n"))
}

#[cfg(test)]
mod tests;
